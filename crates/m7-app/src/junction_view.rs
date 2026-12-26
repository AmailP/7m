//! Junctions of a baked road scene on screen: the junction patches' paved surface (cut
//! cleanly along the paved edge and the verge edge of the baked distance field), the
//! raised kerbed islands, and the scene's paint list (junction lane and edge lines, stop
//! and give-way lines, hatched areas). Same flat-shaded vertex-colour style as `road_view`.
//!
//! Inside a patch rectangle the ribbons' own quads and flag markings are not drawn (see
//! `road_view`): this module draws everything paved there, the terrain mesh dips under it.

use crate::meshes::MeshBuilder;
use crate::road_view::{hash, shade, v3, Tiles, ASPHALT, PAINT, VERGE};
use crate::scenery_view::{area2, centroid, clip, offset, out_normal, triangulate};
use bevy::prelude::*;
use m7_scene::format::{paint, Paint, Patch};
use m7_scene::terrain::{KERB_EDGE, SQUARE_EDGE};
use m7_scene::{Scene, SceneTerrain};

/// Junction surface and islands.
pub(crate) const LAYER_JUNCTION: u8 = 7;
/// The scene's paint list.
pub(crate) const LAYER_JPAINT: u8 = 8;

/// Paint above the junction surface [m] (the surface mesh is linear between 0.5 m nodes,
/// the paint samples the exact surface).
const JLIFT: f64 = 0.016;
/// Skirt under the verge's outer edge [m].
const SKIRT_DEPTH: f32 = 0.6;
const KERB: [f32; 4] = [0.80, 0.79, 0.75, 1.0];
const SOIL: [f32; 4] = [0.47, 0.40, 0.29, 1.0];
const PLANTED: [f32; 4] = [0.38, 0.44, 0.23, 1.0];
/// Width of a kerb stone's top [m].
const KERB_TOP: f64 = 0.2;

type P2 = [f64; 2];

fn mix(a: [f32; 4], b: [f32; 4], t: f32) -> [f32; 4] {
    [
        a[0] + (b[0] - a[0]) * t,
        a[1] + (b[1] - a[1]) * t,
        a[2] + (b[2] - a[2]) * t,
        1.0,
    ]
}

fn smoothstep(x: f64) -> f64 {
    let t = x.clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

/// The scene's raised islands with a kerb (outline and lookup grid, `IslandOutline`).
pub(crate) struct Islands {
    v: Vec<m7_scene::terrain::IslandOutline>,
}

impl Islands {
    pub(crate) fn new(scene: &Scene) -> Islands {
        let v = scene
            .islands
            .iter()
            .filter(|i| i.kerb > 0.0 && i.pts.len() >= 3)
            .map(m7_scene::terrain::IslandOutline::new)
            .collect();
        Islands { v }
    }

    /// Whether (x, z) is inside an island grown by `grow` m (the terrain mesh dips there).
    pub(crate) fn near(&self, x: f64, z: f64, grow: f64) -> bool {
        self.v
            .iter()
            .any(|o| o.inset(x, z, grow).is_some_and(|u| u > -grow))
    }

    /// The height the physics adds for kerbs at (x, z) (see `SceneTerrain::patch_height`).
    pub(crate) fn kerb_add(&self, x: f64, z: f64) -> f64 {
        let mut h = 0.0;
        for o in &self.v {
            if let Some(u) = o.inset(x, z, 0.0) {
                if u > 0.0 {
                    h += o.kerb() * smoothstep(u / KERB_EDGE);
                }
            }
        }
        h
    }
}

/// The paved / ground surface without the islands' kerbs (what the asphalt, the paint and
/// the island bases sit on).
pub(crate) fn surface_y(t: &SceneTerrain, isl: &Islands, x: f64, z: f64) -> f64 {
    t.height_at_bare(x, z) - isl.kerb_add(x, z)
}

/// Rectangles [x0, x1, z0, z1] in which the junction patches take the roads' place: a patch's
/// own, or those it holds (one that several patches hold a part of once).
pub(crate) fn patch_rects(t: &SceneTerrain) -> Vec<[f64; 4]> {
    let whole = t.patches().filter(|p| p.within.is_empty()).map(|p| {
        [
            p.x0,
            p.x0 + p.cell * (p.nx - 1) as f64,
            p.z0,
            p.z0 + p.cell * (p.nz - 1) as f64,
        ]
    });
    let mut held = std::collections::BTreeSet::new();
    let parts = t.patches().flat_map(|p| p.within.iter().copied()).filter(|r| held.insert(r.map(f64::to_bits)));
    whole.chain(parts).collect()
}

/// The junctions' rectangles (`patch_rects`), found by place: a town's brick has a thousand,
/// and each piece of road and each point of the ground beside it asks for those over it.
pub(crate) struct Rects {
    all: Vec<[f64; 4]>,
    /// Which of them reach into each square of `RECTS_CELL`.
    cells: std::collections::HashMap<(i32, i32), Vec<u32>>,
}

const RECTS_CELL: f64 = 64.0;

impl Rects {
    pub(crate) fn new(all: Vec<[f64; 4]>) -> Rects {
        let mut cells: std::collections::HashMap<(i32, i32), Vec<u32>> = Default::default();
        let at = |v: f64| (v / RECTS_CELL).floor() as i32;
        for (n, r) in all.iter().enumerate() {
            for i in at(r[0])..=at(r[1]) {
                for k in at(r[2])..=at(r[3]) {
                    cells.entry((i, k)).or_default().push(n as u32);
                }
            }
        }
        Rects { all, cells }
    }

    pub(crate) fn all(&self) -> &[[f64; 4]] {
        &self.all
    }

    /// Whether one of them holds the point (their edges are theirs).
    pub(crate) fn hold(&self, x: f64, z: f64) -> bool {
        let c = ((x / RECTS_CELL).floor() as i32, (z / RECTS_CELL).floor() as i32);
        self.cells.get(&c).is_some_and(|v| v.iter().any(|&n| inside_any(&self.all[n as usize..=n as usize], x, z)))
    }
}

pub(crate) fn inside_any(rects: &[[f64; 4]], x: f64, z: f64) -> bool {
    rects
        .iter()
        .any(|r| x >= r[0] && x <= r[1] && z >= r[2] && z <= r[3])
}

/// A square's outline in a junction patch, its bounding box and its paving
/// (`paint::SQUARE`, `PAVEMENT` or `SETTS`).
type SquareOutline<'a> = (&'a [P2], [f64; 4], u8);

pub(crate) fn spawn_junctions(tiles: &mut Tiles, scene: &Scene, t: &SceneTerrain, isl: &Islands) {
    let squares: Vec<SquareOutline> = scene
        .paint
        .iter()
        .filter(|p| matches!(p.kind, paint::SQUARE | paint::PAVEMENT | paint::SETTS) && p.pts.len() >= 3)
        .map(|p| {
            (
                p.pts.as_slice(),
                crate::road_view::bbox2(p.pts.iter().copied()),
                p.kind,
            )
        })
        .collect();
    let town = crate::scene::town_look(scene);
    for (pi, p) in t.patches().enumerate() {
        if tiles.overlaps(
            [
                p.x0,
                p.x0 + p.cell * (p.nx - 1) as f64,
                p.z0,
                p.z0 + p.cell * (p.nz - 1) as f64,
            ],
            4.0,
        ) {
            patch_surface(tiles, t, isl, pi, p, &squares, town);
        }
    }
    for o in &isl.v {
        if tiles.overlaps(o.bb(), 4.0) {
            island(tiles, t, isl, o);
        }
    }
    for p in scene
        .paint
        .iter()
        .filter(|p| !matches!(p.kind, paint::SQUARE | paint::PAVEMENT | paint::SETTS))
    {
        if tiles.overlaps(crate::road_view::bbox2(p.pts.iter().copied()), 4.0) {
            paint_item(tiles, t, isl, p);
        }
    }
}

// ---------------------------------------------------------------------------------------
// Patch surface
// ---------------------------------------------------------------------------------------

/// A polygon vertex while cutting cells along the distance field: position, signed
/// distance, and whether it lies on the verge's outer edge.
#[derive(Clone, Copy)]
struct Cv {
    p: Vec3,
    s: f64,
    edge: bool,
}

/// The part of a convex polygon where `s <= c` (`below`) or `s >= c`; new vertices are
/// interpolated. With `mark`, vertices on the cut are flagged as edge vertices.
fn clip_s(poly: &[Cv], c: f64, below: bool, mark: bool) -> Vec<Cv> {
    let f = |v: &Cv| if below { v.s - c } else { c - v.s };
    let n = poly.len();
    let mut out = Vec::with_capacity(n + 2);
    for i in 0..n {
        let (a, b) = (poly[i], poly[(i + 1) % n]);
        let (fa, fb) = (f(&a), f(&b));
        if fa <= 0.0 {
            out.push(Cv {
                edge: a.edge || (mark && fa.abs() < 1e-9),
                ..a
            });
        }
        if (fa < 0.0 && fb > 0.0) || (fa > 0.0 && fb < 0.0) {
            let t = fa / (fa - fb);
            out.push(Cv {
                p: a.p.lerp(b.p, t as f32),
                s: a.s + (b.s - a.s) * t,
                edge: mark || (a.edge && b.edge),
            });
        }
    }
    out
}

fn fan(bld: &mut MeshBuilder, poly: &[Cv]) {
    if poly.len() < 3 {
        return;
    }
    let c = poly.iter().map(|v| v.p).sum::<Vec3>() / poly.len() as f32;
    for k in 1..poly.len() - 1 {
        bld.tri(poly[0].p, poly[k].p, poly[k + 1].p, Some(c - Vec3::Y));
    }
}

/// What a piece of a junction patch's paving is laid in where that is not asphalt: the
/// surface the tyres feel there (`SceneTerrain::surface_near_model`), coloured as the street's own
/// ribbon (`road_view::road_mesh`).
struct Laid {
    colour: [f32; 4],
}

/// The surface kind (`surf::*`) a junction patch's paving is laid in at `q`, and the street
/// it comes from; asphalt without its street, whose joins do not show.
fn laid_kind(t: &SceneTerrain, q: Vec3) -> (u8, Option<m7_scene::terrain::Hit>) {
    use m7_scene::format::surf;
    use m7_scene::terrain::Surface;
    let (x, z) = (crate::meshes::wx(q.x), crate::meshes::wz(q.z));
    // (on the patch's own level, under a deck above it)
    let (felt, hit) = t.surface_near_model(x, z, q.y as f64 + 0.3);
    match felt {
        Surface::Asphalt => (surf::ASPHALT, None),
        Surface::Stone => (surf::STONE, hit.filter(|h| h.lat.surf == surf::STONE)),
        // (paint, and a spot off the paving felt but drawn paved - a filled hole, the
        // smoothed edge: the street's there)
        _ => {
            let off = |h: &m7_scene::terrain::Hit| h.d.abs() - h.lat.asphalt(h.d) + h.beyond;
            match hit.or_else(|| t.hits(x, z).into_iter().flatten().min_by(|a, b| off(a).total_cmp(&off(b)))) {
                Some(h) if h.lat.surf != surf::ASPHALT => (h.lat.surf, Some(h)),
                _ => (surf::ASPHALT, None),
            }
        }
    }
}

/// Draws a convex piece of a junction patch's paving in what is laid there, `asphalt` its
/// colour where that is asphalt: cut in two where the border between two surfaces, or two
/// stone streets, crosses it.
fn pave(bld: &mut MeshBuilder, t: &SceneTerrain, poly: &[Vec3], asphalt: [f32; 4], jit: f32) {
    let n = poly.len();
    if n < 3 {
        return;
    }
    let of = |q: Vec3| {
        let (kind, hit) = laid_kind(t, q);
        (kind, hit.map(|h| h.road))
    };
    let at: Vec<_> = poly.iter().map(|&q| of(q)).collect();
    let turns: Vec<usize> = (0..n).filter(|&j| at[j] != at[(j + 1) % n]).collect();
    let mut parts = vec![poly.to_vec()];
    // (two surfaces, each at corners in a row; more meeting in one cell are drawn as the
    // piece's middle)
    if let [a, b] = turns[..] {
        let cross = |j: usize| {
            let (mut p, mut q) = (poly[j], poly[(j + 1) % n]);
            // (to under a centimetre on a 3 m cell)
            for _ in 0..9 {
                let m = (p + q) / 2.0;
                if of(m) == at[j] { p = m } else { q = m }
            }
            (p + q) / 2.0
        };
        let (ca, cb) = (cross(a), cross(b));
        let one = [ca].into_iter().chain((a + 1..=b).map(|j| poly[j])).chain([cb]).collect();
        let two = [cb].into_iter().chain((b + 1..=a + n).map(|j| poly[j % n])).chain([ca]).collect();
        parts = vec![one, two];
    }
    for part in &parts {
        match Laid::at(t, part, jit) {
            Some(l) => l.draw(bld, part),
            None => Laid { colour: asphalt }.draw(bld, part),
        }
    }
}

impl Laid {
    /// What the piece `poly` is laid in, asked at its middle; None for asphalt.
    fn at(t: &SceneTerrain, poly: &[Vec3], jit: f32) -> Option<Laid> {
        use m7_scene::format::surf;
        let (kind, _) = laid_kind(t, poly.iter().copied().sum::<Vec3>() / poly.len().max(1) as f32);
        match kind {
            surf::STONE => Some(Laid { colour: crate::setts_view::LAID }),
            surf::GRAVEL => Some(Laid { colour: shade(crate::road_view::GRAVEL, 0.93 + 0.14 * jit) }),
            _ => None,
        }
    }

    /// Draws the piece in its colour (setts: `setts_view::LAID`).
    fn draw(&self, bld: &mut MeshBuilder, poly: &[Vec3]) {
        let c = poly.iter().copied().sum::<Vec3>() / poly.len() as f32;
        bld.colour = self.colour;
        for e in 1..poly.len() - 1 {
            bld.tri(poly[0], poly[e], poly[e + 1], Some(c - Vec3::Y));
        }
    }
}

/// The patch's paved area (sdf <= 0: asphalt, or what the street there is laid in, `Laid`)
/// and verge (0 < sdf < 1, gravel) on its 0.5 m raster, the cells cut along both contours so the edges are smooth, a skirt
/// under the verge's outer edge. Beyond the verge the terrain mesh shows the ground.
fn patch_surface(
    tiles: &mut Tiles,
    t: &SceneTerrain,
    isl: &Islands,
    pi: usize,
    p: &Patch,
    squares: &[SquareOutline],
    town: bool,
) {
    let (nx, nz) = (p.nx, p.nz);
    let mut hy = vec![f32::NAN; nx * nz];
    let node = |i: usize, k: usize| (p.x0 + i as f64 * p.cell, p.z0 + k as f64 * p.cell);
    let mut sd = smooth_sdf(p, isl);
    fill_holes(p, &mut sd);
    // A square's paving (lighter) where no street's asphalt runs, decided at the nodes
    // (0 not yet known, 1 street asphalt, 2 square paving).
    let mut sqn = vec![0u8; nx * nz];
    let street = |x: f64, z: f64| {
        t.hits(x, z)
            .iter()
            .flatten()
            .any(|h| h.d.abs() <= h.lat.asphalt(h.d) + SQUARE_EDGE)
    };
    // (nor in a seam between streets' asphalt, under 4 m across: a pale fleck in the middle
    // of a piazza's asphalt where two streets' ribbons left a gap between them)
    let seam = |x: f64, z: f64| {
        (0..4).any(|k| {
            let a = k as f64 * std::f64::consts::FRAC_PI_4;
            let (dx, dz) = (a.cos(), a.sin());
            [1.0, -1.0].iter().all(|sg| {
                (1..=8)
                    .any(|j| street(x + sg * 0.25 * j as f64 * dx, z + sg * 0.25 * j as f64 * dz))
            })
        })
    };
    // (and how far a node lies outside the streets' asphalt, negative on it: where only
    // that decides between two nodes, the line between paving and asphalt crosses the
    // cell's side where it is zero - at the sides' midpoints it ran in steps of a cell,
    // a saw-tooth along a street crossing a piazza at a shallow angle, road68_00045)
    let margin = |x: f64, z: f64| {
        t.hits(x, z)
            .iter()
            .flatten()
            .map(|h| h.d.abs() - h.lat.asphalt(h.d) - SQUARE_EDGE)
            .fold(f64::INFINITY, f64::min)
    };
    let mut sqm = vec![f64::NAN; nx * nz];
    let mut in_sq = |i: usize, k: usize| {
        let j = k * nx + i;
        if sqn[j] == 0 {
            let (x, z) = node(i, k);
            let poly = squares.iter().any(|(q, bb, _)| {
                x >= bb[0] - 1.0
                    && x <= bb[1] + 1.0
                    && z >= bb[2] - 1.0
                    && z <= bb[3] + 1.0
                    && point_in(q, x, z)
            });
            let m = margin(x, z);
            let q = poly && m > 0.0 && !seam(x, z);
            // (the margin only where the street alone decides)
            sqm[j] = if poly && (q || m <= 0.0) { m } else { f64::NAN };
            sqn[j] = if q { 2 } else { 1 };
        }
        (sqn[j] == 2, sqm[j])
    };
    // (`low`: every sixth node, a 3 m grid, and every third, 1.5 m, in a 3 m block that a
    // retaining wall's cut reaches (`wall_cut` is asked at a cell's centre and reaches 1 m
    // from the wall's line: at 3 m a cell the line crosses could be missed, its face drawn
    // across the step). Cefalù's paving at 1.5 m everywhere: 106 k of the 429 k triangles of
    // the worst `low` view, at 3 m everywhere 47 k (`stream::tests::low_quality_budget`,
    // full bake of 2026-12-17). A 1.5 m block meets a 3 m one with a node in the middle of the coarse
    // edge, under which the skirts reach. Only with the town work's look, `town`
    // (`scene::town_look`); without it 1.5 m everywhere.)
    // (whether the patch has any but asphalt: a street, asked every 2 m, or a square in
    // setts; the paving of one without is not asked piece by piece)
    let every = ((2.0 / p.cell) as usize).max(1);
    let mixed = squares.iter().any(|(_, bb, k)| *k == paint::SETTS && bb[0] <= p.x0 + nx as f64 * p.cell && bb[1] >= p.x0 && bb[2] <= p.z0 + nz as f64 * p.cell && bb[3] >= p.z0) || (0..nz).step_by(every).any(|k| {
        (0..nx).step_by(every).any(|i| {
            let (x, z) = node(i, k);
            t.hits(x, z).iter().flatten().any(|h| h.lat.surf != m7_scene::format::surf::ASPHALT)
        })
    });
    let (fine, coarse) = match (crate::road_view::low_geometry(), town) {
        (true, true) => (3, 6),
        (true, false) => (3, 3),
        (false, _) => (1, 1),
    };
    let bnx = (nx - 1).div_ceil(coarse);
    let mut walled: Vec<Option<bool>> = vec![None; bnx * (nz - 1).div_ceil(coarse)];
    // (a block whose cells are filed in more than one brick is drawn in its smallest cells
    // there: the brick beside may be in the near detail)
    let apart = |tiles: &Tiles, i: usize, k: usize, n: usize| {
        let at = |a: usize, b: usize| {
            let (x, z) = node(a, b);
            [x + 0.25, z + 0.25]
        };
        n > 1 && tiles.apart(&[at(i, k), at(i + n - 1, k), at(i, k + n - 1), at(i + n - 1, k + n - 1)])
    };
    let mut split: Vec<Option<bool>> = vec![None; walled.len()];
    // (whether the cells of a block lie in the part the patch takes up: all, or some)
    let held = |i: usize, k: usize, n: usize| {
        let in_it = |(i, k): (usize, usize)| {
            let (x, z) = node(i, k);
            p.within.is_empty() || inside_any(&p.within, x + 0.5 * p.cell, z + 0.5 * p.cell)
        };
        let mut all = (k..(k + n).min(nz - 1)).flat_map(|k| (i..(i + n).min(nx - 1)).map(move |i| (i, k))).map(in_it);
        let first = all.next().unwrap_or(false);
        (first, all.all(|h| h == first))
    };
    for k in 0..nz - 1 {
        for i in 0..nx - 1 {
            let (bi, bk) = (i / coarse, k / coarse);
            let split = *split[bk * bnx + bi].get_or_insert_with(|| {
                apart(tiles, bi * coarse, bk * coarse, coarse) || coarse > 1 && !held(bi * coarse, bk * coarse, coarse).1
            });
            if !split && (i % fine != 0 || k % fine != 0) {
                continue;
            }
            let wall = *walled[bk * bnx + bi].get_or_insert_with(|| {
                coarse > fine && (0..coarse).step_by(fine).any(|dk| {
                    (0..coarse).step_by(fine).any(|di| {
                        let (x, z) = node(bi * coarse + di, bk * coarse + dk);
                        let m = 0.5 * fine as f64 * p.cell;
                        t.wall_cut(pi, x + m, z + m).is_some()
                    })
                })
            });
            let st = match (split, wall) {
                (true, _) if apart(tiles, i / fine * fine, k / fine * fine, fine) || fine > 1 && !held(i / fine * fine, k / fine * fine, fine).1 => 1,
                (true, _) | (_, true) => fine,
                _ => coarse,
            };
            if i % st != 0 || k % st != 0 {
                continue;
            }
            if !held(i, k, 1).0 {
                continue;
            }
            let (i1, k1) = ((i + st).min(nx - 1), (k + st).min(nz - 1));
            let idx = [k * nx + i, k * nx + i1, k1 * nx + i1, k1 * nx + i];
            let s4 = idx.map(|j| sd[j]);
            // A kerbed pavement runs up to 2 m past the paved edge.
            let kerbed = !p.kerb.is_empty() && idx.iter().any(|&j| p.kerb[j] > 0.0);
            let lim = if kerbed { 2.0 } else { 1.0 };
            if s4.iter().all(|&s| s >= lim) {
                continue;
            }
            // (only the chunk's own cells are drawn, by the place `tiles.at` takes below: a
            // town's one patch reaches over dozens of chunks)
            let (cx, cz) = node(i, k);
            if !tiles.near(cx + 0.25, cz + 0.25, 0.0) {
                continue;
            }
            let ij = [(i, k), (i1, k), (i1, k1), (i, k1)];
            let mut v = [Vec3::ZERO; 4];
            for c in 0..4 {
                let (x, z) = node(ij[c].0, ij[c].1);
                if hy[idx[c]].is_nan() {
                    hy[idx[c]] = (surface_y(t, isl, x, z) - t.patch_kerb(x, z)) as f32;
                }
                v[c] = crate::road_view::v3(x, hy[idx[c]] as f64, z); // from the thread's origin (made chunk-relative later)
            }
            // A retaining wall's line across the cell (`SceneTerrain::wall_cut`): the cell is
            // cut along it, each side at its own level up to the line (inside the wall), no
            // face across the step rising in front of the wall's lower face.
            let cut = {
                let m = 0.5 * st as f64 * p.cell;
                t.wall_cut(pi, cx + m, cz + m).and_then(|c| {
                    let f: [f64; 4] = v.map(|q| (crate::meshes::wx(q.x) - c.at[0]) * c.n[0] + (crate::meshes::wz(q.z) - c.at[1]) * c.n[1]);
                    (f.iter().any(|&a| a > 0.0) && f.iter().any(|&a| a < 0.0)).then_some((c, f))
                })
            };
            let bld = tiles.at(cx + 0.25, cz + 0.25, LAYER_JUNCTION);
            let jit = hash(cx.floor() as i64, cz.floor() as i64 + 7777);
            let sqv = ij.map(|(a, b)| in_sq(a, b));
            let sq4 = sqv.map(|q| q.0);
            // (a footway's paving in the village pavements' grey; a square paved in setts in
            // the stone streets' setts, as `SceneTerrain::surface` has it)
            // (asked at the drawn cell's centre; without the town work's look, `town`, half a
            // lattice cell in from its corner, as before it)
            let pm = if town {
                0.5 * st as f64 * p.cell
            } else {
                0.5 * p.cell
            };
            let paved_as = |kind: u8| {
                squares.iter().any(|(q, bb, k)| {
                    *k == kind
                        && cx + pm >= bb[0]
                        && cx + pm <= bb[1]
                        && cz + pm >= bb[2]
                        && cz + pm <= bb[3]
                        && point_in(q, cx + pm, cz + pm)
                })
            };
            let sq_paving = if paved_as(paint::PAVEMENT) {
                shade(crate::road_view::PAVEMENT, 0.95 + 0.08 * jit)
            } else if paved_as(paint::SETTS) {
                crate::setts_view::LAID
            } else {
                shade(SQUARE_PAVING, 0.95 + 0.1 * jit)
            };
            let street_asphalt = shade(ASPHALT, 0.97 + 0.06 * jit);
            // (A cell on the line between the two: split on the diagonal that follows it,
            // each half coloured by the most of its corners.)
            let n_sq = sq4.iter().filter(|&&q| q).count();
            let asphalt = if n_sq >= 2 { sq_paving } else { street_asphalt };
            let verge = shade(VERGE, 0.95 + 0.1 * jit);
            if s4.iter().all(|&s| s <= 0.0) && cut.is_none() {
                // (a stone or gravel street crossing the patch keeps its own surface)
                if mixed && n_sq == 0 {
                    pave(bld, t, &v, asphalt, jit);
                } else if n_sq == 0 || n_sq == 4 {
                    bld.colour = asphalt;
                    let c = (v[0] + v[2]) / 2.0;
                    bld.quad(v[0], v[1], v[2], v[3], Some(c - Vec3::Y));
                } else {
                    // Marching squares on the nodes' decision: the line runs through the
                    // edge midpoints (a corner cut off, or the cell halved).
                    let mid = |a: usize, b: usize| {
                        let (ma, mb) = (sqv[a].1, sqv[b].1);
                        let f = if ma.is_finite() && mb.is_finite() && (ma > 0.0) != (mb > 0.0) {
                            (ma / (ma - mb)).clamp(0.05, 0.95) as f32
                        } else {
                            0.5
                        };
                        v[a] + (v[b] - v[a]) * f
                    };
                    let mut polys: Vec<(bool, Vec<Vec3>)> = Vec::new();
                    let odd: Vec<usize> = (0..4)
                        .filter(|&j| sq4[j] != sq4[(j + 1) % 4] && sq4[j] != sq4[(j + 3) % 4])
                        .collect();
                    if odd.len() == 1 {
                        let j = odd[0];
                        let (n1, n2, n3) = ((j + 1) % 4, (j + 2) % 4, (j + 3) % 4);
                        polys.push((sq4[j], vec![v[j], mid(j, n1), mid(j, n3)]));
                        polys.push((sq4[n2], vec![mid(j, n1), v[n1], v[n2], v[n3], mid(j, n3)]));
                    } else if odd.is_empty() {
                        // Two and two side by side: the pair 0-1 / 2-3 or 1-2 / 3-0.
                        let (a, b) = if sq4[0] == sq4[1] { (0, 1) } else { (1, 2) };
                        let (c, d) = ((b + 1) % 4, (b + 2) % 4);
                        polys.push((sq4[a], vec![v[a], v[b], mid(b, c), mid(d, a)]));
                        polys.push((sq4[c], vec![mid(b, c), v[c], v[d], mid(d, a)]));
                    } else {
                        // (A saddle: each half by the most of its corners.)
                        for tri in [[0, 1, 2], [0, 2, 3]] {
                            let m = tri.iter().filter(|&&j| sq4[j]).count();
                            polys.push((m >= 2, tri.iter().map(|&j| v[j]).collect()));
                        }
                    }
                    for (q, poly) in polys {
                        if mixed && !q {
                            pave(bld, t, &poly, street_asphalt, jit);
                            continue;
                        }
                        bld.colour = if q { sq_paving } else { street_asphalt };
                        let c = poly.iter().copied().sum::<Vec3>() / poly.len() as f32;
                        for e in 1..poly.len() - 1 {
                            bld.tri(poly[0], poly[e], poly[e + 1], Some(c - Vec3::Y));
                        }
                    }
                }
                continue;
            }
            // Split along the diagonal with the smaller sdf change (follows the contour); a cut
            // cell in the two parts either side of the wall's line, fanned.
            let tris: Vec<Vec<Cv>> = if let Some((c, f)) = cut {
                let corner = |j: usize| Cv {
                    p: v[j],
                    s: s4[j],
                    edge: false,
                };
                let mut out = Vec::new();
                for sg in [1.0, -1.0] {
                    let mut poly: Vec<Cv> = Vec::new();
                    for j in 0..4 {
                        let jn = (j + 1) % 4;
                        let (fa, fb) = (sg * f[j], sg * f[jn]);
                        if fa >= 0.0 {
                            poly.push(corner(j));
                        }
                        if (fa > 0.0 && fb < 0.0) || (fa < 0.0 && fb > 0.0) {
                            let u = fa / (fa - fb);
                            let q = v[j].lerp(v[jn], u as f32);
                            // (on the line: this side's level, just off it)
                            let (x, z) = (crate::meshes::wx(q.x) + sg * 0.01 * c.n[0], crate::meshes::wz(q.z) + sg * 0.01 * c.n[1]);
                            let y = (surface_y(t, isl, x, z) - t.patch_kerb(x, z)) as f32;
                            poly.push(Cv {
                                p: Vec3::new(q.x, y, q.z),
                                s: s4[j] + (s4[jn] - s4[j]) * u,
                                edge: false,
                            });
                        }
                    }
                    for e in 1..poly.len().saturating_sub(1) {
                        out.push(vec![poly[0], poly[e], poly[e + 1]]);
                    }
                }
                out
            } else {
                let tris = if (s4[0] - s4[2]).abs() <= (s4[1] - s4[3]).abs() {
                    [[0, 1, 2], [0, 2, 3]]
                } else {
                    [[0, 1, 3], [1, 2, 3]]
                };
                tris.iter()
                    .map(|tri| {
                        tri.iter()
                            .map(|&j| Cv {
                                p: v[j],
                                s: s4[j],
                                edge: false,
                            })
                            .collect()
                    })
                    .collect()
            };
            for poly in tris {
                let p1 = clip_s(&poly, lim, true, true);
                if p1.len() < 3 {
                    continue;
                }
                let inner_part = clip_s(&p1, 0.0, true, false);
                if mixed && n_sq < 2 {
                    pave(bld, t, &inner_part.iter().map(|q| q.p).collect::<Vec<_>>(), asphalt, jit);
                } else {
                    bld.colour = asphalt;
                    fan(bld, &inner_part);
                }
                let outer = clip_s(&p1, 0.0, false, false);
                if kerbed {
                    // The pavement top (lifted by the patch's kerb) and the kerb face down
                    // to the paving along the paved edge.
                    let kerb_at = |q: Vec3| p.sample(&p.kerb, crate::meshes::wx(q.x), crate::meshes::wz(q.z)) as f32;
                    let lifted: Vec<Cv> = outer
                        .iter()
                        .map(|c| Cv {
                            p: c.p + Vec3::Y * kerb_at(c.p),
                            ..*c
                        })
                        .collect();
                    bld.colour = shade(crate::road_view::PAVEMENT, 0.95 + 0.08 * jit);
                    fan(bld, &lifted);
                    bld.colour = shade(crate::road_view::PAVEMENT, 0.8);
                    let m = outer.len();
                    // (The faces turn to the road: away from a point 1 m to the pavement's
                    // side of each edge, at the face's own height, the side from the piece's
                    // winding, so a piece concave towards the road turns every edge the
                    // same way. A point straight below a vertical face left its side to
                    // rounding, so half its triangles faced the pavement and were culled: a
                    // saw-tooth along the kerb.)
                    // (about the first vertex: world coordinates' products lose a small
                    // piece's area in f32)
                    let o = outer.first().map_or(Vec3::ZERO, |q| q.p);
                    let area2: f32 = (0..m)
                        .map(|e| {
                            let (a, b) = (outer[e].p - o, outer[(e + 1) % m].p - o);
                            a.x * b.z - b.x * a.z
                        })
                        .sum();
                    for e in 0..m {
                        let (a, b) = (outer[e], outer[(e + 1) % m]);
                        if a.s.abs() < 1e-9 && b.s.abs() < 1e-9 && a.p.distance_squared(b.p) > 1e-8
                        {
                            let (ka, kb) = (kerb_at(a.p), kerb_at(b.p));
                            if ka > 0.01 || kb > 0.01 {
                                // (left of a -> b in x, z is (-dz, dx): the inside of
                                // a ring of positive area)
                                let d = b.p - a.p;
                                let inward =
                                    Vec3::new(-d.z, 0.0, d.x).normalize_or_zero() * area2.signum();
                                let c = (a.p + b.p) * 0.5 + inward;
                                bld.quad(a.p, b.p, b.p + Vec3::Y * kb, a.p + Vec3::Y * ka, Some(c));
                            }
                        }
                    }
                    continue;
                }
                // (between two diverging ribbons: the gore island's grass, see `gore_grass`)
                let oc = outer.iter().map(|q| q.p).sum::<Vec3>() / outer.len().max(1) as f32;
                // (or any verge on an island enclosed by paving: the stepped verge contour
                // of the patch's raster showed as a tan band at the island's corner)
                // (never in a hole or narrow seam of the paving, `SceneTerrain::paving_hole`,
                // which leaves the gore islands enclosed by paving to the grass)
                let in_gore = outer.len() >= 3
                    && (t.surface(crate::meshes::wx(oc.x), crate::meshes::wz(oc.z)).1.is_some_and(|h| {
                        t.gore_half_plane(h.road, crate::meshes::wx(oc.x), crate::meshes::wz(oc.z))
                            .is_some()
                    }) || t.enclosed_by_paving(crate::meshes::wx(oc.x), crate::meshes::wz(oc.z)))
                    && !t.paving_hole(crate::meshes::wx(oc.x), crate::meshes::wz(oc.z));
                // (a sliver of verge whose middle the surface has as asphalt - a paved gore
                // or another ribbon's lane - is drawn as asphalt: a tan fleck at the island's
                // tip)
                // (and so is one in a hole or narrow seam of the paving where the ribbons, not
                // the patch, give the surface - its border's blend: the patch's raster left a
                // tan or grass fleck in a piazza's asphalt there; in its core the holes are
                // filled by `fill_holes`)
                let (ox, oz) = (crate::meshes::wx(oc.x), crate::meshes::wz(oc.z));
                let paved = outer.len() >= 3
                    && (matches!(
                        t.surface(ox, oz).0,
                        m7_scene::terrain::Surface::Asphalt | m7_scene::terrain::Surface::Paint | m7_scene::terrain::Surface::Stone
                    ) || (!in_gore && t.patch_sdf(ox, oz).is_none() && t.paving_hole(ox, oz)));
                // (a gore cell whose middle the surface has as a carriageway's asphalt is that
                // asphalt, unless it is the island's wedge on the paved gore, `island_wedge`:
                // the patch's verge contour and the ribbons' edges differ by a few decimetres,
                // grass slivers on the lanes at the motorway junction)
                let grass = in_gore && !(paved && !t.island_wedge(ox, oz));
                bld.colour = if grass {
                    crate::road_view::gore_grass(jit)
                } else if paved {
                    asphalt
                } else {
                    verge
                };
                if mixed && paved && !grass && n_sq < 2 {
                    pave(bld, t, &outer.iter().map(|q| q.p).collect::<Vec<_>>(), asphalt, jit);
                } else {
                    fan(bld, &outer);
                }
                // Skirt under the verge's outer edge (outwards, away from the paving).
                let inner = p1.iter().map(|q| q.p).sum::<Vec3>() / p1.len() as f32;
                bld.colour = if paved {
                    shade(ASPHALT, 0.8)
                } else {
                    shade(VERGE, 0.8)
                };
                for e in 0..p1.len() {
                    let (a, b) = (p1[e], p1[(e + 1) % p1.len()]);
                    if a.edge && b.edge && a.p.distance_squared(b.p) > 1e-6 {
                        let down = Vec3::Y * SKIRT_DEPTH;
                        bld.quad(a.p, b.p, b.p - down, a.p - down, Some(inner));
                    }
                }
            }
        }
    }
}

/// Widest unpaved hole in a patch's paving drawn paved [m from its edge]: a hole whose
/// every node lies at most this far from the paving is under 2 m across.
const HOLE_SD: f64 = 1.0;

/// Fills the holes in a patch's paving as drawn (distance field `sd`, the nodes' 4-connected
/// unpaved regions that do not reach the patch's border, no node of them more than
/// `HOLE_SD` from the paving): the raster leaves small unpaved spots between the streets'
/// ribbons in a piazza, drawn as a verge's tan (or grass) fleck in the middle of the
/// asphalt. Drawn only: the surface felt there stays as baked. Raised islands are paved
/// under their kerb (`smooth_sdf`) and so never a hole.
fn fill_holes(p: &Patch, sd: &mut [f64]) {
    let (nx, nz) = (p.nx, p.nz);
    let mut seen = vec![false; nx * nz];
    let mut stack = Vec::new();
    let mut comp = Vec::new();
    for start in 0..nx * nz {
        if seen[start] || sd[start] <= 0.0 {
            continue;
        }
        seen[start] = true;
        stack.push(start);
        comp.clear();
        let (mut border, mut wide) = (false, false);
        while let Some(j) = stack.pop() {
            comp.push(j);
            let (i, k) = (j % nx, j / nx);
            border |= i == 0 || k == 0 || i == nx - 1 || k == nz - 1;
            wide |= sd[j] > HOLE_SD;
            for (di, dk) in [(-1i64, 0i64), (1, 0), (0, -1), (0, 1)] {
                let (ii, kk) = (i as i64 + di, k as i64 + dk);
                if ii < 0 || kk < 0 || ii >= nx as i64 || kk >= nz as i64 {
                    continue;
                }
                let q = kk as usize * nx + ii as usize;
                if !seen[q] && sd[q] > 0.0 {
                    seen[q] = true;
                    stack.push(q);
                }
            }
        }
        if !border && !wide {
            for &j in &comp {
                sd[j] = -0.05;
            }
        }
    }
}

/// The patch's distance field as drawn: the baked one is measured between raster cells
/// (stair steps of a cell along diagonal edges, of several where an edge runs at a shallow
/// angle), so it is smoothed with a 5 x 5 binomial kernel three times (straight edges stay
/// where they are); around raised islands the paving runs
/// on under the kerb. A joined brick's distances are exact, and its patches meet side by side:
/// those stay as they are.
fn smooth_sdf(p: &Patch, isl: &Islands) -> Vec<f64> {
    let (nx, nz) = (p.nx, p.nz);
    const K: [f64; 5] = [1.0 / 16.0, 4.0 / 16.0, 6.0 / 16.0, 4.0 / 16.0, 1.0 / 16.0];
    let raw: Vec<f64> = p.sdf.iter().map(|&v| v as f64).collect();
    let mut cur = raw.clone();
    let mut out = raw.clone();
    // (three passes: the baked contour also steps by two to four cells where the paving
    // meets a ribbon at a shallow angle, a saw-tooth paved edge, road68_00045)
    for _ in 0..if p.within.is_empty() { 3 } else { 0 } {
        let mut tmp = vec![0.0; nx * nz];
        for k in 0..nz {
            for i in 0..nx {
                let mut a = 0.0;
                for (j, w) in K.iter().enumerate() {
                    let ii = (i as i64 + j as i64 - 2).clamp(0, nx as i64 - 1) as usize;
                    a += w * cur[k * nx + ii];
                }
                tmp[k * nx + i] = a;
            }
        }
        for k in 0..nz {
            for i in 0..nx {
                let mut a = 0.0;
                for (j, w) in K.iter().enumerate() {
                    let kk = (k as i64 + j as i64 - 2).clamp(0, nz as i64 - 1) as usize;
                    a += w * tmp[kk * nx + i];
                }
                // Keep the far field as baked (only the contours matter).
                out[k * nx + i] = if raw[k * nx + i].abs() > 2.0 {
                    raw[k * nx + i]
                } else {
                    a
                };
            }
        }
        cur.clone_from(&out);
    }
    for o in &isl.v {
        let bb = o.bb();
        let i0 = (((bb[0] - 1.0 - p.x0) / p.cell).floor().max(0.0) as usize).min(nx - 1);
        let i1 = (((bb[1] + 1.0 - p.x0) / p.cell).ceil().max(0.0) as usize).min(nx - 1);
        let k0 = (((bb[2] - 1.0 - p.z0) / p.cell).floor().max(0.0) as usize).min(nz - 1);
        let k1 = (((bb[3] + 1.0 - p.z0) / p.cell).ceil().max(0.0) as usize).min(nz - 1);
        for k in k0..=k1 {
            for i in i0..=i1 {
                let (x, z) = (p.x0 + i as f64 * p.cell, p.z0 + k as f64 * p.cell);
                if o.inset(x, z, 1.0).is_some_and(|u| u > -0.6) {
                    out[k * nx + i] = out[k * nx + i].min(-0.05);
                }
            }
        }
    }
    out
}

// ---------------------------------------------------------------------------------------
// Islands
// ---------------------------------------------------------------------------------------

/// How far under its kerb an island's earth lies [m].
const EARTH_UNDER: f64 = 0.03;

/// The paving under an island's flat top stays at least this far under it [m]; where the
/// ground rises more, the top is drawn on the ground.
const LID_CLEAR: f32 = 0.03;

/// A raised island: kerb faces all round, a kerb top band, a planted / earth top a little
/// below the kerb. The top follows the ground felt there, which may rise in the middle.
fn island(tiles: &mut Tiles, t: &SceneTerrain, isl: &Islands, o: &m7_scene::terrain::IslandOutline) {
    let (pts, kerb) = (o.pts(), o.kerb());
    let ring: Vec<P2> = if area2(pts) >= 0.0 {
        pts.to_vec()
    } else {
        pts.iter().rev().copied().collect()
    };
    let n = ring.len();
    let inner = offset(&ring, -KERB_TOP);
    let y = |q: P2| surface_y(t, isl, q[0], q[1]);
    let ys: Vec<f64> = ring.iter().map(|&q| y(q)).collect();
    let yi: Vec<f64> = inner.iter().map(|&q| y(q)).collect();
    let c = centroid(&ring);
    let bld = tiles.at(c[0], c[1], LAYER_JUNCTION);
    let below = v3(c[0], ys[0] - 1000.0, c[1]);
    for i in 0..n {
        let j = (i + 1) % n;
        let (a, b) = (ring[i], ring[j]);
        let o = out_normal(a, b);
        let mid = v3(
            0.5 * (a[0] + b[0]) - o[0],
            0.5 * (ys[i] + ys[j]),
            0.5 * (a[1] + b[1]) - o[1],
        );
        let jit = hash(i as i64, (c[0] * 10.0) as i64);
        bld.colour = shade(KERB, 0.86 + 0.06 * jit);
        bld.quad(
            v3(a[0], ys[i] - 0.08, a[1]),
            v3(b[0], ys[j] - 0.08, b[1]),
            v3(b[0], ys[j] + kerb, b[1]),
            v3(a[0], ys[i] + kerb, a[1]),
            Some(mid),
        );
        bld.colour = shade(KERB, 0.97 + 0.05 * jit);
        let (ia, ib) = (inner[i], inner[j]);
        bld.quad(
            v3(a[0], ys[i] + kerb, a[1]),
            v3(b[0], ys[j] + kerb, b[1]),
            v3(ib[0], yi[j] + kerb, ib[1]),
            v3(ia[0], yi[i] + kerb, ia[1]),
            Some(below),
        );
        // Inner lip down to the soil.
        let out = v3(
            0.5 * (ia[0] + ib[0]) + o[0],
            0.5 * (yi[i] + yi[j]),
            0.5 * (ia[1] + ib[1]) + o[1],
        );
        bld.colour = shade(KERB, 0.8);
        bld.quad(
            v3(ia[0], yi[i] + kerb, ia[1]),
            v3(ib[0], yi[j] + kerb, ib[1]),
            v3(ib[0], yi[j] + kerb - EARTH_UNDER, ib[1]),
            v3(ia[0], yi[i] + kerb - EARTH_UNDER, ia[1]),
            Some(out),
        );
    }
    let top = mix(SOIL, PLANTED, 0.35 + 0.4 * hash((c[0] * 10.0) as i64, 5));
    // (cut in cells at the kerb's inner edge)
    let step = if crate::road_view::low_geometry() { 1.0 } else { 0.5 };
    let cells = |lo: f64, hi: f64| (lo / step).floor() as i64..(hi / step).ceil() as i64;
    let bb = o.bb();
    let depth = |i: i64, k: i64| o.inset(i as f64 * step, k as f64 * step, 2.0).unwrap_or(-2.0);
    // (one flat lid, where the paving under it stays under it)
    let lid: Vec<[Vec3; 3]> = triangulate(&inner).into_iter().map(|t| t.map(|j| v3(inner[j][0], yi[j] + kerb - EARTH_UNDER, inner[j][1]))).collect();
    let through = |q: Vec3| {
        lid.iter().any(|t| {
            let side = |a: Vec3, b: Vec3| (b.x - a.x) * (q.z - a.z) - (b.z - a.z) * (q.x - a.x);
            let w = [side(t[1], t[2]), side(t[2], t[0]), side(t[0], t[1])];
            let sum: f32 = w.iter().sum();
            sum.abs() > 1e-6 && w.iter().all(|v| v / sum >= 0.0) && q.y > (0..3).map(|k| w[k] / sum * t[k].y).sum::<f32>() - LID_CLEAR
        })
    };
    // (a joined brick's islands alone: the baked scenes have whole blocks of houses as islands)
    let rises = t.patches().any(|p| !p.within.is_empty()) && cells(bb[2], bb[3]).any(|k| {
        cells(bb[0], bb[1]).any(|i| {
            let q = [i as f64 * step, k as f64 * step];
            depth(i, k) > KERB_TOP && through(v3(q[0], y(q), q[1]))
        })
    });
    if !rises {
        for (k, v) in lid.iter().enumerate() {
            let jit = hash(k as i64, (c[1] * 10.0) as i64);
            bld.colour = shade(top, 0.97 + 0.04 * jit);
            bld.tri(v[0], v[1], v[2], Some(below));
        }
        return;
    }
    for k in cells(bb[2], bb[3]) {
        for i in cells(bb[0], bb[1]) {
            let corner = |a: i64, b: i64| ((i + a) as f64 * step, (k + b) as f64 * step, KERB_TOP - depth(i + a, k + b));
            let c4 = [corner(0, 0), corner(1, 0), corner(1, 1), corner(0, 1)];
            if c4.iter().all(|c| c.2 >= 0.0) {
                continue;
            }
            let v = c4.map(|(x, z, s)| Cv { p: v3(x, y([x, z]) + kerb - EARTH_UNDER, z), s, edge: false });
            bld.colour = shade(top, 0.97 + 0.04 * hash((i as f64 * step).floor() as i64, (k as f64 * step).floor() as i64));
            for tri in if (v[0].s - v[2].s).abs() <= (v[1].s - v[3].s).abs() { [[0, 1, 2], [0, 2, 3]] } else { [[0, 1, 3], [1, 2, 3]] } {
                fan(bld, &clip_s(&tri.map(|j| v[j]), 0.0, true, false));
            }
        }
    }
}

// ---------------------------------------------------------------------------------------
// Paint
// ---------------------------------------------------------------------------------------

/// A polyline with arc length and mitred right-hand normals (`[-v.z, v.x]` for direction
/// `v`, the paint list's convention).
struct Line {
    p: Vec<P2>,
    cum: Vec<f64>,
    nrm: Vec<P2>,
}

impl Line {
    fn new(pts: &[P2]) -> Option<Line> {
        let mut p: Vec<P2> = Vec::with_capacity(pts.len());
        for &q in pts {
            if p.last()
                .is_none_or(|l: &P2| (l[0] - q[0]).hypot(l[1] - q[1]) > 1e-6)
            {
                p.push(q);
            }
        }
        if p.len() < 2 {
            return None;
        }
        let n = p.len();
        let seg_n: Vec<P2> = p
            .windows(2)
            .map(|w| {
                let (dx, dz) = (w[1][0] - w[0][0], w[1][1] - w[0][1]);
                let l = dx.hypot(dz);
                [-dz / l, dx / l]
            })
            .collect();
        let mut cum = vec![0.0; n];
        for i in 1..n {
            cum[i] = cum[i - 1] + (p[i][0] - p[i - 1][0]).hypot(p[i][1] - p[i - 1][1]);
        }
        let nrm = (0..n)
            .map(|i| {
                if i == 0 {
                    return seg_n[0];
                }
                if i == n - 1 {
                    return seg_n[n - 2];
                }
                let (a, b) = (seg_n[i - 1], seg_n[i]);
                let m = [a[0] + b[0], a[1] + b[1]];
                let l = m[0].hypot(m[1]);
                if l < 1e-6 {
                    return a;
                }
                let m = [m[0] / l, m[1] / l];
                let k = 1.0 / (m[0] * a[0] + m[1] * a[1]).max(0.5);
                [m[0] * k, m[1] * k]
            })
            .collect();
        Some(Line { p, cum, nrm })
    }

    fn len(&self) -> f64 {
        self.cum[self.cum.len() - 1]
    }

    /// Point and (mitred) normal at arc length `u` (clamped).
    fn at(&self, u: f64) -> (P2, P2) {
        let u = u.clamp(0.0, self.len());
        let i = match self.cum.binary_search_by(|c| c.total_cmp(&u)) {
            Ok(i) => i.min(self.p.len() - 2),
            Err(i) => i.saturating_sub(1).min(self.p.len() - 2),
        };
        let l = (self.cum[i + 1] - self.cum[i]).max(1e-12);
        let f = ((u - self.cum[i]) / l).clamp(0.0, 1.0);
        let (a, b) = (self.p[i], self.p[i + 1]);
        let (na, nb) = (self.nrm[i], self.nrm[i + 1]);
        (
            [a[0] + f * (b[0] - a[0]), a[1] + f * (b[1] - a[1])],
            [na[0] + f * (nb[0] - na[0]), na[1] + f * (nb[1] - na[1])],
        )
    }

    fn world(&self, u: f64, w: f64) -> P2 {
        let (p, n) = self.at(u);
        [p[0] + w * n[0], p[1] + w * n[1]]
    }

    /// Stations from u0 to u1: the vertices in between, pieces at most 1 m.
    fn stations(&self, u0: f64, u1: f64) -> Vec<f64> {
        let mut us = vec![u0];
        for &c in &self.cum {
            if c > u0 + 1e-6 && c < u1 - 1e-6 {
                us.push(c);
            }
        }
        us.push(u1);
        let mut out = vec![u0];
        for w in us.windows(2) {
            let k = ((w[1] - w[0]) / 1.0).ceil().max(1.0) as usize;
            for j in 1..=k {
                out.push(w[0] + (w[1] - w[0]) * j as f64 / k as f64);
            }
        }
        out
    }

    /// A strip from u0 to u1 between lateral offsets w0 and w1, draped.
    fn strip(
        &self,
        bld: &mut MeshBuilder,
        y: &dyn Fn(P2) -> f64,
        u0: f64,
        u1: f64,
        w0: f64,
        w1: f64,
    ) {
        if u1 <= u0 + 1e-4 {
            return;
        }
        let us = self.stations(u0, u1);
        let pt = |u: f64, w: f64| {
            let q = self.world(u, w);
            v3(q[0], y(q), q[1])
        };
        for s in us.windows(2) {
            let (a, b, c, d) = (pt(s[0], w0), pt(s[1], w0), pt(s[1], w1), pt(s[0], w1));
            bld.quad(a, b, c, d, Some((a + c) / 2.0 - Vec3::Y));
        }
    }
}

fn paint_item(tiles: &mut Tiles, t: &SceneTerrain, isl: &Islands, p: &Paint) {
    if p.pts.len() < 2 {
        return;
    }
    let c = p.pts[p.pts.len() / 2];
    let bld = tiles.at(c[0], c[1], LAYER_JPAINT);
    bld.colour = PAINT;
    let y = |q: P2| surface_y(t, isl, q[0], q[1]) + JLIFT;
    if p.kind == paint::HATCH && p.width <= 0.0 {
        hatch_polygon(bld, &y, p);
        return;
    }
    let Some(line) = Line::new(&p.pts) else {
        return;
    };
    let (len, hw) = (line.len(), 0.5 * p.width);
    match p.kind {
        paint::GIVE_WAY => {
            // Triangles with their base on the line, pointing back at the approaching
            // drivers (they travel along the right-hand normal).
            let (base, per) = (p.dash[0].max(0.1), p.dash[1].max(p.dash[0]).max(0.2));
            let count = ((len - base) / per).floor().max(0.0) as usize + 1;
            let start = 0.5 * (len - (count - 1) as f64 * per);
            for k in 0..count {
                let u = start + k as f64 * per;
                let (a, b, tip) = (
                    line.world(u - 0.5 * base, 0.0),
                    line.world(u + 0.5 * base, 0.0),
                    line.world(u, -p.width),
                );
                let (a, b, tip) = (
                    v3(a[0], y(a), a[1]),
                    v3(b[0], y(b), b[1]),
                    v3(tip[0], y(tip), tip[1]),
                );
                bld.tri(a, b, tip, Some((a + b + tip) / 3.0 - Vec3::Y));
            }
        }
        paint::HATCH => hatch_band(bld, &y, &line, p.width, p.dash[1].max(0.8)),
        _ => {
            let (dl, per) = (p.dash[0], p.dash[1]);
            // A lane or edge line is left out, in 0.5 m pieces, where it lies inside the
            // union of two or more ribbons' carriageways (where lanes fan out across each
            // other, only the union's outer edge keeps a line; before, every ribbon's lines
            // were drawn and crossed as a fan of curves in the middle of the asphalt).
            let lane = p.kind == paint::LINE && p.width < 0.5;
            let mut piece = |u0: f64, u1: f64| {
                if !lane {
                    line.strip(bld, &y, u0, u1, -hw, hw);
                    return;
                }
                let n = ((u1 - u0) / 0.5).ceil().max(1.0) as usize;
                for k in 0..n {
                    let (a, b) = (
                        u0 + (u1 - u0) * k as f64 / n as f64,
                        u0 + (u1 - u0) * (k + 1) as f64 / n as f64,
                    );
                    let m = line.world(0.5 * (a + b), 0.0);
                    if t.asphalt_ribbons(m[0], m[1]) < 2 {
                        line.strip(bld, &y, a, b, -hw, hw);
                    }
                }
            };
            if (p.kind == paint::LINE || p.kind == paint::ZEBRA)
                && per > 0.0
                && dl > 0.0
                && dl < per
            {
                // (A zebra: bars `dl` wide across the road, `width` deep along it.)
                let mut u = 0.0;
                while u < len {
                    piece(u, (u + dl).min(len));
                    u += per;
                }
            } else {
                piece(0.0, len);
            }
        }
    }
}

/// Hatched band along a line: outlines along both edges, diagonal stripes 0.5 m wide
/// every `per` m.
fn hatch_band(bld: &mut MeshBuilder, y: &dyn Fn(P2) -> f64, line: &Line, width: f64, per: f64) {
    let (len, hw) = (line.len(), 0.5 * width);
    let ow = 0.15f64.min(0.3 * hw);
    line.strip(bld, y, 0.0, len, -hw, -hw + ow);
    line.strip(bld, y, 0.0, len, hw - ow, hw);
    // Stripes at 45 degrees in the band's (u, w) frame, cut to the band.
    let sw = 0.5 * std::f64::consts::SQRT_2;
    let slabs = (width / 1.0).ceil().max(1.0) as usize;
    let mut u = -width;
    while u < len {
        let quad = vec![
            [u, -hw],
            [u + sw, -hw],
            [u + sw + width, hw],
            [u + width, hw],
        ];
        let mut q = clip(&quad, [-1.0, 0.0, 0.0]);
        if q.len() >= 3 {
            q = clip(&q, [1.0, 0.0, -len]);
        }
        for j in 0..slabs {
            if q.len() < 3 {
                break;
            }
            let (w0, w1) = (
                -hw + width * j as f64 / slabs as f64,
                -hw + width * (j + 1) as f64 / slabs as f64,
            );
            let mut s = clip(&q, [0.0, -1.0, w0]);
            if s.len() >= 3 {
                s = clip(&s, [0.0, 1.0, -w1]);
            }
            if s.len() < 3 {
                continue;
            }
            let v: Vec<Vec3> = s
                .iter()
                .map(|&uw| {
                    let p = line.world(uw[0], uw[1]);
                    v3(p[0], y(p), p[1])
                })
                .collect();
            let c = v.iter().copied().sum::<Vec3>() / v.len() as f32;
            for k in 1..v.len() - 1 {
                bld.tri(v[0], v[k], v[k + 1], Some(c - Vec3::Y));
            }
        }
        u += per;
    }
}

/// Hatched polygon: an outline just inside it, diagonal stripes 0.5 m wide every `dash[1]`
/// m at 45 degrees to its longest edge.
fn hatch_polygon(bld: &mut MeshBuilder, y: &dyn Fn(P2) -> f64, p: &Paint) {
    if p.pts.len() < 3 {
        return;
    }
    let ring: Vec<P2> = if area2(&p.pts) >= 0.0 {
        p.pts.clone()
    } else {
        p.pts.iter().rev().copied().collect()
    };
    let n = ring.len();
    let mut closed = ring.clone();
    closed.push(ring[0]);
    if let Some(line) = Line::new(&closed) {
        // Counter-clockwise ring: the right-hand normal points outwards.
        line.strip(bld, y, 0.0, line.len(), -0.15, 0.0);
    }
    let longest = (0..n)
        .max_by(|&i, &j| {
            let l = |k: usize| {
                (ring[(k + 1) % n][0] - ring[k][0]).hypot(ring[(k + 1) % n][1] - ring[k][1])
            };
            l(i).total_cmp(&l(j))
        })
        .unwrap_or(0);
    let e = [
        ring[(longest + 1) % n][0] - ring[longest][0],
        ring[(longest + 1) % n][1] - ring[longest][1],
    ];
    let el = e[0].hypot(e[1]).max(1e-9);
    let a = 0.25 * std::f64::consts::PI;
    let s = [
        (e[0] * a.cos() - e[1] * a.sin()) / el,
        (e[0] * a.sin() + e[1] * a.cos()) / el,
    ];
    let q = [-s[1], s[0]];
    let proj: Vec<f64> = ring.iter().map(|r| r[0] * q[0] + r[1] * q[1]).collect();
    let (lo, hi) = (
        proj.iter().copied().fold(f64::INFINITY, f64::min),
        proj.iter().copied().fold(f64::NEG_INFINITY, f64::max),
    );
    let per = p.dash[1].max(0.8);
    let mut v = lo + 0.25;
    while v < hi {
        let mut r = clip(&ring, [-q[0], -q[1], v]);
        if r.len() >= 3 {
            r = clip(&r, [q[0], q[1], -(v + 0.5)]);
        }
        if r.len() >= 3 {
            for tri in triangulate(&r) {
                let w = tri.map(|j| v3(r[j][0], y(r[j]), r[j][1]));
                bld.tri(w[0], w[1], w[2], Some((w[0] + w[1] + w[2]) / 3.0 - Vec3::Y));
            }
        }
        v += per;
    }
}

/// Paving of squares and car parks (lighter, weathered asphalt and setts).
const SQUARE_PAVING: [f32; 4] = [0.46, 0.44, 0.41, 1.0];

/// Whether (x, z) is inside the polygon (even-odd).
fn point_in(poly: &[P2], x: f64, z: f64) -> bool {
    let mut inside = false;
    let n = poly.len();
    for i in 0..n {
        let (a, b) = (poly[i], poly[(i + n - 1) % n]);
        if (a[1] > z) != (b[1] > z) && x < a[0] + (z - a[1]) / (b[1] - a[1]) * (b[0] - a[0]) {
            inside = !inside;
        }
    }
    inside
}

//! The look of the lot's asphalt and of the training area's grounds, made in code: tones
//! per vertex on fine grids, the way the real-road scenes colour their ground
//! (`road_view::hash`, `value_noise`, `shade`, `mix`; no textures, no images), and a few
//! thin pieces laid over them (repair patches, oil stains, tyre marks, stones).
//!
//! A flat ground is an indexed grid (`Grid`): one vertex per node, the up normal, the
//! colours interpolated across each cell. Pieces with a hard edge (repairs, the pad under
//! the cone circle) are laid over it opaque; marks that fade in (oil stains, tyre marks,
//! sealed cracks) are a mesh of their own drawn blended, dark in the middle and clear at
//! the rim (vertex alpha), so where two cross both show.
//! A training piece that is not flat is drawn as its physics triangles cut into smaller
//! ones in their own planes (`subdivide`), so what is drawn is still exactly the surface
//! the tyres roll on.
//!
//! Every tone here is a look choice (an estimate by eye of how such ground looks in
//! daylight), not a measured figure. Nothing in this module touches the physics.

use crate::layout::bay_rows;
use crate::meshes::MeshBuilder;
use crate::road_view::{hash, mix, shade, smooth01, value_noise, ASPHALT};
use crate::training::{Area, Look, Piece};
use bevy::asset::RenderAssetUsages;
use bevy::mesh::{Indices, PrimitiveTopology};
use bevy::prelude::*;

/// Height of laid-over pieces above the ground they lie on [m] (under the paint's 4 mm).
const OVER: f32 = 0.0012;
/// Patches' seal lines and tyre marks, over the patches.
const OVER2: f32 = 0.0022;

/// `road_view::value_noise` on a lattice turned by an angle of its own per seed, so the
/// blots of different layers do not line up along the world's axes.
pub(crate) fn noise(x: f32, z: f32, cell: f64, seed: i64) -> f32 {
    let a = 0.45 + 0.71 * seed as f64;
    let (s, c) = a.sin_cos();
    let (x, z) = (x as f64, z as f64);
    value_noise(c * x - s * z, s * x + c * z, cell, seed)
}

fn gauss(d: f32, sigma: f32) -> f32 {
    (-0.5 * (d / sigma) * (d / sigma)).exp()
}

// ---- Grids --------------------------------------------------------------------------

/// A flat ground: nodes on the lines `xs` × `zs` (ascending), a colour at each.
pub struct Grid {
    pub xs: Vec<f32>,
    pub zs: Vec<f32>,
    col: Vec<[f32; 4]>,
}

/// Lines from `a` to `b` every `step` or closer, through both ends, with every `extra`
/// line in range, sorted and without near-duplicates.
pub fn lines(a: f32, b: f32, step: f32, extra: &[f32]) -> Vec<f32> {
    let n = ((b - a) / step).ceil().max(1.0) as usize;
    let mut v: Vec<f32> = (0..=n).map(|i| a + (b - a) * i as f32 / n as f32).collect();
    v.extend(extra.iter().copied().filter(|&x| x > a && x < b));
    v.sort_by(f32::total_cmp);
    v.dedup_by(|x, y| (*x - *y).abs() < 1e-3);
    v
}

/// Lines every `step` over [`c` − `half`, `c` + `half`] (refinement bands).
pub fn band(c: f32, half: f32, step: f32) -> Vec<f32> {
    let n = (2.0 * half / step).round() as usize;
    (0..=n).map(|i| c - half + i as f32 * step).collect()
}

impl Grid {
    pub fn new(xs: Vec<f32>, zs: Vec<f32>, colour: impl Fn(f32, f32) -> [f32; 4]) -> Grid {
        let mut col = Vec::with_capacity(xs.len() * zs.len());
        for &z in &zs {
            for &x in &xs {
                col.push(colour(x, z));
            }
        }
        Grid { xs, zs, col }
    }

    fn node(&self, i: usize, k: usize) -> [f32; 4] {
        self.col[k * self.xs.len() + i]
    }

    /// The colour the grid shows at (x, z): its cell's triangle interpolated as the GPU
    /// does (the cell split from (x0, z1) to (x1, z0)). Outside the grid: the nearest edge.
    pub fn colour_at(&self, x: f32, z: f32) -> [f32; 4] {
        let find = |v: &[f32], t: f32| -> (usize, f32) {
            let i = v.partition_point(|&q| q <= t).clamp(1, v.len() - 1) - 1;
            let f = ((t - v[i]) / (v[i + 1] - v[i])).clamp(0.0, 1.0);
            (i, f)
        };
        let (i, u) = find(&self.xs, x);
        let (k, v) = find(&self.zs, z);
        let (a, b, c, d) = (
            self.node(i, k),
            self.node(i, k + 1),
            self.node(i + 1, k),
            self.node(i + 1, k + 1),
        );
        let mut out = [1.0; 4];
        for j in 0..3 {
            out[j] = if u + v <= 1.0 {
                a[j] + (c[j] - a[j]) * u + (b[j] - a[j]) * v
            } else {
                d[j] + (b[j] - d[j]) * (1.0 - u) + (c[j] - d[j]) * (1.0 - v)
            };
        }
        out
    }

    /// Its cells whose centre `keep` accepts, at height `y`, into `out`.
    pub fn emit(&self, out: &mut FlatMesh, y: f32, keep: impl Fn(f32, f32) -> bool) {
        let (nx, nz) = (self.xs.len(), self.zs.len());
        let base = out.pos.len() as u32;
        for (k, &z) in self.zs.iter().enumerate() {
            for (i, &x) in self.xs.iter().enumerate() {
                out.pos.push([x, y, z]);
                out.col.push(self.node(i, k));
            }
        }
        let id = |i: usize, k: usize| base + (k * nx + i) as u32;
        for k in 0..nz - 1 {
            for i in 0..nx - 1 {
                let (xm, zm) = (
                    0.5 * (self.xs[i] + self.xs[i + 1]),
                    0.5 * (self.zs[k] + self.zs[k + 1]),
                );
                if !keep(xm, zm) {
                    continue;
                }
                let (a, b, c, d) = (id(i, k), id(i, k + 1), id(i + 1, k), id(i + 1, k + 1));
                out.idx.extend([a, b, c, c, b, d]);
            }
        }
    }
}

/// Flat ground as one indexed mesh, every normal up (vertices shared between cells).
#[derive(Default)]
pub struct FlatMesh {
    pub pos: Vec<[f32; 3]>,
    pub col: Vec<[f32; 4]>,
    pub idx: Vec<u32>,
}

impl FlatMesh {
    pub fn triangles(&self) -> usize {
        self.idx.len() / 3
    }

    /// `other`'s triangles added to these (one mesh, one draw call).
    pub fn append(&mut self, other: FlatMesh) {
        let base = self.pos.len() as u32;
        self.pos.extend(other.pos);
        self.col.extend(other.col);
        self.idx.extend(other.idx.into_iter().map(|i| i + base));
    }

    pub fn build(self) -> Mesh {
        // (sRGB colours to linear vertex colours, as `MeshBuilder::build`.)
        let col: Vec<[f32; 4]> = self
            .col
            .iter()
            .map(|c| {
                let l = Color::srgba(c[0], c[1], c[2], c[3]).to_linear();
                [l.red, l.green, l.blue, l.alpha]
            })
            .collect();
        let nor = vec![[0.0, 1.0, 0.0]; self.pos.len()];
        Mesh::new(
            PrimitiveTopology::TriangleList,
            RenderAssetUsages::default(),
        )
        .with_inserted_attribute(Mesh::ATTRIBUTE_POSITION, self.pos)
        .with_inserted_attribute(Mesh::ATTRIBUTE_NORMAL, nor)
        .with_inserted_attribute(Mesh::ATTRIBUTE_COLOR, col)
        .with_inserted_indices(Indices::U32(self.idx))
    }
}

/// A triangle with a colour per vertex and the normal `n` (unit; the winding as given).
fn tri3(b: &mut MeshBuilder, p: [Vec3; 3], c: [[f32; 4]; 3], n: Vec3) {
    for j in 0..3 {
        b.pos.push(p[j].into());
        b.nor.push(n.into());
        b.col.push(c[j]);
    }
}

/// A triangle lying on the ground, wound so its normal is up, a colour per vertex.
fn tri_up(b: &mut MeshBuilder, p: [Vec3; 3], c: [[f32; 4]; 3]) {
    if (p[1] - p[0]).cross(p[2] - p[0]).y >= 0.0 {
        tri3(b, p, c, Vec3::Y);
    } else {
        tri3(b, [p[0], p[2], p[1]], [c[0], c[2], c[1]], Vec3::Y);
    }
}

/// The triangle (a, b, c), oriented away from `outside`, cut by halving its longest edge
/// until no edge is longer than `max`, each vertex coloured by `colour`. Two triangles
/// sharing an edge cut it at the same points, so the result has no cracks; every new
/// vertex lies in the triangle's plane.
pub fn subdivide(
    out: &mut MeshBuilder,
    a: Vec3,
    b: Vec3,
    c: Vec3,
    outside: Vec3,
    max: f32,
    colour: &dyn Fn(Vec3, Vec3) -> [f32; 4],
) {
    let n = (b - a).cross(c - a);
    if n.length_squared() < 1e-14 {
        return;
    }
    let (b, c, n) = if n.dot((a + b + c) / 3.0 - outside) < 0.0 {
        (c, b, -n)
    } else {
        (b, c, n)
    };
    let n = n.normalize();
    fn go(
        out: &mut MeshBuilder,
        p: [Vec3; 3],
        n: Vec3,
        max: f32,
        colour: &dyn Fn(Vec3, Vec3) -> [f32; 4],
    ) {
        let l = [
            p[0].distance_squared(p[1]),
            p[1].distance_squared(p[2]),
            p[2].distance_squared(p[0]),
        ];
        let (j, lm) = l
            .iter()
            .copied()
            .enumerate()
            .max_by(|x, y| x.1.total_cmp(&y.1))
            .unwrap();
        if lm <= max * max {
            tri3(
                out,
                p,
                [colour(p[0], n), colour(p[1], n), colour(p[2], n)],
                n,
            );
            return;
        }
        let (a, b, c) = (p[j], p[(j + 1) % 3], p[(j + 2) % 3]);
        let m = 0.5 * (a + b);
        go(out, [a, m, c], n, max, colour);
        go(out, [m, b, c], n, max, colour);
    }
    go(out, [a, b, c], n, max, colour);
}

/// A soft blot: a ring of `segs` points round `c` (radius `r(angle)`), `dark` at
/// `strength` (alpha) in the middle, clear at the rim. For the blended marks mesh.
fn blot(
    out: &mut MeshBuilder,
    c: Vec2,
    y: f32,
    r: &dyn Fn(f32) -> f32,
    dark: [f32; 4],
    strength: f32,
    segs: usize,
) {
    let at = |v: Vec2| Vec3::new(v.x, y, v.y);
    let ring = |f: f32| -> Vec<Vec2> {
        (0..segs)
            .map(|k| {
                let a = k as f32 / segs as f32 * std::f32::consts::TAU;
                c + Vec2::new(a.cos(), a.sin()) * r(a) * f
            })
            .collect()
    };
    let (inner, outer) = (ring(0.55), ring(1.0));
    let tone = |s: f32| [dark[0], dark[1], dark[2], s];
    let (mid, ci, co) = (tone(strength), tone(0.8 * strength), tone(0.0));
    for k in 0..segs {
        let k1 = (k + 1) % segs;
        let (i0, i1, o0, o1) = (inner[k], inner[k1], outer[k], outer[k1]);
        tri_up(out, [at(c), at(i1), at(i0)], [mid, ci, ci]);
        tri_up(out, [at(i0), at(i1), at(o1)], [ci, ci, co]);
        tri_up(out, [at(i0), at(o1), at(o0)], [ci, co, co]);
    }
}

/// A soft streak along the points `path` (each with its strength, the alpha down its
/// middle), `w` wide, clear at both edges. For the blended marks mesh.
fn streak(out: &mut MeshBuilder, path: &[(Vec2, f32)], w: f32, y: f32, dark: [f32; 4]) {
    let at = |v: Vec2| Vec3::new(v.x, y, v.y);
    let tone = |s: f32| [dark[0], dark[1], dark[2], s];
    let clear = tone(0.0);
    for j in 0..path.len().saturating_sub(1) {
        let (p0, s0) = path[j];
        let (p1, s1) = path[j + 1];
        let d = (p1 - p0).normalize_or_zero();
        let side = Vec2::new(-d.y, d.x) * (0.5 * w);
        let (l0, r0, l1, r1) = (p0 - side, p0 + side, p1 - side, p1 + side);
        let (c0, c1) = (tone(s0), tone(s1));
        // Two strips: left edge to middle, middle to right edge.
        for (a, ca, b, cb, e, ce, f, cf) in [
            (l0, clear, l1, clear, p0, c0, p1, c1),
            (p0, c0, p1, c1, r0, clear, r1, clear),
        ] {
            tri_up(out, [at(a), at(b), at(e)], [ca, cb, ce]);
            tri_up(out, [at(e), at(b), at(f)], [ce, cb, cf]);
        }
    }
}

// ---- The lot's asphalt --------------------------------------------------------------

/// Pale grey of the stone in the asphalt, showing where the binder has weathered off.
const AGGREGATE: [f32; 4] = [0.47, 0.46, 0.44, 1.0];
/// Rubber and oil laid down in the wheel paths.
const POLISHED: [f32; 4] = [0.15, 0.15, 0.17, 1.0];
/// Engine oil soaked into the asphalt.
const OIL: [f32; 4] = [0.10, 0.10, 0.11, 1.0];
/// Fresh black rubber of tyre marks.
const RUBBER: [f32; 4] = [0.07, 0.07, 0.08, 1.0];
/// Bitumen seal along a patch's joints.
const SEAL: [f32; 4] = [0.09, 0.09, 0.10, 1.0];

/// The lot's one-way loops (one each side of the centre line): the centre of the drive
/// line is a stadium (`STADIUM_X` the half length of its straight, `STADIUM_R` the
/// radius of its ends) round z = ±`STADIUM_Z`, so its straights run down the aisle
/// between the wall bays and the island (z = ±48) and down the lane inside the island's
/// bays (z = ±22), as the painted arrows send the traffic.
const STADIUM_X: f32 = 80.0;
const STADIUM_Z: f32 = 35.0;
const STADIUM_R: f32 = 13.0;
/// Half the track of a car (wheel path to the drive line) [m]: about the period cars'.
const HALF_TRACK: f32 = 0.70;

/// Signed distance from the drive line of the lot's loops (0 on it).
fn drive_line(x: f32, z: f32) -> f32 {
    let zc = STADIUM_Z * z.signum();
    let dx = (x.abs() - STADIUM_X).max(0.0);
    (dx * dx + (z - zc) * (z - zc)).sqrt() - STADIUM_R
}

/// How dark the wheel paths are at (x, z), 0 to 1: two sharp lines a half track either
/// side of the drive line, a wider spread of passes round them, and a faint oil band
/// down the middle. (The loops only: the open middle of the lot is driven every way.)
fn wheel_paths(x: f32, z: f32) -> f32 {
    let d = drive_line(x, z).abs();
    if d > 3.0 {
        return 0.0;
    }
    let vary = 0.75 + 0.5 * noise(x, z, 9.0, 41);
    let lines = gauss(d - HALF_TRACK, 0.30);
    let spread = 0.45 * gauss(d - HALF_TRACK, 0.85);
    let oil = 0.30 * gauss(d, 0.32);
    (vary * (lines + spread) + oil).min(1.0)
}

/// How much of a bay (where cars stand, not drive) (x, z) is, 0 to 1, fading in over
/// the half metre inside the bay's mouth.
fn bay_share(x: f32, z: f32) -> f32 {
    static ROWS: std::sync::OnceLock<Vec<(f64, f64, f64, f64)>> = std::sync::OnceLock::new();
    let mut best: f32 = 0.0;
    for &(mouth, back, x0, x1) in ROWS.get_or_init(bay_rows) {
        let (mouth, back, x0, x1) = (mouth as f32, back as f32, x0 as f32, x1 as f32);
        if x < x0 - 0.3 || x > x1 + 0.3 {
            continue;
        }
        let dir = (back - mouth).signum();
        let into = (z - mouth) * dir;
        let depth = (back - mouth).abs();
        if into < -0.3 || into > depth + 0.3 {
            continue;
        }
        let w =
            smooth01(into / 0.8) * smooth01((x - x0 + 0.3) / 0.6) * smooth01((x1 + 0.3 - x) / 0.6);
        best = best.max(w);
    }
    best
}

/// Old asphalt laid in one go: the scenes' tone, broad patches a few per cent lighter or
/// darker, a fine mottle; bleached and its stone showing in the bays, which cars stand
/// on but do not drive over; dark wheel paths down the aisles.
pub fn lot_asphalt(x: f32, z: f32) -> [f32; 4] {
    let (c, mid, fine, grain) = asphalt_tone(x, z);
    let bay = bay_share(x, z);
    let c = mix(
        c,
        shade(AGGREGATE, 0.90 + 0.18 * grain),
        bay * (0.28 + 0.30 * mid),
    );
    mix(c, POLISHED, 0.42 * wheel_paths(x, z) * (0.8 + 0.4 * fine))
}

/// A newer repair or pad of asphalt: darker and more even than the old, and polished in
/// the wheel paths like it.
pub fn new_asphalt(x: f32, z: f32) -> [f32; 4] {
    let mid = noise(x, z, 5.0, 311);
    let grain = noise(x, z, 0.6, 312);
    let c = shade(ASPHALT, 0.86 + 0.06 * mid + 0.08 * (grain - 0.5));
    mix(c, POLISHED, 0.35 * wheel_paths(x, z))
}

/// Repairs in the lot's asphalt (x0, x1, z0, z1): a trench reinstatement down part of
/// each long aisle, and patches where the old surface broke up, all clear of the bays'
/// markings, the bumps, the kerb strips and the platform.
const PATCHES: [[f32; 4]; 10] = [
    [-66.0, -26.0, 50.3, 51.5],
    [26.0, 58.0, -46.1, -44.9],
    [-4.0, -0.5, 43.0, 45.2],
    [36.0, 39.5, -53.0, -50.6],
    [-74.0, -71.5, -23.5, -21.0],
    [58.0, 61.5, 21.0, 23.4],
    [-33.0, -31.0, -47.5, -45.9],
    [77.0, 82.0, -6.0, -2.5],
    [-12.0, -9.0, 6.0, 8.5],
    [93.0, 96.5, 30.0, 33.0],
];

/// Old asphalt's tone at (x, z) without any wear (the lot's, the Test Yard's and the
/// training area's asphalt are one surface), and its mid, fine and grain noises.
fn asphalt_tone(x: f32, z: f32) -> ([f32; 4], f32, f32, f32) {
    let big = noise(x, z, 26.0, 301);
    let mid = noise(x, z, 6.5, 302);
    let fine = noise(x, z, 1.7, 303);
    let grain = noise(x, z, 0.75, 304);
    let c = shade(
        ASPHALT,
        0.93 + 0.14 * big + 0.12 * (mid - 0.5) + 0.14 * (fine - 0.5) + 0.16 * (grain - 0.5),
    );
    (c, mid, fine, grain)
}

/// The lot's asphalt as a grid (nodes every 0.75 m, closer across the straight wheel
/// paths so their lines stay sharp; `coarse`, the `low` preset's lighter geometry: every
/// 1.5 m, no closer lines).
pub fn lot_grid(hx: f32, hz: f32, coarse: bool) -> Grid {
    if coarse {
        return Grid::new(
            lines(-hx, hx, 1.5, &[]),
            lines(-hz, hz, 1.5, &[]),
            lot_asphalt,
        );
    }
    let mut zx = Vec::new();
    for s in [-1.0f32, 1.0] {
        for zc in [STADIUM_Z - STADIUM_R, STADIUM_Z + STADIUM_R] {
            for o in [-HALF_TRACK, HALF_TRACK] {
                zx.extend(band(s * zc + o, 0.6, 0.15));
            }
        }
    }
    Grid::new(
        lines(-hx, hx, 0.75, &[]),
        lines(-hz, hz, 0.75, &zx),
        lot_asphalt,
    )
}

/// The pad under the cone circle reaches this far past the cones [m].
pub const PAD_MARGIN: f32 = 6.0;

/// The colour of the lot's ground at (x, z) as drawn: the pad under the cone circle and
/// the repairs where they lie, else the grid (`circle`: the cone circle's centre and
/// radius).
pub fn lot_under(grid: &Grid, circle: (Vec2, f32), x: f32, z: f32) -> [f32; 4] {
    let p = Vec2::new(x, z);
    if p.distance(circle.0) < circle.1 + PAD_MARGIN {
        return new_asphalt(x, z);
    }
    for (j, r) in PATCHES.iter().enumerate() {
        if x > r[0] && x < r[1] && z > r[2] && z < r[3] {
            return patch_asphalt(j, x, z);
        }
    }
    grid.colour_at(x, z)
}

/// The tone of repair `j` (`PATCHES`) at (x, z).
fn patch_asphalt(j: usize, x: f32, z: f32) -> [f32; 4] {
    shade(new_asphalt(x, z), 0.97 + 0.06 * hash(j as i64, 5))
}

/// Everything laid over the lot's asphalt: opaque, the repairs with their sealed joints
/// and the newer pad under the cone circle; blended (the second mesh, vertex alpha),
/// oil stains in the bays, sealed cracks, and black tyre marks round the circle, through
/// the slalom and where cars have braked hard. `circle` is the cone circle's centre and
/// radius, `slalom` its cones.
pub fn lot_details(circle: (Vec2, f32), slalom: &[Vec2]) -> (MeshBuilder, MeshBuilder) {
    let mut b = MeshBuilder::new();
    // Repairs: sharp-edged, their own tone, a seal line round each.
    for (j, r) in PATCHES.iter().enumerate() {
        let [x0, x1, z0, z1] = *r;
        let sub = Grid::new(lines(x0, x1, 0.6, &[]), lines(z0, z1, 0.6, &[]), |x, z| {
            patch_asphalt(j, x, z)
        });
        let mut m = FlatMesh::default();
        sub.emit(&mut m, OVER, |_, _| true);
        for t in m.idx.chunks(3) {
            let t = [t[0] as usize, t[1] as usize, t[2] as usize];
            tri_up(&mut b, t.map(|i| Vec3::from(m.pos[i])), t.map(|i| m.col[i]));
        }
        b.colour = mix(SEAL, new_asphalt(x0, z0), 0.35);
        let w = 0.025;
        for (a, c) in [
            ([x0, z0], [x1, z0]),
            ([x1, z0], [x1, z1]),
            ([x1, z1], [x0, z1]),
            ([x0, z1], [x0, z0]),
        ] {
            let (a, c) = (Vec2::from(a), Vec2::from(c));
            let d = (c - a).normalize();
            let n = Vec2::new(-d.y, d.x) * w;
            let p = |v: Vec2| Vec3::new(v.x, OVER2, v.y);
            let (a, c) = (a - d * w, c + d * w);
            b.quad(
                p(a - n),
                p(c - n),
                p(c + n),
                p(a + n),
                Some(Vec3::new(a.x, -1.0, a.y)),
            );
        }
    }
    // The pad under the cone circle: newer asphalt in rings.
    let (cc, cr) = circle;
    let rr = cr + PAD_MARGIN;
    let ring_n = 64;
    let rings = (rr / 1.0).ceil() as usize;
    let pad = |p: Vec2| new_asphalt(p.x, p.y);
    for i in 0..rings {
        let (r0, r1) = (
            rr * i as f32 / rings as f32,
            rr * (i + 1) as f32 / rings as f32,
        );
        for k in 0..ring_n {
            let a0 = k as f32 / ring_n as f32 * std::f32::consts::TAU;
            let a1 = (k + 1) as f32 / ring_n as f32 * std::f32::consts::TAU;
            let v = |r: f32, a: f32| cc + Vec2::new(a.cos(), a.sin()) * r;
            let at = |v: Vec2| Vec3::new(v.x, OVER, v.y);
            let (p00, p01, p10, p11) = (v(r0, a0), v(r0, a1), v(r1, a0), v(r1, a1));
            tri_up(
                &mut b,
                [at(p00), at(p10), at(p11)],
                [pad(p00), pad(p10), pad(p11)],
            );
            if i > 0 {
                tri_up(
                    &mut b,
                    [at(p00), at(p11), at(p01)],
                    [pad(p00), pad(p11), pad(p01)],
                );
            }
        }
    }
    // The marks, blended over all that.
    let mut b = (b, MeshBuilder::new());
    // Tyre marks round the circle: arcs of a car circling inside and outside the cones,
    // pairs a track apart, slowly widening or tightening, faded in and out at the ends.
    for j in 0..12 {
        let h = |k: i64| hash(j as i64 + 900, k);
        let r0 = if h(1) < 0.45 {
            4.5 + 3.5 * h(2)
        } else {
            cr + 1.0 + 3.0 * h(2)
        };
        let a0 = h(3) * std::f32::consts::TAU;
        let span = (0.35 + 0.9 * h(4)) * std::f32::consts::TAU;
        let dr = (h(5) - 0.5) * 3.0;
        let centre = cc + Vec2::new(h(6) - 0.5, h(7) - 0.5) * 4.0;
        let strength = 0.30 + 0.45 * h(8);
        for side in [0.0, 2.0 * HALF_TRACK] {
            let n = (span * (r0 + side) / 0.5).ceil() as usize;
            let path: Vec<(Vec2, f32)> = (0..=n)
                .map(|i| {
                    let t = i as f32 / n as f32;
                    let a = a0 + span * t;
                    let r = r0 + side + dr * t;
                    let fade = smooth01(t / 0.15) * smooth01((1.0 - t) / 0.2);
                    let patchy = 0.55 + 0.9 * noise(a * r, r, 3.0, 90 + j as i64);
                    (
                        centre + Vec2::new(a.cos(), a.sin()) * r,
                        (strength * fade * patchy).min(0.85),
                    )
                })
                .collect();
            streak(&mut b.1, &path, 0.20, OVER2, RUBBER);
        }
    }
    // Through the slalom: faint weaving lines where the tyres slid, either side of a
    // line that passes each cone on alternate sides.
    if slalom.len() >= 2 && (slalom[1].x - slalom[0].x).abs() > 0.1 {
        let (x0, x1) = (slalom[0].x - 6.0, slalom[slalom.len() - 1].x + 6.0);
        let gap = (slalom[1].x - slalom[0].x).abs();
        let z0 = slalom[0].y;
        for pass in 0..3 {
            let amp = 1.5 + 0.35 * pass as f32;
            let phase = 0.15 * pass as f32;
            for side in [-HALF_TRACK, HALF_TRACK] {
                let n = ((x1 - x0) / 0.5) as usize;
                let path: Vec<(Vec2, f32)> = (0..=n)
                    .map(|i| {
                        let x = x0 + (x1 - x0) * i as f32 / n as f32;
                        let ph = std::f32::consts::PI * ((x - slalom[0].x) / gap + 0.5 + phase);
                        let z = z0 + amp * ph.sin() + side;
                        // (marks where the car changes direction hardest: past each cone)
                        let s = 0.35
                            * smooth01((ph.sin().abs() - 0.55) / 0.4)
                            * (0.6 + 0.8 * noise(x, z, 4.0, 77 + pass));
                        (Vec2::new(x, z), s.min(0.5))
                    })
                    .collect();
                streak(&mut b.1, &path, 0.18, OVER2, RUBBER);
            }
        }
    }
    // Hard stops in the open middle: straight pairs of black streaks, darkest where the
    // wheels locked last.
    for j in 0..14 {
        let h = |k: i64| hash(j as i64 + 700, k);
        let start = Vec2::new(-70.0 + 95.0 * h(1), -8.0 + 16.0 * h(2));
        if start.distance(cc) < rr + 2.0 {
            continue;
        }
        let heading = if h(3) < 0.5 {
            0.0f32
        } else {
            std::f32::consts::PI
        } + (h(4) - 0.5) * 0.3;
        let d = Vec2::new(heading.cos(), heading.sin());
        let side = Vec2::new(-d.y, d.x) * HALF_TRACK;
        let len = 6.0 + 12.0 * h(5);
        let strength = 0.5 + 0.35 * h(6);
        for s in [-1.0f32, 1.0] {
            let n = (len / 0.5).ceil() as usize;
            let path: Vec<(Vec2, f32)> = (0..=n)
                .map(|i| {
                    let t = i as f32 / n as f32;
                    let wob = side.normalize() * 0.08 * (t * 7.0 + j as f32).sin();
                    (
                        start + d * len * t + side * s + wob,
                        strength * smooth01(t / 0.6) * smooth01((1.0 - t) / 0.04),
                    )
                })
                .collect();
            streak(&mut b.1, &path, 0.19, OVER2, RUBBER);
        }
    }
    // Cracks sealed with bitumen: thin black lines wandering a few metres, where the old
    // surface has cracked (in the open middle and down the aisles).
    for j in 0..60 {
        let h = |k: i64| hash(j as i64 + 1300, k);
        let mut p = Vec2::new(-95.0 + 190.0 * h(1), -58.0 + 116.0 * h(2));
        let in_patch = PATCHES
            .iter()
            .any(|r| p.x > r[0] - 0.5 && p.x < r[1] + 0.5 && p.y > r[2] - 0.5 && p.y < r[3] + 0.5);
        if bay_share(p.x, p.y) > 0.0 || p.distance(cc) < rr || in_patch {
            continue;
        }
        let mut a = h(3) * std::f32::consts::TAU;
        let n = 6 + (h(4) * 26.0) as usize;
        let mut path = vec![(p, 0.0)];
        for i in 0..n {
            a += (hash(j as i64 + 1300, 10 + i as i64) - 0.5) * 1.1;
            p += Vec2::new(a.cos(), a.sin()) * 0.45;
            if p.x.abs() > 99.0 || p.y.abs() > 59.0 || p.distance(cc) < rr {
                break;
            }
            path.push((p, 0.85));
        }
        if let Some(last) = path.last_mut() {
            last.1 = 0.0;
        }
        streak(&mut b.1, &path, 0.07, OVER2, SEAL);
    }
    // Oil stains in about half the bays: under the engine of a car parked nose-in, a
    // metre or so in from the back of the bay, now and then a smaller drip beside it.
    for (ri, (mouth, back, x0, x1)) in bay_rows().into_iter().enumerate() {
        let (mouth, back, x0, x1) = (mouth as f32, back as f32, x0 as f32, x1 as f32);
        let n = ((x1 - x0) / crate::layout::BAY_WIDTH as f32).round() as usize;
        let dir = (back - mouth).signum();
        for k in 0..n {
            let h = |q: i64| hash((ri * 1000 + k) as i64, q + 40);
            if h(0) > 0.55 {
                continue;
            }
            let bw = crate::layout::BAY_WIDTH as f32;
            let x = x0 + (k as f32 + 0.5) * bw + (h(1) - 0.5) * 0.6;
            let z = back - dir * (0.9 + 0.9 * h(2));
            let r = 0.28 + 0.38 * h(3);
            let seed = (ri * 1000 + k) as i64;
            let shape = move |a: f32| r * (0.75 + 0.5 * hash(seed, ((a * 1.9) as i64) + 3));
            blot(
                &mut b.1,
                Vec2::new(x, z),
                OVER2,
                &shape,
                OIL,
                0.55 + 0.3 * h(4),
                10,
            );
            if h(5) < 0.4 {
                let c2 = Vec2::new(x + (h(6) - 0.5) * 0.8, z - dir * (0.5 + 0.4 * h(7)));
                let r2 = 0.12 + 0.12 * h(8);
                blot(&mut b.1, c2, OVER2, &move |_| r2, OIL, 0.5, 8);
            }
        }
    }
    b
}

/// A painted line's colour at (x, z) on the lot: the paint worn thin in places (broad
/// patches, worst in the wheel paths) so the asphalt (`under`) shows through.
pub fn worn_paint(paint: [f32; 4], under: [f32; 4], x: f32, z: f32) -> [f32; 4] {
    let wear = 0.12 + 0.45 * noise(x, z, 3.0, 321) + 0.15 * noise(x, z, 0.7, 322);
    let wear = wear + 0.45 * wheel_paths(x, z);
    mix(paint, under, wear.min(0.85))
}

// ---- The training area --------------------------------------------------------------

/// The yard: rolled hardcore of crushed stone and dust (rigid, gravel friction).
const YARD: [f32; 4] = [0.57, 0.53, 0.46, 1.0];
/// The yard's service track: down the area's east side past the start of every lane,
/// and in from the gate (x of the north-south run, its z range).
const TRACK_X: f32 = -111.0;
const TRACK_Z: [f32; 2] = [-132.0, 146.0];

/// How worn by wheels the yard is at (x, z), 0 to 1: the two compacted wheel lines of
/// the service track (and of the way in from the gate), and the ground in front of each
/// lane where cars stop, turn and set off.
fn yard_wear(x: f32, z: f32, starts: &[Vec2]) -> f32 {
    let mut w: f32 = 0.0;
    let wob = 0.25 * (z / 23.0).sin() + 0.15 * (z / 7.0 + 1.0).sin();
    if z > TRACK_Z[0] && z < TRACK_Z[1] {
        let fade = smooth01((z - TRACK_Z[0]) / 6.0) * smooth01((TRACK_Z[1] - z) / 6.0);
        let d = (x - TRACK_X - wob).abs();
        w = w.max(fade * (gauss(d - HALF_TRACK, 0.25) + 0.35 * gauss(d, 1.6)));
    }
    if x > TRACK_X && x < -100.0 {
        let d = (z - 0.2 * (x / 5.0).sin()).abs();
        w = w.max(gauss(d - HALF_TRACK, 0.25) + 0.35 * gauss(d, 1.6));
    }
    for s in starts {
        let d = (Vec2::new(x, z) - *s) * Vec2::new(0.35, 1.0);
        w = w.max(0.45 * gauss(d.length(), 1.6));
    }
    w.min(1.0)
}

fn yard_colour(x: f32, z: f32, starts: &[Vec2]) -> [f32; 4] {
    let big = noise(x, z, 30.0, 501);
    let mid = noise(x, z, 4.0, 502);
    let grain = noise(x, z, 0.9, 503);
    let hue = noise(x, z, 2.2, 504) - 0.5;
    let fine = noise(x, z, 0.5, 506);
    let c = shade(
        YARD,
        0.90 + 0.12 * big + 0.12 * (mid - 0.5) + 0.16 * (grain - 0.5) + 0.10 * (fine - 0.5),
    );
    // (A warmer or greyer cast from load to load of stone.)
    let c = [
        c[0] * (1.0 + 0.06 * hue),
        c[1],
        c[2] * (1.0 - 0.06 * hue),
        1.0,
    ];
    // Damp, darker hollows.
    let damp = smooth01((0.30 - noise(x, z, 14.0, 505)) / 0.12) * 0.12;
    let c = shade(c, 1.0 - damp);
    // The wheel lines: packed hard, the dust blown off, a darker grey.
    mix(c, [0.43, 0.41, 0.37, 1.0], 0.7 * yard_wear(x, z, starts))
}

/// How worn by wheels a lane is at `z`, `centre_z` its middle line, `x` along it.
fn lane_wear(x: f32, z: f32, centre_z: f32) -> f32 {
    let d = (z - centre_z - 0.15 * (x / 11.0).sin()).abs();
    let vary = 0.7 + 0.6 * noise(x, z, 8.0, 601);
    (vary * (gauss(d - HALF_TRACK, 0.22) + 0.4 * gauss(d - HALF_TRACK, 0.7))).min(1.0)
}

/// The colour of a surface at a point `p` with face normal `n` (on a piece whose lane
/// runs along `centre_z`): each recognisable at a glance by its tone and grain, darker
/// where the wheels run, the soil faces of steps and banks a shade darker.
pub fn surface_colour(look: Look, p: Vec3, n: Vec3, centre_z: Option<f32>) -> [f32; 4] {
    let (x, z) = (p.x, p.z);
    let wear = centre_z.map_or(0.0, |cz| lane_wear(x, z, cz));
    let big = noise(x, z, 12.0, 701);
    let mid = noise(x, z, 3.0, 702);
    let grain = noise(x, z, 0.5, 703);
    let fine = noise(x, z, 0.33, 704);
    let wall = n.y.abs() < 0.5;
    let c = match look {
        Look::Asphalt => mix(asphalt_tone(x, z).0, POLISHED, 0.55 * wear),
        Look::WetAsphalt => {
            // The same asphalt wet: darker, darkest where the water stands in its
            // hollows.
            let c = shade(asphalt_tone(x, z).0, 0.68);
            let pool = smooth01((0.38 - noise(x, z, 3.4, 706)) / 0.15);
            mix(c, [0.10, 0.11, 0.14, 1.0], 0.5 * pool)
        }
        Look::WetGravel => {
            // Gravel wet: the grain darker and less sharp.
            let c = shade(
                [0.38, 0.37, 0.35, 1.0],
                0.90 + 0.08 * big + 0.08 * (mid - 0.5) + 0.22 * (grain - 0.5),
            );
            mix(c, [0.26, 0.25, 0.24, 1.0], 0.55 * wear)
        }
        Look::Scrub => {
            // Rough grass, as outside the lot's walls on average: drier and greener
            // tufts, a few bare patches.
            let c = mix(
                [0.36, 0.66, 0.25, 1.0],
                [0.52, 0.62, 0.30, 1.0],
                smooth01((big - 0.4) / 0.4) * 0.5,
            );
            let c = shade(c, 0.97 + 0.10 * (mid - 0.5) + 0.12 * (grain - 0.5));
            let bare = smooth01((0.2 - noise(x, z, 9.0, 707)) / 0.15);
            mix(c, [0.46, 0.46, 0.30, 1.0], 0.35 * bare)
        }
        Look::Wood => {
            // Weathered logs: grey-brown, streaked.
            let streak = noise(x * 0.2, z * 0.2, 0.15, 708);
            shade(
                [0.42, 0.33, 0.24, 1.0],
                0.90 + 0.16 * (streak - 0.5) + 0.10 * (grain - 0.5),
            )
        }
        Look::Concrete => {
            // Brushed concrete: pale, a faint mottle, rubber in the wheel lines; the
            // steep faces in its darker shade.
            let c = shade(
                [0.73, 0.72, 0.69, 1.0],
                0.94 + 0.07 * big + 0.05 * (mid - 0.5) + 0.04 * (grain - 0.5),
            );
            let c = mix(c, [0.45, 0.44, 0.43, 1.0], 0.45 * wear);
            if wall {
                [0.50, 0.50, 0.48, 1.0]
            } else {
                c
            }
        }
        Look::Gravel => {
            // Loose grey stone: a strong salt-and-pepper grain with a warm or cool
            // cast per stone, the wheel lines pressed darker.
            let warm = fine - 0.5;
            let c = shade(
                [0.52, 0.51, 0.49, 1.0],
                0.84 + 0.10 * big + 0.10 * (mid - 0.5) + 0.34 * (grain - 0.5) + 0.20 * warm,
            );
            let c = [
                c[0] * (1.0 + 0.10 * warm),
                c[1],
                c[2] * (1.0 - 0.10 * warm),
                1.0,
            ];
            mix(c, [0.36, 0.35, 0.34, 1.0], 0.55 * wear)
        }
        Look::Loam => {
            // Grass: tufts of greener and yellower blades, worn to bare earth in the
            // wheel lines; in a rut, wet earth.
            let c = mix(
                [0.30, 0.52, 0.18, 1.0],
                [0.50, 0.56, 0.24, 1.0],
                smooth01((big - 0.35) / 0.4) * 0.6,
            );
            let c = shade(
                c,
                0.86 + 0.12 * (mid - 0.5) + 0.26 * (grain - 0.5) + 0.12 * (fine - 0.5),
            );
            let c = mix(c, [0.40, 0.31, 0.20, 1.0], 0.75 * wear);
            let rut = smooth01((-p.y - 0.01) / 0.08);
            mix(c, [0.25, 0.19, 0.13, 1.0], rut)
        }
        Look::WetSand => {
            // Damp sand: a darker tan, broad wetter patches, smoothed darker in the tracks.
            let wet = smooth01((0.55 - big) / 0.3);
            let c = shade(
                [0.58, 0.50, 0.36, 1.0],
                0.92 + 0.08 * (mid - 0.5) + 0.07 * (grain - 0.5),
            );
            let c = mix(c, [0.42, 0.36, 0.27, 1.0], 0.55 * wet);
            mix(c, [0.38, 0.32, 0.24, 1.0], 0.55 * wear)
        }
        Look::Windrow => {
            // Loose graded dirt: a light tan, cloddy.
            let c = shade(
                [0.70, 0.60, 0.46, 1.0],
                0.93 + 0.08 * (mid - 0.5) + 0.16 * (grain - 0.5),
            );
            mix(c, [0.52, 0.44, 0.33, 1.0], 0.5 * wear)
        }
        Look::DrySand => {
            // Dry sand: pale and warm, wind ripples across it, churned a little darker
            // and greyer in the tracks.
            let rip = (0.5 + 0.5 * ((x * 0.9 + z * 4.6 + 3.0 * mid) * 1.1).sin()) * 0.05;
            let c = shade(
                [0.86, 0.77, 0.57, 1.0],
                0.95 + 0.06 * (big - 0.5) + 0.05 * (grain - 0.5) - rip,
            );
            mix(c, [0.70, 0.62, 0.47, 1.0], 0.55 * wear)
        }
        Look::Clay => {
            // Clay: red-brown, dried paler in a crust between darker damp blotches,
            // smeared dark and wet in the tracks.
            let crust = smooth01((mid - 0.55) / 0.2);
            let c = shade(
                [0.55, 0.37, 0.26, 1.0],
                0.92 + 0.10 * (big - 0.5) + 0.10 * (grain - 0.5),
            );
            let c = mix(c, [0.66, 0.51, 0.39, 1.0], 0.5 * crust);
            mix(c, [0.38, 0.25, 0.18, 1.0], 0.65 * wear)
        }
        Look::Mud | Look::DeepMud => {
            // Mud: dark wet brown, glistening puddles of grey-brown water in its hollows,
            // the deep mud darker and wetter, the tracks churned darkest.
            let deep = look == Look::DeepMud;
            let base = if deep {
                [0.25, 0.19, 0.13, 1.0]
            } else {
                [0.35, 0.27, 0.18, 1.0]
            };
            let c = shade(base, 0.92 + 0.10 * (big - 0.5) + 0.14 * (grain - 0.5));
            let pool = if deep { 0.42 } else { 0.32 };
            let water = smooth01((pool - noise(x, z, 2.6, 705)) / 0.12);
            let c = mix(c, [0.20, 0.19, 0.17, 1.0], 0.7 * water);
            mix(c, [0.17, 0.13, 0.09, 1.0], 0.6 * wear)
        }
    };
    if wall && look != Look::Concrete {
        shade(c, 0.75)
    } else {
        c
    }
}

/// Small stones lying on the ground over the rectangle [x0, x1] × [z0, z1], about
/// `per_m2` to the square metre, each a low three-sided pyramid of 2 to 5 cm in a grey
/// or brown of its own (look only: the tyres roll on the flat ground under them).
fn stones(
    b: &mut MeshBuilder,
    r: [f32; 4],
    per_m2: f32,
    seed: i64,
    keep: &dyn Fn(f32, f32) -> bool,
) {
    let [x0, x1, z0, z1] = r;
    let n = ((x1 - x0) * (z1 - z0) * per_m2) as usize;
    for k in 0..n {
        let h = |q: i64| hash(seed + k as i64, q);
        let (x, z) = (x0 + (x1 - x0) * h(1), z0 + (z1 - z0) * h(2));
        if !keep(x, z) {
            continue;
        }
        let size = 0.02 + 0.03 * h(3) * h(3);
        let a = h(4) * std::f32::consts::TAU;
        let tone = 0.38 + 0.32 * h(5);
        let warm = (h(6) - 0.5) * 0.12;
        b.colour = [tone + warm, tone, tone - warm, 1.0];
        let c = Vec3::new(x, 0.0, z);
        let p = |t: f32| c + Vec3::new((a + t).cos(), 0.0, (a + t).sin()) * size;
        let top = c + Vec3::Y * size * (0.35 + 0.3 * h(7));
        let below = c - Vec3::Y;
        let third = std::f32::consts::TAU / 3.0;
        for j in 0..3 {
            b.tri(
                p(j as f32 * third),
                p((j + 1) as f32 * third),
                top,
                Some(below),
            );
        }
    }
}

/// The training area's grounds: the yard and the flat strips as one indexed mesh, every
/// other piece cut fine and coloured (`subdivide`) with the stones and the turned
/// pieces' corners of yard into `b`. `coarse` (the `low` preset's lighter geometry):
/// the grids at 2 m and 1 m, the pieces cut to 2 m, no stones.
pub fn area_ground(b: &mut MeshBuilder, area: &Area, coarse: bool) -> FlatMesh {
    let (yard_step, strip_step) = if coarse { (2.0, 1.0) } else { (1.0, 0.4) };
    use crate::training::{AREA_HALF_Z, AREA_X, GATE_Z, WALL_X};
    let starts: Vec<Vec2> = area
        .pieces
        .iter()
        .map(|p| {
            let (s, _) = p.start();
            Vec2::new(s[0] as f32, s[1] as f32)
        })
        .collect();
    let mut flat = FlatMesh::default();
    // The yard: lines on every piece's rectangle and the gate's, a metre apart between,
    // closer across the service track's wheel lines.
    let (ax0, ax1, az) = (AREA_X[0] as f32, AREA_X[1] as f32, AREA_HALF_Z as f32);
    let (mut xe, mut ze) = if coarse {
        (Vec::new(), Vec::new())
    } else {
        (band(TRACK_X, 1.8, 0.2), band(0.0, 1.8, 0.2))
    };
    for p in &area.pieces {
        let r = p.rect();
        xe.extend([r[0] as f32, r[1] as f32]);
        ze.extend([r[2] as f32, r[3] as f32]);
    }
    ze.extend([GATE_Z[0] as f32, GATE_Z[1] as f32]);
    let yard = Grid::new(
        lines(ax0, ax1, yard_step, &xe),
        lines(-az, az, yard_step, &ze),
        |x, z| yard_colour(x, z, &starts),
    );
    let taken = |x: f32, z: f32| {
        area.pieces.iter().any(|p| {
            let r = p.rect();
            (x as f64) > r[0] && (x as f64) < r[1] && (z as f64) > r[2] && (z as f64) < r[3]
        })
    };
    yard.emit(&mut flat, 0.0, |x, z| !taken(x, z));
    // The gate's floor, under the wall line (its nodes on the yard's edge where the
    // yard's are).
    let (g0, g1) = (GATE_Z[0] as f32, GATE_Z[1] as f32);
    let gz: Vec<f32> = yard
        .zs
        .iter()
        .copied()
        .filter(|&z| z >= g0 - 1e-3 && z <= g1 + 1e-3)
        .collect();
    let gate = Grid::new(lines(ax1, WALL_X as f32, 0.3, &[]), gz, |x, z| {
        yard_colour(x, z, &starts)
    });
    gate.emit(&mut flat, 0.0, |_, _| true);
    // A turned piece: its bounding box less its outline, a triangle at each corner of the
    // box (between the outline's two corners on the box's sides there).
    for p in area.pieces.iter().filter(|p| p.turn.is_some()) {
        let r = p.rect();
        let c = p.corners();
        let pick =
            |f: &dyn Fn(&[f64; 2]) -> f64| *c.iter().max_by(|a, b| f(a).total_cmp(&f(b))).unwrap();
        let (east, west) = (pick(&|q| q[0]), pick(&|q| -q[0]));
        let (south, north) = (pick(&|q| q[1]), pick(&|q| -q[1]));
        let v = |q: [f64; 2]| Vec3::new(q[0] as f32, 0.0, q[1] as f32);
        for (corner, a, d) in [
            ([r[1], r[3]], east, south),
            ([r[1], r[2]], east, north),
            ([r[0], r[3]], west, south),
            ([r[0], r[2]], west, north),
        ] {
            let o = v(corner);
            subdivide(b, o, v(a), v(d), o - Vec3::Y, 1.0, &|q, _| {
                yard.colour_at(q.x, q.z)
            });
        }
    }
    // The pieces: flat strips as grids of their own, the rest their physics triangles
    // cut fine.
    for p in &area.pieces {
        let cz = p.centre_z as f32;
        let colour = |q: Vec3, n: Vec3| surface_colour(p.look, q, n, Some(cz));
        if p.flat && p.turn.is_none() {
            let r = p.rect();
            let (x0, x1, z0, z1) = (r[0] as f32, r[1] as f32, r[2] as f32, r[3] as f32);
            let g = Grid::new(
                lines(x0, x1, strip_step, &[]),
                lines(z0, z1, strip_step, &[]),
                |x, z| colour(Vec3::new(x, 0.0, z), Vec3::Y),
            );
            g.emit(&mut flat, 0.0, |_, _| true);
            continue;
        }
        piece(b, p, coarse, &colour);
    }
    if coarse {
        return flat;
    }
    // Stones: thick on the gravel strip, a few on the yard.
    for p in &area.pieces {
        if p.look == Look::Gravel && p.flat {
            let r = p.rect();
            stones(
                b,
                [r[0] as f32, r[1] as f32, r[2] as f32, r[3] as f32],
                1.2,
                9000,
                &|_, _| true,
            );
        }
    }
    stones(b, [ax0, ax1, -az, az], 0.012, 20_000, &|x, z| !taken(x, z));
    flat
}

/// A piece of the circuit or the yard: its physics triangles cut fine, coloured with its
/// look's grain (no lane wear: their pieces are not straight lanes).
pub fn place_piece(b: &mut MeshBuilder, p: &Piece, coarse: bool) {
    piece(b, p, coarse, &|q, n| surface_colour(p.look, q, n, None));
}

/// The colour of a look on flat ground at (x, z), no lane wear.
pub fn flat_colour(look: Look, x: f32, z: f32) -> [f32; 4] {
    surface_colour(look, Vec3::new(x, 0.0, z), Vec3::Y, None)
}

/// Every triangle of a piece as the physics has them (`Piece::height`), cut fine.
fn piece(b: &mut MeshBuilder, p: &Piece, coarse: bool, colour: &dyn Fn(Vec3, Vec3) -> [f32; 4]) {
    piece_cut(b, p, coarse, None, colour);
}

/// As `piece`, cut to `fine` [m] when given (and not `coarse`).
fn piece_cut(
    b: &mut MeshBuilder,
    p: &Piece,
    coarse: bool,
    fine: Option<f32>,
    colour: &dyn Fn(Vec3, Vec3) -> [f32; 4],
) {
    // (Grassy and sandy ground needs its grain finer than concrete's mottle; the ruts'
    // lattice is already fine across, so along them a metre does.)
    let max = match (p.look, p.kind, fine) {
        _ if coarse => 2.0,
        (_, _, Some(f)) => f,
        (Look::Concrete | Look::Asphalt | Look::WetAsphalt, _, _) => 1.2,
        (Look::Gravel | Look::WetGravel | Look::Scrub | Look::Wood, _, _) => 1.0,
        // (A windrow's lattice is already its shape: 6 cells across its 2.5 m, 2 m along.)
        (Look::Windrow, _, _) => 2.5,
        (_, crate::training::Kind::Ruts, _) => 1.0,
        _ => 0.7,
    };
    let v = |i: usize, k: usize| {
        let w = p.world(p.xs[i], p.zs[k]);
        Vec3::new(w[0] as f32, p.node(i, k) as f32, w[1] as f32)
    };
    for i in 0..p.xs.len() - 1 {
        for k in 0..p.zs.len() - 1 {
            let (a, c) = (v(i, k), v(i + 1, k + 1));
            for t in [[a, v(i + 1, k), c], [a, c, v(i, k + 1)]] {
                let mid = (t[0] + t[1] + t[2]) / 3.0;
                subdivide(b, t[0], t[1], t[2], mid - Vec3::Y, max, colour);
            }
        }
    }
}

// ---- The Scrub Loop: a motocross track's look ---------------------------------------
//
// Look only (the tyres feel the pieces' own ground, unchanged): the track's gravel drawn
// as packed bare earth in ochre, tan and red-brown, slowly changing along the lap, darker
// driving lines along it and a lighter crown; a worn fringe of bare earth a few metres
// wide fading into the infield's pale, stony loose gravel and soil with patches of dry
// grass, scraped patches, darker islands of scrub and faint old tracks across the land;
// the windrows along the edges lighter loose dirt; the splash and the mud wetter and
// darker, the splash's dip an ochre muddy-water tint. All tones chosen by eye.

/// Packed earth: dry ochre, tan, damp red-brown.
const EARTH_DRY: [f32; 4] = [0.66, 0.52, 0.34, 1.0];
const EARTH_TAN: [f32; 4] = [0.60, 0.50, 0.38, 1.0];
const EARTH_DAMP: [f32; 4] = [0.46, 0.31, 0.21, 1.0];
/// The width the loop's land fades to the grass outside over at the place's edge [m].
const LAND_FADE: f32 = 25.0;
/// The infield's loose gravel and soil: pale, and greyer where stones show.
const INFIELD_PALE: [f32; 4] = [0.80, 0.75, 0.68, 1.0];
const INFIELD_STONY: [f32; 4] = [0.70, 0.68, 0.64, 1.0];
/// Dry grass of the loop's land, its greener tufts, scrub islands.
const GRASS_DRY: [f32; 4] = [0.50, 0.60, 0.28, 1.0];
const GRASS_GREEN: [f32; 4] = [0.36, 0.62, 0.24, 1.0];
const SCRUB_DARK: [f32; 4] = [0.22, 0.40, 0.16, 1.0];
/// Muddy water in the splash's dip.
const MUDDY_WATER: [f32; 4] = [0.52, 0.40, 0.22, 1.0];

/// How far each point of the loop's place is from its track (any piece that is not
/// scrub or a windrow) [m], on a 1 m raster (a chamfer distance; 0 on the track).
pub struct LoopMask {
    x0: f32,
    z0: f32,
    nx: usize,
    nz: usize,
    d: Vec<f32>,
}

impl LoopMask {
    pub fn new(area: &Area, bounds: [f64; 4]) -> LoopMask {
        let (x0, z0) = (bounds[0] as f32, bounds[2] as f32);
        let nx = (bounds[1] - bounds[0]).ceil() as usize + 1;
        let nz = (bounds[3] - bounds[2]).ceil() as usize + 1;
        let big = 1e6f32;
        let mut d = vec![big; nx * nz];
        for k in 0..nz {
            for i in 0..nx {
                let (x, z) = (x0 as f64 + i as f64, z0 as f64 + k as f64);
                if area
                    .piece_at(x, z)
                    .is_some_and(|p| !matches!(p.look, Look::Scrub | Look::Windrow))
                {
                    d[k * nx + i] = 0.0;
                }
            }
        }
        // Two passes of the 3-4 chamfer (in metres: 1 and 1.4).
        let (a, b) = (1.0f32, std::f32::consts::SQRT_2);
        for k in 0..nz {
            for i in 0..nx {
                let mut v = d[k * nx + i];
                if i > 0 {
                    v = v.min(d[k * nx + i - 1] + a);
                }
                if k > 0 {
                    v = v.min(d[(k - 1) * nx + i] + a);
                    if i > 0 {
                        v = v.min(d[(k - 1) * nx + i - 1] + b);
                    }
                    if i + 1 < nx {
                        v = v.min(d[(k - 1) * nx + i + 1] + b);
                    }
                }
                d[k * nx + i] = v;
            }
        }
        for k in (0..nz).rev() {
            for i in (0..nx).rev() {
                let mut v = d[k * nx + i];
                if i + 1 < nx {
                    v = v.min(d[k * nx + i + 1] + a);
                }
                if k + 1 < nz {
                    v = v.min(d[(k + 1) * nx + i] + a);
                    if i + 1 < nx {
                        v = v.min(d[(k + 1) * nx + i + 1] + b);
                    }
                    if i > 0 {
                        v = v.min(d[(k + 1) * nx + i - 1] + b);
                    }
                }
                d[k * nx + i] = v;
            }
        }
        LoopMask { x0, z0, nx, nz, d }
    }

    /// Distance from the track at (x, z) [m] (bilinear between the raster's nodes).
    pub fn dist(&self, x: f32, z: f32) -> f32 {
        let fx = (x - self.x0).clamp(0.0, (self.nx - 1) as f32);
        let fz = (z - self.z0).clamp(0.0, (self.nz - 1) as f32);
        let (i, k) = (
            (fx as usize).min(self.nx - 2),
            (fz as usize).min(self.nz - 2),
        );
        let (u, v) = (fx - i as f32, fz - k as f32);
        let g = |i: usize, k: usize| self.d[k * self.nx + i];
        let a = g(i, k) + (g(i + 1, k) - g(i, k)) * u;
        let b = g(i, k + 1) + (g(i + 1, k + 1) - g(i, k + 1)) * u;
        a + (b - a) * v
    }
}

/// The earth of the track at (x, z): dry ochre to tan, damp red-brown in broad stretches
/// along the lap.
fn loop_earth(x: f32, z: f32) -> [f32; 4] {
    let along = noise(x, z, 45.0, 801);
    let mid = noise(x, z, 9.0, 802);
    let grain = noise(x, z, 0.8, 803);
    let c = mix(EARTH_DRY, EARTH_TAN, smooth01((mid - 0.3) / 0.4));
    let c = mix(c, EARTH_DAMP, 0.85 * smooth01((0.45 - along) / 0.25));
    shade(c, 0.95 + 0.10 * (grain - 0.5))
}

/// The loop's land at (x, z), `d` metres from the track: pale stony loose gravel and soil
/// with patches of dry grass, darker scrub islands and faint old tracks, a fringe of
/// worn bare earth along the track with an irregular edge, scraped patches near it.
pub fn loop_land(x: f32, z: f32, d: f32) -> [f32; 4] {
    let patch = noise(x, z, 14.0, 811);
    let tuft = noise(x, z, 3.5, 812);
    // The ground: pale soil, greyer and stonier in blotches.
    let soil = mix(INFIELD_PALE, INFIELD_STONY, smooth01((tuft - 0.35) / 0.35));
    let soil = shade(soil, 0.94 + 0.12 * (noise(x, z, 1.7, 818) - 0.5));
    // Grass in patches over about a third of it, greener in their middles.
    let grass = mix(GRASS_DRY, GRASS_GREEN, smooth01((patch - 0.65) / 0.2));
    let grass = shade(grass, 0.92 + 0.14 * (tuft - 0.5));
    let land = mix(soil, grass, smooth01((patch - 0.5) / 0.22));
    let bush = smooth01((noise(x, z, 11.0, 813) - 0.78) / 0.06);
    let land = mix(land, SCRUB_DARK, 0.8 * bush);
    // Old tracks: thin wavering lines of worn earth.
    let warp = 6.0 * noise(x, z, 30.0, 814);
    let line = |a: f32, s: f32| {
        let t = ((a + warp) / s).fract();
        smooth01(1.0 - (t - 0.5).abs() / 0.03)
    };
    let old = (line(0.8 * x + 0.6 * z, 55.0) + line(-0.5 * x + 0.87 * z, 70.0)).min(1.0)
        * smooth01((noise(x, z, 20.0, 815) - 0.45) / 0.2);
    let earth = loop_earth(x, z);
    let land = mix(land, shade(earth, 1.05), 0.45 * old);
    // The fringe: bare within 1.5 to 5 m of the track, its edge broken by noise; spoil
    // and scraped patches a little further out.
    let edge = 1.5 + 3.5 * noise(x, z, 6.0, 816);
    let bare = smooth01((edge - d) / 1.5);
    let scrape = smooth01((noise(x, z, 8.0, 817) - 0.8) / 0.08) * smooth01((14.0 - d) / 6.0);
    let worn = mix(shade(earth, 1.06), INFIELD_PALE, 0.35);
    let land = mix(land, worn, bare.max(0.8 * scrape));
    // Towards the place's edge, the rough grass outside it, so the pale ground does not
    // stop at a straight line.
    let b = crate::circuit::BOUNDS;
    let (xf, zf) = (x as f64, z as f64);
    let edge = (xf - b[0]).min(b[1] - xf).min(zf - b[2]).min(b[3] - zf) as f32;
    let outside = surface_colour(Look::Scrub, Vec3::new(x, 0.0, z), Vec3::Y, None);
    mix(land, outside, smooth01((LAND_FADE - edge) / LAND_FADE))
}

/// A windrow's loose dirt at (x, z): the track's earth graded up, lighter and drier, with
/// clods.
fn windrow_dirt(x: f32, z: f32) -> [f32; 4] {
    let c = mix(shade(loop_earth(x, z), 1.15), [0.88, 0.80, 0.67, 1.0], 0.5);
    shade(c, 0.95 + 0.14 * (noise(x, z, 0.6, 819) - 0.5))
}

/// The colour of a loop piece's ground at `q` (normal `n`), `w` metres right of its
/// centre line, `d` metres from the track (0 on it).
fn loop_colour(look: Look, q: Vec3, n: Vec3, w: f32, d: f32) -> [f32; 4] {
    let (x, z) = (q.x, q.z);
    let wall = n.y.abs() < 0.5;
    let earth = loop_earth(x, z);
    // Driving lines: grooves either side of the middle, wavering; a lighter, dustier crown.
    let wav = 0.5 * (noise(x, z, 12.0, 821) - 0.5);
    let groove = |off: f32| gauss(w - off - wav, 0.28);
    let lines = (groove(-1.9) + groove(-0.7) + 0.7 * groove(0.6) + groove(1.8)).min(1.0);
    let crown = gauss(w - wav, 0.9) * (1.0 - lines);
    let track = |c: [f32; 4]| {
        let c = mix(c, shade(EARTH_DAMP, 0.80), 0.55 * lines);
        mix(c, [0.74, 0.64, 0.48, 1.0], 0.30 * crown)
    };
    let c = match look {
        Look::Gravel => track(earth),
        Look::WetGravel => {
            // The splash: wet dark earth, an ochre muddy-water tint in its dip.
            let c = track(shade(mix(earth, EARTH_DAMP, 0.6), 0.75));
            mix(c, MUDDY_WATER, 0.85 * smooth01((-q.y - 0.03) / 0.1))
        }
        Look::Loam => track(mix(earth, EARTH_DAMP, 0.25)),
        Look::Mud | Look::DeepMud => {
            let c = surface_colour(look, q, n, None);
            mix(c, shade(EARTH_DAMP, 0.55), 0.35 * lines)
        }
        Look::Scrub => loop_land(x, z, d),
        Look::Windrow => windrow_dirt(x, z),
        _ => surface_colour(look, q, n, None),
    };
    if wall && !matches!(look, Look::Wood | Look::Concrete) {
        shade(c, 0.85)
    } else {
        c
    }
}

/// The piece's own w (offset right of its frame's centre line) at world (x, z).
fn own_w(p: &Piece, x: f64, z: f64) -> f64 {
    if let Some(a) = p.arc {
        let rad = ((x - a.c[0]).powi(2) + (z - a.c[1]).powi(2)).sqrt();
        return (a.r - rad) / a.d;
    }
    match p.turn {
        None => z,
        Some(t) => (x - t.origin[0]) * t.az[0] + (z - t.origin[1]) * t.az[1],
    }
}

/// A piece of the Scrub Loop: its physics triangles cut fine, in the motocross look.
pub fn loop_piece(b: &mut MeshBuilder, p: &Piece, coarse: bool, mask: &LoopMask) {
    let colour = |q: Vec3, n: Vec3| {
        let w = own_w(p, q.x as f64, q.z as f64) as f32;
        loop_colour(p.look, q, n, w, mask.dist(q.x, q.z))
    };
    // (The driving lines want the track cut to 0.6 m.)
    let fine = matches!(p.look, Look::Gravel | Look::WetGravel | Look::Loam).then_some(0.6);
    piece_cut(b, p, coarse, fine, &colour);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn grid_colour_at_matches_nodes_and_cells() {
        let g = Grid::new(vec![0.0, 1.0, 3.0], vec![0.0, 2.0], |x, z| {
            [x, z, x * z, 1.0]
        });
        let c = g.colour_at(3.0, 2.0);
        assert!((c[2] - 6.0).abs() < 1e-5, "{c:?}");
        // Middle of the first cell's diagonal: the mean of its ends.
        let c = g.colour_at(0.5, 1.0);
        assert!(
            (c[0] - 0.5).abs() < 1e-5 && (c[1] - 1.0).abs() < 1e-5,
            "{c:?}"
        );
    }

    #[test]
    fn subdivided_pieces_lie_on_the_physics_surface() {
        // Every vertex drawn for a piece is on the ground the tyres feel.
        let area = Area::new();
        for p in area.pieces.iter().filter(|p| !p.flat) {
            let mut b = MeshBuilder::new();
            piece(&mut b, p, false, &|_, _| [1.0; 4]);
            assert!(!b.pos.is_empty(), "{}", p.key);
            for q in b.pos.iter().step_by(7) {
                let r = p.rect();
                let (x, z) = (q[0] as f64, q[2] as f64);
                if x <= r[0] + 1e-3 || x >= r[1] - 1e-3 || z <= r[2] + 1e-3 || z >= r[3] - 1e-3 {
                    continue;
                }
                let h = p.height(x, z);
                // (Steep faces: a 2 cm run, where the lookup's cell choice matters.)
                let tol = if p.key.starts_with("step") { 0.3 } else { 2e-3 };
                assert!(
                    (h - q[1] as f64).abs() < tol,
                    "{} at ({x:.3}, {z:.3}): drawn {} physics {h}",
                    p.key,
                    q[1]
                );
            }
        }
    }

    #[test]
    fn ground_mesh_sizes() {
        let mut b = MeshBuilder::new();
        let flat = area_ground(&mut b, &Area::new(), false);
        let lot = lot_grid(100.0, 60.0, false);
        let mut lf = FlatMesh::default();
        lot.emit(&mut lf, 0.0, |_, _| true);
        let (det, marks) = lot_details(
            (Vec2::new(50.0, 0.0), 10.0),
            &(0..7)
                .map(|k| Vec2::new(-55.0 + 10.0 * k as f32, 0.0))
                .collect::<Vec<_>>(),
        );
        println!(
            "ground: lot grid {} triangles ({} vertices), lot details {}, area flat {} ({} vertices), area pieces and stones {}",
            lf.triangles(),
            lf.pos.len(),
            det.pos.len() / 3 + marks.pos.len() / 3,
            flat.triangles(),
            flat.pos.len(),
            b.pos.len() / 3
        );
        // (About 1.5 times the sizes measured: 122 000, 220 000, 93 000, 3 000.)
        assert!(lf.triangles() < 183_000 && flat.triangles() < 330_000);
        assert!(b.pos.len() / 3 < 140_000 && det.pos.len() / 3 < 45_000);
    }

    #[test]
    fn surfaces_are_told_apart_by_their_mean_tone() {
        // Each strip's mean colour differs from every other's by a clear step.
        let looks = [
            Look::Asphalt,
            Look::Gravel,
            Look::Loam,
            Look::WetSand,
            Look::DrySand,
            Look::Clay,
            Look::Mud,
            Look::DeepMud,
            Look::Concrete,
        ];
        let mean = |l: Look| {
            let mut s = [0.0f32; 3];
            let n = 40;
            for i in 0..n {
                for k in 0..n {
                    let c = surface_colour(
                        l,
                        Vec3::new(i as f32 * 0.7, 0.0, k as f32 * 0.7 + 3.0),
                        Vec3::Y,
                        Some(0.0),
                    );
                    for j in 0..3 {
                        s[j] += c[j] / (n * n) as f32;
                    }
                }
            }
            Vec3::from(s)
        };
        for (i, a) in looks.iter().enumerate() {
            for b in &looks[i + 1..] {
                let d = mean(*a).distance(mean(*b));
                assert!(d > 0.05, "{a:?} and {b:?} look alike: {d}");
            }
        }
    }
}

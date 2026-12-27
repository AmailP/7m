//! Structures of a baked road scene on screen: bridge decks, abutments and piers, tunnel
//! bores with their portals and lights, culvert headwalls, and the static motorway scenery
//! (viaducts, tunnel portals). Flat-shaded vertex colours like the rest of the scene.
//!
//! The road surface over a bridge and through a tunnel is the ribbon (`road_view`, drawn
//! at the road's own level); this module draws what carries or encloses it.

use crate::meshes::MeshBuilder;
use crate::road_view::{cover_blend, ground_colour, hash, shade, v3, Tiles};
use bevy::prelude::*;
use m7_scene::shapes::DeckFrame;
use m7_scene::format::{scenery, StructKind, Structure};
use m7_scene::terrain::Gap;
use m7_scene::{Scene, SceneTerrain};

/// Bridges, tunnels, culverts.
pub(crate) const LAYER_STRUCTURES: u8 = 9;
/// Motorway viaducts and portals.
pub(crate) const LAYER_SCENERY: u8 = 10;
/// Tunnel lights (drawn with an unlit material).
pub(crate) const LAYER_LIGHTS: u8 = 11;

const CONCRETE: [f32; 4] = [0.72, 0.71, 0.67, 1.0];
const CONCRETE_DARK: [f32; 4] = [0.55, 0.54, 0.51, 1.0];
const BORE_WALL: [f32; 4] = [0.66, 0.66, 0.63, 1.0];
const BORE_VAULT: [f32; 4] = [0.36, 0.36, 0.35, 1.0];
const OPENING: [f32; 4] = [0.04, 0.04, 0.05, 1.0];
const LAMP: [f32; 4] = [1.0, 0.96, 0.84, 1.0];
/// Railway masonry (buff limestone) and plate-girder steel.
/// The railway's masonry (arch viaducts, abutments): warm reddish-brown brick and
/// sandstone, as photos of the viaducts at Castel di Tusa show; the parapet's coping (a
/// string course along the deck's edge) a lighter stone.
const STONE: [f32; 4] = [0.64, 0.43, 0.32, 1.0];
const COPING: [f32; 4] = [0.80, 0.73, 0.60, 1.0];
/// The masonry of the abutments of plate girder decks and street decks (grey-beige
/// limestone, like the abutment and wing walls along the roads under them, `wall::RAIL`;
/// the brick is the arch viaducts').
const ABUTMENT: [f32; 4] = [0.67, 0.63, 0.56, 1.0];
const STEEL: [f32; 4] = [0.30, 0.27, 0.25, 1.0];

/// Bridge deck slab depth below the road surface [m] (less than `terrain::DECK`).
const DECK_DEPTH: f64 = 1.0;
/// Tunnel portal headwall: wings beyond the bore [m], thickness, how far it stands out of
/// the portal face.
const WING: f64 = 5.5;
const HEAD_OUT: f64 = 0.6;
const HEAD_IN: f64 = 0.4;

type P2 = [f64; 2];

/// Road frame at station s: centre (x, z), unit right normal, unit tangent, yaw.
fn frame(t: &SceneTerrain, ri: usize, s: f64) -> (P2, P2, P2, f64) {
    let (p, yaw, _) = t.road_point(ri, s, 0.0);
    let tng = [yaw.cos(), -yaw.sin()];
    let n = [-tng[1], tng[0]];
    (p, n, tng, yaw)
}

fn at(p: P2, n: P2, tng: P2, d: f64, a: f64) -> P2 {
    [p[0] + d * n[0] + a * tng[0], p[1] + d * n[1] + a * tng[1]]
}

/// Within this distance of a station building the track has portal gantries, not masts [m].
pub(crate) const STATION_REACH: f64 = 85.0;

/// A railway station building (`m7_scene::ground::is_station`).
pub(crate) fn is_station(b: &m7_scene::format::Building) -> bool {
    m7_scene::ground::is_station(b)
}

/// Mean of a footprint's points.
pub(crate) fn centre(pts: &[[f64; 2]]) -> [f64; 2] {
    m7_scene::ground::centre(pts)
}

/// The colour of a station platform's triangle (`m7_scene::ground::Platform`, drawn from
/// the ground set's chunk by `road_view::ground_set`): its top grey, its track-side edge a
/// pale strip, its faces' ramps a darker grey.
pub(crate) fn platform_colour(f: m7_scene::ground::SlabFace) -> [f32; 4] {
    use m7_scene::ground::SlabFace;
    match f {
        SlabFace::Paving => [0.62, 0.61, 0.58, 1.0],
        SlabFace::Stone => [0.90, 0.88, 0.80, 1.0],
        SlabFace::Side | SlabFace::End => [0.50, 0.49, 0.47, 1.0],
    }
}

/// A railway bridge deck's top (`m7_scene::ground::Part::Deck`, drawn by
/// `road_view::ground_set`): the masonry's stone on an arch bridge, else dark concrete, at
/// the middle of the old picture's per-bridge shade (0.9 to 0.95: its 5 % jitter per bridge
/// is not kept; the top lies under the ballast but for the strip beyond the shoulders).
pub(crate) fn deck_colour(arch: bool) -> [f32; 4] {
    shade(if arch { STONE } else { CONCRETE_DARK }, 0.925)
}

/// A station's gantries: portal gantries every 54 m within `STATION_REACH` spanning every
/// track there, around the track nearest the building (its platform is the ground set's,
/// `m7_scene::ground::Platform`, drawn by `road_view::ground_set`).
fn station(tiles: &mut Tiles, scene: &Scene, b: &m7_scene::format::Building) {
    let c = centre(&b.pts);
    // (the platform's track, `m7_scene::ground::platforms`)
    let Some((bl, bi)) = m7_scene::ground::station_track(scene, b) else {
        return;
    };
    let l = &scene.railway[bl].pts;
    let n_pts = l.len();
    let frame = |i: usize| {
        let (a, b) = (l[i.saturating_sub(1)], l[(i + 1).min(n_pts - 1)]);
        let len = (b[0] - a[0]).hypot(b[2] - a[2]).max(1e-9);
        let d = [(b[0] - a[0]) / len, (b[2] - a[2]) / len];
        (l[i], d, [-d[1], d[0]])
    };
    let step = if n_pts > 1 {
        (l[1][0] - l[0][0]).hypot(l[1][2] - l[0][2]).max(0.5)
    } else {
        2.0
    };
    // Gantries.
    let gstep = (54.0 / step).round() as isize;
    for k in -2isize..=2 {
        let i = bi as isize + k * gstep;
        if i < 1 || i as usize + 1 >= n_pts {
            continue;
        }
        let (p, d, n) = frame(i as usize);
        if (p[0] - c[0]).hypot(p[2] - c[1]) > STATION_REACH {
            continue;
        }
        let (mut emin, mut emax) = (0.0f64, 0.0f64);
        for (li, o) in scene.railway.iter().enumerate() {
            if li == bl {
                continue;
            }
            let near = o
                .pts
                .iter()
                .map(|q| {
                    (
                        (q[0] - p[0]) * n[0] + (q[2] - p[2]) * n[1],
                        ((q[0] - p[0]) * d[0] + (q[2] - p[2]) * d[1]).abs(),
                    )
                })
                .filter(|(e, a)| *a < 2.0 && e.abs() < 9.0)
                .min_by(|a, b| a.1.total_cmp(&b.1));
            if let Some((e, _)) = near {
                emin = emin.min(e);
                emax = emax.max(e);
            }
        }
        let pt = |e: f64, dy: f64| v3(p[0] + e * n[0], p[1] + dy, p[2] + e * n[1]);
        let rot = Quat::from_rotation_arc(Vec3::X, Vec3::new(d[0] as f32, 0.0, d[1] as f32));
        let bld = tiles.at(p[0], p[2], 2);
        bld.colour = [0.46, 0.47, 0.46, 1.0];
        let (ea, eb) = (emin - 2.6, emax + 2.6);
        for e in [ea, eb] {
            bld.cuboid(pt(e, 3.7), Vec3::new(0.14, 3.5, 0.14), rot);
        }
        let w = (eb - ea) as f32;
        bld.cuboid(
            pt(0.5 * (ea + eb), 7.0),
            Vec3::new(0.10, 0.18, 0.5 * w + 0.15),
            rot,
        );
        let mut tracks = vec![0.0];
        if emin < -0.5 {
            tracks.push(emin);
        }
        if emax > 0.5 {
            tracks.push(emax);
        }
        for e in tracks {
            bld.cuboid(pt(e, 6.45), Vec3::new(0.03, 0.45, 0.03), rot);
        }
    }
}

pub(crate) fn spawn_structures(tiles: &mut Tiles, scene: &Scene, t: &SceneTerrain) {
    for b in scene.buildings.iter().filter(|b| is_station(b)) {
        if tiles.overlaps(crate::road_view::bbox2(b.pts.iter().copied()), 120.0) {
            station(tiles, scene, b);
        }
    }
    for ri in 0..t.road_count() {
        for g in t.gaps(ri) {
            let ss = t.samples(ri);
            // (the whole road's sample at a station, in this road's own numbering: a part's
            // road starts at the whole's sample `RoadPiece::first`)
            let first = t.piece(ri).first as usize;
            let (a, b) = (
                ((g.s[0].max(0.0) as usize).saturating_sub(first)).min(ss.len() - 1),
                ((g.s[1].max(0.0) as usize).saturating_sub(first)).min(ss.len() - 1),
            );
            let bb = crate::road_view::bbox2(ss[a..=b.max(a)].iter().map(|q| q.p));
            if !tiles.overlaps(bb, 40.0) {
                continue;
            }
            match g.kind {
                // (one of a group of bridges side by side: drawn as the group's one deck below)
                StructKind::Bridge if t.bridge_group(g.index).is_some() => {}
                StructKind::Bridge => bridge(tiles, &scene.structures[g.index].piers, t, ri, g),
                StructKind::Tunnel => tunnel(tiles, scene, t, ri, g),
                StructKind::Culvert => {}
            }
        }
    }
    for g in &scene.bridge_groups {
        let g: Vec<usize> = g.iter().map(|&k| k as usize).collect();
        let gd = m7_scene::shapes::group_deck(&scene.roads, &scene.structures, &g);
        let bb = crate::road_view::bbox2(
            gd.secs
                .iter()
                .flat_map(|&(a, v, _)| [gd.at(a, v[0]), gd.at(a, v[1])]),
        );
        if tiles.overlaps(bb, 40.0) {
            group_bridge(tiles, scene, t, &g, &gd);
        }
    }
    for st in scene
        .structures
        .iter()
        .filter(|s| s.kind == StructKind::Culvert)
    {
        let (p, _, _) = t.road_point(st.road as usize, st.s[0], 0.0);
        if tiles.near(p[0], p[1], 40.0) {
            culvert(tiles, t, st);
        }
    }
    for sc in &scene.scenery {
        if !tiles.overlaps(
            crate::road_view::bbox2(sc.pts.iter().map(|p| [p[0], p[2]])),
            40.0,
        ) {
            continue;
        }
        match sc.kind {
            // (a viaduct wholly beyond the terrain grid is drawn by the far field alone,
            // `stream::far_viaducts`)
            scenery::VIADUCT if beyond_grid(t, &sc.pts) => {}
            scenery::VIADUCT => viaduct(tiles, t, &sc.pts, sc.half, sc.height),
            scenery::PORTAL if sc.pts.len() >= 2 => {
                portal_scenery(tiles, t, sc.pts[0], sc.pts[1], sc.half, sc.height)
            }
            scenery::RAIL_GIRDER | scenery::RAIL_ARCH | scenery::RAIL_DECK => {
                rail_bridge(tiles, t, sc, &scene.walls)
            }
            _ => {}
        }
    }
}

/// Stations from s0 to s1, at most `step` apart.
fn stations(s0: f64, s1: f64, step: f64) -> Vec<f64> {
    let n = ((s1 - s0) / step).ceil().max(1.0) as usize;
    (0..=n)
        .map(|k| s0 + (s1 - s0) * k as f64 / n as f64)
        .collect()
}

// ---------------------------------------------------------------------------------------
// Bridges
// ---------------------------------------------------------------------------------------

fn bridge(tiles: &mut Tiles, piers: &[f64], t: &SceneTerrain, ri: usize, g: &Gap) {
    let (s0, s1) = (g.s[0], g.s[1]);
    let half = g.half;
    let y = |s: f64, d: f64| t.design_y(ri, s, d);
    let mid = frame(t, ri, 0.5 * (s0 + s1)).0;
    let bld = tiles.at(mid[0], mid[1], LAYER_STRUCTURES);
    // Deck slab: side faces and the underside (the ribbon is its top).
    let ss = stations(s0, s1, 1.0);
    for w in ss.windows(2) {
        let (fa, fb) = (frame(t, ri, w[0]), frame(t, ri, w[1]));
        let jit = hash(t.piece(ri).id as i64, (w[0] * 3.0) as i64);
        let side = |f: &(P2, P2, P2, f64), s: f64, k: usize| {
            let d = if k == 0 { -half[0] } else { half[1] };
            let q = at(f.0, f.1, f.2, d, 0.0);
            (
                v3(q[0], y(s, d) + 0.02, q[1]),
                v3(q[0], y(s, d) - DECK_DEPTH, q[1]),
            )
        };
        for k in 0..2 {
            let (at_, ab) = side(&fa, w[0], k);
            let (bt, bb) = side(&fb, w[1], k);
            let inner = v3(fa.0[0], y(w[0], 0.0) - 0.5, fa.0[1]);
            bld.colour = shade(CONCRETE, 0.95 + 0.06 * jit);
            bld.quad(at_, bt, bb, ab, Some(inner));
        }
        let (_, la) = side(&fa, w[0], 0);
        let (_, ra) = side(&fa, w[0], 1);
        let (_, lb) = side(&fb, w[1], 0);
        let (_, rb) = side(&fb, w[1], 1);
        bld.colour = shade(CONCRETE_DARK, 0.95 + 0.06 * jit);
        bld.quad(la, ra, rb, lb, Some((la + rb) / 2.0 + Vec3::Y));
    }
    // Abutments: a block behind each end face, from the deck down into the ground.
    for (s_end, back) in [(s0, -1.0), (s1, 1.0)] {
        let f = frame(t, ri, s_end);
        let (w0, w1) = (-half[0] - 0.4, half[1] + 0.4);
        let depth = 2.5;
        let mut foot = f64::INFINITY;
        for d in [w0, 0.5 * w0, 0.0, 0.5 * w1, w1] {
            for a in [-back * 0.5, -back * 2.0, back * depth] {
                let q = at(f.0, f.1, f.2, d, a);
                foot = foot.min(t.ground_at(q[0], q[1]));
            }
        }
        let foot = foot - 0.6;
        // (0.15 m under the design surface: the ribbon over it carries the roughness, a few
        // centimetres down in places, and the shelf showed through as a pale sliver)
        let top = |d: f64| y(s_end, d) - 0.15;
        let c = at(f.0, f.1, f.2, 0.0, back * 0.5 * depth);
        let inside = v3(c[0], 0.5 * (foot + top(0.0)), c[1]);
        let p = |d: f64, a: f64, yy: f64| {
            let q = at(f.0, f.1, f.2, d, a);
            v3(q[0], yy, q[1])
        };
        bld.colour = shade(CONCRETE, 0.9);
        // Face into the gap.
        bld.quad(
            p(w0, 0.0, foot),
            p(w1, 0.0, foot),
            p(w1, 0.0, top(w1)),
            p(w0, 0.0, top(w0)),
            Some(inside),
        );
        // Sides.
        for d in [w0, w1] {
            bld.quad(
                p(d, 0.0, foot),
                p(d, back * depth, foot),
                p(d, back * depth, top(d)),
                p(d, 0.0, top(d)),
                Some(inside),
            );
        }
        // Bearing shelf / top under the verge.
        bld.colour = shade(CONCRETE, 1.0);
        bld.quad(
            p(w0, 0.0, top(w0)),
            p(w1, 0.0, top(w1)),
            p(w1, back * depth, top(w1)),
            p(w0, back * depth, top(w0)),
            Some(v3(c[0], foot - 10.0, c[1])),
        );
    }
    // Piers.
    for &sp in piers {
        let f = frame(t, ri, sp);
        let top = y(sp, 0.0) - DECK_DEPTH;
        let mut foot = f64::INFINITY;
        for d in [-half[0] * 0.7, 0.0, half[1] * 0.7] {
            let q = at(f.0, f.1, f.2, d, 0.0);
            foot = foot.min(t.ground_at(q[0], q[1]));
        }
        let foot = foot - 0.6;
        if top - foot < 0.3 {
            continue;
        }
        let rot = Quat::from_rotation_y(f.3 as f32);
        let w = 0.5 * (half[0] + half[1]);
        let c = at(f.0, f.1, f.2, 0.5 * (half[1] - half[0]), 0.0);
        bld.colour = shade(CONCRETE, 0.92);
        bld.cuboid(
            v3(c[0], 0.5 * (top - 0.3 + foot), c[1]),
            Vec3::new(0.55, (0.5 * (top - 0.3 - foot)) as f32, (0.62 * w) as f32),
            rot,
        );
        bld.colour = shade(CONCRETE, 0.98);
        bld.cuboid(
            v3(c[0], top - 0.15, c[1]),
            Vec3::new(0.75, 0.15, (0.95 * w) as f32),
            rot,
        );
    }
}

/// A cell of a group deck (or of its abutment's top) that an island's asphalt edges cross:
/// drawn cut along them (`SceneTerrain::asphalt_edges`), `asphalt` on the carriageways and
/// grass off them where that belongs to the island (`SceneTerrain::island_wedge`; a cell no
/// edge crosses wholly grass there), and true; false (nothing drawn) elsewhere.
fn island_cell(
    bld: &mut MeshBuilder,
    t: &SceneTerrain,
    cell: &[Vec3; 4],
    asphalt: [f32; 4],
    jit: f32,
) -> bool {
    let c = (cell[0] + cell[1] + cell[2] + cell[3]) / 4.0;
    // (the deck's level: the abutment's top lies 6 cm under it)
    let edges = t.asphalt_edges(crate::meshes::wx(c.x), crate::meshes::wz(c.z), c.y as f64 + 0.06, None, 1.0);
    let (on, rest) = crate::road_view::split_at_edges(cell, &edges);
    let m = crate::road_view::centroid(&rest);
    if rest.len() < 3 || !t.island_wedge(crate::meshes::wx(m.x), crate::meshes::wz(m.z)) {
        return false;
    }
    for (pc, col) in on
        .into_iter()
        .map(|p| (p, asphalt))
        .chain(std::iter::once((rest, crate::road_view::gore_grass(jit))))
    {
        if pc.len() < 3 {
            continue;
        }
        bld.colour = col;
        for q in 1..pc.len() - 1 {
            bld.tri(pc[0], pc[q], pc[q + 1], Some(c - Vec3::Y));
        }
    }
    true
}

/// A group of road bridges side by side (`Scene::bridge_groups`) as one structure: one deck
/// surface over all the members' lanes (the physics level at every point: the members'
/// decks lie on one plane and their widened halves close the gaps between them), asphalt
/// on the members' carriageways, gravel off them (under the parapets, in the gores); the slab's sides
/// along the outer edges and its underside; one abutment across the whole width at each
/// end; piers across the whole width where the span is long.
fn group_bridge(
    tiles: &mut Tiles,
    scene: &Scene,
    t: &SceneTerrain,
    members: &[usize],
    gd: &m7_scene::shapes::GroupDeck,
) {
    let secs = &gd.secs;
    if secs.len() < 2 {
        return;
    }
    let mid = gd.at(
        secs[secs.len() / 2].0,
        0.5 * (secs[secs.len() / 2].1[0] + secs[secs.len() / 2].1[1]),
    );
    let bld = tiles.at(mid[0], mid[1], LAYER_STRUCTURES);
    let lvl = |p: [f64; 2], y: f64| t.level_height_bare(p[0], p[1], y + 0.3);
    // On a member's asphalt (`hw`, not its widened deck half): the surface the car feels.
    let _ = (members, scene);
    let on_asphalt = |p: [f64; 2], y: f64| {
        matches!(
            t.surface_near_model(p[0], p[1], y + 0.3).0,
            m7_scene::terrain::Surface::Asphalt | m7_scene::terrain::Surface::Paint
        )
    };
    const ACROSS: f64 = 0.5;
    let knots = |v: [f64; 2]| -> Vec<f64> {
        let n = ((v[1] - v[0]) / ACROSS).ceil().max(1.0) as usize;
        (0..=n)
            .map(|k| v[0] + (v[1] - v[0]) * k as f64 / n as f64)
            .collect()
    };
    let asphalt = crate::road_view::ASPHALT;
    let verge = crate::road_view::VERGE;
    for w in secs.windows(2) {
        let ((a0, v0, y0), (a1, v1, y1)) = (w[0], w[1]);
        let (k0, k1) = (knots(v0), knots(v1));
        // (the same number of knots both sides: the finer of the two)
        let n = k0.len().max(k1.len()) - 1;
        let lerp = |v: [f64; 2], f: f64| v[0] + (v[1] - v[0]) * f;
        let top = |a: f64, v: f64, y: f64| {
            let p = gd.at(a, v);
            v3(p[0], lvl(p, y), p[1])
        };
        let ra: Vec<Vec3> = (0..=n)
            .map(|k| top(a0, lerp(v0, k as f64 / n as f64), y0))
            .collect();
        let rb: Vec<Vec3> = (0..=n)
            .map(|k| top(a1, lerp(v1, k as f64 / n as f64), y1))
            .collect();
        let jit = hash((a0 * 3.0) as i64, 7_711);
        for k in 0..n {
            let c = (ra[k] + ra[k + 1] + rb[k] + rb[k + 1]) / 4.0;
            // (off every member's asphalt - the strips under the parapets, the gores between
            // diverging lanes - gravel, as `SceneTerrain::surface` has it)
            // (a lone 0.5 m cell off the asphalt by its centre alone - at most one corner
            // off too - is drawn as asphalt: it showed as a tan fleck on the deck at km 11.6;
            // between two members' lanes the gore island's grass, see `gore_grass`)
            // (a cell an island's asphalt edges cross: cut along them, grass off the
            // carriageways where it belongs to the island, so the island's tip on the deck is a
            // clean point where the edges meet - see `SceneTerrain::island_wedge`; whole cells
            // by their centre and corners cut a notch with a pale fleck into the km 11.6 tip)
            if island_cell(
                bld,
                t,
                &[ra[k], ra[k + 1], rb[k + 1], rb[k]],
                shade(asphalt, 0.97 + 0.06 * jit),
                jit,
            ) {
                continue;
            }
            let off = |v: Vec3| !on_asphalt([crate::meshes::wx(v.x), crate::meshes::wz(v.z)], v.y as f64);
            let verge_cell = off(c)
                && [ra[k], ra[k + 1], rb[k], rb[k + 1]]
                    .into_iter()
                    .filter(|&v| off(v))
                    .count()
                    >= 2;
            let gore = verge_cell
                && (t
                    .surface_near_model(crate::meshes::wx(c.x), crate::meshes::wz(c.z), c.y as f64 + 0.3)
                    .1
                    .is_some_and(|h| t.gore_half_plane(h.road, crate::meshes::wx(c.x), crate::meshes::wz(c.z)).is_some())
                    || t.enclosed_by_paving(crate::meshes::wx(c.x), crate::meshes::wz(c.z)));
            bld.colour = if gore {
                crate::road_view::gore_grass(jit)
            } else if verge_cell
                && !matches!(
                    t.surface(crate::meshes::wx(c.x), crate::meshes::wz(c.z)).0,
                    m7_scene::terrain::Surface::Asphalt | m7_scene::terrain::Surface::Paint
                )
            {
                // (a cell the top surface has as asphalt - a lane or paved gore just off the
                // deck's end - stays asphalt: a pale fleck at the km 11.6 island's tip)
                shade(verge, 0.95 + 0.1 * jit)
            } else {
                shade(asphalt, 0.97 + 0.06 * jit)
            };
            bld.quad(ra[k], ra[k + 1], rb[k + 1], rb[k], Some(c - Vec3::Y));
        }
        // Outer sides and underside of the slab.
        let down = Vec3::Y * DECK_DEPTH as f32;
        bld.colour = shade(CONCRETE, 0.95 + 0.06 * jit);
        let inner = (ra[n / 2] + rb[n / 2]) / 2.0 - Vec3::Y * 0.5;
        for (ea, eb) in [(ra[0], rb[0]), (ra[n], rb[n])] {
            bld.quad(
                ea + Vec3::Y * 0.02,
                eb + Vec3::Y * 0.02,
                eb - down,
                ea - down,
                Some(inner),
            );
        }
        bld.colour = shade(CONCRETE_DARK, 0.95 + 0.06 * jit);
        for k in 0..n {
            bld.quad(
                ra[k] - down,
                ra[k + 1] - down,
                rb[k + 1] - down,
                rb[k] - down,
                Some((ra[k] + rb[k + 1]) / 2.0),
            );
        }
    }
    // Abutments: one block across the whole width behind each end line.
    let ends = [(secs[0], -1.0), (secs[secs.len() - 1], 1.0)];
    for ((a, v, y), back) in ends {
        let depth = 2.5;
        let (w0, w1) = (v[0] - 0.4, v[1] + 0.4);
        let p = |vv: f64, da: f64| gd.at(a + back * da, vv);
        let mut foot = f64::INFINITY;
        for f in [0.0, 0.25, 0.5, 0.75, 1.0] {
            let vv = w0 + (w1 - w0) * f;
            for da in [-0.5, 2.0, -depth] {
                let q = p(vv, -da);
                foot = foot.min(t.ground_at(q[0], q[1]));
            }
        }
        let foot = foot - 0.6;
        let ks = knots([w0, w1]);
        // (its top 6 cm under the deck level and, across the deck's width, asphalt: between
        // members diverging beyond the end line no ribbon covers it, and its light concrete
        // top 15 cm down showed there as pale wedges beside the deck ends)
        let topy = |vv: f64| lvl(p(vv.clamp(v[0] + 0.05, v[1] - 0.05), 0.0), y) - 0.06;
        let c = p(0.5 * (w0 + w1), 0.5 * depth);
        let inside = v3(c[0], 0.5 * (foot + y), c[1]);
        let pv = |vv: f64, da: f64, yy: f64| {
            let q = p(vv, da);
            v3(q[0], yy, q[1])
        };
        for wk in ks.windows(2) {
            let (va, vb) = (wk[0], wk[1]);
            bld.colour = shade(CONCRETE, 0.9);
            bld.quad(
                pv(va, 0.0, foot),
                pv(vb, 0.0, foot),
                pv(vb, 0.0, topy(vb)),
                pv(va, 0.0, topy(va)),
                Some(inside),
            );
            let vm = 0.5 * (va + vb);
            // (beyond the deck's edges concrete; on a gore island enclosed by paving its grass:
            // the strip showed as a pale fleck at the km 11.6 island's tip)
            let qm = p(vm, 0.5 * depth);
            bld.colour = if vm > v[0] && vm < v[1] {
                shade(crate::road_view::ASPHALT, 0.98)
            } else if t.enclosed_by_paving(qm[0], qm[1]) {
                crate::road_view::gore_grass(0.5)
            } else {
                shade(CONCRETE, 1.0)
            };
            // (across the deck's width cut like the deck's cells where an island's edges cross
            // it: behind the end line the abutment's top showed as a grey notch in the km 11.6
            // island)
            if vm > v[0] && vm < v[1] {
                const STEPS: usize = 5;
                for q in 0..STEPS {
                    let (d0, d1) = (
                        depth * q as f64 / STEPS as f64,
                        depth * (q + 1) as f64 / STEPS as f64,
                    );
                    let cell = [
                        pv(va, d0, topy(va)),
                        pv(vb, d0, topy(vb)),
                        pv(vb, d1, topy(vb)),
                        pv(va, d1, topy(va)),
                    ];
                    if !island_cell(bld, t, &cell, shade(crate::road_view::ASPHALT, 0.98), 0.5) {
                        bld.colour = shade(crate::road_view::ASPHALT, 0.98);
                        bld.quad(
                            cell[0],
                            cell[1],
                            cell[2],
                            cell[3],
                            Some(v3(c[0], foot - 10.0, c[1])),
                        );
                    }
                }
                continue;
            }
            bld.quad(
                pv(va, 0.0, topy(va)),
                pv(vb, 0.0, topy(vb)),
                pv(vb, depth, topy(vb)),
                pv(va, depth, topy(va)),
                Some(v3(c[0], foot - 10.0, c[1])),
            );
        }
        bld.colour = shade(CONCRETE, 0.9);
        for vv in [w0, w1] {
            bld.quad(
                pv(vv, 0.0, foot),
                pv(vv, depth, foot),
                pv(vv, depth, topy(vv)),
                pv(vv, 0.0, topy(vv)),
                Some(inside),
            );
        }
    }
    // Piers across the whole width, at most `SPAN` apart.
    let (a0, a1) = (secs[0].0, secs[secs.len() - 1].0);
    let np = if a1 - a0 > m7_scene::shapes::SPAN {
        ((a1 - a0) / m7_scene::shapes::SPAN).ceil() as usize - 1
    } else {
        0
    };
    for q in 1..=np {
        let a = a0 + (a1 - a0) * q as f64 / (np + 1) as f64;
        let Some(&(_, v, y)) = secs
            .iter()
            .min_by(|x, z| (x.0 - a).abs().total_cmp(&(z.0 - a).abs()))
        else {
            continue;
        };
        let c = gd.at(a, 0.5 * (v[0] + v[1]));
        let top = lvl(c, y) - DECK_DEPTH;
        let mut foot = f64::INFINITY;
        for f in [0.15, 0.5, 0.85] {
            let p = gd.at(a, v[0] + (v[1] - v[0]) * f);
            foot = foot.min(t.ground_at(p[0], p[1]));
        }
        let foot = foot - 0.6;
        if top - foot < 0.3 {
            continue;
        }
        let rot = Quat::from_rotation_y((-gd.u[1]).atan2(gd.u[0]) as f32);
        let w = 0.5 * (v[1] - v[0]);
        bld.colour = shade(CONCRETE, 0.92);
        bld.cuboid(
            v3(c[0], 0.5 * (top - 0.3 + foot), c[1]),
            Vec3::new(0.55, (0.5 * (top - 0.3 - foot)) as f32, (0.8 * w) as f32),
            rot,
        );
        bld.colour = shade(CONCRETE, 0.98);
        bld.cuboid(
            v3(c[0], top - 0.15, c[1]),
            Vec3::new(0.75, 0.15, (0.95 * w) as f32),
            rot,
        );
    }
}

// ---------------------------------------------------------------------------------------
// Tunnels
// ---------------------------------------------------------------------------------------

/// Bore cross-section (d, height above the centre-line floor), left wall foot to right
/// wall foot: vertical walls to the springing, an elliptic vault to the crown.
fn bore_profile(half: [f64; 2], h: f64) -> (Vec<(f64, f64)>, usize, f64) {
    let spring = 0.45 * h;
    let dado = 1.2f64.min(0.8 * spring);
    let mut v = vec![(-half[0], -0.4), (-half[0], dado), (-half[0], spring)];
    const NA: usize = 12;
    for k in 1..NA {
        let th = std::f64::consts::PI * (1.0 - k as f64 / NA as f64);
        let d = if th.cos() < 0.0 {
            half[0] * th.cos()
        } else {
            half[1] * th.cos()
        };
        v.push((d, spring + (h - spring) * th.sin()));
    }
    v.push((half[1], spring));
    v.push((half[1], dado));
    v.push((half[1], -0.4));
    (v, 2, spring)
}

fn arc_y(half: [f64; 2], h: f64, d: f64) -> f64 {
    let spring = 0.45 * h;
    let r = if d < 0.0 { half[0] } else { half[1] };
    spring + (h - spring) * (1.0 - (d / r).powi(2)).max(0.0).sqrt()
}

fn tunnel(tiles: &mut Tiles, scene: &Scene, t: &SceneTerrain, ri: usize, g: &Gap) {
    let (s0, s1) = (g.s[0], g.s[1]);
    let (h, half) = (g.height, g.half);
    let (prof, _, spring) = bore_profile(half, h);
    let floor = |s: f64, d: f64| t.design_y(ri, s, d);
    // Bore rings, from the outer face of one headwall to the other.
    let ss = stations(s0 - HEAD_OUT - 0.25, s1 + HEAD_OUT + 0.25, 2.0);
    let ring = |s: f64| -> Vec<Vec3> {
        let f = frame(t, ri, s);
        let y0 = floor(s, 0.0);
        prof.iter()
            .map(|&(d, yy)| {
                let q = at(f.0, f.1, f.2, d, 0.0);
                let base = if yy < 0.0 { floor(s, d) } else { y0 };
                v3(q[0], base + yy, q[1])
            })
            .collect()
    };
    let rings: Vec<Vec<Vec3>> = ss.iter().map(|&s| ring(s)).collect();
    for (w, sw) in rings.windows(2).zip(ss.windows(2)) {
        let f = frame(t, ri, 0.5 * (sw[0] + sw[1]));
        let bld = tiles.at(f.0[0], f.0[1], LAYER_STRUCTURES);
        let axis = v3(f.0[0], floor(sw[0], 0.0) + 0.5 * spring, f.0[1]);
        let jit = hash(t.piece(ri).id as i64, (sw[0] * 2.0) as i64);
        for k in 0..prof.len() - 1 {
            let (a, b, c, d) = (w[0][k], w[0][k + 1], w[1][k + 1], w[1][k]);
            let m = (a + b + c + d) / 4.0;
            let lower = prof[k].1.max(prof[k + 1].1) <= 1.21;
            let wall = (prof[k].0 - prof[k + 1].0).abs() < 1e-6;
            bld.colour = if lower {
                shade(BORE_WALL, 0.95 + 0.06 * jit)
            } else if wall {
                shade(BORE_VAULT, 1.1 + 0.05 * jit)
            } else {
                shade(BORE_VAULT, 0.95 + 0.06 * jit)
            };
            // Faces turned inwards: the outside reference is beyond the face, away from the axis.
            let o = m + (m - axis) * 4.0;
            bld.quad(a, b, c, d, Some(o));
            // An outward shell 0.3 m out (unseen; it makes the bore cast its own shadow,
            // so no sunlight leaks in where the hill over the portals is thin).
            let push = |v: Vec3| v + (v - axis).normalize_or_zero() * 0.3;
            bld.quad(push(a), push(b), push(c), push(d), Some(axis));
        }
    }
    // Lights: two rows of strips under the vault every 5 m, and small point lights.
    let lights = tiles.at(
        0.5 * (frame(t, ri, s0).0[0] + frame(t, ri, s1).0[0]),
        0.5 * (frame(t, ri, s0).0[1] + frame(t, ri, s1).0[1]),
        LAYER_LIGHTS,
    );
    lights.colour = LAMP;
    let mut s = s0 + 2.5;
    while s < s1 - 1.5 {
        let f = frame(t, ri, s);
        for dl in [-0.42 * half[0], 0.42 * half[1]] {
            let yy = floor(s, 0.0) + arc_y(half, h, dl) - 0.06;
            let (a, b) = (
                at(f.0, f.1, f.2, dl - 0.14, -0.7),
                at(f.0, f.1, f.2, dl + 0.14, 0.7),
            );
            let (c, d) = (
                at(f.0, f.1, f.2, dl + 0.14, -0.7),
                at(f.0, f.1, f.2, dl - 0.14, 0.7),
            );
            let (pa, pb, pc, pd) = (
                v3(a[0], yy, a[1]),
                v3(c[0], yy, c[1]),
                v3(b[0], yy, b[1]),
                v3(d[0], yy, d[1]),
            );
            lights.quad(pa, pb, pc, pd, Some((pa + pc) / 2.0 + Vec3::Y));
        }
        s += 5.0;
    }
    // Portals at both ends.
    for (sp, out) in [(s0, -1.0), (s1, 1.0)] {
        portal(tiles, scene, t, ri, g, sp, out);
    }
    // A road ending at a portal (not into another road): the bore closed by a blank wall
    // there (looking out of the bore at the slip road's dead end, struct 29, showed the
    // underside of the hill beyond it).
    let ss = t.samples(ri);
    // (a part's road: the whole road's length)
    let len = t.piece(ri).s1 - t.piece(ri).s0;
    for (sp, out, smp) in [(s0, -1.0, ss.first()), (s1, 1.0, ss.last())] {
        let free = smp.is_some_and(|q| q.flags & m7_scene::format::flags::ATTACHED == 0);
        if !free || (out > 0.0 && sp < len - 1.0) || (out < 0.0 && sp > 1.0) {
            continue;
        }
        let r = ring(sp);
        let f = frame(t, ri, sp);
        let y0 = floor(sp, 0.0);
        let c = v3(f.0[0], y0 + 0.5 * spring, f.0[1]);
        let beyond = at(f.0, f.1, f.2, 0.0, out * 5.0);
        let bld = tiles.at(f.0[0], f.0[1], LAYER_STRUCTURES);
        bld.colour = shade(BORE_WALL, 0.8);
        for k in 0..r.len() {
            bld.tri(
                c,
                r[k],
                r[(k + 1) % r.len()],
                Some(v3(beyond[0], y0 + 0.5 * spring, beyond[1])),
            );
        }
    }
}

/// Tunnel portal: a headwall standing out of the hill's vertical portal face, framing the
/// bore up to the hill surface, its top and ends, and covers over the band where the
/// terrain mesh is cut away along the portal face (see `road_view::terrain_mesh`).
fn portal(
    tiles: &mut Tiles,
    scene: &Scene,
    t: &SceneTerrain,
    ri: usize,
    g: &Gap,
    sp: f64,
    out: f64,
) {
    let (h, half) = (g.height, g.half);
    let f = frame(t, ri, sp);
    let y0 = t.design_y(ri, sp, 0.0);
    let (prof, _, _) = bore_profile(half, h);
    let p = |d: f64, a: f64, yy: f64| {
        let q = at(f.0, f.1, f.2, d, out * a);
        v3(q[0], yy, q[1])
    };
    // Height of the headwall top: over the opening and its frame (`PORTAL_PIER` beside the
    // bore) the hill just inside the portal, at least 0.7 m above the crown; beyond, past a
    // 0.3 m chamfer, 0.3 m over the higher ground 0.5 m off its front and back faces (never
    // over that, nor under its foot): on a hillside the wings step down with the slope
    // instead of standing at the crown's height over the falling ground.
    let bottom = |d: f64| t.design_y(ri, sp, d) - 0.6;
    let line = |d: f64| {
        let q = at(f.0, f.1, f.2, d, -out * 1.5);
        t.ground_at(q[0], q[1]).max(y0 + h + 0.7) + 0.3
    };
    let beside = |d: f64| {
        [HEAD_OUT + 0.5, -HEAD_IN - 0.5]
            .iter()
            .map(|&a| {
                let q = at(f.0, f.1, f.2, d, out * a);
                t.ground_at(q[0], q[1])
            })
            .fold(f64::NEG_INFINITY, f64::max)
            + 0.3
    };
    let wing = |d: f64| beside(d).min(line(d)).max(bottom(d) + 0.3);
    // (over the opening: down to the arch ring where the ground beside is lower)
    let mid = |d: f64| line(d).min((y0 + portal_ring(d, half, h)).max(beside(d)));
    let (f0, f1) = (
        [-half[0] - PORTAL_PIER, half[1] + PORTAL_PIER],
        [-half[0] - PORTAL_PIER - 0.3, half[1] + PORTAL_PIER + 0.3],
    );
    let top = |d: f64| {
        if d >= f0[0] && d <= f0[1] {
            mid(d)
        } else if d <= f1[0] || d >= f1[1] {
            wing(d)
        } else {
            let (e0, e1) = if d < 0.0 {
                (f0[0], f1[0])
            } else {
                (f0[1], f1[1])
            };
            mid(e0) + (d - e0) / (e1 - e0) * (wing(e1) - mid(e0))
        }
    };
    let bld = tiles.at(f.0[0], f.0[1], LAYER_STRUCTURES);
    let inside = p(0.0, -HEAD_IN - 3.0, y0 + h);
    let face = |bld: &mut MeshBuilder, d0: f64, d1: f64, b0: f64, b1: f64| {
        let (t0, t1) = (top(d0), top(d1));
        bld.quad(
            p(d0, HEAD_OUT, b0),
            p(d1, HEAD_OUT, b1),
            p(d1, HEAD_OUT, t1),
            p(d0, HEAD_OUT, t0),
            Some(inside),
        );
    };
    bld.colour = shade(CONCRETE, 0.9);
    // Wings.
    let (wl, wr) = (-half[0] - WING, half[1] + WING);
    let mut ds: Vec<f64> = (0..=16).map(|k| wl + (wr - wl) * k as f64 / 16.0).collect();
    ds.extend([f0[0], f0[1], f1[0], f1[1], -half[0], half[1]]);
    ds.extend((1..20).map(|k| f0[0] + (f0[1] - f0[0]) * k as f64 / 20.0));
    ds.extend(
        prof.iter()
            .map(|q| q.0)
            .filter(|d| d.abs() < 0.999 * half[0].max(half[1])),
    );
    ds.sort_by(|a, b| a.total_cmp(b));
    ds.dedup_by(|a, b| (*a - *b).abs() < 0.05);
    for w in ds.windows(2) {
        for (lo, hi) in [(wl, -half[0]), (half[1], wr)] {
            let (d0, d1) = (w[0].max(lo), w[1].min(hi));
            if d1 > d0 + 1e-6 {
                face(bld, d0, d1, bottom(d0), bottom(d1));
            }
        }
    }
    // Over the opening: from the vault outline up (split at the top's breaks, so the face's
    // top edge runs along the top cap's).
    for (d0, d1, b0, b1) in split_arc(&prof, h, &ds) {
        face(bld, d0, d1, y0 + b0, y0 + b1);
    }
    // Top cap and ends.
    bld.colour = shade(CONCRETE, 1.0);
    for w in ds.windows(2) {
        let (t0, t1) = (top(w[0]), top(w[1]));
        bld.quad(
            p(w[0], HEAD_OUT, t0),
            p(w[1], HEAD_OUT, t1),
            p(w[1], -HEAD_IN, t1),
            p(w[0], -HEAD_IN, t0),
            Some(p(0.5 * (w[0] + w[1]), 0.0, t0.min(t1) - 5.0)),
        );
    }
    bld.colour = shade(CONCRETE, 0.85);
    for d in [wl, wr] {
        let c = p(0.0, 0.0, 0.5 * (bottom(d) + top(d)));
        bld.quad(
            p(d, HEAD_OUT, bottom(d)),
            p(d, -HEAD_IN, bottom(d)),
            p(d, -HEAD_IN, top(d)),
            p(d, HEAD_OUT, top(d)),
            Some(c),
        );
    }
    // Covers over the cut-away terrain band, slightly below the ground: behind the headwall
    // (over the hill) and in front of it (beside the road).
    let ground = |q: P2| t.ground_at(q[0], q[1]);
    for (a0, a1) in [
        (-HEAD_IN - 4.0, -HEAD_IN + 0.1),
        (HEAD_OUT - 0.1, HEAD_OUT + 4.0),
    ] {
        let nd = 10;
        let na = 4;
        for i in 0..nd {
            for j in 0..na {
                let d = |k: usize| wl - 1.0 + (wr - wl + 2.0) * k as f64 / nd as f64;
                let a = |k: usize| a0 + (a1 - a0) * k as f64 / na as f64;
                let pt = |di: usize, aj: usize| {
                    let q = at(f.0, f.1, f.2, d(di), out * a(aj));
                    v3(q[0], ground(q) - 0.1, q[1])
                };
                let (v00, v10, v11, v01) = (pt(i, j), pt(i + 1, j), pt(i + 1, j + 1), pt(i, j + 1));
                let c = (v00 + v11) / 2.0;
                bld.colour = ground_colour(
                    cover_blend(&scene.cover, crate::meshes::wx(c.x), crate::meshes::wz(c.z)),
                    0.5,
                    c.y,
                    0.5,
                );
                bld.quad(v00, v10, v11, v01, Some(c - Vec3::Y));
            }
        }
    }
}

// ---------------------------------------------------------------------------------------
// Culverts
// ---------------------------------------------------------------------------------------

/// A culvert: at each end of the barrel (at the embankment toe, or at the formation edge
/// where the road is at grade) a small concrete headwall with the pipe mouth.
fn culvert(tiles: &mut Tiles, t: &SceneTerrain, st: &Structure) {
    let ri = st.road as usize;
    if ri >= t.road_count() {
        return;
    }
    let sc = 0.5 * (st.s[0] + st.s[1]);
    let f = frame(t, ri, sc);
    let dia = st.height.max(0.4);
    // (the whole road's sample there, in a part's numbering: `SceneTerrain::piece`)
    let first = t.piece(ri).first as usize;
    let smp = &t.samples(ri)[((sc.round().max(0.0) as usize).saturating_sub(first)).min(t.samples(ri).len() - 1)];
    for side in [-1.0f64, 1.0] {
        let form = (if side < 0.0 { smp.hw[0] } else { smp.hw[1] }) + smp.verge;
        let road_y = t.design_y(ri, sc, side * form);
        let mut d = form.max(st.half[(side > 0.0) as usize]) + 0.3;
        let mut found = false;
        while d < form + 14.0 {
            let q = at(f.0, f.1, f.2, side * d, 0.0);
            if t.ground_at(q[0], q[1]) <= road_y - dia - 0.4 {
                found = true;
                break;
            }
            d += 0.5;
        }
        if !found {
            d = form + 0.4;
        }
        let q = at(f.0, f.1, f.2, side * d, 0.0);
        // Not on another road or a junction's paving.
        if t.owner_road(q[0], q[1]).is_some_and(|o| o != ri)
            || t.patch_sdf(q[0], q[1]).is_some_and(|(_, s)| s < 1.5)
        {
            continue;
        }
        let foot = t.ground_at(q[0], q[1]) - 0.25;
        let top = if found {
            foot + dia + 0.55
        } else {
            road_y - 0.05
        };
        let bld = tiles.at(q[0], q[1], LAYER_STRUCTURES);
        let rot = Quat::from_rotation_y(f.3 as f32);
        let hw = 0.5 * dia + 0.7;
        bld.colour = shade(CONCRETE, 0.93);
        bld.cuboid(
            v3(q[0], 0.5 * (foot - 0.3 + top), q[1]),
            Vec3::new(hw as f32, (0.5 * (top - foot + 0.3)) as f32, 0.15),
            rot,
        );
        // Pipe mouth on the outer face: concrete ring and dark opening.
        let n = Vec3::new((side * f.1[0]) as f32, 0.0, (side * f.1[1]) as f32);
        let u = Vec3::new(f.2[0] as f32, 0.0, f.2[1] as f32);
        let centre = v3(q[0], (foot + 0.25 + 0.5 * dia).min(top - 0.5 * dia), q[1]) + n * 0.16;
        let r = 0.5 * dia as f32;
        for (rr, col, off) in [
            (r + 0.09, shade(CONCRETE, 0.75), 0.0f32),
            (r, OPENING, 0.01),
        ] {
            bld.colour = col;
            let c = centre + n * off;
            let ring: Vec<Vec3> = (0..10)
                .map(|k| {
                    c + (u * (k as f32 * 0.628).cos() + Vec3::Y * (k as f32 * 0.628).sin()) * rr
                })
                .collect();
            for k in 0..10 {
                bld.tri(c, ring[k], ring[(k + 1) % 10], Some(c - n));
            }
        }
    }
}

// ---------------------------------------------------------------------------------------
// Motorway scenery
// ---------------------------------------------------------------------------------------

/// The motorway viaducts' pier concrete (pale, warm), the same as the far field's.
pub(crate) const PIER: [f32; 4] = [0.80, 0.78, 0.72, 1.0];

/// The span between a viaduct's piers [m] for its deck's greatest height over the ground
/// [m]: the tall valley viaducts about 90 m (the Tusa viaduct's piers on aerial imagery,
/// its two decks' piers abreast), lower ones shorter in proportion, down to 30 m.
pub(crate) fn pier_span(clear: f64) -> f64 {
    (2.0 * clear).clamp(30.0, 90.0)
}

/// Normals tipped up towards the sky (a pier's sides at a distance: shaded, not black).
pub(crate) fn tip_up(nor: &mut [[f32; 3]]) {
    for nn in nor {
        *nn = (Vec3::from(*nn) * 0.55 + Vec3::Y * 0.8).normalize().into();
    }
}

/// Whether all of `pts` lie beyond the terrain grid.
pub(crate) fn beyond_grid(t: &SceneTerrain, pts: &[[f64; 3]]) -> bool {
    let g = t.grid();
    pts.iter().all(|p| p[0] < g.x0 || p[0] > g.x_max() || p[2] < g.z0 || p[2] > g.z_max())
}

/// A viaduct: deck slab (top, sides with a low parapet, underside) along the deck centre
/// line, piers down to the ground at even spans (`pier_span`, the far field's own).
fn viaduct(tiles: &mut Tiles, t: &SceneTerrain, pts: &[[f64; 3]], half: f64, depth: f64) {
    if pts.len() < 2 {
        return;
    }
    let n = pts.len();
    let nrm: Vec<P2> = (0..n)
        .map(|i| {
            let (a, b) = (pts[i.saturating_sub(1)], pts[(i + 1).min(n - 1)]);
            let (dx, dz) = (b[0] - a[0], b[2] - a[2]);
            let l = dx.hypot(dz).max(1e-9);
            [-dz / l, dx / l]
        })
        .collect();
    let depth = depth.max(1.0);
    let edge = |i: usize, s: f64, dy: f64| {
        v3(
            pts[i][0] + s * half * nrm[i][0],
            pts[i][1] + dy,
            pts[i][2] + s * half * nrm[i][1],
        )
    };
    // Piers at even spans along the deck: the span from the deck's height over the valley
    // (`pier_span`), each pier at the stored point nearest its share. (No pier within 5 m
    // of the deck's ends: the abutments carry it there; a pier block at a short rail deck's
    // end stood in the embankment, the bank's slope cutting an arch into its face.)
    let mut acc = vec![0.0; n];
    for i in 1..n {
        acc[i] = acc[i - 1] + (pts[i][0] - pts[i - 1][0]).hypot(pts[i][2] - pts[i - 1][2]);
    }
    let total = acc[n - 1];
    // (the deck's height over the grid's ground, as the far field measures it: the same
    // piers in both)
    let clear = pts.iter().map(|p| p[1] - t.grid().sample(p[0], p[2])).fold(0.0, f64::max);
    let spans = ((total / pier_span(clear)).round() as usize).max(1);
    let piers: Vec<usize> = (1..spans)
        .map(|j| acc.partition_point(|&a| a < total * j as f64 / spans as f64).min(n - 1))
        .filter(|&i| acc[i] >= 5.0 && total - acc[i] >= 5.0)
        .collect();
    for i in 0..n - 1 {
        let bld = tiles.at(pts[i][0], pts[i][2], LAYER_SCENERY);
        let jit = hash(i as i64, (pts[0][0] * 7.0) as i64);
        let mid = v3(
            0.5 * (pts[i][0] + pts[i + 1][0]),
            0.5 * (pts[i][1] + pts[i + 1][1]) - 0.5 * depth,
            0.5 * (pts[i][2] + pts[i + 1][2]),
        );
        // Top (road surface).
        bld.colour = shade([0.36, 0.37, 0.39, 1.0], 0.97 + 0.05 * jit);
        bld.quad(
            edge(i, -1.0, 0.0),
            edge(i + 1, -1.0, 0.0),
            edge(i + 1, 1.0, 0.0),
            edge(i, 1.0, 0.0),
            Some(mid),
        );
        // Sides up to a 0.9 m parapet, parapet tops and inner faces.
        bld.colour = shade(CONCRETE, 0.93 + 0.06 * jit);
        for s in [-1.0, 1.0] {
            bld.quad(
                edge(i, s, -depth),
                edge(i + 1, s, -depth),
                edge(i + 1, s, 0.9),
                edge(i, s, 0.9),
                Some(mid),
            );
            let si = s * (1.0 - 0.25 / half.max(0.5));
            let far = edge(i, s * 3.0, 0.5);
            bld.quad(
                edge(i, si, 0.0),
                edge(i + 1, si, 0.0),
                edge(i + 1, si, 0.9),
                edge(i, si, 0.9),
                Some(far),
            );
            bld.quad(
                edge(i, si, 0.9),
                edge(i + 1, si, 0.9),
                edge(i + 1, s, 0.9),
                edge(i, s, 0.9),
                Some(mid),
            );
        }
        bld.colour = shade(CONCRETE_DARK, 0.95);
        bld.quad(
            edge(i, -1.0, -depth),
            edge(i + 1, -1.0, -depth),
            edge(i + 1, 1.0, -depth),
            edge(i, 1.0, -depth),
            Some(mid + Vec3::Y * 10.0),
        );
        // Piers (pale warm concrete, their side normals tipped up: the shaded faces read as
        // concrete in shade, not black, as in the far field).
        if piers.contains(&i) {
            let (x, z) = (pts[i][0], pts[i][2]);
            let under = pts[i][1] - depth;
            let g = t.ground_at(x, z);
            if under - g > 1.5 {
                let yaw = (-(pts[i + 1][2] - pts[i][2])).atan2(pts[i + 1][0] - pts[i][0]);
                let rot = Quat::from_rotation_y(yaw as f32);
                bld.colour = PIER;
                let foot = g - 1.0;
                let k0 = bld.nor.len();
                bld.cuboid(
                    v3(x, 0.5 * (foot + under), z),
                    Vec3::new(
                        1.0,
                        (0.5 * (under - foot)) as f32,
                        (0.35 * half).clamp(1.0, 3.0) as f32,
                    ),
                    rot,
                );
                bld.cuboid(
                    v3(x, under - 0.4, z),
                    Vec3::new(1.2, 0.4, (0.85 * half) as f32),
                    rot,
                );
                tip_up(&mut bld.nor[k0..]);
            }
        }
    }
    // End faces of the slab and its parapets (seen from beyond an end where the deck stops
    // short of the hill, the slab showed its sides' and underside's backs: survey shot
    // deck62_e0b).
    let bld = tiles.at(pts[0][0], pts[0][2], LAYER_SCENERY);
    bld.colour = shade(CONCRETE, 0.85);
    for (i, j) in [(0usize, 1usize), (n - 1, n - 2)] {
        let inside = v3(pts[j][0], pts[j][1] - 0.5 * depth, pts[j][2]);
        bld.quad(
            edge(i, -1.0, -depth),
            edge(i, 1.0, -depth),
            edge(i, 1.0, 0.0),
            edge(i, -1.0, 0.0),
            Some(inside),
        );
        for s in [-1.0, 1.0] {
            let si = s * (1.0 - 0.25 / half.max(0.5));
            bld.quad(
                edge(i, si, 0.0),
                edge(i, s, 0.0),
                edge(i, s, 0.9),
                edge(i, si, 0.9),
                Some(inside),
            );
        }
    }
}

/// A tunnel portal (the motorway's, the railway's): headwall with a dark bore receding
/// into the hill. The headwall's top follows the hill just behind it (at least 1 m over
/// the bore's crown), its back face and ends reach down into the ground, and where the
/// hill behind is lower than the bore the bore's outside shows as a concrete barrel.
fn portal_scenery(
    tiles: &mut Tiles,
    t: &SceneTerrain,
    foot: [f64; 3],
    inward: [f64; 3],
    half: f64,
    h: f64,
) {
    let (dx, dz) = (inward[0] - foot[0], inward[2] - foot[2]);
    let l = dx.hypot(dz).max(1e-9);
    let tng = [dx / l, dz / l];
    let n = [-tng[1], tng[0]];
    let y0 = foot[1];
    let p = |d: f64, a: f64, yy: f64| {
        v3(
            foot[0] + d * n[0] + a * tng[0],
            y0 + yy,
            foot[2] + d * n[1] + a * tng[1],
        )
    };
    let ground = |d: f64, a: f64| {
        t.ground_at(
            foot[0] + d * n[0] + a * tng[0],
            foot[2] + d * n[1] + a * tng[1],
        ) - y0
    };
    let bld = tiles.at(foot[0], foot[2], LAYER_SCENERY);
    let (prof, _, _) = bore_profile([half, half], h);
    // Its top (relative to the foot): a straight line 0.3 m over the line fitting the hill
    // behind (3.5 and 5 m behind the face; the baker takes the cutting down to the
    // formation 2.5 m back), between 1 m and 5 m over the crown
    // (`m7_scene::shapes::portal_top`).
    let back = 3.0;
    let fit = m7_scene::shapes::portal_top(&|d, a| ground(d, a), half);
    let top = |d: f64| portal_head_top(&|d, a| ground(d, a), fit, d, half, h, back);
    let (wl, wr) = (-half - 3.0, half + 3.0);
    let ds = portal_head_breaks(wl, wr, half, &prof);
    let inside = p(0.0, 5.0, 0.5 * h);
    // Headwall front (facing out of the hill, at a = -0.5) and back (at a = back): the
    // wings beside the bore down to 1.5 m under the formation, over the opening from the
    // vault outline up.
    bld.colour = shade(CONCRETE, 0.9);
    let face = |bld: &mut MeshBuilder, a: f64, d0: f64, d1: f64, b0: f64, b1: f64| {
        let r = if a < 0.0 {
            inside
        } else {
            p(0.0, -5.0, 0.5 * h)
        };
        bld.quad(
            p(d0, a, b0),
            p(d1, a, b1),
            p(d1, a, top(d1)),
            p(d0, a, top(d0)),
            Some(r),
        );
    };
    let arc = split_arc(&prof, h, &ds);
    // (the faces' foot: 1.5 m under the formation, or 0.5 m under the ground in front of
    // the face where it lies lower: a portal over a valley, a viaduct running into it,
    // showed the block's inside from below)
    let low = |d: f64| (ground(d, -0.6).min(ground(d, back + 0.1)) - 0.5).min(-1.5);
    for a in [-0.5, back] {
        for w in ds.windows(2) {
            for (lo, hi) in [(wl, -half), (half, wr)] {
                let (d0, d1) = (w[0].max(lo), w[1].min(hi));
                if d1 > d0 + 1e-6 {
                    // (flat under each piece: the lowest of five points across it)
                    let lp = (0..=4)
                        .map(|k| low(d0 + (d1 - d0) * k as f64 / 4.0))
                        .fold(f64::INFINITY, f64::min);
                    face(bld, a, d0, d1, lp, lp);
                }
            }
        }
        // Under the bore's floor, down to the ground where it lies under the formation.
        if !crate::road_view::low_geometry()
            && (0..=4).any(|k| low(-half + 2.0 * half * k as f64 / 4.0) < -1.5 - 1e-6)
        {
            let r = if a < 0.0 {
                inside
            } else {
                p(0.0, -5.0, 0.5 * h)
            };
            for k in 0..4 {
                let (d0, d1) = (
                    -half + 2.0 * half * k as f64 / 4.0,
                    -half + 2.0 * half * (k + 1) as f64 / 4.0,
                );
                bld.quad(
                    p(d0, a, low(d0)),
                    p(d1, a, low(d1)),
                    p(d1, a, -0.4),
                    p(d0, a, -0.4),
                    Some(r),
                );
            }
        }
        for &(d0, d1, b0, b1) in &arc {
            face(bld, a, d0, d1, b0, b1);
        }
    }
    // Its top and ends.
    bld.colour = shade(CONCRETE, 1.0);
    for w in ds.windows(2) {
        let (t0, t1) = (top(w[0]), top(w[1]));
        bld.quad(
            p(w[0], -0.5, t0),
            p(w[1], -0.5, t1),
            p(w[1], back, t1),
            p(w[0], back, t0),
            Some(p(0.5 * (w[0] + w[1]), 0.0, t0.min(t1) - 5.0)),
        );
    }
    for d in [wl, wr] {
        bld.quad(
            p(d, -0.5, low(d)),
            p(d, back, low(d)),
            p(d, back, top(d)),
            p(d, -0.5, top(d)),
            Some(p(0.0, 0.0, 0.5 * top(d))),
        );
    }
    // Dark bore 12 m deep and its end.
    bld.colour = OPENING;
    let depth = 12.0;
    let axis = p(0.0, 0.0, 0.4 * h);
    for w in prof.windows(2) {
        let (a, b) = (w[0], w[1]);
        let m = p(0.5 * (a.0 + b.0), 0.0, 0.5 * (a.1 + b.1));
        let o = m + (m - axis) * 4.0;
        bld.quad(
            p(a.0, -0.5, a.1),
            p(b.0, -0.5, b.1),
            p(b.0, depth, b.1),
            p(a.0, depth, a.1),
            Some(o),
        );
    }
    bld.quad(
        p(-half, depth, -0.4),
        p(half, depth, -0.4),
        p(half, depth, h),
        p(-half, depth, h),
        Some(p(0.0, depth + 5.0, 0.5 * h)),
    );
    bld.colour = shade([0.30, 0.30, 0.32, 1.0], 1.0);
    bld.quad(
        p(-half, -0.5, 0.02),
        p(half, -0.5, 0.02),
        p(half, depth, 0.02),
        p(-half, depth, 0.02),
        Some(p(0.0, 0.0, -5.0)),
    );
    // The barrel's outside behind the headwall, 0.5 m out (in the hill where it covers the
    // bore; a concrete vault where it does not), its walls too (where the hill behind lay
    // under the springing, e.g. over a valley, the bore's walls showed their backs), and
    // its end.
    bld.colour = shade(CONCRETE, 0.85);
    let out = |d: f64, yy: f64, a: f64| {
        let r = (d * d + (yy - 0.4 * h).powi(2)).sqrt().max(1e-6);
        let k = (r + 0.5) / r;
        p(d * k, a, 0.4 * h + (yy - 0.4 * h) * k)
    };
    // (`low`: the vault only, as before: its triangle budget)
    let low_geo = crate::road_view::low_geometry();
    // (the walls and the end only where the hill beside the barrel lies under the springing
    // somewhere along it: elsewhere they stood in the cutting behind a low headwall and
    // showed their insides over it)
    let exposed = !low_geo
        && (0..=6).any(|k| {
            let a = back + (depth - back) * k as f64 / 6.0;
            ground(-half - 0.5, a).min(ground(half + 0.5, a)) < 0.45 * h
        });
    for w in prof.windows(2) {
        let (a, b) = (w[0], w[1]);
        if !exposed && a.1.max(b.1) < 0.45 * h - 1e-6 {
            continue;
        }
        let m = 0.5 * (back + depth);
        bld.quad(
            out(a.0, a.1, back),
            out(b.0, b.1, back),
            out(b.0, b.1, depth),
            out(a.0, a.1, depth),
            Some(p(0.0, m, 0.4 * h)),
        );
    }
    if !exposed {
        return;
    }
    let ends: Vec<Vec3> = prof.iter().map(|&(d, yy)| out(d, yy, depth)).collect();
    let cap = p(0.0, depth, 0.4 * h);
    for w in ends.windows(2) {
        bld.tri(cap, w[0], w[1], Some(p(0.0, 0.0, 0.4 * h)));
    }
    bld.tri(
        cap,
        ends[ends.len() - 1],
        ends[0],
        Some(p(0.0, 0.0, 0.4 * h)),
    );
}

/// Width of a portal's arch frame beside the bore: there the headwall keeps its full height
/// over the crown; beyond it the wall steps down to the ground [m].
const PORTAL_PIER: f64 = 1.0;

/// The top of a railway portal's headwall at `d` across the bore (relative to the
/// formation; `ground(d, a)` the ground relative to it, `a` metres into the hill): over
/// the opening and its frame (`PORTAL_PIER` beside the bore) the line fitted to the hill
/// (`m7_scene::shapes::portal_top_at`: 1-5 m over the crown); beyond, past a 0.3 m chamfer, 0.3 m
/// over the higher ground beside the wall (0.5 m off its front and back faces), never over
/// that line: on a hillside the wall steps down with the slope
/// instead of standing as a slab over the falling ground (the portal beside the road at
/// km 12.6 stood 7 m over the ground on its sea side).
fn portal_head_top(
    ground: &dyn Fn(f64, f64) -> f64,
    fit: [f64; 2],
    d: f64,
    half: f64,
    h: f64,
    back: f64,
) -> f64 {
    let line = |d: f64| m7_scene::shapes::portal_top_at(fit, d, h);
    let (p0, p1) = (half + PORTAL_PIER, half + PORTAL_PIER + 0.3);
    let beside = |d: f64| {
        [-1.0, back + 0.5]
            .iter()
            .map(|&a| ground(d, a))
            .filter(|g| g.is_finite())
            .fold(f64::NEG_INFINITY, f64::max)
            + 0.3
    };
    let wing = |d: f64| {
        let g = beside(d);
        if g.is_finite() {
            g.min(line(d))
        } else {
            line(d)
        }
    };
    // (over the opening: the line, but where the ground beside is lower, down to a ring
    // `PORTAL_PIER` wide round the vault: on the sea side of the portal at km 12.6 the
    // frame stood 7 m over the falling ground)
    let mid = |d: f64| line(d).min(portal_ring(d, [half, half], h).max(beside(d)));
    let ad = d.abs();
    if ad <= p0 {
        mid(d)
    } else if ad >= p1 {
        wing(d)
    } else {
        let s = d.signum();
        let f = (ad - p0) / (p1 - p0);
        mid(s * p0) + f * (wing(s * p1) - mid(s * p0))
    }
}

/// The vault outline of bore profile `prof` (height `h`) from the springing up, in pieces
/// between the breaks `ds` (and the profile's own points): (d0, d1, y0, y1).
fn split_arc(prof: &[(f64, f64)], h: f64, ds: &[f64]) -> Vec<(f64, f64, f64, f64)> {
    let arc: Vec<(f64, f64)> = prof
        .iter()
        .copied()
        .filter(|&(_, yy)| yy >= 0.45 * h - 1e-6)
        .collect();
    let mut out = Vec::new();
    for w in arc.windows(2) {
        let ((da, ya), (db, yb)) = (w[0], w[1]);
        if (db - da).abs() < 1e-9 {
            continue;
        }
        let mut cuts = vec![da, db];
        cuts.extend(
            ds.iter()
                .copied()
                .filter(|&d| d > da.min(db) + 1e-6 && d < da.max(db) - 1e-6),
        );
        cuts.sort_by(|x, y| x.total_cmp(y));
        if db < da {
            cuts.reverse();
        }
        let y = |d: f64| ya + (d - da) / (db - da) * (yb - ya);
        for c in cuts.windows(2) {
            out.push((c[0], c[1], y(c[0]), y(c[1])));
        }
    }
    out
}

/// The outline of a portal's arch ring at `d` across the bore (relative to the floor): the
/// vault's ellipse (`bore_profile`) grown by `PORTAL_PIER` (down to the springing at the
/// ring's sides).
fn portal_ring(d: f64, half: [f64; 2], h: f64) -> f64 {
    let spring = 0.45 * h;
    let r = if d < 0.0 { half[0] } else { half[1] } + PORTAL_PIER;
    spring + (h - spring + PORTAL_PIER) * (1.0 - (d / r).powi(2)).max(0.0).sqrt()
}

/// The breaks across a portal's headwall from `wl` to `wr`: every metre or so, and the
/// ends of the arch frame's chamfer (`portal_head_top`).
fn portal_head_breaks(wl: f64, wr: f64, half: f64, prof: &[(f64, f64)]) -> Vec<f64> {
    let mut ds: Vec<f64> = (0..=12).map(|k| wl + (wr - wl) * k as f64 / 12.0).collect();
    ds.extend(prof.iter().map(|q| q.0).filter(|d| d.abs() < 0.999 * half));
    // (the arch ring's outline: every tenth of the frame's width)
    ds.extend((1..20).map(|k| -half - PORTAL_PIER + 2.0 * (half + PORTAL_PIER) * k as f64 / 20.0));
    for s in [-1.0, 1.0] {
        for e in [half + PORTAL_PIER, half + PORTAL_PIER + 0.3] {
            if s * e > wl && s * e < wr {
                ds.push(s * e);
            }
        }
    }
    ds.sort_by(|a, b| a.total_cmp(b));
    ds.dedup_by(|a, b| (*a - *b).abs() < 0.05);
    ds
}

/// A vertical prism over a convex plan `quad` (x, z) from `lo` to `hi`: its four sides and
/// its top.
fn prism(bld: &mut MeshBuilder, quad: &[P2; 4], lo: f64, hi: f64) {
    let c = [
        0.25 * quad.iter().map(|q| q[0]).sum::<f64>(),
        0.25 * quad.iter().map(|q| q[1]).sum::<f64>(),
    ];
    let inside = v3(c[0], 0.5 * (lo + hi), c[1]);
    for k in 0..4 {
        let (a, b) = (quad[k], quad[(k + 1) % 4]);
        bld.quad(
            v3(a[0], lo, a[1]),
            v3(b[0], lo, b[1]),
            v3(b[0], hi, b[1]),
            v3(a[0], hi, a[1]),
            Some(inside),
        );
    }
    let top = |q: P2| v3(q[0], hi, q[1]);
    bld.quad(
        top(quad[0]),
        top(quad[1]),
        top(quad[2]),
        top(quad[3]),
        Some(v3(c[0], lo - 10.0, c[1])),
    );
}

/// A railway bridge: the deck (formation level at `pts`, `depth` deep, `half` wide) with
/// a low parapet. Masonry arch: stone spandrel walls over round arches on piers about
/// 10 m apart (a solid wall where the deck is too low for an arch); plate girder: two
/// steel girders under the deck's edges. Both stand on stone abutments at their ends.
/// A street deck (`scenery::RAIL_DECK`) rests on the abutment walls along the street
/// (`wall::RAIL`, in `walls`): its slab shows between them (`street_deck_span`), and
/// beyond them, where the mapped deck runs on over the embankment, its sides and ends are
/// limestone down into the ground (no slab hanging over a hollow).
fn rail_bridge(
    tiles: &mut Tiles,
    t: &SceneTerrain,
    sc: &m7_scene::format::Scenery,
    walls: &[m7_scene::format::Wall],
) {
    let (pts, half, depth, arch) = (
        &sc.pts[..],
        sc.half,
        sc.height,
        sc.kind == scenery::RAIL_ARCH,
    );
    // (a deck over a village street: a slab on the abutment walls, no girders, no blocks)
    let slab = sc.kind == scenery::RAIL_DECK;
    let n = pts.len();
    let Some(df) = DeckFrame::new(sc) else { return };
    // (a skewed deck's ends run along its abutments: `DeckFrame::edge` at the sample's
    // fraction of the way between the end faces)
    let at = |i: usize, s: f64, dy: f64| {
        let (p, y) = df.edge(s, df.lam(i));
        v3(p[0], y + dy, p[1])
    };
    let total = df.total;
    // Point at arc length u (interpolated): position, formation level, normal.
    let along = |u: f64| df.along(u);
    let bld = tiles.at(pts[0][0], pts[0][2], LAYER_SCENERY);
    let jit = hash((pts[0][0] * 3.0) as i64, (pts[0][2] * 3.0) as i64);
    for i in 0..n - 1 {
        let mid = 0.5 * (at(i, 0.0, 0.0) + at(i + 1, 0.0, 0.0)) - Vec3::Y * (0.5 * depth) as f32;
        // Parapets, underside. (The deck's top between the parapets is the ground set's,
        // `m7_scene::ground::deck_tris`, drawn by `road_view::ground_set`; under the parapets
        // it is enclosed by their faces and coping, so not drawn.)
        for sd in [-1.0, 1.0] {
            bld.colour = shade(
                if arch || slab { STONE } else { CONCRETE },
                0.95 + 0.05 * jit,
            );
            let (o, inn) = (sd * half, sd * (half - m7_scene::ground::PARAPET));
            // (a street deck's outer faces: `street_deck_sides` below)
            if !slab {
                bld.quad(
                    at(i, o, -depth),
                    at(i + 1, o, -depth),
                    at(i + 1, o, 0.8),
                    at(i, o, 0.8),
                    Some(mid),
                );
            } else {
                bld.colour = shade(ABUTMENT, 0.95 + 0.05 * jit);
            }
            bld.quad(
                at(i, inn, 0.0),
                at(i + 1, inn, 0.0),
                at(i + 1, inn, 0.8),
                at(i, inn, 0.8),
                Some(at(i, sd * 3.0 * half, 0.0)),
            );
            if arch || slab {
                bld.colour = shade(COPING, 0.95 + 0.05 * jit);
            }
            bld.quad(
                at(i, inn, 0.8),
                at(i + 1, inn, 0.8),
                at(i + 1, o, 0.8),
                at(i, o, 0.8),
                Some(mid),
            );
            if !arch && !slab {
                // Plate girder under the deck's edge.
                bld.colour = shade(STEEL, 0.95 + 0.05 * jit);
                // (a web 6 cm thick with its bottom flange: two faces on one plane, one
                // facing each way, showed the back of one through the other)
                let (gi, go) = (sd * (half - 0.63), sd * (half - 0.57));
                bld.quad(
                    at(i, gi, -depth),
                    at(i + 1, gi, -depth),
                    at(i + 1, gi, -depth - 1.2),
                    at(i, gi, -depth - 1.2),
                    Some(at(i, sd * 3.0 * half, -depth)),
                );
                bld.quad(
                    at(i, go, -depth),
                    at(i + 1, go, -depth),
                    at(i + 1, go, -depth - 1.2),
                    at(i, go, -depth - 1.2),
                    Some(at(i, -sd * half, -depth)),
                );
                bld.quad(
                    at(i, gi, -depth - 1.2),
                    at(i + 1, gi, -depth - 1.2),
                    at(i + 1, go, -depth - 1.2),
                    at(i, go, -depth - 1.2),
                    Some(at(i, sd * (half - 0.6), 0.0)),
                );
            }
        }
        if !arch && !slab {
            bld.colour = shade(CONCRETE_DARK, 0.8);
            bld.quad(
                at(i, -half, -depth),
                at(i + 1, -half, -depth),
                at(i + 1, half, -depth),
                at(i, half, -depth),
                Some(mid + Vec3::Y * 10.0),
            );
        }
    }
    if slab {
        street_deck_sides(bld, t, &df, sc, walls, jit);
    }
    // End faces of the deck (and the parapets' ends): along the end face.
    for (i, out) in [(0usize, -1.0f64), (n - 1, 1.0)] {
        let (p, _, nm) = along(if i == 0 { 0.0 } else { total });
        // (a point inside the deck, back along the line from this end)
        let inside = v3(
            p[0] - out * nm[1] * 5.0,
            pts[i][1] - 0.5 * depth,
            p[1] + out * nm[0] * 5.0,
        );
        bld.colour = shade(if arch { STONE } else if slab { ABUTMENT } else { CONCRETE }, 0.85);
        // (a street deck's end: limestone down into the ground under its corners)
        let low = if slab {
            let g = [-half, half].map(|s| {
                let (q, y) = df.edge(s, if i == 0 { 0.0 } else { 1.0 });
                t.ground_at(q[0], q[1]) - 0.5 - y
            });
            g[0].min(g[1]).min(-depth)
        } else {
            -depth
        };
        bld.quad(
            at(i, -half, low),
            at(i, half, low),
            at(i, half, 0.0),
            at(i, -half, 0.0),
            Some(inside),
        );
        for sd in [-1.0, 1.0] {
            let (a, b) = (sd * half, sd * (half - m7_scene::ground::PARAPET));
            bld.quad(
                at(i, a, 0.0),
                at(i, b, 0.0),
                at(i, b, 0.8),
                at(i, a, 0.8),
                Some(inside),
            );
        }
    }
    // Abutments: a stone block from the deck down into the ground at each end, its plan
    // along the end face (`DeckFrame::abutment`).
    for end in [0usize, 1] {
        let (quad, y) = df.abutment(end, half);
        let (p, _, _) = along(if end == 0 { 0.0 } else { total });
        let g = t.ground_at(p[0], p[1]);
        if slab || y - depth - g < 0.3 {
            continue;
        }
        let foot = quad
            .iter()
            .map(|q| t.ground_at(q[0], q[1]))
            .filter(|v| v.is_finite())
            .fold(g, f64::min)
            - 1.0;
        bld.colour = shade(if arch { STONE } else { ABUTMENT }, 0.92);
        prism(bld, &quad, foot, y - depth);
    }
    if !arch {
        return;
    }
    // Spans about 10 m between piers, the arches under the deck; a short bridge (under 24
    // m) has one arch over the lowest ground (the stream bed or street it crosses), up to
    // 12 m wide, solid spandrel walls either side.
    let spans: Vec<(f64, f64, bool)> = if total < 24.0 {
        let w = (total - 2.0).min(12.0).max(1.0);
        let low = (0..=((total - w) / 0.5).floor() as usize)
            .map(|i| 0.5 * w + 0.5 * i as f64)
            .map(|c| {
                let (p, _, _) = along(c);
                (c, t.ground_at(p[0], p[1]))
            })
            .fold(
                (0.5 * total, f64::INFINITY),
                |a, b| if b.1 < a.1 { b } else { a },
            )
            .0;
        let (a, b) = (low - 0.5 * w, low + 0.5 * w);
        [(0.0, a, true), (a, b, false), (b, total, true)]
            .into_iter()
            .filter(|s| s.1 - s.0 > 0.05)
            .collect()
    } else {
        let n = ((total / 10.0).round() as usize).max(1);
        (0..n)
            .map(|k| {
                (
                    k as f64 * total / n as f64,
                    (k + 1) as f64 * total / n as f64,
                    false,
                )
            })
            .collect()
    };
    for (k, &(u0, u1, solid)) in spans.iter().enumerate() {
        let span = u1 - u0;
        let (pm, ym, _) = along(0.5 * (u0 + u1));
        let g = t.ground_at(pm[0], pm[1]);
        let soffit = ym - depth;
        let clear = soffit - g;
        let r = if solid {
            0.0
        } else {
            (0.5 * span - 0.9).min(clear - 0.8)
        };
        let seg = 10;
        // Spandrel faces with the arch opening, and the barrel vault.
        for sd in [-1.0f64, 1.0] {
            let face = |u: f64, y: f64| {
                let (p, _, nm) = along(u);
                v3(p[0] + sd * half * nm[0], y, p[1] + sd * half * nm[1])
            };
            bld.colour = shade(STONE, 0.86 + 0.06 * hash(k as i64, sd as i64));
            if r < 1.0 {
                // (too low for an arch: a solid wall to the ground)
                let (pa, ya, _) = along(u0);
                let (pb, yb, _) = along(u1);
                let (ga, gb) = (
                    t.ground_at(pa[0], pa[1]) - 0.5,
                    t.ground_at(pb[0], pb[1]) - 0.5,
                );
                bld.quad(
                    face(u0, ga),
                    face(u1, gb),
                    face(u1, yb - depth),
                    face(u0, ya - depth),
                    Some(v3(pm[0], ym - depth - 1.0, pm[1])),
                );
                continue;
            }
            let c = 0.5 * (u0 + u1);
            let spring = soffit - 0.5 - r;
            for j in 0..seg {
                let (a0, a1) = (
                    std::f64::consts::PI * j as f64 / seg as f64,
                    std::f64::consts::PI * (j + 1) as f64 / seg as f64,
                );
                let (ua, ub) = (c + r * a0.cos(), c + r * a1.cos());
                let (ya, yb) = (spring + r * a0.sin(), spring + r * a1.sin());
                let (_, da, _) = along(ua);
                let (_, db, _) = along(ub);
                // Spandrel: arch ring up to the deck's underside.
                bld.colour = shade(STONE, 0.86 + 0.06 * hash(k as i64, sd as i64));
                bld.quad(
                    face(ua, ya),
                    face(ub, yb),
                    face(ub, db - depth),
                    face(ua, da - depth),
                    Some(v3(pm[0], spring, pm[1])),
                );
                // Vault (intrados), darker, facing the arch's axis: the reference point is
                // beyond the vault radially (a point high over the arch flipped the lowest
                // 18 degrees on each side: a band seen through at the piers' tops).
                if sd > 0.0 {
                    bld.colour = shade(STONE, 0.5);
                    let other = |u: f64, y: f64| {
                        let (p, _, nm) = along(u);
                        v3(p[0] - half * nm[0], y, p[1] - half * nm[1])
                    };
                    let am = 0.5 * (a0 + a1);
                    let (pr, _, _) = along(c + 2.0 * r * am.cos());
                    let beyond = v3(pr[0], spring + 2.0 * r * am.sin(), pr[1]);
                    bld.quad(
                        face(ua, ya),
                        face(ub, yb),
                        other(ub, yb),
                        other(ua, ya),
                        Some(beyond),
                    );
                }
            }
            // Pier faces either side of the arch, from the springing down to the ground.
            for (ua, ub) in [(u0, c - r), (c + r, u1)] {
                if ub - ua < 0.05 {
                    continue;
                }
                let (pa, ya, _) = along(ua);
                let (pb, yb, _) = along(ub);
                let (ga, gb) = (
                    t.ground_at(pa[0], pa[1]) - 0.5,
                    t.ground_at(pb[0], pb[1]) - 0.5,
                );
                bld.colour = shade(STONE, 0.84 + 0.06 * hash(k as i64, sd as i64));
                bld.quad(
                    face(ua, ga),
                    face(ub, gb),
                    face(ub, yb - depth),
                    face(ua, ya - depth),
                    Some(v3(pm[0], spring, pm[1])),
                );
            }
        }
        if r >= 1.0 {
            // Pier inner faces (under the arch springing, facing the opening).
            let c = 0.5 * (u0 + u1);
            let spring = soffit - 0.5 - r;
            for u in [c - r, c + r] {
                let (p, _, nm) = along(u);
                let g = t.ground_at(p[0], p[1]) - 0.5;
                let a = v3(p[0] - half * nm[0], g, p[1] - half * nm[1]);
                let b = v3(p[0] + half * nm[0], g, p[1] + half * nm[1]);
                let (pc, _, _) = along(c);
                bld.colour = shade(STONE, 0.72);
                bld.quad(
                    a,
                    b,
                    b.with_y(spring as f32),
                    a.with_y(spring as f32),
                    Some(v3(2.0 * p[0] - pc[0], spring, 2.0 * p[1] - pc[1])),
                );
            }
        }
    }
}

/// A street deck's span at lateral offset `s` (`scenery::RAIL_DECK`, a straight deck):
/// the fractions of the way from its start face to its end face between which its slab
/// shows: over the roads' formations under its edge there, run on 1 m across the street
/// beyond them each way (the abutment wall stands 0.35 m past the formation, 0.6 m thick:
/// the slab bears on it), and over every abutment wall crossing the edge (`wall::RAIL`,
/// its top at the deck's underside, 0.5 m allowed) to its back face. `None` where no road
/// runs under the edge (a wall's crossing alone: an abutment can end inside the deck's
/// width where the street curves under it).
pub(crate) fn street_deck_span(
    t: &SceneTerrain,
    df: &DeckFrame,
    sc: &m7_scene::format::Scenery,
    walls: &[m7_scene::format::Wall],
    s: f64,
) -> Option<(f64, f64)> {
    use m7_scene::format::wall;
    let (e0, y0) = df.edge(s, 0.0);
    let (e1, y1) = df.edge(s, 1.0);
    let d = [e1[0] - e0[0], e1[1] - e0[1]];
    let len = d[0].hypot(d[1]).max(1e-9);
    // (per crossing: its fraction and half the wall's thickness along the edge, as a fraction)
    let mut hits: Vec<(f64, f64)> = Vec::new();
    for w in walls.iter().filter(|w| w.kind == wall::RAIL && w.pts.len() >= 2) {
        for k in 0..w.pts.len() - 1 {
            let (a, b) = (w.pts[k], w.pts[k + 1]);
            let r = [b[0] - a[0], b[1] - a[1]];
            let den = d[0] * r[1] - d[1] * r[0];
            if den.abs() < 1e-9 {
                continue;
            }
            let q = [a[0] - e0[0], a[1] - e0[1]];
            let lam = (q[0] * r[1] - q[1] * r[0]) / den;
            let v = (q[0] * d[1] - q[1] * d[0]) / den;
            if !(-0.05..=1.05).contains(&lam) || !(0.0..=1.0).contains(&v) {
                continue;
            }
            let top = w.top[k] + v * (w.top[k + 1] - w.top[k]);
            if top < y0 + lam * (y1 - y0) - sc.height - 0.5 {
                continue;
            }
            // (sine of the angle between the wall and the edge: a skewed wall is longer
            // along the edge)
            let sin = (den / (len * r[0].hypot(r[1]).max(1e-9))).abs().max(0.3);
            hits.push((lam, 0.5 * w.thick / sin / len));
        }
    }
    // (the roads' formations along the edge, every 0.25 m; the street's direction from
    // the end faces, which run along it)
    let mut on = (f64::INFINITY, f64::NEG_INFINITY);
    let mut u = 0.0;
    while u <= 1.0 {
        let (q, _) = df.edge(s, u);
        if t.hits(q[0], q[1])
            .iter()
            .flatten()
            .any(|h| h.beyond == 0.0 && h.d.abs() <= h.lat.formation(h.d))
        {
            on = (on.0.min(u), on.1.max(u));
        }
        u += 0.25 / len;
    }
    if !on.0.is_finite() {
        return None;
    }
    let sin = sc.ends.map_or(1.0, |e| ((e[0][0] * d[1] - e[0][1] * d[0]) / len).abs().max(0.3));
    let e = 1.0 / sin / len;
    let (mut lo, mut hi) = (on.0 - e, on.1 + e);
    for (lam, half) in hits {
        lo = lo.min(lam - half);
        hi = hi.max(lam + half);
    }
    Some((lo.max(0.0), hi.min(1.0)))
}

/// A street deck's sides (`scenery::RAIL_DECK`): its slab's edge (concrete, `sc.height`
/// deep) and underside over the span between the abutment walls (`street_deck_span`), the
/// parapet's outer face over its whole length, and beyond the span, where the mapped deck
/// runs on over the embankment behind the abutments, limestone from its top down to 0.5 m
/// into the ground (in pieces of at most 1.5 m, following it), closed by the end faces;
/// not over a road's formation (the slab's edge there). Without a span: the slab all along.
fn street_deck_sides(
    bld: &mut MeshBuilder,
    t: &SceneTerrain,
    df: &DeckFrame,
    sc: &m7_scene::format::Scenery,
    walls: &[m7_scene::format::Wall],
    jit: f32,
) {
    let (half, depth) = (sc.half, sc.height);
    let span = [-1.0f64, 1.0].map(|sd| street_deck_span(t, df, sc, walls, sd * half).unwrap_or((0.0, 1.0)));
    let (pm, ym, _) = df.along(0.5 * df.total);
    let inside = v3(pm[0], ym - 0.5 * depth, pm[1]);
    let on_road = |q: [f64; 2]| {
        t.hits(q[0], q[1])
            .iter()
            .flatten()
            .any(|h| h.beyond == 0.0 && h.d.abs() <= h.lat.formation(h.d) + 0.5)
    };
    for (k, sd) in [-1.0f64, 1.0].into_iter().enumerate() {
        let s = sd * half;
        let pt = |lam: f64, dy: f64| {
            let (q, y) = df.edge(s, lam);
            v3(q[0], y + dy, q[1])
        };
        // Parapet's outer face, all along.
        bld.colour = shade(ABUTMENT, 0.95 + 0.05 * jit);
        bld.quad(pt(0.0, 0.0), pt(1.0, 0.0), pt(1.0, 0.8), pt(0.0, 0.8), Some(inside));
        let (la, lb) = span[k];
        // Slab edge over the span.
        bld.colour = shade(CONCRETE, 0.95 + 0.05 * jit);
        bld.quad(pt(la, -depth), pt(lb, -depth), pt(lb, 0.0), pt(la, 0.0), Some(inside));
        // Beyond it: limestone into the ground (the slab's edge where a road runs under).
        let len = (df.edge(s, 1.0).0[0] - df.edge(s, 0.0).0[0]).hypot(df.edge(s, 1.0).0[1] - df.edge(s, 0.0).0[1]);
        for (a, b) in [(0.0, la), (lb, 1.0)] {
            if b - a < 1e-6 {
                continue;
            }
            let m = ((b - a) * len / 1.5).ceil().max(1.0) as usize;
            for j in 0..m {
                let (u0, u1) = (a + (b - a) * j as f64 / m as f64, a + (b - a) * (j + 1) as f64 / m as f64);
                let low = |u: f64| {
                    let (q, y) = df.edge(s, u);
                    (t.ground_at(q[0], q[1]) - 0.5 - y).min(-depth)
                };
                let (q, _) = df.edge(s, 0.5 * (u0 + u1));
                let road = on_road(q);
                let (d0, d1) = if road { (-depth, -depth) } else { (low(u0), low(u1)) };
                bld.colour = shade(if road { CONCRETE } else { ABUTMENT }, 0.92 + 0.05 * jit);
                bld.quad(pt(u0, d0), pt(u1, d1), pt(u1, 0.0), pt(u0, 0.0), Some(inside));
            }
        }
    }
    // Across the deck where the span ends (the abutment's face under the slab, from the
    // underside into the ground; where the street's corner runs under it, the opening):
    // the limestone beyond the span closed towards the opening (from under the deck its
    // inside showed past the abutment walls' ends).
    for end in [0usize, 1] {
        let (la, lb) = if end == 0 { (span[0].0, span[1].0) } else { (span[0].1, span[1].1) };
        if (end == 0 && la.max(lb) < 1e-6) || (end == 1 && la.min(lb) > 1.0 - 1e-6) {
            continue;
        }
        // (a point inside the limestone, towards the deck's end)
        let mid = 0.5 * (la + lb);
        let (pi, yi) = df.edge(0.0, if end == 0 { 0.5 * mid } else { 0.5 * (1.0 + mid) });
        let behind = v3(pi[0], yi - depth - 1.0, pi[1]);
        let (qa, qb) = (df.edge(-half, la).0, df.edge(half, lb).0);
        let m = (((qb[0] - qa[0]).hypot(qb[1] - qa[1])) / 1.5).ceil().max(1.0) as usize;
        let at = |f: f64| {
            let (q, y) = (
                [qa[0] + f * (qb[0] - qa[0]), qa[1] + f * (qb[1] - qa[1])],
                df.edge(-half, la).1 + f * (df.edge(half, lb).1 - df.edge(-half, la).1),
            );
            (q, y)
        };
        bld.colour = shade(ABUTMENT, 0.88 + 0.05 * jit);
        for j in 0..m {
            let (f0, f1) = (j as f64 / m as f64, (j + 1) as f64 / m as f64);
            let (c, _) = at(0.5 * (f0 + f1));
            if on_road(c) {
                continue;
            }
            let (q0, y0) = at(f0);
            let (q1, y1) = at(f1);
            let (g0, g1) = (t.ground_at(q0[0], q0[1]) - 0.5, t.ground_at(q1[0], q1[1]) - 0.5);
            if g0 >= y0 - depth && g1 >= y1 - depth {
                continue;
            }
            bld.quad(
                v3(q0[0], g0.min(y0 - depth), q0[1]),
                v3(q1[0], g1.min(y1 - depth), q1[1]),
                v3(q1[0], y1 - depth, q1[1]),
                v3(q0[0], y0 - depth, q0[1]),
                Some(behind),
            );
        }
    }
    // Underside over the span (its corners on either side's span).
    bld.colour = shade(CONCRETE_DARK, 0.8);
    let pt = |s: f64, lam: f64| {
        let (q, y) = df.edge(s, lam);
        v3(q[0], y - depth, q[1])
    };
    bld.quad(
        pt(-half, span[0].0),
        pt(-half, span[0].1),
        pt(half, span[1].1),
        pt(half, span[1].0),
        Some(inside + Vec3::Y * 10.0),
    );
}

#[cfg(test)]
mod tests {
    use super::*;
    use m7_scene::format::wall;

    /// The railway as drawn is closed against the terrain (needs the baked tusa-cefalu
    /// scene; skipped without it):
    /// - ballast bank and skirts: on every segment off the bridge decks and outside the
    ///   tunnels, on both sides, the skirt under the bank's foot reaches 0.1 m or more under
    ///   the drawn ground at its ends and its middle (where the ground beside a road lay 3 m
    ///   or more under the bed no skirt was drawn: the far skirt showed its back through the
    ///   gap, survey shot r0_09640_left);
    /// - masts: the pole's foot lies in the bank's slope, and off the decks the skirt under
    ///   it reaches under the ground there (no mast standing over daylight);
    /// - bridge decks (girder and arch): at each end the deck's underside meets the ground
    ///   within 0.3 m or its abutment block's foot lies under the ground all along the end
    ///   face; an arch's pier faces reach under the ground across their width (sampled);
    /// - tunnel portals (the railway's and the motorway's scenery portals): the headwall's
    ///   front face reaches under the ground in front of it all across (sampled every
    ///   0.5 m; it had stopped 1.5 m under the formation over a valley).
    #[test]
    fn railway_is_closed() {
        let Ok(road) = crate::scene::road(crate::scene::SceneId::TusaCefalu) else {
            eprintln!("no tusa-cefalu scene: skipped");
            return;
        };
        let _from = crate::meshes::origin_from(crate::road_view::scene_origin(&road));
        let (scene, t) = (&road.scene, &road.terrain);
        let decks = crate::road_view::rail_decks(scene);
        let stations: Vec<[f64; 2]> = scene
            .buildings
            .iter()
            .filter(|b| is_station(b))
            .map(|b| centre(&b.pts))
            .collect();
        let g = |p: Vec3| t.ground_at(crate::meshes::wx(p.x), crate::meshes::wz(p.z)) as f32;
        let (mut segs, mut open, mut masts, mut floating) =
            (0usize, Vec::new(), 0usize, Vec::new());
        for l in &scene.railway {
            let mt = m7_scene::ground::miters(&l.pts);
            for (i, w) in l.pts.windows(2).enumerate() {
                let (a, b) = (v3(w[0][0], w[0][1], w[0][2]), v3(w[1][0], w[1][1], w[1][2]));
                let n = Vec3::new(-(b - a).z, 0.0, (b - a).x).normalize_or_zero();
                if n == Vec3::ZERO {
                    continue;
                }
                // (in a tunnel: the hill over the bed)
                let m = (a + b) / 2.0;
                if g(m) > m.y + 3.0 {
                    continue;
                }
                for sd in [-1.0f32, 1.0] {
                    let foot = |p: Vec3| p + n * (2.6 * sd);
                    let on_deck = [a, b, foot(a), foot(b)]
                        .iter()
                        .any(|p| crate::road_view::on_rail_deck(&decks, crate::meshes::wx(p.x), crate::meshes::wz(p.z)));
                    if on_deck {
                        continue;
                    }
                    segs += 1;
                    match crate::road_view::rail_skirt(t, &decks, a, b, mt[i], mt[i + 1], sd) {
                        None => open.push((a, sd, f32::NAN)),
                        Some([_, _, qb, qa]) => {
                            for (f, bottom) in
                                [(0.0, qa.y), (1.0, qb.y), (0.5, 0.5 * (qa.y + qb.y))]
                            {
                                let p = foot(a + (b - a) * f);
                                let ground = g(p);
                                if bottom > ground - 0.1 {
                                    open.push((p, sd, bottom - ground));
                                }
                            }
                        }
                    }
                }
            }
            for (c, n, dir) in crate::road_view::rail_masts(&l.pts, &stations, |p, y| crate::road_view::beside_road(t, p, y)) {
                masts += 1;
                // (the pole from 0.5 m under the bed; the bank's slope 2.4 m out lies 0.16 m
                // under it)
                let base = c.y - 0.5;
                let slope = c.y + 0.45 - 0.75 * (0.9 / 1.1);
                if base > slope - 0.05 {
                    floating.push((c, base - slope));
                    continue;
                }
                let pole = c + n * 2.4;
                if crate::road_view::on_rail_deck(&decks, crate::meshes::wx(pole.x), crate::meshes::wz(pole.z))
                    || g(c) > c.y + 3.0
                {
                    continue;
                }
                // (the metre of bank round the mast; beside a deck's end, the half of it
                // that has a bank)
                let nn = [n.x as f64, n.z as f64];
                let h = dir * 0.5;
                let side = [(c - h, c + h), (c - h, c), (c, c + h)]
                    .iter()
                    .find_map(|&(a, b)| crate::road_view::rail_skirt(t, &decks, a, b, nn, nn, 1.0));
                match side {
                    Some([_, _, qb, qa]) if 0.5 * (qa.y + qb.y) < g(c + n * 2.6) - 0.1 => {}
                    _ => floating.push((c, f32::NAN)),
                }
            }
        }
        // Bridge decks: the ends and the arches' piers.
        let mut ends = Vec::new();
        for sc in scene
            .scenery
            .iter()
            .filter(|s| matches!(s.kind, scenery::RAIL_GIRDER | scenery::RAIL_ARCH))
        {
            let Some(df) = DeckFrame::new(sc) else {
                continue;
            };
            for end in [0usize, 1] {
                let (quad, y) = df.abutment(end, sc.half);
                let (p, _, _) = df.along(if end == 0 { 0.0 } else { df.total });
                let g0 = t.ground_at(p[0], p[1]);
                if y - sc.height - g0 < 0.3 {
                    continue;
                }
                let foot = quad
                    .iter()
                    .map(|q| t.ground_at(q[0], q[1]))
                    .filter(|v| v.is_finite())
                    .fold(g0, f64::min)
                    - 1.0;
                // (along the end face and the block's sides, every 0.25 of an edge)
                for k in 0..4 {
                    for j in 0..4 {
                        let f = j as f64 / 4.0;
                        let (q0, q1) = (quad[k], quad[(k + 1) % 4]);
                        let q = [q0[0] + f * (q1[0] - q0[0]), q0[1] + f * (q1[1] - q0[1])];
                        if t.ground_at(q[0], q[1]) < foot + 0.1 {
                            ends.push((q, foot - t.ground_at(q[0], q[1])));
                        }
                    }
                }
            }
        }
        // Tunnel portals (the railway's: their bore is the railway's, 3.2 m half width).
        let mut portals = Vec::new();
        for sc in scene
            .scenery
            .iter()
            .filter(|s| s.kind == scenery::PORTAL && s.pts.len() >= 2)
        {
            let (foot, inward) = (sc.pts[0], sc.pts[1]);
            let l = (inward[0] - foot[0]).hypot(inward[2] - foot[2]).max(1e-9);
            let tng = [(inward[0] - foot[0]) / l, (inward[2] - foot[2]) / l];
            let n = [-tng[1], tng[0]];
            let ground = |d: f64, a: f64| {
                t.ground_at(
                    foot[0] + d * n[0] + a * tng[0],
                    foot[2] + d * n[1] + a * tng[1],
                ) - foot[1]
            };
            let low = |d: f64| (ground(d, -0.6).min(ground(d, 3.1)) - 0.5).min(-1.5);
            // (the wings' faces as drawn: straight between the 13 points across and the
            // bore's sides, each piece's foot at `low` at its ends)
            let (wl, wr) = (-sc.half - 3.0, sc.half + 3.0);
            let ds = portal_head_breaks(
                wl,
                wr,
                sc.half,
                &bore_profile([sc.half, sc.half], sc.height).0,
            );
            for w in ds.windows(2) {
                for (lo, hi) in [(wl, -sc.half), (sc.half, wr)] {
                    let (d0, d1) = (w[0].max(lo), w[1].min(hi));
                    if d1 <= d0 + 1e-6 {
                        continue;
                    }
                    let lp = (0..=4)
                        .map(|k| low(d0 + (d1 - d0) * k as f64 / 4.0))
                        .fold(f64::INFINITY, f64::min);
                    for j in 0..=8 {
                        let f = j as f64 / 8.0;
                        let d = d0 + f * (d1 - d0);
                        let foot_y = lp;
                        let gr = ground(d, -0.55);
                        if foot_y > gr {
                            portals.push((foot, d, foot_y - gr));
                        }
                    }
                }
            }
        }
        eprintln!(
            "{segs} railway segment sides off decks and tunnels, {} open: {:?}; {masts} masts, {} floating: {:?}; bridge ends {} over the ground: {:?}; portal faces {} over the ground: {:?}",
            open.len(),
            open.iter().take(6).map(|e| format!("({:.1},{:.1}) side {} {:.2} m", e.0.x, e.0.z, e.1, e.2)).collect::<Vec<_>>(),
            floating.len(),
            floating.iter().take(6).map(|e| format!("({:.1},{:.1}) {:.2}", e.0.x, e.0.z, e.1)).collect::<Vec<_>>(),
            ends.len(),
            ends.iter().take(6).map(|e| format!("({:.1},{:.1}) {:.2}", e.0[0], e.0[1], e.1)).collect::<Vec<_>>(),
            portals.len(),
            portals.iter().take(6).map(|e| format!("({:.1},{:.1}) d {:.1} {:.2}", e.0[0], e.0[2], e.1, e.2)).collect::<Vec<_>>()
        );
        assert!(
            segs > 1000 && masts > 100,
            "too few railway segments or masts"
        );
        assert!(
            open.is_empty(),
            "{} railway skirt points over the ground",
            open.len()
        );
        assert!(
            floating.is_empty(),
            "{} masts not standing in the bank",
            floating.len()
        );
        assert!(
            ends.is_empty(),
            "{} bridge abutment points over the ground",
            ends.len()
        );
        assert!(
            portals.is_empty(),
            "{} portal face points over the ground",
            portals.len()
        );
    }

    /// The highest face of `tris` over (x, z), if any.
    fn top_at(tris: &[[Vec3; 3]], x: f32, z: f32) -> Option<f32> {
        let mut best: Option<f32> = None;
        for t in tris {
            let (a, b, c) = (t[0], t[1], t[2]);
            let det = (b.x - a.x) * (c.z - a.z) - (c.x - a.x) * (b.z - a.z);
            if det.abs() < 1e-9 {
                continue;
            }
            let u = ((x - a.x) * (c.z - a.z) - (c.x - a.x) * (z - a.z)) / det;
            let v = ((b.x - a.x) * (z - a.z) - (x - a.x) * (b.z - a.z)) / det;
            if u >= -1e-4 && v >= -1e-4 && u + v <= 1.0 + 1e-4 {
                let y = a.y + u * (b.y - a.y) + v * (c.y - a.y);
                best = Some(best.map_or(y, |o| o.max(y)));
            }
        }
        best
    }

    /// Every tunnel portal as drawn (the railway's scenery portals and the roads' tunnel
    /// portals, needs the baked tusa-cefalu scene) follows the ground: across its headwall,
    /// beyond the arch's frame (the bore and 1.3 m either side), the wall's top (the highest
    /// face over the middle of its thickness, sampled every 0.25 m) stands at most 1.5 m
    /// over the higher ground beside it (0.5 m off its front and back faces); and every
    /// point within 12 m of a portal of a retaining, railway or culvert headwall (wings,
    /// the road's holding walls) stands at most 1.5 m over the higher ground 1 m off either
    /// face, unless the earth is drawn up to its top behind it (`scenery_view::backfill`).
    /// (The railway portal beside the road at km 12.6 stood 7 m over the
    /// falling ground on its sea side, a slab in the air.)
    #[test]
    fn portals_follow_the_ground() {
        let Ok(road) = crate::scene::road(crate::scene::SceneId::TusaCefalu) else {
            eprintln!("no tusa-cefalu scene: skipped");
            return;
        };
        let (scene, t) = (&road.scene, &road.terrain);
        // (the ground beside a headwall: 0.5 m off its front and back faces, here and 0.25 m
        // either side)
        let beside = |c: P2, n: P2, into: P2, d: f64, a: [f64; 2]| {
            let mut g = f64::NEG_INFINITY;
            for dd in [d - 0.25, d, d + 0.25] {
                for aa in a {
                    g = g.max(t.ground_at(
                        c[0] + dd * n[0] + aa * into[0],
                        c[1] + dd * n[1] + aa * into[1],
                    ));
                }
            }
            g
        };
        let tris_of = |b: &MeshBuilder| -> Vec<[Vec3; 3]> {
            b.pos
                .chunks(3)
                .map(|c| [Vec3::from(c[0]), Vec3::from(c[1]), Vec3::from(c[2])])
                .collect()
        };
        // (portal: name, centre, unit across, unit into the hill, half widths left / right,
        // its front and back faces along `into`, its tris)
        let mut portals: Vec<(String, P2, P2, P2, [f64; 2], [f64; 2], Vec<[Vec3; 3]>)> = Vec::new();
        let mut bad = Vec::new();
        for sc in scene
            .scenery
            .iter()
            .filter(|s| s.kind == scenery::PORTAL && s.pts.len() >= 2)
        {
            let (foot, inward) = (sc.pts[0], sc.pts[1]);
            let mut tiles = Tiles::default();
            portal_scenery(&mut tiles, t, foot, inward, sc.half, sc.height);
            let tris: Vec<[Vec3; 3]> = tiles.into_layers().flat_map(|(_, b)| tris_of(&b)).collect();
            let l = (inward[0] - foot[0]).hypot(inward[2] - foot[2]).max(1e-9);
            let tng = [(inward[0] - foot[0]) / l, (inward[2] - foot[2]) / l];
            // (behind the headwall only the barrel: never over its crown, 0.5 m over the
            // vault's; its points once went in with height and depth swapped, a 9 m slab
            // standing on end behind the portal at km 12.6)
            let behind = tris.iter().flatten().filter(|v| {
                (crate::meshes::wx(v.x) - foot[0]) * tng[0] + (crate::meshes::wz(v.z) - foot[2]) * tng[1] > 3.1
            });
            let over = behind
                .map(|v| v.y as f64 - foot[1] - sc.height - 0.5)
                .fold(f64::NEG_INFINITY, f64::max);
            if over > 0.05 {
                bad.push(format!(
                    "railway portal ({:.0}, {:.0}): barrel {over:.2} m over its crown",
                    foot[0], foot[2]
                ));
            }
            portals.push((
                format!("railway portal ({:.0}, {:.0})", foot[0], foot[2]),
                [foot[0], foot[2]],
                [-tng[1], tng[0]],
                tng,
                [sc.half + 3.0, sc.half + 3.0],
                [-0.5, 3.0],
                tris,
            ));
        }
        for ri in 0..t.road_count() {
            for g in t.gaps(ri).iter().filter(|g| g.kind == StructKind::Tunnel) {
                for (sp, out) in [(g.s[0], -1.0), (g.s[1], 1.0)] {
                    let mut tiles = Tiles::default();
                    portal(&mut tiles, scene, t, ri, g, sp, out);
                    let tris: Vec<[Vec3; 3]> = tiles
                        .into_layers()
                        .filter(|((_, _, l), _)| *l == LAYER_STRUCTURES)
                        .flat_map(|(_, b)| tris_of(&b))
                        .collect();
                    let f = frame(t, ri, sp);
                    // (into the hill: against `out`; across: the road's normal, left negative)
                    let into = [-out * f.2[0], -out * f.2[1]];
                    portals.push((
                        format!("road {ri} tunnel portal ({:.0}, {:.0})", f.0[0], f.0[1]),
                        f.0,
                        f.1,
                        into,
                        [g.half[0] + WING, g.half[1] + WING],
                        [-HEAD_OUT, HEAD_IN],
                        tris,
                    ));
                }
            }
        }
        let mut worst: Vec<(f64, String)> = Vec::new();
        for (name, c, n, into, ext, faces, tris) in &portals {
            let mid = 0.5 * (faces[0] + faces[1]);
            let mut w = f64::NEG_INFINITY;
            let mut d = -ext[0];
            while d <= ext[1] + 1e-9 {
                // (the arch's frame: 3.2 m for the railway's bore, the road tunnel's own half
                // widths, and 1.3 m beside)
                let frame_half = if name.starts_with("road") {
                    if d < 0.0 {
                        ext[0] - WING
                    } else {
                        ext[1] - WING
                    }
                } else {
                    ext[0] - 3.0
                };
                if d.abs() > frame_half + 1.3 + 0.05 {
                    let (x, z) = (
                        c[0] + d * n[0] + mid * into[0],
                        c[1] + d * n[1] + mid * into[1],
                    );
                    if let Some(top) = top_at(tris, crate::meshes::to_f32(x, z)[0], crate::meshes::to_f32(x, z)[1]) {
                        let over =
                            top as f64 - beside(*c, *n, *into, d, [faces[0] - 0.5, faces[1] + 0.5]);
                        w = w.max(over);
                        if over > 1.5 {
                            bad.push(format!(
                                "{name}: headwall top {over:.2} m over the ground at d {d:+.2}"
                            ));
                        }
                    }
                }
                d += 0.25;
            }
            worst.push((w, name.clone()));
        }
        // Walls near the portals (a wall holding ground has the earth drawn up to its top
        // behind it where a segment holds ground: `scenery_view::backfill`).
        let mut nw = 0;
        // (the walls of a portal's cutting and approach: not the parapets on the decks over
        // them nor the free field and garden walls beside them)
        for (wi, wl) in scene.walls.iter().enumerate().filter(|(_, w)| {
            w.pts.len() >= 2 && matches!(w.kind, wall::RETAINING | wall::RAIL | wall::HEADWALL)
        }) {
            if !wl.pts.iter().any(|p| {
                portals
                    .iter()
                    .any(|q| (p[0] - q.1[0]).hypot(p[1] - q.1[1]) < 12.0)
            }) {
                continue;
            }
            nw += 1;
            let m = wl.pts.len();
            let fill = if wall::holds_ground(wl.kind) {
                t.backfill(wi)
            } else {
                None
            };
            let held = |i: usize| {
                fill.as_ref()
                    .is_some_and(|f| (i > 0 && f.segs[i - 1].1) || (i + 1 < m && f.segs[i].1))
            };
            for i in 0..m {
                let p = wl.pts[i];
                if held(i)
                    || !portals
                        .iter()
                        .any(|q| (p[0] - q.1[0]).hypot(p[1] - q.1[1]) < 12.0)
                {
                    continue;
                }
                let (a, b) = (wl.pts[i.saturating_sub(1)], wl.pts[(i + 1).min(m - 1)]);
                let l = (b[0] - a[0]).hypot(b[1] - a[1]).max(1e-9);
                let nr = [-(b[1] - a[1]) / l, (b[0] - a[0]) / l];
                let off = 0.5 * wl.thick + 1.0;
                let g = t
                    .ground_at(p[0] + off * nr[0], p[1] + off * nr[1])
                    .max(t.ground_at(p[0] - off * nr[0], p[1] - off * nr[1]));
                let top = wl.top[i];
                if top - g > 1.5 {
                    bad.push(format!("wall (kind {}) at ({:.1}, {:.1}) near a portal: top {:.2} m over the ground beside it", wl.kind, p[0], p[1], top - g));
                }
            }
        }
        worst.sort_by(|a, b| b.0.total_cmp(&a.0));
        eprintln!(
            "{} portals, {nw} walls near them checked; worst headwall tops over the ground: {:?}",
            portals.len(),
            worst
                .iter()
                .take(6)
                .map(|w| format!("{} {:.2}", w.1, w.0))
                .collect::<Vec<_>>()
        );
        assert!(portals.len() > 20, "too few portals");
        assert!(
            bad.is_empty(),
            "{} problems:\n{}",
            bad.len(),
            bad.join("\n")
        );
    }

    /// No terrain inside a road tunnel's bore (needs the baked tusa-cefalu scene): every
    /// terrain triangle of the chunks over each tunnel, sampled at 15 points, has none
    /// inside the bore as drawn (between the portals, within its walls, over its floor and
    /// under its vault, 5 cm in). The hill over a tunnel's formation had been pulled 0.13 m
    /// into the vault, and triangles to vertices beside a shallow bore sliced through its
    /// upper corners: hill through the roof from inside (survey shot struct29_1_right).
    #[test]
    fn no_terrain_in_tunnel_bores() {
        let Ok(road) = crate::scene::road(crate::scene::SceneId::TusaCefalu) else {
            eprintln!("no tusa-cefalu scene: skipped");
            return;
        };
        let (scene, t) = (&road.scene, &road.terrain);
        let sh = crate::road_view::shared(t, scene);
        let ch = crate::road_view::CHUNK;
        let (mut tunnels, mut tris_checked, mut bad) = (0, 0usize, Vec::new());
        for ri in 0..t.road_count() {
            for g in t.gaps(ri).iter().filter(|g| g.kind == StructKind::Tunnel) {
                tunnels += 1;
                let mut keys = std::collections::BTreeSet::new();
                let mut s = g.s[0];
                while s <= g.s[1] {
                    for d in [-g.half[0] - 3.0, 0.0, g.half[1] + 3.0] {
                        let (p, _, _) = t.road_point(ri, s, d);
                        keys.insert(((p[0] / ch).floor() as i32, (p[1] / ch).floor() as i32));
                    }
                    s += 2.0;
                }
                for k in keys {
                    let (x0, z0) = (k.0 as f64 * ch, k.1 as f64 * ch);
                    let mut tiles = Tiles::chunk([x0, x0 + ch, z0, z0 + ch]);
                    crate::road_view::terrain_mesh(&mut tiles, t, scene, &sh, k);
                    for (_, b) in tiles.into_layers().filter(|((_, _, l), _)| *l == 0) {
                        for c in b.pos.chunks(3) {
                            let v = [Vec3::from(c[0]), Vec3::from(c[1]), Vec3::from(c[2])];
                            let mut near = false;
                            for q in [0.25f32, 0.5, 0.75] {
                                for r in [0.0f32, 0.25, 0.5, 0.75, 1.0] {
                                    let (u, w) = (q * (1.0 - r), q * r);
                                    let p = v[0] + (v[1] - v[0]) * u + (v[2] - v[0]) * w;
                                    let Some(hit) = t.locate(ri, crate::meshes::wx(p.x), crate::meshes::wz(p.z)) else {
                                        continue;
                                    };
                                    let (sr, d) = (hit.raw.2, hit.d);
                                    if sr < g.s[0] + 0.3
                                        || sr > g.s[1] - 0.3
                                        || d < -g.half[0] + 0.05
                                        || d > g.half[1] - 0.05
                                    {
                                        continue;
                                    }
                                    near = true;
                                    let floor = t.design_y(ri, sr, d);
                                    let y = p.y as f64;
                                    if y > floor + 0.05
                                        && y < floor + arc_y(g.half, g.height, d) - 0.05
                                    {
                                        bad.push(format!("road {ri} tunnel at s {sr:.1} d {d:+.2}: terrain {:.2} m under the vault", floor + arc_y(g.half, g.height, d) - y));
                                    }
                                }
                            }
                            tris_checked += near as usize;
                        }
                    }
                }
            }
        }
        bad.sort();
        bad.dedup();
        eprintln!("{tunnels} road tunnels, {tris_checked} terrain triangles over their bores; {} points inside: {:?}", bad.len(), &bad[..bad.len().min(12)]);
        assert!(
            tunnels > 0 && tris_checked > 100,
            "too few tunnels or triangles"
        );
        assert!(
            bad.is_empty(),
            "{} terrain points inside tunnel bores",
            bad.len()
        );
    }

    /// A tunnel whose road starts at its mouth, where another road leads up to it, is as open
    /// there as one in the middle of its road: no ground stands across the mouth.
    /// A tunnel under a junction: its floor is felt from inside it, the junction from above.
    #[test]
    fn a_tunnel_passes_under_a_junction() {
        let q = [1000.0, 700.0];
        let (made, _, _) = crate::world_bricks::tests::made_up_area(m7_scene::geo::Tangent::cells(37.98, 14.23), q, 1024.0, false, (q, [1.0, 0.0], 200.0));
        let mut s = (*made.scene).clone();
        let m = s.roads[0].samples[100].clone();
        s.structures.push(m7_scene::format::Structure { kind: StructKind::Tunnel, road: 0, s: [m.s - 60.0, m.s + 60.0], half: [4.5, 4.5], height: 5.0, piers: Vec::new(), name: String::new() });
        let floor = SceneTerrain::new(&s).design_y(0, m.s, 0.0);
        let (n, over) = (41, floor + 9.0);
        s.patches.push(m7_scene::format::Patch { x0: m.p[0] - 10.0, z0: m.p[1] - 10.0, cell: 0.5, nx: n, nz: n, h: vec![over as f32; n * n], sdf: vec![-3.0; n * n], blend: 1.0, kerb: vec![0.0; n * n], within: vec![] }.into());
        let t = SceneTerrain::new(&s);
        for d in [-2.0, 0.0, 2.0] {
            let (x, z) = (m.p[0] + d * m.n[0], m.p[1] + d * m.n[1]);
            let (inside, above) = (t.level_height(x, z, floor + 0.3), t.level_height(x, z, over + 0.3));
            assert!((inside - floor).abs() < 0.2, "{d} m off the middle the tunnel's floor is felt at {inside}, not {floor}");
            assert!((above - over).abs() < 0.2, "the junction over it at {above}, not {over}");
        }
    }

    #[test]
    fn a_tunnel_that_starts_with_its_road_is_open() {
        use m7_scene::format::flags::ATTACHED;
        let t = m7_scene::geo::Tangent::cells(37.98, 14.23);
        let q = [1000.0, 700.0];
        let (made, _, _) = crate::world_bricks::tests::made_up_area(t, q, 1024.0, false, (q, [1.0, 0.0], 200.0));
        let mut s = (*made.scene).clone();
        let mouth = 100;
        let mut inside = s.roads[0].clone();
        inside.samples.drain(..mouth);
        inside.samples[0].flags |= ATTACHED;
        s.roads[0].samples.truncate(mouth + 1);
        s.roads[0].samples[mouth].flags |= ATTACHED;
        let (x, from) = (inside.samples[0].p[0], inside.samples[0].s);
        s.roads.push(inside);
        s.structures.push(m7_scene::format::Structure { kind: StructKind::Tunnel, road: 1, s: [from, from + 80.0], half: [4.5, 4.5], height: 5.0, piers: Vec::new(), name: String::new() });
        let g = &mut s.grid.fine;
        let hill: Vec<(usize, usize)> = (0..g.nz).flat_map(|k| (0..g.nx).map(move |i| (i, k))).filter(|&(i, _)| g.x0 + i as f64 * g.cell > x).collect();
        for (i, k) in hill {
            let y = g.get(i, k) + 12.0;
            g.set(i, k, y);
        }
        let t = SceneTerrain::new(&s);
        let sh = crate::road_view::shared(&t, &s);
        let ch = crate::road_view::CHUNK;
        let eye = |a: f64| {
            let (p, _, _) = t.road_point(1, from, 0.0);
            v3(p[0] + a, t.design_y(1, from, 0.0) + 1.5, p[1])
        };
        let (a, b) = (eye(-6.0), eye(6.0));
        let k = ((x / ch).floor() as i32, (q[1] / ch).floor() as i32);
        let (x0, z0) = (k.0 as f64 * ch, k.1 as f64 * ch);
        let mut tiles = Tiles::chunk([x0, x0 + ch, z0, z0 + ch]);
        crate::road_view::terrain_mesh(&mut tiles, &t, &s, &sh, k);
        let across = |c: &[[f32; 3]]| {
            let v = [Vec3::from(c[0]), Vec3::from(c[1]), Vec3::from(c[2])];
            let n = (v[1] - v[0]).cross(v[2] - v[0]);
            let (da, db) = ((a - v[0]).dot(n), (b - v[0]).dot(n));
            let p = a + (b - a) * (da / (da - db));
            da * db < 0.0 && (0..3).all(|i| (v[(i + 1) % 3] - v[i]).cross(p - v[i]).dot(n) >= 0.0)
        };
        let ground: Vec<[[f32; 3]; 3]> = tiles.into_layers().filter(|((_, _, l), _)| *l == 0).flat_map(|(_, m)| m.pos.chunks(3).map(|c| [c[0], c[1], c[2]]).collect::<Vec<_>>()).collect();
        assert!(ground.len() > 100, "{} triangles", ground.len());
        let shut: Vec<_> = ground.iter().filter(|c| across(&c[..])).collect();
        assert!(shut.is_empty(), "ground across the mouth, from {a} to {b}: {shut:?}");
    }

    /// The railway's decks over village streets (`scenery::RAIL_DECK`) rest on their
    /// abutment walls (needs the baked tusa-cefalu scene): on both sides of each deck the
    /// slab shows between two abutment walls (`street_deck_span`), every road under the
    /// deck crosses its edges inside that span (asphalt and formation), and the span is at
    /// most the formation's width across the edge plus 3 m (the slab of the mapped deck
    /// ran 5 m and more past the abutments over a hollow at Via Nazario Sauro, read as a
    /// 3 m slab lying on nothing).
    #[test]
    fn street_decks_rest_on_their_abutments() {
        let Ok(road) = crate::scene::road(crate::scene::SceneId::TusaCefalu) else {
            eprintln!("no tusa-cefalu scene: skipped");
            return;
        };
        let (scene, t) = (&road.scene, &road.terrain);
        let mut bad = Vec::new();
        let mut n = 0;
        for sc in scene.scenery.iter().filter(|s| s.kind == scenery::RAIL_DECK) {
            let Some(df) = DeckFrame::new(sc) else { continue };
            n += 1;
            let at = format!("({:.0}, {:.0})", sc.pts[0][0], sc.pts[0][2]);
            for sd in [-1.0, 1.0] {
                let s = sd * sc.half;
                let Some((la, lb)) = street_deck_span(t, &df, sc, &scene.walls, s) else {
                    bad.push(format!("deck at {at} side {sd}: no span between abutments"));
                    continue;
                };
                let len = {
                    let (a, b) = (df.edge(s, 0.0).0, df.edge(s, 1.0).0);
                    (b[0] - a[0]).hypot(b[1] - a[1])
                };
                // (along the edge: where it lies on a road's formation)
                let mut on = (f64::INFINITY, f64::NEG_INFINITY);
                let mut u = 0.0;
                while u <= 1.0 {
                    let (q, _) = df.edge(s, u);
                    if t
                        .hits(q[0], q[1])
                        .iter()
                        .flatten()
                        .any(|h| h.beyond == 0.0 && h.d.abs() <= h.lat.formation(h.d))
                    {
                        on = (on.0.min(u), on.1.max(u));
                    }
                    u += 0.25 / len;
                }
                if on.0 < la - 0.25 / len || on.1 > lb + 0.25 / len {
                    bad.push(format!(
                        "deck at {at} side {sd}: road under it from {:.1} to {:.1} m, outside the span {:.1}-{:.1} m",
                        on.0 * len, on.1 * len, la * len, lb * len
                    ));
                }
                if on.0.is_finite() && (lb - la) - (on.1 - on.0) > 3.0 / len {
                    bad.push(format!(
                        "deck at {at} side {sd}: span {:.1} m over a formation {:.1} m wide",
                        (lb - la) * len,
                        (on.1 - on.0) * len
                    ));
                }
            }
        }
        eprintln!("{n} street decks");
        assert!(bad.is_empty(), "{}", bad.join("\n"));
    }
}

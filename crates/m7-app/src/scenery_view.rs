//! Scenery of a baked road scene: buildings, walls and roadside props, in the same flat-
//! shaded vertex-colour low-poly style as the road (see `road_view`). Heights come from
//! the baked data (buildings and walls) and the physics surface (props, shelter posts).

use crate::meshes::{cylinder, MeshBuilder};
use crate::road_view::{hash, shade, v3, Tiles};
use bevy::prelude::*;
use m7_scene::bake::features::{dir_of, roof_planes, roof_rise, shelter_posts};
use m7_scene::format::{prop, roof, wall, Building, Prop, Wall};
use m7_scene::{Scene, SceneTerrain};

/// Mesh layers (after the road view's terrain 0, road 1, rails 2, trees 3).
pub(crate) const LAYER_BUILDINGS: u8 = 4;
pub(crate) const LAYER_WALLS: u8 = 5;
pub(crate) const LAYER_PROPS: u8 = 6;
/// Masonry faces of walls: drawn near the car only and casting no shadow (the plain face
/// 2 cm behind them, in `LAYER_WALLS`, casts the wall's shadow and shows beyond).
pub(crate) const LAYER_MASONRY: u8 = 14;

type P2 = [f64; 2];

fn rgb(c: [u8; 3]) -> [f32; 4] {
    [
        c[0] as f32 / 255.0,
        c[1] as f32 / 255.0,
        c[2] as f32 / 255.0,
        1.0,
    ]
}

fn mix(a: [f32; 4], b: [f32; 4], t: f32) -> [f32; 4] {
    [
        a[0] + (b[0] - a[0]) * t,
        a[1] + (b[1] - a[1]) * t,
        a[2] + (b[2] - a[2]) * t,
        1.0,
    ]
}

/// Draw every building, wall (bore walls excepted: the tunnel draws those) and prop.
///
/// `sink(x, z)`: how far the drawn terrain at (x, z) lies under the 2 m lattice of terrain
/// heights (`road_view::ChunkGround::below`): buildings' and walls' feet, shelter posts and
/// the posts and feet of props reach that much further down, and beached boats lie that
/// much lower, so none stands over a gap where the terrain is drawn lowered. Nothing else
/// moves (a sign on the verge stays on the verge).
pub(crate) fn spawn_scenery(
    tiles: &mut Tiles,
    scene: &Scene,
    t: &SceneTerrain,
    sink: &dyn Fn(f64, f64) -> f64,
) {
    let core = Core::of(scene);
    for (k, b) in scene.buildings.iter().enumerate() {
        if b.pts.len() < 3 {
            continue;
        }
        let c = centroid(&b.pts);
        if !tiles.near(c[0], c[1], 0.0) {
            continue;
        }
        // (the foot under the lowered terrain along its walls, every metre)
        let deepest = along(&b.pts, true)
            .map(|p| sink(p[0], p[1]))
            .fold(0.0, f64::max);
        let lowered;
        let b = if deepest > 0.0 {
            let mut c = b.clone();
            c.foot -= deepest;
            lowered = c;
            &lowered
        } else {
            b
        };
        building_mesh(
            tiles.at(c[0], c[1], LAYER_BUILDINGS),
            b,
            k,
            core.as_ref(),
            t,
            sink,
        );
        if !crate::road_view::low_geometry() {
            building_details(tiles.at(c[0], c[1], LAYER_PROPS), b, core.as_ref().map(|c| c.at));
        }
    }
    let pav = Paving::new(scene, &|bb| tiles.overlaps(bb, 8.0));
    for w in &scene.walls {
        if w.kind == wall::BORE
            || w.pts.len() < 2
            || !tiles.overlaps(crate::road_view::bbox2(w.pts.iter().copied()), 4.0)
        {
            continue;
        }
        if w.kind == wall::KERB {
            kerb_mesh(tiles, w);
        } else if w.kind == wall::RAILING {
            railing_mesh(tiles, w);
        } else {
            wall_mesh(tiles, t, w, sink);
            // (every wall that holds ground, terraces too: the earth up to its top; on `low`
            // only beside village streets, as before: its triangle budget)
            if !crate::road_view::low_geometry()
                || (wall::holds_ground(w.kind)
                    && w.pts.iter().any(|p| {
                        t.hits(p[0], p[1])
                            .into_iter()
                            .flatten()
                            .any(|h| t.is_street(h.road))
                    }))
            {
                wall_backfill(tiles, t, w, &pav);
            }
        }
    }
    for p in &scene.props {
        if !tiles.near(p.p[0], p.p[2], 0.0) {
            continue;
        }
        // A town sign's name: the place its value indexes.
        let name = if matches!(p.kind, prop::TOWN_IN | prop::TOWN_OUT | prop::NAME_SIGN)
            && p.value >= 0.0
        {
            scene
                .places
                .get(p.value as usize)
                .map(|pl| pl.name.as_str())
        } else {
            None
        };
        let d = sink(p.p[0], p.p[2]);
        placed_prop(
            tiles.at(p.p[0], p.p[2], LAYER_PROPS),
            p,
            name,
            d,
            t.sea_level(),
        );
    }
}

/// Prop `p` (a town or name sign's `name`) as drawn where the drawn terrain lies `d` under
/// the lattice (`spawn_scenery`'s `sink`; `sea`: the sea level): its posts' and feet's
/// vertices at and under its foot reach `d` further down; a beached boat lies `d` lower,
/// never under the sea; nothing else moves.
pub(crate) fn placed_prop(b: &mut MeshBuilder, p: &Prop, name: Option<&str>, d: f64, sea: f64) {
    if p.kind == prop::BOAT {
        // (one afloat stays on the water)
        let mut q = *p;
        if p.value < 4.0 {
            q.p[1] -= d.min(p.p[1] - sea).max(0.0);
        }
        prop_mesh(b, &q, name);
        return;
    }
    let start = b.pos.len();
    prop_mesh(b, p, name);
    if d > 0.0 {
        let foot = (p.p[1] + 1e-3) as f32;
        for v in &mut b.pos[start..] {
            if v[1] <= foot {
                v[1] -= d as f32;
            }
        }
    }
}

/// Points every metre or less along a polyline (closed: back to its first point).
fn along(pts: &[[f64; 2]], closed: bool) -> impl Iterator<Item = [f64; 2]> + '_ {
    let n = pts.len();
    let segs = if closed { n } else { n.saturating_sub(1) };
    (0..segs).flat_map(move |i| {
        let (a, c) = (pts[i], pts[(i + 1) % n]);
        let m = dist(a, c).ceil().max(1.0) as usize;
        (0..=m).map(move |j| lerp2(a, c, j as f64 / m as f64))
    })
}

/// Building `k` of the scene as drawn (`core`: the village core and its old headland).
///
/// `sink`: as `spawn_scenery`'s (a shelter's posts).
pub(crate) fn building_mesh(
    bld: &mut MeshBuilder,
    b: &Building,
    k: usize,
    core: Option<&Core>,
    t: &SceneTerrain,
    sink: &dyn Fn(f64, f64) -> f64,
) {
    // (the skirt's foot under the lowest ground along the walls, sampled every metre: the
    // baked foot, from the footprint's cells, lay up to 0.4 m above it on steep slopes)
    let mut b = b.clone();
    let n = b.pts.len();
    for i in 0..n {
        let (a, c) = (b.pts[i], b.pts[(i + 1) % n]);
        let m = dist(a, c).ceil().max(1.0) as usize;
        for j in 0..m {
            let p = lerp2(a, c, j as f64 / m as f64);
            b.foot = b.foot.min(t.ground_at(p[0], p[1]));
        }
    }
    let b = &b;
    match b.roof {
        roof::SHELTER => shelter(bld, b, t, sink),
        roof::NONE => ruin(bld, b, k),
        roof::TOWER => watchtower(bld, b),
        roof::ROCK => rock(bld, b, k),
        roof::KEEP => keep(bld, b),
        roof::BASTION => bastion(bld, b),
        roof::OCTAGON => octagon_tower(bld, b),
        // (drawn in the far field, from every distance: `stream::far_builder`)
        roof::PYRAMID | roof::SCULPTURE => {}
        roof::RESTAURANT => {
            let mut hb = b.clone();
            hb.roof = roof::HIP;
            house(bld, &hb, k, false, None, &TOWN);
        }
        _ => {
            // (drawn only: footprint, floor and the colliders stay as baked)
            let low = crate::road_view::low_geometry();
            let in_town = !low && core.is_some_and(|c| in_core(b, c.at));
            let mut hb = b.clone();
            // (not the low-lying seafront rows: their lidar heights hold, 2-3 storeys)
            if in_town && b.floor >= 9.0 {
                hb.height += core_lift(k);
            }
            // (the old headland: ochre, tan and buff walls, weathered brown-orange tiles; not
            // the castle's wing, its walls the castle's dark stone, no house colour)
            let pal = if core.is_some_and(|c| c.headland(centroid(&b.pts))) && b.wall_rgb[0] >= STONE_DARK {
                hb.wall_rgb = to_u8(mix(
                    rgb(b.wall_rgb),
                    HEADLAND_FACADES[(hash(k as i64, 713) * HEADLAND_FACADES.len() as f32) as usize % HEADLAND_FACADES.len()],
                    0.85,
                ));
                if b.roof != roof::FLAT {
                    hb.roof_rgb = to_u8(mix(rgb(b.roof_rgb), WEATHERED_TILES, 0.6));
                }
                &HEADLAND
            } else {
                &TOWN
            };
            match long_axis(b) {
                Some(axis) if !low => long_block(bld, &hb, k, axis, pal),
                Some(_) => {
                    // `low`: the same triangles, a town facade colour for the whole block.
                    hb.wall_rgb = to_u8(mix(
                        rgb(hb.wall_rgb),
                        pal.long[(hash(k as i64, 711) * pal.long.len() as f32) as usize % pal.long.len()],
                        0.9,
                    ));
                    if b.roof == roof::FLAT {
                        hb.roof_rgb = to_u8(mix(rgb(b.roof_rgb), pal.roof, 0.45));
                    }
                    house(bld, &hb, k, false, None, pal);
                }
                None => house(bld, &hb, k, in_town, None, pal),
            }
        }
    }
}

/// Façade detail drawn with the props (their shorter visibility range; not on `low`): the
/// balconies of the low-lying seafront houses near the village (a slab and a dark railing
/// per upper storey on each sea-facing wall), and the seafront restaurant's balconied
/// windows, big doors and lean-to canopy (`roof::RESTAURANT`).
fn building_details(bld: &mut MeshBuilder, b: &Building, core_at: Option<P2>) {
    let n = b.pts.len();
    let area2: f64 = (0..n).map(|i| b.pts[i][0] * b.pts[(i + 1) % n][1] - b.pts[(i + 1) % n][0] * b.pts[i][1]).sum();
    let ring_s = if area2 > 0.0 { -1.0 } else { 1.0 };
    let outw = |i: usize| {
        let o = out_normal(b.pts[i], b.pts[(i + 1) % n]);
        [ring_s * o[0], ring_s * o[1]]
    };
    const RAIL: [f32; 4] = [0.14, 0.14, 0.15, 1.0];
    // One balcony on wall `i` from `u0` to `u1` (fractions), its slab at `y`.
    let balcony = |bld: &mut MeshBuilder, i: usize, u0: f64, u1: f64, y: f64, slab_c: [f32; 4]| {
        let (a, c) = (b.pts[i], b.pts[(i + 1) % n]);
        let o = outw(i);
        let p0 = lerp2(a, c, u0);
        let p1 = lerp2(a, c, u1);
        let d = 0.85;
        let q0 = [p0[0] + d * o[0], p0[1] + d * o[1]];
        let q1 = [p1[0] + d * o[0], p1[1] + d * o[1]];
        let inside = v3(0.5 * (p0[0] + p1[0]) - o[0], y, 0.5 * (p0[1] + p1[1]) - o[1]);
        bld.colour = slab_c;
        // Slab: top, underside, front edge.
        bld.quad(v3(p0[0], y, p0[1]), v3(p1[0], y, p1[1]), v3(q1[0], y, q1[1]), v3(q0[0], y, q0[1]), Some(inside - Vec3::Y));
        bld.quad(v3(p0[0], y - 0.15, p0[1]), v3(p1[0], y - 0.15, p1[1]), v3(q1[0], y - 0.15, q1[1]), v3(q0[0], y - 0.15, q0[1]), Some(inside + Vec3::Y * 2.0));
        bld.quad(v3(q0[0], y - 0.15, q0[1]), v3(q1[0], y - 0.15, q1[1]), v3(q1[0], y, q1[1]), v3(q0[0], y, q0[1]), Some(inside));
        // Railing: front and ends, both faces.
        bld.colour = RAIL;
        let r = 1.0;
        for (e0, e1) in [(q0, q1), (p0, q0), (q1, p1)] {
            let m = v3(0.5 * (e0[0] + e1[0]), y + 0.5, 0.5 * (e0[1] + e1[1]));
            let nn = out_normal(e0, e1);
            for s in [-1.0, 1.0] {
                bld.quad(v3(e0[0], y, e0[1]), v3(e1[0], y, e1[1]), v3(e1[0], y + r, e1[1]), v3(e0[0], y + r, e0[1]), Some(m + v3(s * nn[0], 0.0, s * nn[1]) - v3(0.0, 0.0, 0.0)));
            }
        }
    };
    if b.roof == roof::RESTAURANT {
        // The facade facing the beach (east): the edge whose outward normal points most east.
        let i = (0..n).max_by(|&p, &q| outw(p)[0].total_cmp(&outw(q)[0])).unwrap_or(0);
        let (a, c) = (b.pts[i], b.pts[(i + 1) % n]);
        let len = dist(a, c);
        let o = outw(i);
        let at = |u: f64, out: f64, y: f64| {
            let p = lerp2(a, c, u);
            v3(p[0] + out * o[0], y, p[1] + out * o[1])
        };
        let inside = |u: f64, y: f64| at(u, -1.0, y);
        let y0 = b.floor;
        // Three big doors below.
        bld.colour = [0.16, 0.13, 0.11, 1.0];
        for k in 0..3 {
            let u = (k as f64 + 0.5) / 3.0;
            let hw = (1.1 / len).min(0.12);
            bld.quad(at(u - hw, 0.04, y0), at(u + hw, 0.04, y0), at(u + hw, 0.04, y0 + 2.7), at(u - hw, 0.04, y0 + 2.7), Some(inside(u, y0 + 1.0)));
        }
        // Lean-to canopy over the doors on four timber posts: reed mats, one stretch of
        // green corrugated sheet.
        let (cy0, cy1, depth) = (y0 + 3.3, y0 + 2.8, 2.6);
        for (u0, u1, c) in [(0.04, 0.62, [0.66, 0.56, 0.38, 1.0]), (0.62, 0.80, [0.30, 0.46, 0.32, 1.0]), (0.80, 0.96, [0.66, 0.56, 0.38, 1.0])] {
            bld.colour = c;
            bld.quad(at(u0, 0.0, cy0), at(u1, 0.0, cy0), at(u1, depth, cy1), at(u0, depth, cy1), Some(at(0.5, 1.0, cy0 - 3.0)));
            bld.colour = shade(c, 0.7);
            bld.quad(at(u0, 0.0, cy0 - 0.08), at(u1, 0.0, cy0 - 0.08), at(u1, depth, cy1 - 0.08), at(u0, depth, cy1 - 0.08), Some(at(0.5, 1.0, cy0 + 3.0)));
        }
        bld.colour = [0.36, 0.28, 0.20, 1.0];
        for k in 0..4 {
            let u = 0.06 + 0.88 * k as f64 / 3.0;
            let p = at(u, depth - 0.1, 0.0);
            bld.cuboid(Vec3::new(p.x, (y0 + 0.5 * cy1) as f32, p.z), Vec3::new(0.07, (0.5 * (cy1 - y0)) as f32, 0.07), Quat::IDENTITY);
        }
        // Upstairs: two balcony doors behind white shutters folded back, each on its own
        // balcony.
        let wy = y0 + 4.0;
        for u in [0.3, 0.7] {
            let hw = 0.5 / len;
            bld.colour = [0.16, 0.15, 0.14, 1.0];
            bld.quad(at(u - hw, 0.03, wy), at(u + hw, 0.03, wy), at(u + hw, 0.03, wy + 2.2), at(u - hw, 0.03, wy + 2.2), Some(inside(u, wy + 1.0)));
            bld.colour = [0.92, 0.92, 0.88, 1.0];
            for (s0, s1) in [(-2.0 * hw, -hw), (hw, 2.0 * hw)] {
                bld.quad(at(u + s0, 0.05, wy), at(u + s1, 0.05, wy), at(u + s1, 0.05, wy + 2.2), at(u + s0, 0.05, wy + 2.2), Some(inside(u, wy + 1.0)));
            }
            balcony(bld, i, u - 2.4 * hw, u + 2.4 * hw, wy, [0.78, 0.70, 0.56, 1.0]);
        }
        return;
    }
    // Seafront rows: low-lying houses near the village.
    let Some(core) = core_at else { return };
    if !matches!(b.roof, roof::FLAT | roof::GABLE | roof::HIP) || b.floor >= 9.0 || b.height < 5.0 || dist(centroid(&b.pts), core) > 1600.0 {
        return;
    }
    let storeys = (b.height / 2.9).floor() as usize;
    let slab_c = shade(rgb(b.wall_rgb), 0.85);
    for i in 0..n {
        let o = outw(i);
        let len = dist(b.pts[i], b.pts[(i + 1) % n]);
        if o[1] > -0.45 || len < 5.0 {
            continue;
        }
        let m = ((len / 7.0).round() as usize).max(1);
        for s in 1..storeys {
            let y = b.floor + 2.9 * s as f64 - 0.05;
            for k in 0..m {
                let (u0, u1) = ((k as f64 + 0.15) / m as f64, (k as f64 + 0.85) / m as f64);
                balcony(bld, i, u0, u1, y, slab_c);
            }
        }
    }
}

// ---------------------------------------------------------------------------------------
// 2-D polygon helpers (rings counter-clockwise seen from above, not closed)
// ---------------------------------------------------------------------------------------

/// Twice the signed area (positive: counter-clockwise from above, i.e. +X towards -Z).
pub(crate) fn orient(a: P2, b: P2, c: P2) -> f64 {
    (b[1] - a[1]) * (c[0] - a[0]) - (b[0] - a[0]) * (c[1] - a[1])
}

pub(crate) fn area2(pts: &[P2]) -> f64 {
    let n = pts.len();
    (0..n)
        .map(|i| pts[i][1] * pts[(i + 1) % n][0] - pts[i][0] * pts[(i + 1) % n][1])
        .sum()
}

pub(crate) fn centroid(pts: &[P2]) -> P2 {
    let n = pts.len() as f64;
    let s = pts
        .iter()
        .fold([0.0, 0.0], |a, p| [a[0] + p[0], a[1] + p[1]]);
    [s[0] / n, s[1] / n]
}

/// Outward unit normal of edge a -> b of a counter-clockwise ring.
pub(crate) fn out_normal(a: P2, b: P2) -> P2 {
    let (dx, dz) = (b[0] - a[0], b[1] - a[1]);
    let l = dx.hypot(dz).max(1e-12);
    [-dz / l, dx / l]
}

/// Ring offset outwards by `d` (negative: inwards), mitred (miters capped at 3 d).
pub(crate) fn offset(pts: &[P2], d: f64) -> Vec<P2> {
    let n = pts.len();
    (0..n)
        .map(|i| {
            let (a, b, c) = (pts[(i + n - 1) % n], pts[i], pts[(i + 1) % n]);
            let (n1, n2) = (out_normal(a, b), out_normal(b, c));
            let m = [n1[0] + n2[0], n1[1] + n2[1]];
            let ml = m[0].hypot(m[1]);
            if ml < 1e-9 {
                return [b[0] + d * n1[0], b[1] + d * n1[1]];
            }
            let m = [m[0] / ml, m[1] / ml];
            let k = (d / (m[0] * n1[0] + m[1] * n1[1]).max(1.0 / 3.0))
                .clamp(-3.0 * d.abs(), 3.0 * d.abs());
            [b[0] + k * m[0], b[1] + k * m[1]]
        })
        .collect()
}

/// Sutherland-Hodgman: the part of a ring where `a x + b z + c <= 0`.
pub(crate) fn clip(pts: &[P2], h: [f64; 3]) -> Vec<P2> {
    let f = |p: P2| h[0] * p[0] + h[1] * p[1] + h[2];
    let n = pts.len();
    let mut out = Vec::new();
    for i in 0..n {
        let (p, q) = (pts[i], pts[(i + 1) % n]);
        let (fp, fq) = (f(p), f(q));
        if fp <= 0.0 {
            out.push(p);
        }
        if (fp <= 0.0) != (fq <= 0.0) {
            let t = fp / (fp - fq);
            out.push([p[0] + t * (q[0] - p[0]), p[1] + t * (q[1] - p[1])]);
        }
    }
    out.dedup_by(|a, b| (a[0] - b[0]).hypot(a[1] - b[1]) < 1e-7);
    if out.len() > 1
        && (out[0][0] - out[out.len() - 1][0]).hypot(out[0][1] - out[out.len() - 1][1]) < 1e-7
    {
        out.pop();
    }
    out
}

/// The part of a ring where `a x + b z + c <= 0` as separate simple rings: where the line
/// crosses a concave ring more than twice, `clip` joins the pieces by edges running along
/// the line through the gap between them (walls in the air, a roof over the gap); here the
/// crossings, sorted along the line, pair up as the stretches of the line inside the ring,
/// and each piece is closed along its own stretch only.
pub(crate) fn clip_parts(pts: &[P2], h: [f64; 3]) -> Vec<Vec<P2>> {
    let f = |p: P2| h[0] * p[0] + h[1] * p[1] + h[2];
    let n = pts.len();
    // (nodes: kept vertices and crossings; per crossing its node, its place along the line
    // and whether the ring leaves the kept side there)
    let mut nodes: Vec<(P2, Option<usize>)> = Vec::new();
    let mut cross: Vec<(usize, f64, bool)> = Vec::new();
    for i in 0..n {
        let (p, q) = (pts[i], pts[(i + 1) % n]);
        let (fp, fq) = (f(p), f(q));
        if fp <= 0.0 {
            nodes.push((p, None));
        }
        if (fp <= 0.0) != (fq <= 0.0) {
            let t = fp / (fp - fq);
            let x = [p[0] + t * (q[0] - p[0]), p[1] + t * (q[1] - p[1])];
            cross.push((nodes.len(), -h[1] * x[0] + h[0] * x[1], fp <= 0.0));
            nodes.push((x, Some(cross.len() - 1)));
        }
    }
    if cross.is_empty() {
        return if nodes.len() == n && n >= 3 {
            vec![pts.to_vec()]
        } else {
            Vec::new()
        };
    }
    let mut order: Vec<usize> = (0..cross.len()).collect();
    order.sort_by(|&a, &b| cross[a].1.total_cmp(&cross[b].1));
    let mut partner = vec![usize::MAX; cross.len()];
    for w in order.chunks(2) {
        if let [a, b] = *w {
            partner[a] = b;
            partner[b] = a;
        }
    }
    let len = nodes.len();
    let mut used = vec![false; len];
    let mut out = Vec::new();
    for start in 0..len {
        let Some(ci) = nodes[start].1 else { continue };
        if used[start] || cross[ci].2 {
            continue;
        }
        let mut poly = Vec::new();
        let mut k = start;
        for _ in 0..2 * len + 2 {
            used[k] = true;
            poly.push(nodes[k].0);
            if let Some(c) = nodes[k].1.filter(|&c| cross[c].2) {
                let Some(&(j, _, _)) = cross.get(partner[c]) else {
                    break;
                };
                if j == start {
                    break;
                }
                k = j;
                continue;
            }
            k = (k + 1) % len;
            if k == start {
                break;
            }
        }
        poly.dedup_by(|a, b| (a[0] - b[0]).hypot(a[1] - b[1]) < 1e-7);
        if poly.len() > 1
            && (poly[0][0] - poly[poly.len() - 1][0]).hypot(poly[0][1] - poly[poly.len() - 1][1])
                < 1e-7
        {
            poly.pop();
        }
        if poly.len() >= 3 {
            out.push(poly);
        }
    }
    out
}

/// Ring with each edge moved outwards by its own distance (`d[i]` for edge i -> i + 1;
/// mitred, a miter capped at 3 times the larger distance).
pub(crate) fn offset_edges(pts: &[P2], d: &[f64]) -> Vec<P2> {
    let n = pts.len();
    (0..n)
        .map(|i| {
            let ip = (i + n - 1) % n;
            let (a, b, c) = (pts[ip], pts[i], pts[(i + 1) % n]);
            let (n1, n2) = (out_normal(a, b), out_normal(b, c));
            let (d1, d2) = (d[ip], d[i]);
            // b + x solves x.n1 = d1, x.n2 = d2.
            let det = n1[0] * n2[1] - n1[1] * n2[0];
            let cap = 3.0 * d1.abs().max(d2.abs());
            if det.abs() < 1e-6 {
                return [b[0] + d2 * n2[0], b[1] + d2 * n2[1]];
            }
            let x = [
                (d1 * n2[1] - d2 * n1[1]) / det,
                (n1[0] * d2 - n2[0] * d1) / det,
            ];
            let l = x[0].hypot(x[1]);
            let k = if l > cap && l > 1e-12 { cap / l } else { 1.0 };
            [b[0] + k * x[0], b[1] + k * x[1]]
        })
        .collect()
}

/// Ear-clipping triangulation of a simple ring (either orientation); falls back to a fan.
pub(crate) fn triangulate(pts: &[P2]) -> Vec<[usize; 3]> {
    let n = pts.len();
    if n < 3 {
        return Vec::new();
    }
    let sign = if area2(pts) >= 0.0 { 1.0 } else { -1.0 };
    let mut idx: Vec<usize> = (0..n).collect();
    let mut out = Vec::new();
    let mut guard = 0;
    while idx.len() > 3 && guard < 4 * n * n {
        guard += 1;
        let m = idx.len();
        let mut found = false;
        for k in 0..m {
            let (ia, ib, ic) = (idx[(k + m - 1) % m], idx[k], idx[(k + 1) % m]);
            let (a, b, c) = (pts[ia], pts[ib], pts[ic]);
            if sign * orient(a, b, c) <= 1e-12 {
                continue;
            }
            let blocked = idx.iter().any(|&j| {
                if j == ia || j == ib || j == ic {
                    return false;
                }
                let p = pts[j];
                sign * orient(a, b, p) >= 0.0
                    && sign * orient(b, c, p) >= 0.0
                    && sign * orient(c, a, p) >= 0.0
            });
            if blocked {
                continue;
            }
            out.push([ia, ib, ic]);
            idx.remove(k);
            found = true;
            break;
        }
        if !found {
            break;
        }
    }
    if idx.len() == 3 {
        out.push([idx[0], idx[1], idx[2]]);
    } else {
        for k in 1..idx.len().saturating_sub(1) {
            out.push([idx[0], idx[k], idx[k + 1]]);
        }
    }
    out
}

/// Parameters in (0, 1) along a -> b where the active roof plane changes.
fn roof_breaks(planes: &[[f64; 3]], a: P2, b: P2) -> Vec<f64> {
    let mut ts = vec![0.0, 1.0];
    let val = |p: &[f64; 3], q: P2| p[0] * q[0] + p[1] * q[1] + p[2];
    for i in 0..planes.len() {
        for j in i + 1..planes.len() {
            let (fa, fb) = (
                val(&planes[i], a) - val(&planes[j], a),
                val(&planes[i], b) - val(&planes[j], b),
            );
            if (fa > 0.0) != (fb > 0.0) && (fa - fb).abs() > 1e-12 {
                let t = fa / (fa - fb);
                if t > 1e-6 && t < 1.0 - 1e-6 {
                    ts.push(t);
                }
            }
        }
    }
    ts.sort_by(|x, y| x.total_cmp(y));
    ts.dedup_by(|x, y| (*x - *y).abs() < 1e-6);
    ts
}

fn lerp2(a: P2, b: P2, t: f64) -> P2 {
    [a[0] + t * (b[0] - a[0]), a[1] + t * (b[1] - a[1])]
}

// ---------------------------------------------------------------------------------------
// Buildings
// ---------------------------------------------------------------------------------------

/// How far a house's foundation skirt reaches under the lowest ground of its footprint [m]
/// (0.3 m left the downhill wall of some houses on slopes standing over the drawn ground:
/// at least 0.5 m under the ground along the walls, test `buildings_are_closed`).
const SKIRT_DEPTH: f64 = 0.6;

const WINDOW: [f32; 4] = [0.17, 0.19, 0.18, 1.0];
const SHUTTER: [f32; 4] = [0.24, 0.32, 0.24, 1.0];
const DOOR: [f32; 4] = [0.33, 0.22, 0.14, 1.0];

/// The village whose shore-side core is drawn denser and taller (see `in_core`).
const CORE_PLACE: &str = "Castel di Tusa";

/// Whether house `b` is in the shore-side core of the village at `p` (not on `low`, whose
/// triangle budget it would break): within 320 m of the
/// place's point, its floor under 30 m above the sea, at most four storeys as baked.
fn in_core(b: &Building, p: P2) -> bool {
    let c = centroid(&b.pts);
    dist(c, p) < 320.0
        && b.floor < 30.0
        && b.height < 12.5
        && !crate::structures_view::is_station(b)
}

/// Extra wall height of a core house [m]: none, one or two storeys (0.2 / 0.55 / 0.25:
/// about one storey on average; the real houses by the shore are 2-4 storeys, the
/// lidar-fitted boxes often a storey short of that).
fn core_lift(k: usize) -> f64 {
    let h = hash(k as i64, 901);
    if h < 0.2 {
        0.0
    } else if h < 0.75 {
        2.9
    } else {
        5.8
    }
}

/// The village core (`CORE_PLACE`) and its old headland: the castle's keep and the
/// railway that runs along the foot of the headland (from the scene's data).
pub(crate) struct Core {
    /// The core's place point.
    pub(crate) at: P2,
    /// The castle's keep (`roof::KEEP`, the nearest within 600 m of the place), if any.
    keep: Option<P2>,
    /// The railway line passing nearest the place (x, z).
    rail: Vec<P2>,
}

/// Within this distance of the keep a house is on the old headland whichever side of the
/// railway it stands (the houses round the castle rock, over the railway's tunnel) [m].
const HEADLAND_KEEP_R: f64 = 110.0;

impl Core {
    pub(crate) fn of(scene: &Scene) -> Option<Core> {
        let at = scene.places.iter().find(|p| p.name == CORE_PLACE)?.p;
        let keep = scene
            .buildings
            .iter()
            .filter(|b| b.roof == roof::KEEP && b.pts.len() >= 3)
            .map(|b| centroid(&b.pts))
            .filter(|c| dist(*c, at) < 600.0)
            .min_by(|a, b| dist(*a, at).total_cmp(&dist(*b, at)));
        let rail = scene
            .railway
            .iter()
            .map(|l| l.pts.iter().map(|p| [p[0], p[2]]).collect::<Vec<P2>>())
            .filter(|l| l.len() >= 2)
            .min_by(|a, b| {
                let d = |l: &Vec<P2>| l.iter().map(|q| dist(*q, at)).fold(f64::INFINITY, f64::min);
                d(a).total_cmp(&d(b))
            })
            .unwrap_or_default();
        Some(Core { at, keep, rail })
    }

    /// Which side of the railway (x, z) lies on (by the nearest segment's line: past the
    /// line's ends, its end segments run on straight).
    fn rail_side(&self, p: P2) -> f64 {
        let near = self.rail.windows(2).min_by(|a, b| {
            let d = |s: &[P2]| seg_dist2(s[0], s[1], p);
            d(a).total_cmp(&d(b))
        });
        near.map_or(0.0, |s| orient(s[0], s[1], p).signum())
    }

    /// Whether a house at `c` (its centroid) is on the old headland: near the castle's keep,
    /// or nearer the keep than the place and on the keep's side of the railway (the dense
    /// houses between the railway and the point; not the seafront rows east and west, nor
    /// the newer houses up the slope behind the railway).
    fn headland(&self, c: P2) -> bool {
        let Some(k) = self.keep else { return false };
        dist(c, k) < HEADLAND_KEEP_R
            || (dist(c, k) < dist(c, self.at) && self.rail.len() >= 2 && self.rail_side(c) == self.rail_side(k))
    }
}

/// Squared distance from `p` to segment a-b.
fn seg_dist2(a: P2, b: P2, p: P2) -> f64 {
    let d = [b[0] - a[0], b[1] - a[1]];
    let l2 = (d[0] * d[0] + d[1] * d[1]).max(1e-12);
    let u = (((p[0] - a[0]) * d[0] + (p[1] - a[1]) * d[1]) / l2).clamp(0.0, 1.0);
    let q = [a[0] + u * d[0] - p[0], a[1] + u * d[1] - p[1]];
    q[0] * q[0] + q[1] * q[1]
}

/// The facade colours a house draws its fronts from and the tiles of its pitched roofs:
/// `core` for the party-walled rows of a core house, `long` for the fronts of a long block.
pub(crate) struct Palette {
    core: &'static [[f32; 4]],
    long: &'static [[f32; 4]],
    roof: [f32; 4],
}

/// The town (every village house but the old headland's).
const TOWN: Palette = Palette {
    core: &CORE_FACADES,
    long: &LONG_FACADES,
    roof: TERRACOTTA,
};

/// The old headland round the castle (`Core::headland`).
const HEADLAND: Palette = Palette {
    core: &HEADLAND_FACADES,
    long: &HEADLAND_FACADES,
    roof: WEATHERED_TILES,
};

/// Facade colours of the old houses on the headland, as photographs of the village from the
/// hill and from the breakwater show them: ochre, tan and warm buff, one white and one pale
/// salmon as the rare exceptions (one pick in ten each), no pink or yellow. Ordered so that
/// neighbours in the list differ clearly (light and dark alternate).
const HEADLAND_FACADES: [[f32; 4]; 10] = [
    [0.80, 0.62, 0.40, 1.0],
    [0.88, 0.80, 0.66, 1.0],
    [0.74, 0.62, 0.48, 1.0],
    [0.86, 0.74, 0.56, 1.0],
    [0.77, 0.65, 0.50, 1.0],
    [0.92, 0.90, 0.85, 1.0],
    [0.83, 0.68, 0.48, 1.0],
    [0.89, 0.82, 0.70, 1.0],
    [0.76, 0.60, 0.44, 1.0],
    [0.88, 0.72, 0.62, 1.0],
];

/// A wall colour whose red is under this is stone (the castle's), not a house's render
/// (the baker's house colours all have 214 or more).
const STONE_DARK: u8 = 180;

/// Pitched roofs of the old headland: the tiles a browner, more weathered orange than the
/// newer houses' (`TERRACOTTA`).
const WEATHERED_TILES: [f32; 4] = [0.64, 0.42, 0.29, 1.0];

/// Facade colours of the village houses: cream, ochre, pale yellow, white, an occasional
/// pink.
const CORE_FACADES: [[f32; 4]; 6] = [
    [0.90, 0.85, 0.72, 1.0],
    [0.84, 0.68, 0.45, 1.0],
    [0.93, 0.86, 0.60, 1.0],
    [0.93, 0.92, 0.88, 1.0],
    [0.88, 0.80, 0.66, 1.0],
    [0.88, 0.72, 0.64, 1.0],
];

/// Facade colours of the fronts of a long block, ordered so that neighbours in the list
/// differ clearly: white, ochre, cream, pink, pale yellow, light ochre.
const LONG_FACADES: [[f32; 4]; 6] = [
    [0.94, 0.93, 0.89, 1.0],
    [0.84, 0.62, 0.36, 1.0],
    [0.90, 0.83, 0.68, 1.0],
    [0.90, 0.70, 0.63, 1.0],
    [0.93, 0.85, 0.62, 1.0],
    [0.87, 0.72, 0.50, 1.0],
];
/// Pitched roofs of the fronts of a long block.
// (Orange-tan, as the tiled roofs read in photographs of the village from the hill and
// from the breakwater; the pinks and the yellow of the fronts are pale there too.)
const TERRACOTTA: [f32; 4] = [0.74, 0.44, 0.27, 1.0];

fn to_u8(c: [f32; 4]) -> [u8; 3] {
    [
        (c[0].clamp(0.0, 1.0) * 255.0).round() as u8,
        (c[1].clamp(0.0, 1.0) * 255.0).round() as u8,
        (c[2].clamp(0.0, 1.0) * 255.0).round() as u8,
    ]
}

/// Footprint extent [min, max] along unit direction `d`.
fn extent(pts: &[P2], d: P2) -> [f64; 2] {
    pts.iter().fold([f64::INFINITY, f64::NEG_INFINITY], |r, p| {
        let u = p[0] * d[0] + p[1] * d[1];
        [r[0].min(u), r[1].max(u)]
    })
}

/// A long block (house roof, not a station, over 18 m along its longest side's direction):
/// that direction, else None.
fn long_axis(b: &Building) -> Option<P2> {
    if !matches!(b.roof, roof::FLAT | roof::GABLE | roof::HIP)
        || crate::structures_view::is_station(b)
    {
        return None;
    }
    let n = b.pts.len();
    let i = (0..n).max_by(|&i, &j| {
        dist(b.pts[i], b.pts[(i + 1) % n]).total_cmp(&dist(b.pts[j], b.pts[(j + 1) % n]))
    })?;
    let (a, c) = (b.pts[i], b.pts[(i + 1) % n]);
    let l = dist(a, c);
    if l < 1e-6 {
        return None;
    }
    let d = [(c[0] - a[0]) / l, (c[1] - a[1]) / l];
    let e = extent(&b.pts, d);
    (e[1] - e[0] > 18.0).then_some(d)
}

/// A long block drawn as a row of fronts: cut across `axis` every 6-10 m, each front its
/// own facade colour from the town palette, its eaves 0-0.8 m above the block's, and part
/// of the fronts of a flat-roofed block under a terracotta gable (the rest a tinted flat
/// roof). Drawn only: footprint, floor and colliders stay as baked.
fn long_block(bld: &mut MeshBuilder, b: &Building, k: usize, d: P2, pal: &Palette) {
    let e = extent(&b.pts, d);
    let len = e[1] - e[0];
    let m = (len / (6.0 + 4.0 * hash(k as i64, 707) as f64))
        .round()
        .max(2.0) as usize;
    let mut cuts = vec![e[0]];
    for j in 1..m {
        cuts.push(
            e[0] + len * (j as f64 + 0.3 * (hash(k as i64, 710 + j as i64) as f64 - 0.5))
                / m as f64,
        );
    }
    cuts.push(e[1]);
    let inner: Vec<f64> = cuts[1..m].to_vec();
    let v = [-d[1], d[0]];
    let pitched_share = if b.roof == roof::FLAT {
        0.3 + 0.4 * hash(k as i64, 720)
    } else {
        1.0
    };
    let nf = pal.long.len();
    let mut prev = (hash(k as i64, 711) * nf as f32) as usize % nf;
    // (each slice of a concave block may fall apart into separate pieces: each drawn as its
    // own front, closed along its own stretch of the cut - `clip_parts`)
    let mut slices = Vec::new();
    for j in 0..m {
        for a in clip_parts(&b.pts, [-d[0], -d[1], cuts[j]]) {
            for poly in clip_parts(&a, [d[0], d[1], -cuts[j + 1]]) {
                slices.push((j, poly));
            }
        }
    }
    let mut last = usize::MAX;
    let mut fronts: Vec<(i64, Building)> = Vec::new();
    for (pi, (j, poly)) in slices.into_iter().enumerate() {
        if poly.len() < 3 || area2(&poly).abs() < 2.0 {
            continue;
        }
        // (a second piece of one slice: a front of its own, seeded apart)
        let seed = k as i64 * 131 + j as i64 + if j == last { 1000 * pi as i64 } else { 0 };
        last = j;
        let mut s = b.clone();
        s.pts = poly;
        prev = (prev + 2 + (hash(seed, 731) * 3.0) as usize) % nf;
        s.wall_rgb = to_u8(mix(rgb(b.wall_rgb), pal.long[prev], 0.9));
        s.height += 0.4 * ((hash(seed, 732) * 3.0) as usize).min(2) as f64;
        if hash(seed, 740) < pitched_share {
            let depth = extent(&s.pts, v);
            if s.roof == roof::FLAT {
                s.roof = roof::GABLE;
                s.roof_h = (0.22 * (depth[1] - depth[0])).clamp(1.2, 2.6);
            }
            s.ridge = m7_scene::bake::features::yaw_of(d);
            s.roof_rgb = to_u8(shade(pal.roof, 0.9 + 0.2 * hash(seed, 741)));
        } else {
            s.roof_rgb = to_u8(mix(
                rgb(b.roof_rgb),
                pal.roof,
                0.25 + 0.3 * hash(seed, 742),
            ));
        }
        fronts.push((seed, s));
    }
    // (a party wall is drawn only where its front stands over the neighbour across the cut:
    // the neighbour's eaves and roof planes at a point just across it)
    let tops: Vec<(f64, Vec<[f64; 3]>)> = fronts
        .iter()
        .map(|(_, s)| (s.floor + s.height, m7_scene::bake::features::roof_planes(s)))
        .collect();
    for (i, (seed, s)) in fronts.iter().enumerate() {
        let across = |p: P2| -> Option<(f64, Vec<[f64; 3]>)> {
            fronts
                .iter()
                .enumerate()
                .find(|(j, (_, o))| *j != i && inside_ring(&o.pts, p))
                .map(|(j, _)| tops[j].clone())
        };
        house(bld, s, *seed as usize, true, Some((d, &inner, &across)), pal);
    }
}

/// Whether point `p` lies inside ring `pts` (even-odd rule).
pub(crate) fn inside_ring(pts: &[P2], p: P2) -> bool {
    let n = pts.len();
    let mut c = false;
    for i in 0..n {
        let (a, b) = (pts[i], pts[(i + 1) % n]);
        if (a[1] > p[1]) != (b[1] > p[1])
            && p[0] < a[0] + (p[1] - a[1]) / (b[1] - a[1]) * (b[0] - a[0])
        {
            c = !c;
        }
    }
    c
}

/// A house (or a flat-roofed block): foundation skirt, walls up to the roof line,
/// windows and a door, the roof with a small overhang (gable / hip) or a coping (flat).
/// In a village core (`core`) a long wall reads as a row of houses: every 6-10 m its own
/// facade colour, with a pilaster at each party wall. `inner` (axis, cut positions along
/// it): walls on those cuts are party walls between fronts of one long block, drawn
/// plain (no skirt, openings, pilasters or coping) where a neighbour may stand lower.
/// The neighbour across a party wall at a point just across it: its eaves and roof planes.
type Across<'a> = &'a dyn Fn(P2) -> Option<(f64, Vec<[f64; 3]>)>;

fn house(
    bld: &mut MeshBuilder,
    b: &Building,
    k: usize,
    core: bool,
    inner: Option<(P2, &[f64], Across)>,
    pal: &Palette,
) {
    let is_inner = |a: P2, c: P2| {
        inner.is_some_and(|(d, cuts, _)| {
            let (ua, uc) = (a[0] * d[0] + a[1] * d[1], c[0] * d[0] + c[1] * d[1]);
            cuts.iter()
                .any(|&u| (ua - u).abs() < 1e-4 && (uc - u).abs() < 1e-4)
        })
    };
    let planes = roof_planes(b);
    let eave = b.floor + b.height;
    let wall_c = rgb(b.wall_rgb);
    let skirt_c = shade(mix(wall_c, [0.55, 0.50, 0.44, 1.0], 0.6), 0.8);
    let roof_c = rgb(b.roof_rgb);
    let n = b.pts.len();
    let c2 = centroid(&b.pts);
    // (each wall's faces turned away from a point 1 m inside that wall, and its outward
    // normal from the ring's turning sense: the centroid of an L- or U-shaped footprint lies
    // outside it or behind another wing, and faces turned by it pointed into the house,
    // culled from outside - see-through; test `buildings_are_closed`)
    let area2: f64 = (0..n)
        .map(|i| {
            let (p, q) = (b.pts[i], b.pts[(i + 1) % n]);
            p[0] * q[1] - q[0] * p[1]
        })
        .sum();
    let ring_s = if area2 > 0.0 { -1.0 } else { 1.0 };
    let outw = |a: P2, c: P2| {
        let o = out_normal(a, c);
        [ring_s * o[0], ring_s * o[1]]
    };
    let ins = |a: P2, c: P2| {
        let o = outw(a, c);
        v3(
            0.5 * (a[0] + c[0]) - o[0],
            b.floor + 0.5 * b.height,
            0.5 * (a[1] + c[1]) - o[1],
        )
    };
    let top = |p: P2| eave + roof_rise(&planes, p[0], p[1]);
    let longest = (0..n)
        .max_by(|&i, &j| {
            dist(b.pts[i], b.pts[(i + 1) % n]).total_cmp(&dist(b.pts[j], b.pts[(j + 1) % n]))
        })
        .unwrap_or(0);
    // (a station: white string course and surrounds, three round-arched doors on each
    // long side, shuttered windows above; a two-storey one, 7 m or more to the eaves, its
    // storeys taller and its upper windows tall, as the railway's buildings are)
    let station = crate::structures_view::is_station(b);
    let tall_station = station && b.height >= 7.0;
    let (storeys, storey_h, win_h) = if tall_station {
        (2, 0.5 * (b.height - 0.4), 2.0)
    } else {
        (((b.height - 0.3) / 2.9).floor().max(1.0) as usize, 2.9, 1.2)
    };
    let long_len = dist(b.pts[longest], b.pts[(longest + 1) % n]);
    for i in 0..n {
        let (a, c) = (b.pts[i], b.pts[(i + 1) % n]);
        if station {
            let o = outw(a, c);
            let (oa, oc) = (
                [a[0] + 0.06 * o[0], a[1] + 0.06 * o[1]],
                [c[0] + 0.06 * o[0], c[1] + 0.06 * o[1]],
            );
            bld.colour = [0.94, 0.93, 0.89, 1.0];
            let y = if tall_station { b.floor + storey_h - 0.15 } else { b.floor + 3.0 };
            bld.quad(
                v3(oa[0], y, oa[1]),
                v3(oc[0], y, oc[1]),
                v3(oc[0], y + 0.25, oc[1]),
                v3(oa[0], y + 0.25, oa[1]),
                Some(ins(a, c)),
            );
        }
        let mut ts = roof_breaks(&planes, a, c);
        if is_inner(a, c) {
            // A party wall inside a long block: plain, drawn only where this front stands
            // over the neighbour across it (from the neighbour's roof line up to this
            // front's; the full height where there is none), facing out of this front.
            bld.colour = shade(wall_c, 0.9);
            let o = outw(a, c);
            let m = lerp2(a, c, 0.5);
            let nb = inner.and_then(|(_, _, f)| f([m[0] + 0.05 * o[0], m[1] + 0.05 * o[1]]));
            let mut ts = ts.clone();
            if let Some((_, np)) = &nb {
                ts.extend(roof_breaks(np, a, c));
                ts.sort_by(|x, y| x.total_cmp(y));
                ts.dedup_by(|x, y| (*x - *y).abs() < 1e-6);
            }
            let lo = |p: P2| {
                nb.as_ref().map_or(b.floor, |(e, np)| {
                    (e + roof_rise(np, p[0], p[1])).max(b.floor)
                })
            };
            for w in ts.windows(2) {
                let (pa, pb) = (lerp2(a, c, w[0]), lerp2(a, c, w[1]));
                let (la, lb, ha, hb) = (lo(pa), lo(pb), top(pa), top(pb));
                let (da, db) = (ha - la, hb - lb);
                if da <= 1e-3 && db <= 1e-3 {
                    continue;
                }
                if da > 1e-3 && db > 1e-3 {
                    bld.quad(
                        v3(pa[0], la, pa[1]),
                        v3(pb[0], lb, pb[1]),
                        v3(pb[0], hb, pb[1]),
                        v3(pa[0], ha, pa[1]),
                        Some(ins(a, c)),
                    );
                } else {
                    // (the two roof lines cross inside the piece: the triangle over the lower)
                    let f = da / (da - db);
                    let pm = lerp2(pa, pb, f);
                    let ym = la + f * (lb - la);
                    if da > db {
                        bld.tri(
                            v3(pa[0], la, pa[1]),
                            v3(pm[0], ym, pm[1]),
                            v3(pa[0], ha, pa[1]),
                            Some(ins(a, c)),
                        );
                    } else {
                        bld.tri(
                            v3(pm[0], ym, pm[1]),
                            v3(pb[0], lb, pb[1]),
                            v3(pb[0], hb, pb[1]),
                            Some(ins(a, c)),
                        );
                    }
                }
            }
            continue;
        }
        // (core: party walls every 6-10 m along a wall over 12 m long)
        let wall_len = dist(a, c);
        let rows = if core && !station && wall_len > 12.0 {
            (wall_len / (6.0 + 4.0 * hash(k as i64, 707) as f64))
                .round()
                .max(2.0) as usize
        } else {
            1
        };
        for q in 1..rows {
            ts.push(q as f64 / rows as f64);
        }
        ts.sort_by(|x, y| x.total_cmp(y));
        ts.dedup_by(|x, y| (*x - *y).abs() < 1e-6);
        for w in ts.windows(2) {
            let (pa, pb) = (lerp2(a, c, w[0]), lerp2(a, c, w[1]));
            bld.colour = skirt_c;
            bld.quad(
                v3(pa[0], b.foot - SKIRT_DEPTH, pa[1]),
                v3(pb[0], b.foot - SKIRT_DEPTH, pb[1]),
                v3(pb[0], b.floor, pb[1]),
                v3(pa[0], b.floor, pa[1]),
                Some(ins(a, c)),
            );
            let row = ((0.5 * (w[0] + w[1])) * rows as f64).floor() as i64;
            let wc = if rows > 1 && (row + k as i64) % 3 != 0 {
                mix(
                    wall_c,
                    pal.core[(hash(k as i64 * 31 + i as i64, row + 5)
                        * pal.core.len() as f32) as usize
                        % pal.core.len()],
                    0.75,
                )
            } else {
                wall_c
            };
            bld.colour = shade(wc, 0.97 + 0.06 * hash(k as i64, i as i64));
            bld.quad(
                v3(pa[0], b.floor, pa[1]),
                v3(pb[0], b.floor, pb[1]),
                v3(pb[0], top(pb), pb[1]),
                v3(pa[0], top(pa), pa[1]),
                Some(ins(a, c)),
            );
        }
        if rows > 1 {
            // Pilasters at the party walls (a shade darker, standing 5 cm proud).
            let o = outw(a, c);
            let dir = [(c[0] - a[0]) / wall_len, (c[1] - a[1]) / wall_len];
            bld.colour = shade(wall_c, 0.8);
            for q in 1..rows {
                let m = lerp2(a, c, q as f64 / rows as f64);
                let (p0, p1) = (
                    [
                        m[0] - 0.2 * dir[0] + 0.05 * o[0],
                        m[1] - 0.2 * dir[1] + 0.05 * o[1],
                    ],
                    [
                        m[0] + 0.2 * dir[0] + 0.05 * o[0],
                        m[1] + 0.2 * dir[1] + 0.05 * o[1],
                    ],
                );
                bld.quad(
                    v3(p0[0], b.floor, p0[1]),
                    v3(p1[0], b.floor, p1[1]),
                    v3(p1[0], top(m) - 0.05, p1[1]),
                    v3(p0[0], top(m) - 0.05, p0[1]),
                    Some(ins(a, c)),
                );
            }
        }
        // Windows (with shutters) on each storey, a door in the middle of the longest side.
        let len = dist(a, c);
        let nw = (len / 3.2).floor() as usize;
        if nw == 0 {
            continue;
        }
        let dir = [(c[0] - a[0]) / len, (c[1] - a[1]) / len];
        let o = outw(a, c);
        let face = |u: f64, y0: f64, y1: f64, hw: f64, off: f64, bld: &mut MeshBuilder| {
            let m = [
                a[0] + u * dir[0] + off * o[0],
                a[1] + u * dir[1] + off * o[1],
            ];
            let (p, q) = (
                [m[0] - hw * dir[0], m[1] - hw * dir[1]],
                [m[0] + hw * dir[0], m[1] + hw * dir[1]],
            );
            bld.quad(
                v3(p[0], y0, p[1]),
                v3(q[0], y0, q[1]),
                v3(q[0], y1, q[1]),
                v3(p[0], y1, p[1]),
                Some(ins(a, c)),
            );
        };
        for s in 0..storeys {
            let y0 = b.floor + 0.95 + storey_h * s as f64;
            if y0 + win_h + 0.05 > eave - 0.15 {
                break;
            }
            if station && s == 0 && len > 0.7 * long_len {
                // Three round-arched doors, white surrounds.
                for di in 0..3 {
                    let u = len * (di as f64 + 0.5) / 3.0;
                    for (hw, off, col) in [
                        (0.78, 0.03, [0.94, 0.93, 0.89, 1.0]),
                        (0.58, 0.045, [0.30, 0.19, 0.12, 1.0]),
                    ] {
                        bld.colour = col;
                        let spring = b.floor + if tall_station { 2.4 } else { 2.0 };
                        face(u, b.floor, spring, hw, off, bld);
                        let m = [
                            a[0] + u * dir[0] + off * o[0],
                            a[1] + u * dir[1] + off * o[1],
                        ];
                        for q in 0..5 {
                            let (t0, t1) = (
                                std::f64::consts::PI * q as f64 / 5.0,
                                std::f64::consts::PI * (q + 1) as f64 / 5.0,
                            );
                            let pt = |t: f64| {
                                v3(
                                    m[0] + hw * t.cos() * dir[0],
                                    spring + hw * t.sin(),
                                    m[1] + hw * t.cos() * dir[1],
                                )
                            };
                            bld.tri(v3(m[0], spring, m[1]), pt(t0), pt(t1), Some(ins(a, c)));
                        }
                    }
                }
                continue;
            }
            for wi in 0..nw {
                let u = len * (wi as f64 + 0.5) / nw as f64;
                if station {
                    bld.colour = [0.94, 0.93, 0.89, 1.0];
                    face(u, y0 - 0.2, y0 + win_h + 0.2, 0.75, 0.02, bld);
                }
                if s == 0 && i == longest && wi == nw / 2 {
                    bld.colour = DOOR;
                    face(u, b.floor, b.floor + 2.15, 0.5, 0.03, bld);
                    continue;
                }
                // (`low`: the window without its shutters.)
                if !crate::road_view::low_geometry() {
                    bld.colour = SHUTTER;
                    face(u, y0 - 0.05, y0 + win_h + 0.05, 0.6, 0.025, bld);
                }
                bld.colour = WINDOW;
                face(u, y0, y0 + win_h, 0.36, 0.035, bld);
            }
        }
    }
    if b.roof == roof::FLAT || planes.is_empty() {
        // Flat roof and a coping round its edge.
        bld.colour = roof_c;
        for tri in triangulate(&b.pts) {
            let p = tri.map(|j| v3(b.pts[j][0], eave, b.pts[j][1]));
            bld.tri(p[0], p[1], p[2], Some(v3(c2[0], eave - 1.0, c2[1])));
        }
        bld.colour = shade(wall_c, 0.9);
        // (the coping's faces mitred at the corners, and ending on a party wall's line: an
        // unmitred end poked into the neighbour, a face turned inward there)
        let edge_d = |d: f64| -> Vec<f64> {
            (0..n)
                .map(|i| {
                    if is_inner(b.pts[i], b.pts[(i + 1) % n]) {
                        0.0
                    } else {
                        d * ring_s
                    }
                })
                .collect()
        };
        let (outer, inner_r) = (
            offset_edges(&b.pts, &edge_d(0.06)),
            offset_edges(&b.pts, &edge_d(-0.25)),
        );
        for i in 0..n {
            let (a, c) = (b.pts[i], b.pts[(i + 1) % n]);
            if is_inner(a, c) {
                continue;
            }
            let o = outw(a, c);
            let (oa, oc) = (outer[i], outer[(i + 1) % n]);
            let (ia, ic) = (inner_r[i], inner_r[(i + 1) % n]);
            let (y0, y1) = (eave - 0.1, eave + 0.3);
            bld.quad(
                v3(oa[0], y0, oa[1]),
                v3(oc[0], y0, oc[1]),
                v3(oc[0], y1, oc[1]),
                v3(oa[0], y1, oa[1]),
                Some(ins(a, c)),
            );
            bld.quad(
                v3(ia[0], eave, ia[1]),
                v3(ic[0], eave, ic[1]),
                v3(ic[0], y1, ic[1]),
                v3(ia[0], y1, ia[1]),
                Some(v3(c2[0] + 100.0 * o[0], y1, c2[1] + 100.0 * o[1])),
            );
            bld.quad(
                v3(oa[0], y1, oa[1]),
                v3(oc[0], y1, oc[1]),
                v3(ic[0], y1, ic[1]),
                v3(ia[0], y1, ia[1]),
                Some(v3(c2[0], y0, c2[1])),
            );
        }
        return;
    }
    // Pitched roof over the footprint grown by the overhang: each plane over the part of
    // it where that plane is the lowest.
    // (no overhang over a party wall: it stood 0.35 m over the neighbour, its underside
    // seen from beside a lower one with nothing under it - a sliver of back face)
    let ds: Vec<f64> = (0..n)
        .map(|i| {
            if is_inner(b.pts[i], b.pts[(i + 1) % n]) {
                0.0
            } else {
                0.35 * ring_s
            }
        })
        .collect();
    let over = offset_edges(&b.pts, &ds);
    for (pi, p) in planes.iter().enumerate() {
        let mut region = over.clone();
        for (pj, q) in planes.iter().enumerate() {
            if pi != pj && region.len() >= 3 {
                region = clip(&region, [p[0] - q[0], p[1] - q[1], p[2] - q[2]]);
            }
        }
        if region.len() < 3 {
            continue;
        }
        bld.colour = shade(roof_c, 0.95 + 0.1 * hash(k as i64, 50 + pi as i64));
        for tri in triangulate(&region) {
            let v = tri.map(|j| {
                v3(
                    region[j][0],
                    eave + p[0] * region[j][0] + p[1] * region[j][1] + p[2],
                    region[j][1],
                )
            });
            let c = (v[0] + v[1] + v[2]) / 3.0;
            bld.tri(v[0], v[1], v[2], Some(c - Vec3::Y));
        }
    }
    // Eaves: underside from the wall top to the roof edge, and a fascia.
    let fascia = 0.14;
    for i in 0..n {
        let (a, c) = (b.pts[i], b.pts[(i + 1) % n]);
        let (oa, oc) = (over[i], over[(i + 1) % n]);
        if is_inner(a, c) {
            // (no eave on a party wall: it stood inside the taller neighbour, facing into it)
            continue;
        }
        for w in roof_breaks(&planes, a, c).windows(2) {
            let (pa, pb) = (lerp2(a, c, w[0]), lerp2(a, c, w[1]));
            let (qa, qb) = (lerp2(oa, oc, w[0]), lerp2(oa, oc, w[1]));
            let (ya, yb) = (top(qa) - fascia, top(qb) - fascia);
            bld.colour = shade(roof_c, 0.6);
            bld.quad(
                v3(pa[0], top(pa), pa[1]),
                v3(pb[0], top(pb), pb[1]),
                v3(qb[0], yb, qb[1]),
                v3(qa[0], ya, qa[1]),
                Some(v3(c2[0], eave + 50.0, c2[1])),
            );
            bld.colour = shade(roof_c, 0.8);
            bld.quad(
                v3(qa[0], ya, qa[1]),
                v3(qb[0], yb, qb[1]),
                v3(qb[0], yb + fascia, qb[1]),
                v3(qa[0], ya + fascia, qa[1]),
                Some(ins(a, c)),
            );
        }
    }
}

pub(crate) fn dist(a: P2, b: P2) -> f64 {
    (a[0] - b[0]).hypot(a[1] - b[1])
}

/// A ruin: thick stone walls with broken, uneven tops (a slow wave along the perimeter
/// plus rubble noise, a few gaps down to the foundations), no roof.
fn ruin(bld: &mut MeshBuilder, b: &Building, k: usize) {
    let stone = rgb(b.wall_rgb);
    let inner = offset(&b.pts, -0.45);
    let n = b.pts.len();
    let phase = 6.28 * hash(k as i64, 991) as f64;
    let mut along = 0.0;
    let top_at = |u: f64, j: i64| {
        let r = hash(k as i64 * 131 + j, 17) as f64;
        let h = if r < 0.08 {
            0.2
        } else {
            0.62 + 0.3 * (u * 0.33 + phase).sin() + 0.16 * (r - 0.5)
        };
        b.floor + b.height * h.clamp(0.15, 1.0)
    };
    let mut j = 0i64;
    for i in 0..n {
        let (a, c) = (b.pts[i], b.pts[(i + 1) % n]);
        let (ia, ic) = (inner[i], inner[(i + 1) % n]);
        let len = dist(a, c);
        let pieces = (len / 1.2).ceil().max(1.0) as usize;
        let o = out_normal(a, c);
        // Corners share their height so the walls meet.
        let mut prev = top_at(along, j);
        for m in 0..pieces {
            let (t0, t1) = (m as f64 / pieces as f64, (m + 1) as f64 / pieces as f64);
            j += 1;
            let y1b = top_at(along + len * t1, j);
            let y1a = prev;
            prev = y1b;
            let (pa, pb, qa, qb) = (
                lerp2(a, c, t0),
                lerp2(a, c, t1),
                lerp2(ia, ic, t0),
                lerp2(ia, ic, t1),
            );
            let y0 = b.foot - 0.3;
            let midc = [0.5 * (pa[0] + qb[0]), 0.5 * (pa[1] + qb[1])];
            let r = hash(k as i64, j) as f32;
            bld.colour = shade(stone, 0.92 + 0.12 * r);
            bld.quad(
                v3(pa[0], y0, pa[1]),
                v3(pb[0], y0, pb[1]),
                v3(pb[0], y1b, pb[1]),
                v3(pa[0], y1a, pa[1]),
                Some(v3(midc[0] - o[0], b.floor, midc[1] - o[1])),
            );
            bld.quad(
                v3(qa[0], b.floor - 0.2, qa[1]),
                v3(qb[0], b.floor - 0.2, qb[1]),
                v3(qb[0], y1b, qb[1]),
                v3(qa[0], y1a, qa[1]),
                Some(v3(midc[0] + o[0], b.floor, midc[1] + o[1])),
            );
            bld.colour = shade(stone, 1.08);
            bld.quad(
                v3(pa[0], y1a, pa[1]),
                v3(pb[0], y1b, pb[1]),
                v3(qb[0], y1b, qb[1]),
                v3(qa[0], y1a, qa[1]),
                Some(v3(midc[0], y1a.min(y1b) - 1.0, midc[1])),
            );
        }
        along += len;
    }
}

/// An open shelter: a flat roof slab on posts.
fn shelter(bld: &mut MeshBuilder, b: &Building, t: &SceneTerrain, sink: &dyn Fn(f64, f64) -> f64) {
    let eave = b.floor + b.height;
    let slab = b.roof_h.max(0.15);
    let over = offset(&b.pts, 0.3);
    let c2 = centroid(&b.pts);
    bld.colour = rgb(b.wall_rgb);
    for p in shelter_posts(b) {
        let g = t.height_at(p[0], p[1]);
        let foot = g - 0.2 - sink(p[0], p[1]);
        cylinder(
            bld,
            v3(p[0], foot, p[1]),
            Vec3::Y,
            (eave - foot) as f32,
            0.14,
            6,
        );
    }
    let roof_c = rgb(b.roof_rgb);
    let tris = triangulate(&over);
    bld.colour = roof_c;
    for tri in &tris {
        let v = tri.map(|j| v3(over[j][0], eave + slab, over[j][1]));
        bld.tri(v[0], v[1], v[2], Some(v3(c2[0], eave - 5.0, c2[1])));
    }
    bld.colour = shade(roof_c, 0.55);
    for tri in &tris {
        let v = tri.map(|j| v3(over[j][0], eave, over[j][1]));
        bld.tri(v[0], v[1], v[2], Some(v3(c2[0], eave + 5.0, c2[1])));
    }
    bld.colour = shade(rgb(b.wall_rgb), 1.1);
    let n = over.len();
    for i in 0..n {
        let (a, c) = (over[i], over[(i + 1) % n]);
        bld.quad(
            v3(a[0], eave, a[1]),
            v3(c[0], eave, c[1]),
            v3(c[0], eave + slab, c[1]),
            v3(a[0], eave + slab, a[1]),
            Some(v3(c2[0], eave, c2[1])),
        );
    }
}

// ---------------------------------------------------------------------------------------
// Walls
// ---------------------------------------------------------------------------------------

/// Stone tones of a masonry face (sRGB): warm limestone, grey, ochre.
const STONES: [[f32; 4]; 3] = [
    [0.70, 0.65, 0.56, 1.0],
    [0.65, 0.63, 0.58, 1.0],
    [0.71, 0.64, 0.52, 1.0],
];
/// The top course of a masonry face (greyer, a little darker).
const CAP_STONE: [f32; 4] = [0.60, 0.59, 0.56, 1.0];
/// The railway's masonry (`wall::RAIL`: a bridge's abutment and wing walls along a road
/// under it): grey-beige limestone, a little greyer than the village's walls, like the
/// abutments of its girder and street decks (`structures_view::ABUTMENT`; red-brown brick
/// only on the arch viaducts: a 5 m brick wall closing the view under the street deck at
/// Via Nazario Sauro was the one brick wall in the village), the top course a lighter
/// stone.
const RAIL_STONES: [[f32; 4]; 3] = [
    [0.67, 0.63, 0.56, 1.0],
    [0.63, 0.61, 0.57, 1.0],
    [0.69, 0.64, 0.55, 1.0],
];
const RAIL_CAP_STONE: [f32; 4] = [0.76, 0.74, 0.69, 1.0];
/// Masonry course height [m] (each course 0.42-0.58 m) and block length [m].
const COURSE: f64 = 0.5;
const BLOCK: f64 = 1.5;

/// A masonry face over a wall segment: coursed blocks in nearby stone tones, staggered
/// joints (all from a hash of the wall, the course and the block, so a wall looks the same
/// on every build), a greyer top course, and darker damp stone near the foot. `a`, `b`:
/// the face's ends; `u0`, `u1`: their distance along the wall [m]; `foot`, `top`: heights
/// at the ends; `out`: a point behind the face (the wall's middle); `rail`: the railway's
/// stone (`RAIL_STONES`).
#[allow(clippy::too_many_arguments)]
fn masonry(
    bld: &mut MeshBuilder,
    seed: i64,
    a: P2,
    b: P2,
    u0: f64,
    u1: f64,
    foot: [f64; 2],
    top: [f64; 2],
    out: Vec3,
    rail: bool,
) {
    let (stones, cap_stone) = if rail {
        (&RAIL_STONES, RAIL_CAP_STONE)
    } else {
        (&STONES, CAP_STONE)
    };
    let len = u1 - u0;
    if len < 1e-3 {
        return;
    }
    let at = |u: f64, v: f64, cap: bool| {
        // (u along the wall, v above the foot line; at most the top, or the cap's foot.)
        let t = ((u - u0) / len).clamp(0.0, 1.0);
        let (f, tp) = (
            foot[0] + t * (foot[1] - foot[0]),
            top[0] + t * (top[1] - top[0]),
        );
        let cap_h = 0.32f64.min(0.3 * (tp - f).max(0.0));
        let y = if cap {
            (tp - cap_h).max(f)
        } else {
            (f + v).min(tp - cap_h).max(f)
        };
        (
            v3(a[0] + t * (b[0] - a[0]), y, a[1] + t * (b[1] - a[1])),
            y - f,
        )
    };
    let damp = |h: f64| (0.74 + 0.26 * (h / 0.9).clamp(0.0, 1.0)) as f32;
    let tint = |c: [f32; 4], h: f64| {
        let k = damp(h);
        // (Damp stone: darker and a touch greener.)
        [c[0] * k * 0.98, c[1] * k, c[2] * k * 0.97, 1.0]
    };
    let hmax = (top[0] - foot[0]).max(top[1] - foot[1]);
    let mut v = 0.0;
    let mut course = 0i64;
    while v < hmax {
        let ch = COURSE * (0.84 + 0.32 * hash(seed + course, 7) as f64);
        // Blocks of this course: joints from the course's own stagger.
        let shift = BLOCK * hash(seed, course) as f64;
        // (One block early: a joint wandering right of `u0` leaves no gap.)
        let mut j = ((u0 - shift) / BLOCK).floor() as i64 - 1;
        loop {
            let (ja, jb) = (shift + j as f64 * BLOCK, shift + (j + 1) as f64 * BLOCK);
            // (Joints wander a little per block.)
            let wob = |k: i64| BLOCK * 0.35 * (hash(seed + course * 131, k) as f64 - 0.5);
            let (ba, bb) = ((ja + wob(j)).max(u0), (jb + wob(j + 1)).min(u1));
            if ba >= u1 {
                break;
            }
            if bb > ba + 0.02 {
                let (p0, h0) = at(ba, v, false);
                let (p1, h1) = at(bb, v, false);
                let (p2, h2) = at(bb, v + ch, false);
                let (p3, h3) = at(ba, v + ch, false);
                if (p3.y - p0.y) > 0.01 || (p2.y - p1.y) > 0.01 {
                    let r = hash(seed * 7 + course, j);
                    let base = stones[(r * 3.0) as usize % 3];
                    let c = shade(base, 0.95 + 0.08 * hash(j, seed + course * 17));
                    let n0 = bld.pos.len();
                    bld.quad(p0, p1, p2, p3, Some(out));
                    let hs = [h0, h1, h2, h3];
                    let ps = [p0, p1, p2, p3];
                    for k in n0..bld.pos.len() {
                        let q = Vec3::from(bld.pos[k]);
                        let i = (0..4)
                            .min_by(|&x, &y| {
                                q.distance_squared(ps[x])
                                    .total_cmp(&q.distance_squared(ps[y]))
                            })
                            .unwrap_or(0);
                        bld.col[k] = tint(c, hs[i]);
                    }
                }
            }
            j += 1;
        }
        v += ch;
        course += 1;
    }
    // The top course: one grey band of cap stones (joints every block).
    let mut j = (u0 / BLOCK).floor() as i64;
    while (j as f64) * BLOCK < u1 {
        let (ba, bb) = ((j as f64 * BLOCK).max(u0), ((j + 1) as f64 * BLOCK).min(u1));
        if bb > ba + 0.02 {
            let (p0, _) = at(ba, 0.0, true);
            let (p1, _) = at(bb, 0.0, true);
            let tp = |p: Vec3, u: f64| {
                let t = ((u - u0) / len).clamp(0.0, 1.0);
                p.with_y((top[0] + t * (top[1] - top[0])) as f32)
            };
            bld.colour = shade(cap_stone, 0.95 + 0.08 * hash(j, seed + 999));
            bld.quad(p0, p1, tp(p1, bb), tp(p0, ba), Some(out));
        }
        j += 1;
    }
}

/// How far a wall's faces may reach under its foot to meet lower ground beside it [m].
const WALL_SINK: f64 = 1.5;

/// The bottom of wall `w`'s faces on segment `i` (both ends): 0.3 m under its foot or under
/// the lowest level beside either face along the segment (sampled every metre, 0.15 m off
/// the faces; the ground, a road's formation or a deck), whichever is lower, but at most
/// `WALL_SINK` under the foot (a parapet's outer face over a valley stays at its deck). The
/// faces stopped 0.3 m under the foot line between the baked points, and on uneven or
/// sloping ground a slot of sky showed under free and retaining walls (test
/// `walls_stand_in_the_ground`).
/// The lowest level 0.3 m past end point `i` (first or last) of wall `w`, at either face
/// and the middle (ground, formation or deck: the level near the wall's foot).
pub(crate) fn end_ground(t: &SceneTerrain, w: &Wall, i: usize) -> f64 {
    use m7_physics::Terrain;
    let n = w.pts.len();
    let j = if i == 0 { 1 } else { n - 2 };
    let (p, q) = (w.pts[i], w.pts[j]);
    let l = dist(p, q).max(1e-9);
    let u = [(p[0] - q[0]) / l, (p[1] - q[1]) / l];
    let nr = [-u[1], u[0]];
    let h = 0.5 * w.thick;
    [-h, 0.0, h]
        .iter()
        .map(|&o| {
            t.height_near(
                p[0] + 0.3 * u[0] + o * nr[0],
                p[1] + 0.3 * u[1] + o * nr[1],
                w.foot[i] + 0.3,
            )
        })
        .fold(f64::INFINITY, f64::min)
}

pub(crate) fn wall_bottom(t: &SceneTerrain, w: &Wall, i: usize) -> (f64, f64) {
    use m7_physics::Terrain;
    let (a, b) = (w.pts[i], w.pts[i + 1]);
    let l = dist(a, b);
    let h = 0.5 * w.thick;
    let nrm = if l > 1e-9 {
        [-(b[1] - a[1]) / l, (b[0] - a[0]) / l]
    } else {
        [0.0, 0.0]
    };
    let m = l.ceil().max(1.0) as usize;
    let mut low = [w.foot[i], w.foot[i + 1]];
    for j in 0..=m {
        let f = j as f64 / m as f64;
        let p = lerp2(a, b, f);
        let foot = w.foot[i] + f * (w.foot[i + 1] - w.foot[i]);
        for sd in [-1.0, 1.0] {
            let g = t.height_near(
                p[0] + sd * (h + 0.15) * nrm[0],
                p[1] + sd * (h + 0.15) * nrm[1],
                foot + 0.3,
            );
            if g < foot && g > foot - WALL_SINK {
                low = [low[0].min(g), low[1].min(g)];
            }
        }
    }
    (low[0].min(w.foot[i]) - 0.3, low[1].min(w.foot[i + 1]) - 0.3)
}

/// The drawn top of wall `w` at its point `i`.

/// `sink`: as `spawn_scenery`'s (the foot lowered by its deepest along each segment).
pub(crate) fn wall_mesh(
    tiles: &mut Tiles,
    t: &SceneTerrain,
    w: &Wall,
    sink: &dyn Fn(f64, f64) -> f64,
) {
    let (face, cap) = match w.kind {
        wall::FREE => ([0.70, 0.64, 0.55, 1.0], [0.80, 0.78, 0.73, 1.0]),
        wall::RETAINING => ([0.62, 0.58, 0.52, 1.0], [0.70, 0.69, 0.66, 1.0]),
        wall::RAIL => ([0.64, 0.43, 0.32, 1.0], [0.80, 0.73, 0.60, 1.0]),
        wall::TERRACE => ([0.64, 0.60, 0.52, 1.0], [0.68, 0.64, 0.56, 1.0]),
        wall::PARAPET => ([0.80, 0.77, 0.69, 1.0], [0.86, 0.84, 0.78, 1.0]),
        wall::BOARDWALK => ([0.50, 0.41, 0.31, 1.0], [0.64, 0.54, 0.41, 1.0]),
        wall::RENDERED => ([0.93, 0.92, 0.88, 1.0], [0.95, 0.94, 0.91, 1.0]),
        _ => ([0.74, 0.73, 0.70, 1.0], [0.82, 0.81, 0.78, 1.0]),
    };
    let n = w.pts.len();
    let h = 0.5 * w.thick;
    // Mitred side normals per point.
    let nrm: Vec<P2> = (0..n)
        .map(|i| {
            let (a, b) = (w.pts[i.saturating_sub(1)], w.pts[(i + 1).min(n - 1)]);
            let l = dist(a, b).max(1e-9);
            [-(b[1] - a[1]) / l, (b[0] - a[0]) / l]
        })
        .collect();
    let side = |i: usize, s: f64| {
        [
            w.pts[i][0] + s * h * nrm[i][0],
            w.pts[i][1] + s * h * nrm[i][1],
        ]
    };
    // Masonry (not on `low`, not on short posts and bollards): on both faces of a free
    // wall, on the open face of a retaining wall (the other is against the earth).
    let stone = !crate::road_view::low_geometry()
        && matches!(
            w.kind,
            wall::FREE | wall::RETAINING | wall::RAIL | wall::TERRACE | wall::PARAPET
        )
        && w.thick >= 0.2;
    let seed = (w.pts[0][0] * 10.0) as i64 * 7919 + (w.pts[0][1] * 10.0) as i64;
    let mut u = 0.0;
    for i in 0..n - 1 {
        let (y0a, y0b) = wall_bottom(t, w, i);
        let deepest = along(&w.pts[i..i + 2], false)
            .map(|p| sink(p[0], p[1]))
            .fold(0.0, f64::max);
        let (y0a, y0b) = (y0a - deepest, y0b - deepest);
        let (y1a, y1b) = (w.top[i], w.top[i + 1]);
        let mid = v3(
            0.5 * (w.pts[i][0] + w.pts[i + 1][0]),
            0.5 * (y0a + y1a),
            0.5 * (w.pts[i][1] + w.pts[i + 1][1]),
        );
        let jit = hash(i as i64, (w.pts[0][0] * 10.0) as i64);
        let seg = dist(w.pts[i], w.pts[i + 1]);
        for s in [-1.0, 1.0] {
            let (a, b) = (side(i, s), side(i + 1, s));
            // (A retaining wall's earth side: the ground 1 m off it stands near its top.)
            let earth = wall::holds_ground(w.kind) && {
                let c = [
                    0.5 * (a[0] + b[0]) + s * 1.0 * nrm[i][0],
                    0.5 * (a[1] + b[1]) + s * 1.0 * nrm[i][1],
                ];
                t.ground_at(c[0], c[1]) > 0.5 * (y1a + y1b) - 0.6
            };
            let (a, b) = if stone && !earth && seg > 0.05 {
                masonry(
                    tiles.at(w.pts[i][0], w.pts[i][1], LAYER_MASONRY),
                    seed,
                    a,
                    b,
                    u,
                    u + seg,
                    [y0a, y0b],
                    [y1a, y1b],
                    mid,
                    w.kind == wall::RAIL,
                );
                let k = s * (h - 0.02).max(0.0) / h.max(1e-9);
                (side(i, k), side(i + 1, k))
            } else {
                (a, b)
            };
            let bld = tiles.at(w.pts[i][0], w.pts[i][1], LAYER_WALLS);
            bld.colour = shade(face, 0.94 + 0.1 * jit);
            bld.quad(
                v3(a[0], y0a, a[1]),
                v3(b[0], y0b, b[1]),
                v3(b[0], y1b, b[1]),
                v3(a[0], y1a, a[1]),
                Some(mid),
            );
        }
        u += seg;
        let bld = tiles.at(w.pts[i][0], w.pts[i][1], LAYER_WALLS);
        bld.colour = cap;
        if crate::road_view::low_geometry() {
            // (`low`: a flat top instead of the coping.)
            let (la, lb, ra, rb) = (
                side(i, -1.0),
                side(i + 1, -1.0),
                side(i, 1.0),
                side(i + 1, 1.0),
            );
            bld.quad(
                v3(la[0], y1a, la[1]),
                v3(lb[0], y1b, lb[1]),
                v3(rb[0], y1b, rb[1]),
                v3(ra[0], y1a, ra[1]),
                Some(mid),
            );
        } else {
            // Cap: a coping slightly wider than the wall.
            let (la, lb, ra, rb) = (
                side(i, -1.25),
                side(i + 1, -1.25),
                side(i, 1.25),
                side(i + 1, 1.25),
            );
            let c = 0.08;
            bld.quad(
                v3(la[0], y1a + c, la[1]),
                v3(lb[0], y1b + c, lb[1]),
                v3(rb[0], y1b + c, rb[1]),
                v3(ra[0], y1a + c, ra[1]),
                Some(mid),
            );
            for (a, b) in [(la, lb), (ra, rb)] {
                bld.quad(
                    v3(a[0], y1a, a[1]),
                    v3(b[0], y1b, b[1]),
                    v3(b[0], y1b + c, b[1]),
                    v3(a[0], y1a + c, a[1]),
                    Some(mid),
                );
            }
            // (the coping's underside past both faces: from under the top, e.g. a camera
            // on the road below a tall wall, the cap showed its back through the slot)
            for s in [-1.0, 1.0] {
                let (a, b, e, f) = (
                    side(i, s),
                    side(i + 1, s),
                    side(i + 1, 1.25 * s),
                    side(i, 1.25 * s),
                );
                let above = v3(
                    0.5 * (a[0] + e[0]),
                    0.5 * (y1a + y1b) + 1.0,
                    0.5 * (a[1] + e[1]),
                );
                bld.quad(
                    v3(a[0], y1a, a[1]),
                    v3(b[0], y1b, b[1]),
                    v3(e[0], y1b, e[1]),
                    v3(f[0], y1a, f[1]),
                    Some(above),
                );
            }
        }
        if w.kind == wall::HEADWALL && i == (n - 1) / 2 {
            // Dark pipe mouth on both faces.
            bld.colour = [0.08, 0.08, 0.08, 1.0];
            let p = w.pts[i];
            let d = [w.pts[i + 1][0] - p[0], w.pts[i + 1][1] - p[1]];
            let l = d[0].hypot(d[1]).max(1e-9);
            let u = Vec3::new((d[0] / l) as f32, 0.0, (d[1] / l) as f32);
            for s in [-1.0, 1.0] {
                let o = side(i, s * 1.06);
                let centre = v3(o[0], w.foot[i] + 0.55, o[1]);
                let ring: Vec<Vec3> = (0..8)
                    .map(|k| {
                        centre
                            + (u * (k as f32 * 0.785).cos() + Vec3::Y * (k as f32 * 0.785).sin())
                                * 0.45
                    })
                    .collect();
                for k in 0..8 {
                    bld.tri(centre, ring[k], ring[(k + 1) % 8], Some(mid));
                }
            }
        }
    }
    // End faces.
    for i in [0, n - 1] {
        let bld = tiles.at(w.pts[i][0], w.pts[i][1], LAYER_WALLS);
        bld.colour = shade(face, 0.9);
        let (a, b) = (side(i, -1.0), side(i, 1.0));
        let j = if i == 0 { 1 } else { n - 2 };
        let inner = v3(w.pts[j][0], 0.5 * (w.foot[i] + w.top[i]), w.pts[j][1]);
        let y0 = if i == 0 {
            wall_bottom(t, w, 0).0
        } else {
            wall_bottom(t, w, n - 2).1
        };
        // (and 0.3 m under the ground just past the end on either side: a wall ending at a
        // drop, e.g. under a guard rail's start, left a slot of sky under its end face)
        let y0 = y0.min(end_ground(t, w, i) - 0.3).max(w.foot[i] - WALL_SINK);
        bld.quad(
            v3(a[0], y0, a[1]),
            v3(b[0], y0, b[1]),
            v3(b[0], w.top[i], b[1]),
            v3(a[0], w.top[i], a[1]),
            Some(inner),
        );
    }
}

/// A kerbed pavement: paving slab between kerbstone strips along both long edges, its
/// faces down to the foot, end faces.
/// A metal railing (`wall::RAILING`): square posts about every 2 m and two flat rails,
/// the top one at `top`, the other halfway down to `foot`; open between them.
fn railing_mesh(tiles: &mut Tiles, w: &Wall) {
    const METAL: [f32; 4] = [0.20, 0.22, 0.21, 1.0];
    let n = w.pts.len();
    for i in 0..n.saturating_sub(1) {
        let (a, b) = (w.pts[i], w.pts[i + 1]);
        let l = dist(a, b);
        if l < 1e-6 {
            continue;
        }
        let bld = tiles.at(a[0], a[1], LAYER_WALLS);
        bld.colour = METAL;
        let rot = Quat::from_rotation_y(-((b[1] - a[1]).atan2(b[0] - a[0])) as f32);
        let y = |f: f64, v: &[f64]| v[i] + f * (v[i + 1] - v[i]);
        let posts = (l / 2.0).ceil().max(1.0) as usize;
        for k in 0..=posts {
            if k == posts && i + 2 < n {
                continue;
            }
            let f = k as f64 / posts as f64;
            let p = lerp2(a, b, f);
            let (y0, y1) = (y(f, &w.foot), y(f, &w.top));
            bld.cuboid(v3(p[0], 0.5 * (y0 + y1), p[1]), Vec3::new(0.03, (0.5 * (y1 - y0)) as f32, 0.03), rot);
        }
        for r in [0.0, 0.5] {
            let m = lerp2(a, b, 0.5);
            let (y0, y1) = (y(0.5, &w.foot), y(0.5, &w.top));
            let yr = y1 - r * (y1 - y0) - 0.03;
            let slope = Quat::from_rotation_z(((y(1.0, &w.top) - y(0.0, &w.top)) / l).atan() as f32);
            bld.cuboid(v3(m[0], yr, m[1]), Vec3::new((0.5 * l) as f32 + 0.02, 0.03, 0.02), rot * slope);
        }
    }
}

fn kerb_mesh(tiles: &mut Tiles, w: &Wall) {
    const KERBSTONE: [f32; 4] = [0.80, 0.79, 0.76, 1.0];
    const PAVING: [f32; 4] = [0.60, 0.57, 0.54, 1.0];
    const FACE: [f32; 4] = [0.70, 0.69, 0.66, 1.0];
    let n = w.pts.len();
    if n < 2 {
        return;
    }
    let h = 0.5 * w.thick;
    let nrm: Vec<P2> = (0..n)
        .map(|i| {
            let (a, b) = (w.pts[i.saturating_sub(1)], w.pts[(i + 1).min(n - 1)]);
            let l = dist(a, b).max(1e-9);
            [-(b[1] - a[1]) / l, (b[0] - a[0]) / l]
        })
        .collect();
    let at = |i: usize, o: f64| [w.pts[i][0] + o * nrm[i][0], w.pts[i][1] + o * nrm[i][1]];
    let stone = 0.15f64.min(0.3 * h);
    for i in 0..n - 1 {
        let bld = tiles.at(w.pts[i][0], w.pts[i][1], LAYER_WALLS);
        let (ya, yb) = (w.top[i], w.top[i + 1]);
        let below = v3(
            0.5 * (w.pts[i][0] + w.pts[i + 1][0]),
            0.5 * (ya + yb) - 5.0,
            0.5 * (w.pts[i][1] + w.pts[i + 1][1]),
        );
        let jit = hash(i as i64, (w.pts[0][0] * 10.0) as i64);
        for (o0, o1, c) in [
            (-h, -h + stone, KERBSTONE),
            (-h + stone, h - stone, shade(PAVING, 0.96 + 0.08 * jit)),
            (h - stone, h, KERBSTONE),
        ] {
            let (p, q, r, s) = (at(i, o0), at(i + 1, o0), at(i + 1, o1), at(i, o1));
            bld.colour = c;
            bld.quad(
                v3(p[0], ya, p[1]),
                v3(q[0], yb, q[1]),
                v3(r[0], yb, r[1]),
                v3(s[0], ya, s[1]),
                Some(below),
            );
        }
        let mid = v3(
            0.5 * (w.pts[i][0] + w.pts[i + 1][0]),
            0.5 * (ya + yb) - 0.1,
            0.5 * (w.pts[i][1] + w.pts[i + 1][1]),
        );
        bld.colour = FACE;
        for o in [-h, h] {
            let (p, q) = (at(i, o), at(i + 1, o));
            bld.quad(
                v3(p[0], w.foot[i], p[1]),
                v3(q[0], w.foot[i + 1], q[1]),
                v3(q[0], yb, q[1]),
                v3(p[0], ya, p[1]),
                Some(mid),
            );
        }
    }
    for i in [0, n - 1] {
        let bld = tiles.at(w.pts[i][0], w.pts[i][1], LAYER_WALLS);
        bld.colour = shade(FACE, 0.9);
        let (a, b) = (at(i, -h), at(i, h));
        let j = if i == 0 { 1 } else { n - 2 };
        let inner = v3(w.pts[j][0], w.top[i] - 0.1, w.pts[j][1]);
        bld.quad(
            v3(a[0], w.foot[i], a[1]),
            v3(b[0], w.foot[i], b[1]),
            v3(b[0], w.top[i], b[1]),
            v3(a[0], w.top[i], a[1]),
            Some(inner),
        );
    }
}

// ---------------------------------------------------------------------------------------
// Sign lettering: a 5 x 7 pixel font (capitals, digits, ' - . %), runs of pixels as quads
// ---------------------------------------------------------------------------------------

/// Rows top to bottom, bit 4 = leftmost pixel.
pub(crate) fn glyph(c: char) -> Option<[u8; 7]> {
    let c = match c {
        'à' | 'á' | 'À' => 'A',
        'è' | 'é' | 'È' | 'É' => 'E',
        'ì' | 'í' => 'I',
        'ò' | 'ó' => 'O',
        'ù' | 'ú' | 'Ù' => 'U',
        c => c.to_ascii_uppercase(),
    };
    Some(match c {
        'A' => [0x0E, 0x11, 0x11, 0x1F, 0x11, 0x11, 0x11],
        'B' => [0x1E, 0x11, 0x11, 0x1E, 0x11, 0x11, 0x1E],
        'C' => [0x0E, 0x11, 0x10, 0x10, 0x10, 0x11, 0x0E],
        'D' => [0x1E, 0x11, 0x11, 0x11, 0x11, 0x11, 0x1E],
        'E' => [0x1F, 0x10, 0x10, 0x1E, 0x10, 0x10, 0x1F],
        'F' => [0x1F, 0x10, 0x10, 0x1E, 0x10, 0x10, 0x10],
        'G' => [0x0E, 0x11, 0x10, 0x17, 0x11, 0x11, 0x0F],
        'H' => [0x11, 0x11, 0x11, 0x1F, 0x11, 0x11, 0x11],
        'I' => [0x0E, 0x04, 0x04, 0x04, 0x04, 0x04, 0x0E],
        'J' => [0x07, 0x02, 0x02, 0x02, 0x02, 0x12, 0x0C],
        'K' => [0x11, 0x12, 0x14, 0x18, 0x14, 0x12, 0x11],
        'L' => [0x10, 0x10, 0x10, 0x10, 0x10, 0x10, 0x1F],
        'M' => [0x11, 0x1B, 0x15, 0x15, 0x11, 0x11, 0x11],
        'N' => [0x11, 0x11, 0x19, 0x15, 0x13, 0x11, 0x11],
        'O' => [0x0E, 0x11, 0x11, 0x11, 0x11, 0x11, 0x0E],
        'P' => [0x1E, 0x11, 0x11, 0x1E, 0x10, 0x10, 0x10],
        'Q' => [0x0E, 0x11, 0x11, 0x11, 0x15, 0x12, 0x0D],
        'R' => [0x1E, 0x11, 0x11, 0x1E, 0x14, 0x12, 0x11],
        'S' => [0x0F, 0x10, 0x10, 0x0E, 0x01, 0x01, 0x1E],
        'T' => [0x1F, 0x04, 0x04, 0x04, 0x04, 0x04, 0x04],
        'U' => [0x11, 0x11, 0x11, 0x11, 0x11, 0x11, 0x0E],
        'V' => [0x11, 0x11, 0x11, 0x11, 0x11, 0x0A, 0x04],
        'W' => [0x11, 0x11, 0x11, 0x15, 0x15, 0x15, 0x0A],
        'X' => [0x11, 0x11, 0x0A, 0x04, 0x0A, 0x11, 0x11],
        'Y' => [0x11, 0x11, 0x0A, 0x04, 0x04, 0x04, 0x04],
        'Z' => [0x1F, 0x01, 0x02, 0x04, 0x08, 0x10, 0x1F],
        '0' => [0x0E, 0x11, 0x13, 0x15, 0x19, 0x11, 0x0E],
        '1' => [0x04, 0x0C, 0x04, 0x04, 0x04, 0x04, 0x0E],
        '2' => [0x0E, 0x11, 0x01, 0x02, 0x04, 0x08, 0x1F],
        '3' => [0x1F, 0x02, 0x04, 0x02, 0x01, 0x11, 0x0E],
        '4' => [0x02, 0x06, 0x0A, 0x12, 0x1F, 0x02, 0x02],
        '5' => [0x1F, 0x10, 0x1E, 0x01, 0x01, 0x11, 0x0E],
        '6' => [0x06, 0x08, 0x10, 0x1E, 0x11, 0x11, 0x0E],
        '7' => [0x1F, 0x01, 0x02, 0x04, 0x08, 0x08, 0x08],
        '8' => [0x0E, 0x11, 0x11, 0x0E, 0x11, 0x11, 0x0E],
        '9' => [0x0E, 0x11, 0x11, 0x0F, 0x01, 0x02, 0x0C],
        '\'' | '’' => [0x04, 0x04, 0x08, 0, 0, 0, 0],
        '-' => [0, 0, 0, 0x1F, 0, 0, 0],
        '.' => [0, 0, 0, 0, 0, 0x0C, 0x0C],
        '%' => [0x18, 0x19, 0x02, 0x04, 0x08, 0x13, 0x03],
        _ => return None,
    })
}

/// Width of `s` in font pixels (6 per character, less the last gap).
pub(crate) fn text_cols(s: &str) -> usize {
    (s.chars().count() * 6).saturating_sub(1)
}

/// `s` centred at (`x`, `y`) of the sign plane, pixels `px` m, as quads `ahead` in front.
/// (`plate`'s x runs to the left of someone facing the sign: the text runs along -x.)
fn text(b: &mut MeshBuilder, centre: Vec3, f: Vec3, s: &str, x: f32, y: f32, px: f32, ahead: f32) {
    let x0 = -x - 0.5 * px * text_cols(s) as f32;
    let y0 = y + 3.5 * px;
    for (ci, ch) in s.chars().enumerate() {
        let Some(g) = glyph(ch) else { continue };
        let cx = x0 + (ci * 6) as f32 * px;
        for (row, bits) in g.iter().enumerate() {
            let mut col = 0;
            while col < 5 {
                if bits & (0x10 >> col) == 0 {
                    col += 1;
                    continue;
                }
                let start = col;
                while col < 5 && bits & (0x10 >> col) != 0 {
                    col += 1;
                }
                let (ya, yb) = (y0 - (row + 1) as f32 * px, y0 - row as f32 * px);
                plate(
                    b,
                    centre,
                    f,
                    &rect(-(cx + col as f32 * px), ya, -(cx + start as f32 * px), yb),
                    ahead,
                );
            }
        }
    }
}

// ---------------------------------------------------------------------------------------
// Props (Italian road signs, milestones)
// ---------------------------------------------------------------------------------------

const POLE: [f32; 4] = [0.55, 0.57, 0.60, 1.0];
const BACK: [f32; 4] = [0.50, 0.52, 0.55, 1.0];
const RED: [f32; 4] = [0.80, 0.10, 0.10, 1.0];
const WHITE: [f32; 4] = [0.96, 0.96, 0.94, 1.0];
const BLUE: [f32; 4] = [0.10, 0.30, 0.68, 1.0];
const DARK: [f32; 4] = [0.08, 0.08, 0.09, 1.0];

/// Flat plate in the sign's plane: 2-D outline (right, up) around `centre`, `ahead` metres
/// in front of the plane, facing `f`; filled as a fan from its centre.
fn plate(b: &mut MeshBuilder, centre: Vec3, f: Vec3, outline: &[(f32, f32)], ahead: f32) {
    let right = Vec3::new(-f.z, 0.0, f.x);
    let c = centre + f * ahead;
    let pts: Vec<Vec3> = outline
        .iter()
        .map(|(x, y)| c + right * *x + Vec3::Y * *y)
        .collect();
    let mid = pts.iter().copied().sum::<Vec3>() / pts.len() as f32;
    for k in 0..pts.len() {
        b.tri(mid, pts[k], pts[(k + 1) % pts.len()], Some(c - f));
    }
}

fn ngon(n: usize, r: f32, rot: f32) -> Vec<(f32, f32)> {
    (0..n)
        .map(|k| {
            let a = rot + k as f32 / n as f32 * std::f32::consts::TAU;
            (r * a.cos(), r * a.sin())
        })
        .collect()
}

fn rect(x0: f32, y0: f32, x1: f32, y1: f32) -> Vec<(f32, f32)> {
    vec![(x0, y0), (x1, y0), (x1, y1), (x0, y1)]
}

fn prop_mesh(b: &mut MeshBuilder, p: &Prop, name: Option<&str>) {
    let d = dir_of(p.yaw);
    let f = Vec3::new(d[0] as f32, 0.0, d[1] as f32);
    let base = v3(p.p[0], p.p[1], p.p[2]);
    if p.kind == prop::MILESTONE {
        // Low white stone with a red top and a dark number plate on its face.
        let rot = Quat::from_rotation_y(p.yaw as f32 + std::f32::consts::FRAC_PI_2);
        b.colour = WHITE;
        b.cuboid(base + Vec3::Y * 0.30, Vec3::new(0.16, 0.42, 0.09), rot);
        b.colour = RED;
        b.cuboid(base + Vec3::Y * 0.80, Vec3::new(0.165, 0.08, 0.095), rot);
        b.colour = DARK;
        plate(
            b,
            base + Vec3::Y * 0.48,
            f,
            &rect(-0.09, -0.06, 0.09, 0.06),
            0.095,
        );
        return;
    }
    if matches!(p.kind, prop::TOWN_IN | prop::TOWN_OUT) {
        town_sign(b, base, f, p.kind == prop::TOWN_OUT, name.unwrap_or(""));
        return;
    }
    if p.kind == prop::NAME_SIGN {
        name_sign(b, base, f, name.unwrap_or(""));
        return;
    }
    if p.kind == prop::BOAT {
        boat(b, base, f, p.value);
        return;
    }
    if p.kind == prop::PARASOL {
        // Cafe parasol: a slim pole, a round cream canopy (an eight-sided shallow cone) 2.3 m up.
        b.colour = [0.85, 0.84, 0.80, 1.0];
        cylinder(b, base, Vec3::Y, 2.5, 0.035, 4);
        let (r, y0, y1) = (1.5f32, 2.15f32, 2.6f32);
        let top = base + Vec3::Y * y1;
        let ring: Vec<Vec3> = (0..8).map(|k| {
            let a = k as f32 / 8.0 * std::f32::consts::TAU;
            base + Vec3::new(r * a.cos(), y0, r * a.sin())
        }).collect();
        b.colour = [0.93, 0.89, 0.78, 1.0];
        for k in 0..8 {
            let (q0, q1) = (ring[k], ring[(k + 1) % 8]);
            b.tri(top, q0, q1, Some(base));
            b.tri(top, q1, q0, Some(top + Vec3::Y * 5.0));
        }
        return;
    }
    if p.kind == prop::LAMP {
        // Street lamp: a slim grey pole 8 m, the arm curving out 1.6 m over the road, a flat
        // lamp head under its end.
        let grey = [0.50, 0.51, 0.52, 1.0];
        b.colour = grey;
        cylinder(b, base - Vec3::Y * 0.2, Vec3::Y, 7.9, 0.08, 4);
        let top = base + Vec3::Y * 7.7;
        let elbow = top + f * 0.7 + Vec3::Y * 0.45;
        let end = top + f * 1.7 + Vec3::Y * 0.35;
        cylinder(b, top, (elbow - top).normalize(), (elbow - top).length(), 0.05, 3);
        cylinder(b, elbow, (end - elbow).normalize(), (end - elbow).length(), 0.05, 3);
        let rot = Quat::from_rotation_y(p.yaw as f32);
        b.colour = [0.30, 0.31, 0.32, 1.0];
        b.cuboid(end - Vec3::Y * 0.12, Vec3::new(0.35, 0.08, 0.18), rot);
        b.colour = [0.95, 0.93, 0.85, 1.0];
        b.cuboid(end - Vec3::Y * 0.21, Vec3::new(0.28, 0.02, 0.13), rot);
        return;
    }
    // Pole, then the panel 1.9 m up (centre), back plate in grey.
    let h = 1.9;
    let pole_off = -f * 0.04;
    b.colour = POLE;
    cylinder(
        b,
        base + pole_off - Vec3::Y * 0.2,
        Vec3::Y,
        h + 0.6,
        0.035,
        5,
    );
    let c = base + Vec3::Y * h;
    let back = |b: &mut MeshBuilder, outline: &[(f32, f32)]| {
        b.colour = BACK;
        plate(
            b,
            c,
            -f,
            &outline.iter().map(|(x, y)| (-x, *y)).collect::<Vec<_>>(),
            0.0,
        );
    };
    match p.kind {
        prop::STOP => {
            let o = ngon(8, 0.45, std::f32::consts::PI / 8.0);
            back(b, &o);
            b.colour = WHITE;
            plate(b, c, f, &o, 0.004);
            b.colour = RED;
            plate(b, c, f, &ngon(8, 0.41, std::f32::consts::PI / 8.0), 0.008);
            b.colour = WHITE;
            plate(b, c, f, &rect(-0.27, -0.07, 0.27, 0.07), 0.012);
        }
        prop::GIVE_WAY => {
            // Inverted triangle, red rim, white middle.
            let o = ngon(3, 0.52, -std::f32::consts::FRAC_PI_2);
            back(b, &o);
            b.colour = RED;
            plate(b, c, f, &o, 0.004);
            b.colour = WHITE;
            plate(b, c, f, &ngon(3, 0.30, -std::f32::consts::FRAC_PI_2), 0.008);
        }
        prop::SPEED_LIMIT => {
            let o = ngon(14, 0.32, 0.0);
            back(b, &o);
            b.colour = RED;
            plate(b, c, f, &o, 0.004);
            b.colour = WHITE;
            plate(b, c, f, &ngon(14, 0.24, 0.0), 0.008);
            // The number.
            b.colour = DARK;
            let num = format!("{:.0}", p.value.max(0.0));
            let px = (0.19 / 7.0f32).min(0.36 / text_cols(&num).max(1) as f32);
            text(b, c, f, &num, 0.0, 0.0, px, 0.012);
        }
        _ => {
            // Pedestrian crossing: blue square, white triangle, dark figure.
            let o = rect(-0.30, -0.30, 0.30, 0.30);
            back(b, &o);
            b.colour = BLUE;
            plate(b, c, f, &o, 0.004);
            b.colour = WHITE;
            plate(b, c, f, &ngon(3, 0.24, std::f32::consts::FRAC_PI_2), 0.008);
            b.colour = DARK;
            plate(b, c, f, &rect(-0.025, -0.13, 0.025, 0.04), 0.012);
        }
    }
}

/// Italian town-name sign: a white board with a black rim and the name in black, on two
/// posts; the end sign has the name struck through with a red bar.
fn town_sign(b: &mut MeshBuilder, base: Vec3, f: Vec3, end: bool, name: &str) {
    let cols = text_cols(name).max(1) as f32;
    let px = (0.20 / 7.0f32).min(1.7 / cols);
    let hw = (0.5 * px * cols + 0.14).max(0.55);
    let hh = 0.30;
    let h = 1.9;
    let right = Vec3::new(-f.z, 0.0, f.x);
    b.colour = POLE;
    for sx in [-0.6 * hw, 0.6 * hw] {
        cylinder(
            b,
            base - f * 0.04 + right * sx - Vec3::Y * 0.2,
            Vec3::Y,
            h + hh + 0.2,
            0.035,
            5,
        );
    }
    let c = base + Vec3::Y * h;
    let o = rect(-hw, -hh, hw, hh);
    b.colour = BACK;
    plate(b, c, -f, &rect(-hw, -hh, hw, hh), 0.0);
    b.colour = DARK;
    plate(b, c, f, &o, 0.004);
    b.colour = WHITE;
    plate(
        b,
        c,
        f,
        &rect(-hw + 0.035, -hh + 0.035, hw - 0.035, hh - 0.035),
        0.008,
    );
    b.colour = DARK;
    text(b, c, f, name, 0.0, 0.0, px, 0.012);
    if end {
        // Red bar from bottom left to top right, over the name.
        b.colour = RED;
        let (dx, dy) = (hw - 0.08, hh - 0.08);
        let l = (dx * dx + dy * dy).sqrt();
        let (nx, ny) = (-dy / l * 0.035, dx / l * 0.035);
        // (Mirrored x: see `text`.)
        plate(
            b,
            c,
            f,
            &[
                (dx - nx, -dy + ny),
                (dx + nx, -dy - ny),
                (-dx + nx, dy - ny),
                (-dx - nx, dy + ny),
            ],
            0.016,
        );
    }
}

/// A coastal watchtower: the lower third battered (sloped out to 0.7 m at the foot), plain
/// weathered walls, a door on the longest side and one small dark opening high on two
/// sides, a parapet projecting 0.35 m on a row of corbels with merlons on it, a flat roof.
fn watchtower(bld: &mut MeshBuilder, b: &Building) {
    let wall_c = rgb(b.wall_rgb);
    let eave = b.floor + b.height;
    let n = b.pts.len();
    let c2 = centroid(&b.pts);
    let inside = v3(c2[0], b.floor + 0.5 * b.height, c2[1]);
    let batter = offset(&b.pts, 0.7);
    let y_bat = b.floor + b.height / 3.0;
    let par = offset(&b.pts, 0.35);
    let y_par = eave - 1.1;
    let longest = (0..n)
        .max_by(|&i, &j| {
            dist(b.pts[i], b.pts[(i + 1) % n]).total_cmp(&dist(b.pts[j], b.pts[(j + 1) % n]))
        })
        .unwrap_or(0);
    // (the landward face: the one facing furthest south, +z)
    let land = (0..n)
        .max_by(|&i, &j| {
            out_normal(b.pts[i], b.pts[(i + 1) % n])[1]
                .total_cmp(&out_normal(b.pts[j], b.pts[(j + 1) % n])[1])
        })
        .unwrap_or(0);
    for i in 0..n {
        let j = (i + 1) % n;
        let (a, c) = (b.pts[i], b.pts[j]);
        let (ba, bc) = (batter[i], batter[j]);
        let (pa, pc) = (par[i], par[j]);
        // Battered base (from below the ground) and the plain shaft.
        bld.colour = shade(wall_c, 0.9);
        bld.quad(
            v3(ba[0], b.foot - SKIRT_DEPTH, ba[1]),
            v3(bc[0], b.foot - SKIRT_DEPTH, bc[1]),
            v3(bc[0], b.floor, bc[1]),
            v3(ba[0], b.floor, ba[1]),
            Some(inside),
        );
        bld.quad(
            v3(ba[0], b.floor, ba[1]),
            v3(bc[0], b.floor, bc[1]),
            v3(c[0], y_bat, c[1]),
            v3(a[0], y_bat, a[1]),
            Some(inside),
        );
        bld.colour = shade(wall_c, 0.97 + 0.04 * (i % 2) as f32);
        bld.quad(
            v3(a[0], y_bat, a[1]),
            v3(c[0], y_bat, c[1]),
            v3(c[0], y_par, c[1]),
            v3(a[0], y_par, a[1]),
            Some(inside),
        );
        if i == land {
            // One small round-arched window high on the landward face (dark).
            let len = dist(a, c);
            let (dir, o) = ([(c[0] - a[0]) / len, (c[1] - a[1]) / len], out_normal(a, c));
            let m = [
                a[0] + 0.5 * (c[0] - a[0]) + 0.03 * o[0],
                a[1] + 0.5 * (c[1] - a[1]) + 0.03 * o[1],
            ];
            let (hw, y0, spring) = (0.32, y_par - 2.7, y_par - 1.95);
            let pt = |u: f64, y: f64| v3(m[0] + u * dir[0], y, m[1] + u * dir[1]);
            bld.colour = [0.12, 0.10, 0.09, 1.0];
            bld.quad(
                pt(-hw, y0),
                pt(hw, y0),
                pt(hw, spring),
                pt(-hw, spring),
                Some(inside),
            );
            for q in 0..4 {
                let (t0, t1) = (
                    std::f64::consts::PI * q as f64 / 4.0,
                    std::f64::consts::PI * (q + 1) as f64 / 4.0,
                );
                bld.tri(
                    pt(0.0, spring),
                    pt(hw * t0.cos(), spring + hw * t0.sin()),
                    pt(hw * t1.cos(), spring + hw * t1.sin()),
                    Some(inside),
                );
            }
        }
        // Corbel row under the parapet: small blocks along the edge.
        let len = dist(a, c);
        let dir = [(c[0] - a[0]) / len, (c[1] - a[1]) / len];
        let o = out_normal(a, c);
        let nb = (len / 1.1).floor().max(1.0) as usize;
        bld.colour = shade(wall_c, 0.78);
        for q in 0..nb {
            let u = len * (q as f64 + 0.5) / nb as f64;
            let m = [a[0] + u * dir[0], a[1] + u * dir[1]];
            let (p0, p1) = (
                [m[0] - 0.22 * dir[0], m[1] - 0.22 * dir[1]],
                [m[0] + 0.22 * dir[0], m[1] + 0.22 * dir[1]],
            );
            let (q0, q1) = (
                [p0[0] + 0.35 * o[0], p0[1] + 0.35 * o[1]],
                [p1[0] + 0.35 * o[0], p1[1] + 0.35 * o[1]],
            );
            bld.quad(
                v3(q0[0], y_par - 0.6, q0[1]),
                v3(q1[0], y_par - 0.6, q1[1]),
                v3(q1[0], y_par, q1[1]),
                v3(q0[0], y_par, q0[1]),
                Some(inside),
            );
            bld.quad(
                v3(p0[0], y_par - 0.6, p0[1]),
                v3(p1[0], y_par - 0.6, p1[1]),
                v3(q1[0], y_par - 0.6, q1[1]),
                v3(q0[0], y_par - 0.6, q0[1]),
                Some(v3(m[0], y_par + 5.0, m[1])),
            );
        }
        // Parapet: projecting band, its underside, and merlons on top.
        bld.colour = shade(wall_c, 0.93);
        bld.quad(
            v3(pa[0], y_par, pa[1]),
            v3(pc[0], y_par, pc[1]),
            v3(pc[0], eave, pc[1]),
            v3(pa[0], eave, pa[1]),
            Some(inside),
        );
        bld.quad(
            v3(a[0], y_par, a[1]),
            v3(c[0], y_par, c[1]),
            v3(pc[0], y_par, pc[1]),
            v3(pa[0], y_par, pa[1]),
            Some(v3(c2[0], eave + 10.0, c2[1])),
        );
        let plen = dist(pa, pc);
        let pdir = [(pc[0] - pa[0]) / plen, (pc[1] - pa[1]) / plen];
        let nm = (plen / 1.6).round().max(2.0) as usize;
        for q in 0..nm {
            let u0 = plen * q as f64 / nm as f64;
            let u1 = u0 + 0.55 * plen / nm as f64;
            let m0 = [pa[0] + u0 * pdir[0], pa[1] + u0 * pdir[1]];
            let m1 = [pa[0] + u1 * pdir[0], pa[1] + u1 * pdir[1]];
            let (i0, i1) = (
                [m0[0] - 0.4 * o[0], m0[1] - 0.4 * o[1]],
                [m1[0] - 0.4 * o[0], m1[1] - 0.4 * o[1]],
            );
            let yt = eave + 0.7;
            bld.colour = shade(wall_c, 0.95);
            bld.quad(
                v3(m0[0], eave, m0[1]),
                v3(m1[0], eave, m1[1]),
                v3(m1[0], yt, m1[1]),
                v3(m0[0], yt, m0[1]),
                Some(inside),
            );
            bld.quad(
                v3(i0[0], eave, i0[1]),
                v3(i1[0], eave, i1[1]),
                v3(i1[0], yt, i1[1]),
                v3(i0[0], yt, i0[1]),
                Some(v3(c2[0] + 100.0 * o[0], yt, c2[1] + 100.0 * o[1])),
            );
            bld.quad(
                v3(m0[0], yt, m0[1]),
                v3(m1[0], yt, m1[1]),
                v3(i1[0], yt, i1[1]),
                v3(i0[0], yt, i0[1]),
                Some(v3(c2[0], eave, c2[1])),
            );
            for (e, ie) in [(m0, i0), (m1, i1)] {
                bld.quad(
                    v3(e[0], eave, e[1]),
                    v3(ie[0], eave, ie[1]),
                    v3(ie[0], yt, ie[1]),
                    v3(e[0], yt, e[1]),
                    Some(v3(0.5 * (m0[0] + m1[0]), yt, 0.5 * (m0[1] + m1[1]))),
                );
            }
        }
        // Door (longest side) and one small high opening on alternate sides.
        let face = |u: f64, y0: f64, y1: f64, hw: f64, bld: &mut MeshBuilder| {
            let m = [
                a[0] + u * dir[0] + 0.03 * o[0],
                a[1] + u * dir[1] + 0.03 * o[1],
            ];
            let (p, q) = (
                [m[0] - hw * dir[0], m[1] - hw * dir[1]],
                [m[0] + hw * dir[0], m[1] + hw * dir[1]],
            );
            bld.quad(
                v3(p[0], y0, p[1]),
                v3(q[0], y0, q[1]),
                v3(q[0], y1, q[1]),
                v3(p[0], y1, p[1]),
                Some(inside),
            );
        };
        if i == longest {
            bld.colour = DOOR;
            face(0.5 * len, y_bat + 0.2, y_bat + 2.1, 0.5, bld);
        }
        if i % 2 == 0 {
            bld.colour = WINDOW;
            face(0.5 * len + 0.8, y_par - 2.6, y_par - 1.6, 0.3, bld);
        }
    }
    // Flat roof inside the parapet.
    bld.colour = shade(wall_c, 0.8);
    for tri in triangulate(&par) {
        let p = tri.map(|j| v3(par[j][0], eave, par[j][1]));
        bld.tri(p[0], p[1], p[2], Some(v3(c2[0], eave - 1.0, c2[1])));
    }
}

/// A small dark opening on the wall a -> c (outward normal `o`) at `u` along it.
fn opening(bld: &mut MeshBuilder, a: P2, c: P2, u: f64, y0: f64, y1: f64, hw: f64, inside: Vec3) {
    let len = dist(a, c);
    let (d, o) = ([(c[0] - a[0]) / len, (c[1] - a[1]) / len], out_normal(a, c));
    let m = [a[0] + u * d[0] + 0.03 * o[0], a[1] + u * d[1] + 0.03 * o[1]];
    let (p, q) = (
        [m[0] - hw * d[0], m[1] - hw * d[1]],
        [m[0] + hw * d[0], m[1] + hw * d[1]],
    );
    bld.quad(
        v3(p[0], y0, p[1]),
        v3(q[0], y0, q[1]),
        v3(q[0], y1, q[1]),
        v3(p[0], y1, p[1]),
        Some(inside),
    );
}

/// A plain tall stone keep: straight closed walls from under the ground to the top, a few
/// small dark openings high up, a slightly darker coping band and a flat top.
fn keep(bld: &mut MeshBuilder, b: &Building) {
    let wall_c = rgb(b.wall_rgb);
    let top = b.floor + b.height;
    let n = b.pts.len();
    let c2 = centroid(&b.pts);
    let inside = v3(c2[0], b.floor + 0.5 * b.height, c2[1]);
    let y_cop = top - 0.5;
    for i in 0..n {
        let (a, c) = (b.pts[i], b.pts[(i + 1) % n]);
        bld.colour = shade(wall_c, 0.94 + 0.05 * (i % 2) as f32);
        bld.quad(
            v3(a[0], b.foot - SKIRT_DEPTH, a[1]),
            v3(c[0], b.foot - SKIRT_DEPTH, c[1]),
            v3(c[0], y_cop, c[1]),
            v3(a[0], y_cop, a[1]),
            Some(inside),
        );
        bld.colour = shade(wall_c, 0.82);
        bld.quad(
            v3(a[0], y_cop, a[1]),
            v3(c[0], y_cop, c[1]),
            v3(c[0], top, c[1]),
            v3(a[0], top, a[1]),
            Some(inside),
        );
        // One or two small openings high up on alternate faces.
        bld.colour = WINDOW;
        let len = dist(a, c);
        opening(bld, a, c, 0.5 * len, top - 3.6, top - 2.6, 0.32, inside);
        if i % 2 == 1 {
            opening(bld, a, c, 0.3 * len, top - 7.6, top - 6.8, 0.25, inside);
        }
    }
    bld.colour = shade(rgb(b.roof_rgb), 0.9);
    for tri in triangulate(&b.pts) {
        let p = tri.map(|j| v3(b.pts[j][0], top, b.pts[j][1]));
        bld.tri(p[0], p[1], p[2], Some(v3(c2[0], top - 1.0, c2[1])));
    }
    // A slightly uneven top: a few low stumps of the old parapet on the rim, flush with the
    // faces (closed boxes, the notches between them the plain top).
    bld.colour = shade(wall_c, 0.86);
    for (i, h) in [(0usize, 0.9f32), (1, 0.5), (2, 0.75)] {
        if i >= n {
            break;
        }
        let (a, c) = (b.pts[i], b.pts[(i + 1) % n]);
        let len = dist(a, c);
        let (d, o) = ([(c[0] - a[0]) / len, (c[1] - a[1]) / len], out_normal(a, c));
        let (u, w) = (0.18 * len + 0.15 * len * i as f64, 0.22 * len);
        let m = [a[0] + (u + 0.5 * w) * d[0] - 0.4 * o[0], a[1] + (u + 0.5 * w) * d[1] - 0.4 * o[1]];
        let rot = Quat::from_rotation_y(-(d[1].atan2(d[0])) as f32);
        bld.cuboid(v3(m[0], top + 0.5 * h as f64, m[1]), Vec3::new(0.5 * w as f32, 0.5 * h, 0.4), rot);
    }
}

/// A tall brick tower on a polygonal footprint (`roof::OCTAGON`): a sandstone base
/// storey from the foot up to 4.2 m above it, brick above to the eaves (`floor + height`),
/// a row of shuttered windows on every face for each 3 m storey above the base, and a
/// hipped tile roof (`roof_h`) from eaves overhanging 0.5 m to a point over the centroid.
fn octagon_tower(bld: &mut MeshBuilder, b: &Building) {
    const SANDSTONE: [f32; 4] = [0.80, 0.70, 0.53, 1.0];
    const SHUTTER: [f32; 4] = [0.22, 0.40, 0.28, 1.0];
    let brick = rgb(b.wall_rgb);
    let top = b.floor + b.height;
    let base = (b.foot + 0.3 + 4.2).min(top - 3.0);
    let n = b.pts.len();
    let c2 = centroid(&b.pts);
    let inside = v3(c2[0], 0.5 * (b.floor + top), c2[1]);
    for i in 0..n {
        let (a, c) = (b.pts[i], b.pts[(i + 1) % n]);
        bld.colour = shade(SANDSTONE, 0.93 + 0.05 * (i % 2) as f32);
        bld.quad(v3(a[0], b.foot - SKIRT_DEPTH, a[1]), v3(c[0], b.foot - SKIRT_DEPTH, c[1]), v3(c[0], base, c[1]), v3(a[0], base, a[1]), Some(inside));
        bld.colour = shade(brick, 0.92 + 0.07 * (i % 2) as f32);
        bld.quad(v3(a[0], base, a[1]), v3(c[0], base, c[1]), v3(c[0], top, c[1]), v3(a[0], top, a[1]), Some(inside));
        let len = dist(a, c);
        let mut y = base + 0.9;
        while y + 1.6 < top {
            bld.colour = SHUTTER;
            opening(bld, a, c, 0.5 * len, y, y + 1.4, (0.22 * len).min(0.55), inside);
            y += 3.0;
        }
    }
    // Roof: eaves 0.5 m out (outward from the centroid), up to the apex.
    let apex = v3(c2[0], top + b.roof_h.max(0.5), c2[1]);
    let eave = |p: P2| {
        let (dx, dz) = (p[0] - c2[0], p[1] - c2[1]);
        let r = dx.hypot(dz).max(1e-6);
        [p[0] + 0.5 * dx / r, p[1] + 0.5 * dz / r]
    };
    let under = v3(c2[0], top - 3.0, c2[1]);
    for i in 0..n {
        let (a, c) = (eave(b.pts[i]), eave(b.pts[(i + 1) % n]));
        bld.colour = shade(rgb(b.roof_rgb), 0.88 + 0.08 * (i % 2) as f32);
        bld.tri(v3(a[0], top - 0.15, a[1]), v3(c[0], top - 0.15, c[1]), apex, Some(under));
        bld.colour = shade(brick, 0.7);
        let (pa, pc) = (b.pts[i], b.pts[(i + 1) % n]);
        bld.quad(v3(pa[0], top, pa[1]), v3(pc[0], top, pc[1]), v3(c[0], top - 0.15, c[1]), v3(a[0], top - 0.15, a[1]), Some(apex + Vec3::Y * 2.0));
    }
}

/// A squat crenellated stone bastion: straight walls from under the ground to the
/// crenels' sills (`floor + height`), square merlons `roof_h` higher on a parapet 0.55 m
/// thick, and inside it a flat terrace 0.9 m below the sills (pale, a little grass).
fn bastion(bld: &mut MeshBuilder, b: &Building) {
    let wall_c = rgb(b.wall_rgb);
    let sill = b.floor + b.height;
    let mtop = sill + b.roof_h.max(0.6);
    let terrace = sill - 0.9;
    let n = b.pts.len();
    let c2 = centroid(&b.pts);
    let inside = v3(c2[0], b.floor + 0.5 * b.height, c2[1]);
    let thick = 0.55;
    let inner = offset(&b.pts, -thick);
    for i in 0..n {
        let j = (i + 1) % n;
        let (a, c) = (b.pts[i], b.pts[j]);
        let (ia, ic) = (inner[i], inner[j]);
        // Outer wall to the sills.
        bld.colour = shade(wall_c, 0.93 + 0.06 * (i % 2) as f32);
        bld.quad(
            v3(a[0], b.foot - SKIRT_DEPTH, a[1]),
            v3(c[0], b.foot - SKIRT_DEPTH, c[1]),
            v3(c[0], sill, c[1]),
            v3(a[0], sill, a[1]),
            Some(inside),
        );
        // Parapet: its inner face from the terrace to the sills, the sills' top.
        bld.colour = shade(wall_c, 0.86);
        bld.quad(
            v3(ia[0], terrace, ia[1]),
            v3(ic[0], terrace, ic[1]),
            v3(ic[0], sill, ic[1]),
            v3(ia[0], sill, ia[1]),
            Some(v3(c2[0] + 40.0 * (a[0] + c[0] - 2.0 * c2[0]), sill, c2[1] + 40.0 * (a[1] + c[1] - 2.0 * c2[1]))),
        );
        bld.colour = shade(wall_c, 1.05);
        bld.quad(
            v3(a[0], sill, a[1]),
            v3(c[0], sill, c[1]),
            v3(ic[0], sill, ic[1]),
            v3(ia[0], sill, ia[1]),
            Some(v3(c2[0], sill - 5.0, c2[1])),
        );
        // Merlons: four per side, the corner ones shared in place (each side draws its
        // own; the overlap at the corners is hidden inside both).
        let len = dist(a, c);
        let (d, o) = ([(c[0] - a[0]) / len, (c[1] - a[1]) / len], out_normal(a, c));
        let nm = ((len + 1.0) / 2.3).round().max(3.0) as usize;
        let mw = 1.2f64.min(0.5 * len / nm as f64 + 0.2);
        for q in 0..nm {
            let u0 = if nm > 1 { (len - mw) * q as f64 / (nm - 1) as f64 } else { 0.5 * (len - mw) };
            let u1 = u0 + mw;
            let m0 = [a[0] + u0 * d[0], a[1] + u0 * d[1]];
            let m1 = [a[0] + u1 * d[0], a[1] + u1 * d[1]];
            let (i0, i1) = (
                [m0[0] - thick * o[0], m0[1] - thick * o[1]],
                [m1[0] - thick * o[0], m1[1] - thick * o[1]],
            );
            let mc = [0.25 * (m0[0] + m1[0] + i0[0] + i1[0]), 0.25 * (m0[1] + m1[1] + i0[1] + i1[1])];
            let mid = v3(mc[0], 0.5 * (sill + mtop), mc[1]);
            bld.colour = shade(wall_c, 0.95 + 0.05 * (i % 2) as f32);
            bld.quad(v3(m0[0], sill, m0[1]), v3(m1[0], sill, m1[1]), v3(m1[0], mtop, m1[1]), v3(m0[0], mtop, m0[1]), Some(mid));
            bld.colour = shade(wall_c, 0.86);
            bld.quad(v3(i0[0], sill, i0[1]), v3(i1[0], sill, i1[1]), v3(i1[0], mtop, i1[1]), v3(i0[0], mtop, i0[1]), Some(mid));
            bld.colour = shade(wall_c, 0.9);
            bld.quad(v3(m0[0], sill, m0[1]), v3(i0[0], sill, i0[1]), v3(i0[0], mtop, i0[1]), v3(m0[0], mtop, m0[1]), Some(mid));
            bld.quad(v3(m1[0], sill, m1[1]), v3(i1[0], sill, i1[1]), v3(i1[0], mtop, i1[1]), v3(m1[0], mtop, m1[1]), Some(mid));
            bld.colour = shade(wall_c, 1.06);
            bld.quad(v3(m0[0], mtop, m0[1]), v3(m1[0], mtop, m1[1]), v3(i1[0], mtop, i1[1]), v3(i0[0], mtop, i0[1]), Some(v3(mc[0], sill, mc[1])));
        }
    }
    // The terrace inside the parapet.
    bld.colour = rgb(b.roof_rgb);
    for tri in triangulate(&inner) {
        let p = tri.map(|j| v3(inner[j][0], terrace, inner[j][1]));
        bld.tri(p[0], p[1], p[2], Some(v3(c2[0], terrace - 1.0, c2[1])));
    }
}

/// A rock: from below the ground (`foot`) up to an irregular shoulder ring (each corner
/// 55-100 % of `height` above `floor`) and on to a peak `roof_h` higher, off centre.
fn rock(bld: &mut MeshBuilder, b: &Building, k: usize) {
    let n = b.pts.len();
    let c2 = centroid(&b.pts);
    // (darkened toward the dark grey of the rocks at the points and the breakwaters)
    let base = mix(rgb(b.wall_rgb), [0.32, 0.32, 0.31, 1.0], 0.45);
    let h = |i: usize| b.floor + b.height * (0.55 + 0.45 * hash(k as i64, i as i64 + 7) as f64);
    let off = [
        0.3 * (hash(k as i64, 3) as f64 - 0.5),
        0.3 * (hash(k as i64, 5) as f64 - 0.5),
    ];
    let peak_p = [
        c2[0] + off[0] * (b.pts[0][0] - c2[0]).abs().max(1.0),
        c2[1] + off[1] * (b.pts[0][1] - c2[1]).abs().max(1.0),
    ];
    let peak = v3(
        peak_p[0],
        b.floor + b.height + b.roof_h * (0.6 + 0.4 * hash(k as i64, 11) as f64),
        peak_p[1],
    );
    let inside = v3(c2[0], b.floor, c2[1]);
    // Shoulder ring pulled in a little from the foot outline.
    let ring: Vec<P2> = b
        .pts
        .iter()
        .map(|p| [c2[0] + 0.8 * (p[0] - c2[0]), c2[1] + 0.8 * (p[1] - c2[1])])
        .collect();
    for i in 0..n {
        let j = (i + 1) % n;
        let (a, c) = (b.pts[i], b.pts[j]);
        let (ra, rc) = (ring[i], ring[j]);
        bld.colour = shade(base, 0.82 + 0.12 * hash(k as i64, i as i64) as f32);
        bld.quad(
            v3(a[0], b.foot, a[1]),
            v3(c[0], b.foot, c[1]),
            v3(rc[0], h(j), rc[1]),
            v3(ra[0], h(i), ra[1]),
            Some(inside),
        );
        bld.colour = shade(base, 0.95 + 0.12 * hash(k as i64, i as i64 + 40) as f32);
        bld.tri(
            v3(ra[0], h(i), ra[1]),
            v3(rc[0], h(j), rc[1]),
            peak,
            Some(inside),
        );
    }
}

/// Brown tourist sign (white border and name) on two posts.
fn name_sign(b: &mut MeshBuilder, base: Vec3, f: Vec3, name: &str) {
    // About 3 m wide, the same face on both sides (it stands across the road, read from
    // either direction).
    let cols = text_cols(name).max(1) as f32;
    let px = (0.05f32).min(3.0 / cols);
    let hw = (0.5 * px * cols + 0.18).max(0.6);
    let hh = (3.5 * px + 0.14).max(0.32);
    let h = 2.1;
    let right = Vec3::new(-f.z, 0.0, f.x);
    b.colour = POLE;
    for sx in [-0.7 * hw, 0.7 * hw] {
        cylinder(
            b,
            base + right * sx - Vec3::Y * 0.2,
            Vec3::Y,
            h + hh + 0.2,
            0.05,
            6,
        );
    }
    let c = base + Vec3::Y * h;
    for (g, o) in [(f, 0.03f32), (-f, 0.03)] {
        let cc = c + g * o;
        b.colour = WHITE;
        plate(b, cc, g, &rect(-hw, -hh, hw, hh), 0.0);
        b.colour = [0.42, 0.24, 0.12, 1.0];
        plate(
            b,
            cc,
            g,
            &rect(-hw + 0.05, -hh + 0.05, hw - 0.05, hh - 0.05),
            0.004,
        );
        b.colour = WHITE;
        text(b, cc, g, name, 0.0, 0.0, px, 0.008);
    }
}

/// A small wooden fishing boat (about 5.5 m): a tapered hull, its gunwale stripe, a
/// thwart. `value` 0-3: on the sand (listing a little); 4-7: afloat. Painted as the
/// photos of the beach at Castel di Tusa show: mostly white hulls with a blue or red band
/// and gunwale, a few light blue; one in four beached boats under a tarpaulin.
fn boat(b: &mut MeshBuilder, base: Vec3, f: Vec3, value: f32) {
    let k = (value.max(0.0) as usize) % 4;
    let hull = [
        [0.93, 0.93, 0.91, 1.0],
        [0.93, 0.93, 0.91, 1.0],
        [0.92, 0.92, 0.90, 1.0],
        [0.55, 0.72, 0.84, 1.0],
    ][k];
    let stripe = [
        [0.16, 0.34, 0.66, 1.0],
        [0.72, 0.14, 0.12, 1.0],
        [0.16, 0.34, 0.66, 1.0],
        [0.93, 0.93, 0.91, 1.0],
    ][k];
    let tarp = value < 4.0 && k == 2;
    let r = Vec3::new(-f.z, 0.0, f.x);
    let up = Vec3::Y;
    // (beached: on the sand, a little heeled; afloat: the waterline at the sea level)
    let lift = if value >= 4.0 { -0.25 } else { 0.05 };
    let heel = if value >= 4.0 { 0.0 } else { 0.12 };
    let o = base + up * lift;
    // Stations along the hull: (along, half beam at the gunwale, half beam at the keel, gunwale height)
    let st: [(f32, f32, f32, f32); 5] = [
        (-2.7, 0.55, 0.10, 0.85),
        (-1.5, 0.95, 0.25, 0.80),
        (0.0, 1.05, 0.30, 0.78),
        (1.6, 0.85, 0.18, 0.85),
        (2.8, 0.05, 0.02, 1.05),
    ];
    let p = |a: f32, s: f32, h: f32| o + f * a + r * s + up * (h + heel * s);
    let inside = o + up * 0.6;
    for w in st.windows(2) {
        let (a, bb) = (w[0], w[1]);
        for s in [-1.0f32, 1.0] {
            b.colour = hull;
            b.quad(
                p(a.0, s * a.2, 0.0),
                p(bb.0, s * bb.2, 0.0),
                p(bb.0, s * bb.1, bb.3 - 0.15),
                p(a.0, s * a.1, a.3 - 0.15),
                Some(inside),
            );
            b.colour = stripe;
            b.quad(
                p(a.0, s * a.1, a.3 - 0.15),
                p(bb.0, s * bb.1, bb.3 - 0.15),
                p(bb.0, s * bb.1, bb.3),
                p(a.0, s * a.1, a.3),
                Some(inside),
            );
        }
        b.colour = hull;
        b.quad(
            p(a.0, -a.2, 0.0),
            p(bb.0, -bb.2, 0.0),
            p(bb.0, bb.2, 0.0),
            p(a.0, a.2, 0.0),
            Some(o + up),
        );
        if tarp {
            // Tarpaulin over the gunwales.
            b.colour = [0.80, 0.81, 0.80, 1.0];
            b.quad(
                p(a.0, -a.1, a.3 + 0.05),
                p(bb.0, -bb.1, bb.3 + 0.05),
                p(bb.0, bb.1, bb.3 + 0.05),
                p(a.0, a.1, a.3 + 0.05),
                Some(o),
            );
            continue;
        }
        // Inside floor (seen from above).
        b.colour = [0.52, 0.42, 0.30, 1.0];
        b.quad(
            p(a.0, -a.1 * 0.8, 0.35),
            p(bb.0, -bb.1 * 0.8, 0.35),
            p(bb.0, bb.1 * 0.8, 0.35),
            p(a.0, a.1 * 0.8, 0.35),
            Some(o),
        );
    }
    // Transom.
    b.colour = hull;
    let t0 = st[0];
    b.quad(
        p(t0.0, -t0.2, 0.0),
        p(t0.0, t0.2, 0.0),
        p(t0.0, t0.1, t0.3),
        p(t0.0, -t0.1, t0.3),
        Some(o + f),
    );
    // Thwart.
    b.colour = [0.60, 0.48, 0.32, 1.0];
    b.quad(
        p(-0.2, -0.95, 0.62),
        p(0.2, -0.95, 0.62),
        p(0.2, 0.95, 0.62),
        p(-0.2, 0.95, 0.62),
        Some(o),
    );
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn font_covers_town_names() {
        for n in [
            "Cefalù",
            "Castel di Tusa",
            "Sant'Ambrogio",
            "Finale",
            "Pollina",
            "Milianni",
            "110",
            "Camping Lo Scoglio",
            "Torre Selichente",
        ] {
            assert!(n.chars().all(|c| c == ' ' || glyph(c).is_some()), "{n}");
        }
        assert_eq!(text_cols("50"), 11);
    }

    /// Whether the ray from `o` along `d` hits any of the triangles (any side).
    pub(crate) fn ray_hits(tris: &[[[f64; 3]; 3]], o: [f64; 3], d: [f64; 3]) -> bool {
        let sub = |a: [f64; 3], b: [f64; 3]| [a[0] - b[0], a[1] - b[1], a[2] - b[2]];
        let cross = |a: [f64; 3], b: [f64; 3]| {
            [
                a[1] * b[2] - a[2] * b[1],
                a[2] * b[0] - a[0] * b[2],
                a[0] * b[1] - a[1] * b[0],
            ]
        };
        let dot = |a: [f64; 3], b: [f64; 3]| a[0] * b[0] + a[1] * b[1] + a[2] * b[2];
        tris.iter().any(|t| {
            let (e1, e2) = (sub(t[1], t[0]), sub(t[2], t[0]));
            let p = cross(d, e2);
            let det = dot(e1, p);
            if det.abs() < 1e-12 {
                return false;
            }
            let s = sub(o, t[0]);
            let u = dot(s, p) / det;
            let q = cross(s, e1);
            let v = dot(d, q) / det;
            // (a hair of tolerance: rays through a shared edge count as hitting)
            u >= -1e-6 && v >= -1e-6 && u + v <= 1.0 + 1e-6 && dot(e2, q) / det > 1e-6
        })
    }

    /// The nearest triangle a ray meets: (distance, its normal's dot product with the ray).
    pub(crate) fn ray_first(
        tris: &[[[f64; 3]; 3]],
        o: [f64; 3],
        d: [f64; 3],
    ) -> Option<(f64, f64)> {
        ray_first_i(tris, o, d).map(|h| (h.0, h.1))
    }

    pub(crate) fn ray_first_i(
        tris: &[[[f64; 3]; 3]],
        o: [f64; 3],
        d: [f64; 3],
    ) -> Option<(f64, f64, usize)> {
        let sub = |a: [f64; 3], b: [f64; 3]| [a[0] - b[0], a[1] - b[1], a[2] - b[2]];
        let cross = |a: [f64; 3], b: [f64; 3]| {
            [
                a[1] * b[2] - a[2] * b[1],
                a[2] * b[0] - a[0] * b[2],
                a[0] * b[1] - a[1] * b[0],
            ]
        };
        let dot = |a: [f64; 3], b: [f64; 3]| a[0] * b[0] + a[1] * b[1] + a[2] * b[2];
        let mut best: Option<(f64, f64, usize)> = None;
        for (ti, t) in tris.iter().enumerate() {
            let (e1, e2) = (sub(t[1], t[0]), sub(t[2], t[0]));
            let p = cross(d, e2);
            let det = dot(e1, p);
            if det.abs() < 1e-12 {
                continue;
            }
            let s = sub(o, t[0]);
            let u = dot(s, p) / det;
            let q = cross(s, e1);
            let v = dot(d, q) / det;
            let r = dot(e2, q) / det;
            if u >= 1e-4 && v >= 1e-4 && u + v <= 1.0 - 1e-4 && r > 1e-6 {
                let n = cross(e1, e2);
                let l = dot(n, n).sqrt().max(1e-12);
                let nd = dot(n, d) / l;
                // (of faces within 1 cm, the outward one: two slices of a long block share a
                // party wall, each slice's turned away from it)
                best = match best {
                    None => Some((r, nd, ti)),
                    Some(b) if r < b.0 - 0.01 => Some((r, nd, ti)),
                    Some(b) if r < b.0 + 0.01 && nd > b.1 => Some((r.min(b.0), nd, ti)),
                    Some(b) => Some(b),
                };
            }
        }
        best
    }

    pub(crate) fn tris_of(b: &MeshBuilder) -> Vec<[[f64; 3]; 3]> {
        b.pos
            .chunks(3)
            .map(|c| [0, 1, 2].map(|j| [c[j][0] as f64, c[j][1] as f64, c[j][2] as f64]))
            .collect()
    }

    /// The triangles of a closed solid whose back side is open to a look from outside: a ray
    /// from just behind the face, straight back, meets nothing of the solid (nor the cap
    /// `cap_y` under it, the solid's open bottom in the ground) from three origins 1-2 cm
    /// apart. Returns (centroid, unit normal, area) of each, faces under `min_area` left out.
    pub(crate) fn exposed_backs(
        tris: &[[[f64; 3]; 3]],
        cap_y: Option<f64>,
        min_area: f64,
    ) -> Vec<([f64; 3], [f64; 3], f64)> {
        let sub = |a: [f64; 3], b: [f64; 3]| [a[0] - b[0], a[1] - b[1], a[2] - b[2]];
        let cross = |a: [f64; 3], b: [f64; 3]| {
            [
                a[1] * b[2] - a[2] * b[1],
                a[2] * b[0] - a[0] * b[2],
                a[0] * b[1] - a[1] * b[0],
            ]
        };
        let mut all = tris.to_vec();
        if let Some(y) = cap_y {
            let (mut x0, mut z0, mut x1, mut z1) = (
                f64::INFINITY,
                f64::INFINITY,
                f64::NEG_INFINITY,
                f64::NEG_INFINITY,
            );
            for v in tris.iter().flatten() {
                (x0, z0, x1, z1) = (x0.min(v[0]), z0.min(v[2]), x1.max(v[0]), z1.max(v[2]));
            }
            let (a, b, c, d) = (
                [x0 - 1.0, y, z0 - 1.0],
                [x1 + 1.0, y, z0 - 1.0],
                [x1 + 1.0, y, z1 + 1.0],
                [x0 - 1.0, y, z1 + 1.0],
            );
            all.push([a, b, c]);
            all.push([a, c, d]);
        }
        let mut out = Vec::new();
        for t in tris {
            let n = cross(sub(t[1], t[0]), sub(t[2], t[0]));
            let l = (n[0] * n[0] + n[1] * n[1] + n[2] * n[2]).sqrt();
            if l * 0.5 < min_area {
                continue;
            }
            let n = [n[0] / l, n[1] / l, n[2] / l];
            let c = [
                (t[0][0] + t[1][0] + t[2][0]) / 3.0,
                (t[0][1] + t[1][1] + t[2][1]) / 3.0,
                (t[0][2] + t[1][2] + t[2][2]) / 3.0,
            ];
            let o = [
                c[0] - n[0] * 0.003,
                c[1] - n[1] * 0.003,
                c[2] - n[2] * 0.003,
            ];
            let d = [-n[0], -n[1], -n[2]];
            let jit = [
                o,
                [o[0] + 0.013, o[1] + 0.004, o[2] + 0.007],
                [o[0] - 0.011, o[1] - 0.003, o[2] + 0.017],
            ];
            if jit.iter().all(|&o| !ray_hits(&all, o, d)) {
                out.push((c, n, l * 0.5));
            }
        }
        out
    }

    /// Probe: the back faces of the walls near `M7_PROBE` (x, z, r) open to a look from
    /// outside (`exposed_backs`, no ground cap), over 0.3 m2.
    #[test]
    #[ignore]
    fn probe_wall_backs() {
        let Ok(road) = crate::scene::road(crate::scene::SceneId::TusaCefalu) else { return };
        let (scene, t) = (&road.scene, &road.terrain);
        let at: Vec<f64> = std::env::var("M7_PROBE").unwrap_or("10012,1255,12".into()).split(',').filter_map(|v| v.trim().parse().ok()).collect();
        for (wi, w) in scene.walls.iter().enumerate() {
            if w.pts.len() < 2 || !w.pts.iter().any(|p| dist(*p, [at[0], at[1]]) < at[2]) {
                continue;
            }
            let mut tiles = crate::road_view::Tiles::chunk([-1e9, 1e9, -1e9, 1e9]);
            wall_mesh(&mut tiles, t, w, &|_, _| 0.0);
            let mut tris = Vec::new();
            for (_, b) in tiles.into_layers() {
                tris.extend(tris_of(&b));
            }
            for (c, n, a) in exposed_backs(&tris, None, 0.3) {
                eprintln!("wall {wi} kind {} face ({:.2}, {:.2}, {:.2}) n ({:.2}, {:.2}, {:.2}) area {a:.2} ground {:.2}", w.kind, c[0], c[1], c[2], n[0], n[1], n[2], t.ground_at(c[0] + 0.3 * n[0], c[2] + 0.3 * n[2]));
            }
        }
    }

    #[test]
    #[ignore]
    fn probe_walls_near() {
        let Ok(road) = crate::scene::road(crate::scene::SceneId::TusaCefalu) else {
            return;
        };
        let (scene, t) = (&road.scene, &road.terrain);
        let at: Vec<f64> = std::env::var("M7_PROBE")
            .unwrap_or("-1898,459".into())
            .split(',')
            .filter_map(|v| v.trim().parse().ok())
            .collect();
        let r = at.get(2).copied().unwrap_or(40.0);
        for (wi, w) in scene.walls.iter().enumerate() {
            if !w.pts.iter().any(|p| dist(*p, [at[0], at[1]]) < r) {
                continue;
            }
            eprintln!(
                "wall {wi} kind {} thick {:.2} n {}",
                w.kind,
                w.thick,
                w.pts.len()
            );
            for (i, p) in w.pts.iter().enumerate() {
                let n = w.pts.len();
                let (a, b) = (w.pts[i.saturating_sub(1)], w.pts[(i + 1).min(n - 1)]);
                let l = dist(a, b).max(1e-9);
                let nr = [-(b[1] - a[1]) / l, (b[0] - a[0]) / l];
                let g = |d: f64| t.ground_at(p[0] + d * nr[0], p[1] + d * nr[1]);
                eprintln!("   ({:.1}, {:.1}) foot {:.2} top {:.2} ground -2 {:.2} -1 {:.2} 0 {:.2} +1 {:.2} +2 {:.2}", p[0], p[1], w.foot[i], w.top[i], g(-2.0), g(-1.0), g(0.0), g(1.0), g(2.0));
            }
        }
        for sc in &scene.scenery {
            if sc
                .pts
                .iter()
                .any(|p| dist([p[0], p[2]], [at[0], at[1]]) < r)
            {
                eprintln!(
                    "scenery kind {} half {:.2} height {:.2} pts {:?}",
                    sc.kind, sc.half, sc.height, sc.pts
                );
            }
        }
    }

    /// Roofed buildings show (almost) no back of a face to a look from outside
    /// (`exposed_backs`: an open shell, or a face turned inside out). The eaves fascia of a
    /// sloped gable end once rose to the ridge's height on its high side, a triangle over
    /// 1,755 roofs (10,000 m2) seen from behind as a sliver. Not counted: a back seen only
    /// from under the ground (the face's middle is under the ground outside it, or the ray
    /// leaves the footprint under the ground: the three 9 m2 foundation-skirt faces of long
    /// block 521, near x -10330, seen through the space under its floor and out under the
    /// higher skirt on its uphill end - from nowhere a viewer can be). Left (48 m2 on 64
    /// buildings, none over 2.5 m2): eave undersides of about 1-2 m2 that the probe's rays
    /// slip past. Needs the baked tusa-cefalu scene (skipped without it).
    #[test]
    fn buildings_show_no_backs() {
        let Ok(road) = crate::scene::road(crate::scene::SceneId::TusaCefalu) else {
            eprintln!("no tusa-cefalu scene: skipped");
            return;
        };
        let (scene, t) = (&road.scene, &road.terrain);
        let core = Core::of(scene);
        let (mut n, mut area, mut worst) = (0, 0.0, (0.0, 0usize));
        for (k, b) in scene.buildings.iter().enumerate() {
            if b.pts.len() < 3 {
                continue;
            }
            let mut bld = MeshBuilder::new();
            building_mesh(&mut bld, b, k, core.as_ref(), t, &|_, _| 0.0);
            let tris = tris_of(&bld);
            if tris.is_empty() {
                continue;
            }
            let ymin = tris
                .iter()
                .flatten()
                .map(|v| v[1])
                .fold(f64::INFINITY, f64::min);
            // (a face whose middle lies under the ground just outside it is buried; nor is a
            // back seen along a ray that leaves the footprint under the ground: the
            // foundation skirt's, seen from under the floor - the skirt on the far side of a
            // long block on a slope stops higher, block 521)
            let buried = |c: &[f64; 3], n: &[f64; 3]| {
                c[1] <= t.ground_at(c[0] + 0.3 * n[0], c[2] + 0.3 * n[2])
                    || (1..400).map(|j| j as f64 * 0.25).any(|r| {
                        let p = [c[0] - r * n[0], c[2] - r * n[2]];
                        let y = c[1] - r * n[1];
                        !inside_ring(&b.pts, p) && y < t.ground_at(p[0], p[1])
                    })
            };
            let ex: Vec<_> = exposed_backs(&tris, Some(ymin + 0.05), 0.002)
                .into_iter()
                .filter(|(c, n, _)| !buried(c, n))
                .collect();
            if std::env::var("M7_BACKS_DEBUG").is_ok() {
                for e in ex.iter().filter(|e| e.2 > 3.0) {
                    eprintln!("  building {k} roof {} h {:.1} n {} face at ({:.2}, {:.2}, {:.2}) n ({:.2}, {:.2}, {:.2}) area {:.2}", b.roof, b.height, b.pts.len(), e.0[0], e.0[1], e.0[2], e.1[0], e.1[1], e.1[2], e.2);
                }
            }
            if !ex.is_empty() {
                n += 1;
                let a: f64 = ex.iter().map(|e| e.2).sum();
                area += a;
                if a > worst.0 {
                    worst = (a, k);
                }
            }
        }
        eprintln!("{n} of {} buildings with exposed back faces, {area:.1} m2; most {:.2} m2 (building {})", scene.buildings.len(), worst.0, worst.1);
        assert!(
            n < 80 && area < 60.0 && worst.0 < 4.0,
            "buildings show the backs of their faces: {area:.1} m2, building {} {:.2} m2",
            worst.1,
            worst.0
        );
    }

    /// Every roofed building as drawn (houses, long blocks cut into fronts of different
    /// height, the raised village core, stations, towers; full and `low` geometry) is closed
    /// to a look from outside: from points inside it, rays in 41 directions (level, 30 and 60
    /// degrees up, straight up) all meet the mesh (a ray that leaves is a line of sight from
    /// outside into the house: see-through), and its foundation skirt reaches at least 0.5 m
    /// under the lowest ground along its walls (a house on a slope shows no gap under its
    /// downhill wall). Needs the baked tusa-cefalu scene (skipped without it).
    #[test]
    fn buildings_are_closed() {
        let Ok(road) = crate::scene::road(crate::scene::SceneId::TusaCefalu) else {
            eprintln!("no tusa-cefalu scene: skipped");
            return;
        };
        let (scene, t) = (&road.scene, &road.terrain);
        let core = Core::of(scene);
        let mut dirs: Vec<[f64; 3]> = Vec::new();
        for (el, n) in [(0.0f64, 16), (30.0, 16), (60.0, 8)] {
            for k in 0..n {
                let a = (k as f64 + 0.37) / n as f64 * std::f64::consts::TAU;
                let (ce, se) = (el.to_radians().cos(), el.to_radians().sin());
                dirs.push([ce * a.cos(), se, ce * a.sin()]);
            }
        }
        dirs.push([0.0, 1.0, 0.0]);
        let (mut checked, mut open, mut shallow, mut inverted) =
            (0usize, Vec::new(), Vec::new(), Vec::new());
        for low in [false, true] {
            crate::road_view::LOW_HERE.with(|c| c.set(low));
            for (k, b) in scene.buildings.iter().enumerate() {
                if b.pts.len() < 3
                    || !matches!(
                        b.roof,
                        roof::FLAT
                            | roof::GABLE
                            | roof::HIP
                            | roof::TOWER
                            | roof::ROCK
                            | roof::KEEP
                            | roof::BASTION
                    )
                {
                    continue;
                }
                let mut bld = MeshBuilder::new();
                building_mesh(&mut bld, b, k, core.as_ref(), t, &|_, _| 0.0);
                let tris = tris_of(&bld);
                if tris.is_empty() {
                    continue;
                }
                checked += 1;
                let ring = if matches!(b.roof, roof::TOWER | roof::ROCK | roof::KEEP | roof::BASTION) {
                    vec![centroid(&b.pts)]
                } else {
                    triangulate(&b.pts)
                        .into_iter()
                        .take(6)
                        .map(|tr| {
                            let p = tr.map(|j| b.pts[j]);
                            [
                                (p[0][0] + p[1][0] + p[2][0]) / 3.0,
                                (p[0][1] + p[1][1] + p[2][1]) / 3.0,
                            ]
                        })
                        .collect()
                };
                // (a ray that leaves, or meets a face turned inward first, counts only if it
                // does so from two origins 1-2 cm away too: a ray from inside grazing a
                // corner or the line where a roof meets a taller neighbour's party wall
                // slips between the two faces numerically)
                let leaves = |o: [f64; 3], d: [f64; 3]| !ray_hits(&tris, o, d);
                // (the face a ray from inside meets first faces outward: else it is culled
                // from outside and the house is see-through there)
                let inward = |o: [f64; 3], d: [f64; 3]| {
                    ray_first(&tris, o, d).is_some_and(|(_, nd)| nd < -0.05)
                };
                let jit = |o: [f64; 3]| {
                    [
                        o,
                        [o[0] + 0.013, o[1] + 0.004, o[2] + 0.007],
                        [o[0] - 0.011, o[1] - 0.003, o[2] + 0.017],
                    ]
                };
                'pts: for c in ring {
                    for y in [b.floor + 0.2, b.floor + 0.5 * b.height] {
                        for d in &dirs {
                            let o = [c[0], y, c[1]];
                            if jit(o).iter().all(|&o| leaves(o, *d)) {
                                open.push((k, low, [c[0], c[1]], *d));
                                break 'pts;
                            }
                            if jit(o).iter().all(|&o| inward(o, *d)) {
                                inverted.push((k, low, [c[0], c[1]], *d));
                                break 'pts;
                            }
                        }
                    }
                }
                if !matches!(b.roof, roof::TOWER | roof::ROCK | roof::KEEP | roof::BASTION) {
                    let ymin = tris
                        .iter()
                        .flatten()
                        .map(|v| v[1])
                        .fold(f64::INFINITY, f64::min);
                    let n = b.pts.len();
                    let mut g = f64::INFINITY;
                    for i in 0..n {
                        let (a, c) = (b.pts[i], b.pts[(i + 1) % n]);
                        let m = (dist(a, c) / 1.0).ceil().max(1.0) as usize;
                        for j in 0..=m {
                            let p = lerp2(a, c, j as f64 / m as f64);
                            g = g.min(t.ground_at(p[0], p[1]));
                        }
                    }
                    if ymin > g - 0.5 {
                        shallow.push((k, low, ymin - g));
                    }
                }
            }
        }
        crate::road_view::LOW_HERE.with(|c| c.set(false));
        eprintln!("{checked} building meshes checked; see-through {}: {:?}; skirt short of 0.5 m under the ground {}: {:?}", open.len(), &open[..open.len().min(8)], shallow.len(), &shallow[..shallow.len().min(8)]);
        assert!(checked > 100, "too few buildings checked");
        eprintln!(
            "faces turned inward first met from inside {}: {:?}",
            inverted.len(),
            &inverted[..inverted.len().min(8)]
        );
        assert!(open.is_empty(), "{} buildings see-through", open.len());
        // (none: concave blocks are cut into separate pieces, `clip_parts`, and a party wall
        // is drawn only above the neighbour across it. Was 2132 before the walls took their
        // sense from the ring and the eaves left the party walls, 59 before the pieces.)
        assert!(
            inverted.is_empty(),
            "{} buildings with a face turned inward",
            inverted.len()
        );
        assert!(
            shallow.is_empty(),
            "{} buildings with a short skirt",
            shallow.len()
        );
    }

    /// Every wall as drawn (retaining, route-face and portal walls, parapets, free walls)
    /// stands in the ground: its faces go down 0.3 m under its foot, and the foot lies at
    /// or under the ground beside either face along its whole length (sampled every metre,
    /// 0.15 m off each face: no slot of sky under a wall), and wherever a wall holds ground
    /// (retaining, railway abutment and terrace walls, the earth 2 m behind 0.5 m or more
    /// over its open side) the drawn earth meets the back of its top within 5 cm and runs
    /// down (or up) to the ground `BACKFILL` m behind without standing over it (no open
    /// slot between the wall's back and the earth, seen from the road over the wall).
    /// Free walls, parapets and headwalls hold no ground. Needs the baked tusa-cefalu scene
    /// (skipped without it).
    #[test]
    fn walls_stand_in_the_ground() {
        let Ok(road) = crate::scene::road(crate::scene::SceneId::TusaCefalu) else {
            eprintln!("no tusa-cefalu scene: skipped");
            return;
        };
        let (scene, t) = (&road.scene, &road.terrain);
        let (mut n, mut gap_under, mut slot, mut lifted, mut held) =
            (0usize, Vec::new(), Vec::new(), Vec::new(), 0usize);
        let (mut paved_behind, mut strip_vertices, mut on_paving) = (0usize, 0usize, Vec::new());
        let pav = Paving::new(scene, &|_| true);
        for (wi, w) in scene.walls.iter().enumerate() {
            if matches!(w.kind, wall::KERB | wall::BORE) || w.pts.len() < 2 {
                continue;
            }
            let h = 0.5 * w.thick;
            // (free-standing kinds - free walls, parapets, headwalls - hold no ground: closed
            // solids, both faces, coping and end faces, `wall_mesh`)
            let bf = backfill(t, w, &pav);
            if let Some(bf) = &bf {
                // (no strip vertex over paving: each nudged 5 cm into the strip)
                for i in 0..w.pts.len() - 1 {
                    for qd in bf.quads(t, w, i) {
                        let c = [
                            0.25 * (qd[0].0[0] + qd[1].0[0] + qd[2].0[0] + qd[3].0[0]),
                            0.25 * (qd[0].0[1] + qd[1].0[1] + qd[2].0[1] + qd[3].0[1]),
                        ];
                        for (v, y) in qd {
                            let l = dist(v, c);
                            let e = if l > 1e-9 {
                                [
                                    v[0] + 0.05 * (c[0] - v[0]) / l,
                                    v[1] + 0.05 * (c[1] - v[1]) / l,
                                ]
                            } else {
                                v
                            };
                            strip_vertices += 1;
                            // (a deck counts as paving within 3 m of the wall's top, as
                            // `backfill` finds the room: the strip's far edge on steep
                            // ground under a deck stands higher than the top)
                            let (a, b) = (w.pts[i], w.pts[i + 1]);
                            let d = [b[0] - a[0], b[1] - a[1]];
                            let f = (((e[0] - a[0]) * d[0] + (e[1] - a[1]) * d[1])
                                / (d[0] * d[0] + d[1] * d[1]).max(1e-12))
                            .clamp(0.0, 1.0);
                            let top = w.top[i] + f * (w.top[i + 1] - w.top[i]);
                            if pav.at(t, e[0], e[1], top) {
                                on_paving.push((wi, w.kind, v, y));
                            }
                        }
                    }
                }
            }
            for i in 0..w.pts.len() - 1 {
                let (a, b) = (w.pts[i], w.pts[i + 1]);
                let l = dist(a, b);
                if l < 1e-6 {
                    continue;
                }
                let nrm = [-(b[1] - a[1]) / l, (b[0] - a[0]) / l];
                let m = l.ceil().max(1.0) as usize;
                for j in 0..=m {
                    let f = j as f64 / m as f64;
                    let p = lerp2(a, b, f);
                    let (foot, top) = (
                        w.foot[i] + f * (w.foot[i + 1] - w.foot[i]),
                        w.top[i] + f * (w.top[i + 1] - w.top[i]),
                    );
                    if top - foot < 0.05 {
                        continue;
                    }
                    n += 1;
                    // (the level each face stands on: the ground, a road's formation or a deck)
                    let g = [-1.0, 1.0].map(|sd: f64| {
                        use m7_physics::Terrain;
                        let q = [
                            p[0] + sd * (h + 0.15) * nrm[0],
                            p[1] + sd * (h + 0.15) * nrm[1],
                        ];
                        t.height_near(q[0], q[1], foot + 0.3)
                    });
                    let low = g[0].min(g[1]);
                    let (ba, bb) = wall_bottom(t, w, i);
                    let bottom = ba + f * (bb - ba);
                    // (the faces 0.3 m into the ground beside them; ground more than
                    // `WALL_SINK` under the foot is a drop the wall stands at, e.g. a deck's edge)
                    if bottom > low - 0.3 + 0.02 && low > foot - WALL_SINK {
                        gap_under.push((wi, w.kind, [p[0], p[1]], bottom - (low - 0.3)));
                    }
                    if let Some(bf) = &bf {
                        // (a point where the wall holds ground: the earth 2 m behind on its
                        // high side stands 0.5 m or more over the level at its open face)
                        let sd = bf.segs[i].0;
                        if holds_at(t, w, i, f, sd) {
                            held += 1;
                            // (paving within `MIN_ROOM` behind the back face: no strip, the
                            // wall's back face stands against the paving)
                            if bf.room_at(i, f) < MIN_ROOM {
                                paved_behind += 1;
                                continue;
                            }
                            // The drawn earth at the back face: the strip's inner edge (the
                            // wall's top), if the segment has its strip there.
                            let outer = if bf.segs[i].1 {
                                bf.outer_at(t, w, i, f)
                            } else {
                                None
                            };
                            let inner = if outer.is_some() {
                                w.top[i] + f * (w.top[i + 1] - w.top[i])
                            } else {
                                f64::NEG_INFINITY
                            };
                            if (inner - top).abs() > 0.05 {
                                slot.push((wi, w.kind, [p[0], p[1]], top - inner));
                            }
                            // The strip's outer edge on the ground (not over it: a slot under it).
                            if let Some((q, y)) = outer {
                                let gq = t.ground_at(q[0], q[1]);
                                if y > gq + 0.15 {
                                    lifted.push((wi, w.kind, [p[0], p[1]], y - gq));
                                }
                            }
                        }
                    }
                }
            }
        }
        let worst = |v: &mut Vec<(usize, u8, [f64; 2], f64)>| {
            v.sort_by(|x, y| y.3.total_cmp(&x.3));
            v.iter()
                .take(8)
                .map(|e| {
                    format!(
                        "wall {} kind {} ({:.1},{:.1}) {:.2} m",
                        e.0, e.1, e.2[0], e.2[1], e.3
                    )
                })
                .collect::<Vec<_>>()
        };
        for k in 0..8u8 {
            eprintln!(
                "kind {k}: under {} slot {} lifted {}",
                gap_under.iter().filter(|e| e.1 == k).count(),
                slot.iter().filter(|e| e.1 == k).count(),
                lifted.iter().filter(|e| e.1 == k).count()
            );
        }
        eprintln!(
            "{n} wall points, {held} holding ground; foot over the ground beside it at {}: {:?}; earth short of the top at {}: {:?}; earth strip over the ground behind at {}: {:?}",
            gap_under.len(),
            worst(&mut gap_under),
            slot.len(),
            worst(&mut slot),
            lifted.len(),
            worst(&mut lifted)
        );
        on_paving.sort_by(|x, y| x.0.cmp(&y.0));
        eprintln!(
            "{paved_behind} held points with paving within {MIN_ROOM} m behind (no strip); {strip_vertices} strip vertices, {} over paving: {:?}",
            on_paving.len(),
            on_paving.iter().take(8).map(|e| format!("wall {} kind {} ({:.1},{:.1}) y {:.2}", e.0, e.1, e.2[0], e.2[1], e.3)).collect::<Vec<_>>()
        );
        assert!(n > 1000 && held > 1000, "too few wall points");
        // (the strip ends at the edge of paving behind the wall: road79_00005_chase's strip
        // floated over the street behind its wall)
        assert!(
            on_paving.is_empty(),
            "{} earth strip vertices over paving",
            on_paving.len()
        );
        assert!(
            gap_under.is_empty(),
            "{} wall points stand over the ground",
            gap_under.len()
        );
        // (the retained ground meets the back of the wall's top within 5 cm: was about 10 k
        // points of 369 walls more than 0.6 m under it, 2 m behind)
        assert!(
            slot.is_empty(),
            "{} wall points with the earth short of the top",
            slot.len()
        );
        assert!(
            lifted.is_empty(),
            "{} wall points with the earth strip over the ground behind",
            lifted.len()
        );
    }

    #[test]
    fn triangulates_concave_rings() {
        // An L-shaped footprint (counter-clockwise from above: +X towards -Z).
        let l = vec![
            [0.0, 0.0],
            [10.0, 0.0],
            [10.0, -4.0],
            [4.0, -4.0],
            [4.0, -10.0],
            [0.0, -10.0],
        ];
        assert!(area2(&l) > 0.0);
        let tris = triangulate(&l);
        assert_eq!(tris.len(), 4);
        let a: f64 = tris
            .iter()
            .map(|t| 0.5 * orient(l[t[0]], l[t[1]], l[t[2]]))
            .sum();
        assert!((a - 64.0).abs() < 1e-9, "area {a}");
        // Clip at x <= 5 and grow by 1 m.
        let c = clip(&l, [1.0, 0.0, -5.0]);
        assert!((0.5 * area2(&c) - 44.0).abs() < 1e-9, "{}", 0.5 * area2(&c));
        let sq = vec![[0.0, 0.0], [2.0, 0.0], [2.0, -2.0], [0.0, -2.0]];
        let o = offset(&sq, 1.0);
        assert!((0.5 * area2(&o) - 16.0).abs() < 1e-9);
    }
}

/// Paving the earth strip behind a wall must not cover or cross: road formations and
/// junction paving (`SceneTerrain::formation_gap`), bridge decks near the wall's top,
/// kerbed pavements (`wall::KERB` slabs) and building footprints. Buildings and pavements
/// are indexed on an 8 m grid.
pub(crate) struct Paving {
    cells: std::collections::HashMap<(i32, i32), Vec<u32>>,
    /// Building rings, and pavements as (polyline, half width).
    shapes: Vec<(Vec<P2>, f64)>,
}

const PAVING_CELL: f64 = 8.0;

impl Paving {
    /// The paving index over the scene's buildings and pavements within `keep` (a box
    /// [x0, x1, z0, z1]; `None`: all).
    pub(crate) fn new(scene: &Scene, keep: &dyn Fn([f64; 4]) -> bool) -> Paving {
        let mut p = Paving {
            cells: Default::default(),
            shapes: Vec::new(),
        };
        let rings = scene
            .buildings
            .iter()
            .filter(|b| b.pts.len() >= 3)
            .map(|b| (b.pts.clone(), -1.0));
        let kerbs = scene
            .walls
            .iter()
            .filter(|w| w.kind == wall::KERB && w.pts.len() >= 2)
            .map(|w| (w.pts.clone(), 0.5 * w.thick));
        for (pts, h) in rings.chain(kerbs) {
            let bb = crate::road_view::bbox2(pts.iter().copied());
            let m = h.max(0.0);
            let bb = [bb[0] - m, bb[1] + m, bb[2] - m, bb[3] + m];
            if !keep(bb) {
                continue;
            }
            let k = p.shapes.len() as u32;
            for i in (bb[0] / PAVING_CELL).floor() as i32..=(bb[1] / PAVING_CELL).floor() as i32 {
                for j in (bb[2] / PAVING_CELL).floor() as i32..=(bb[3] / PAVING_CELL).floor() as i32
                {
                    p.cells.entry((i, j)).or_default().push(k);
                }
            }
            p.shapes.push((pts, h));
        }
        p
    }

    /// Whether (x, z) lies on paving at about level `y` (a deck counts within 3 m of it).
    pub(crate) fn at(&self, t: &SceneTerrain, x: f64, z: f64, y: f64) -> bool {
        if t.formation_gap(x, z) < 0.0 || t.level_at(x, z).is_some_and(|l| (l - y).abs() < 3.0) {
            return true;
        }
        let Some(v) = self.cells.get(&(
            (x / PAVING_CELL).floor() as i32,
            (z / PAVING_CELL).floor() as i32,
        )) else {
            return false;
        };
        v.iter().any(|&k| {
            let (pts, h) = &self.shapes[k as usize];
            if *h < 0.0 {
                inside_ring(pts, [x, z])
            } else {
                pts.windows(2).any(|s| seg_dist(s[0], s[1], [x, z]) <= *h)
            }
        })
    }
}

fn seg_dist(a: P2, b: P2, p: P2) -> f64 {
    let d = [b[0] - a[0], b[1] - a[1]];
    let l2 = d[0] * d[0] + d[1] * d[1];
    let u = if l2 > 1e-12 {
        (((p[0] - a[0]) * d[0] + (p[1] - a[1]) * d[1]) / l2).clamp(0.0, 1.0)
    } else {
        0.0
    };
    (p[0] - a[0] - u * d[0]).hypot(p[1] - a[1] - u * d[1])
}

/// The earth behind a wall that holds ground (`wall::holds_ground`, terrace walls): per
/// point its mitred normal and top, per segment its high side (+1 along the left normal,
/// -1 right: where the ground 2 m behind stands higher, summed along the segment), whether
/// it holds ground anywhere along it (sampled every metre: the ground 2 m behind on the
/// high side 0.5 m or more over the level at the open face; a stretch holding none stands
/// free and gets no strip), and the room the strip has behind the wall, sampled every
/// 0.5 m along the segment: `BACKFILL` m, or less where paving (`Paving`) lies closer
/// behind the back face (the strip ends at the paving's edge; under `MIN_ROOM` it
/// tapers to the wall's top there and the wall's back face stands bare against the
/// paving). The strip's inner edge is the wall's top, its outer edge the drawn ground
/// at that distance, 5 cm under it.
pub(crate) const BACKFILL: f64 = 2.4;
/// Less room than this behind a wall: no strip there (the wall's back face down to the
/// paving) [m].
pub(crate) const MIN_ROOM: f64 = 0.3;

pub(crate) struct Backfill {
    /// Per point: (mitred normal, top).
    pub pts: Vec<(P2, f64)>,
    /// Per segment: (side, holds ground).
    pub segs: Vec<(f64, bool)>,
    /// Per segment: the room behind the back face at its 0.5 m samples (empty: the full
    /// `BACKFILL` all along).
    pub room: Vec<Vec<f64>>,
}

/// Whether wall `w` holds ground at fraction `f` of segment `i` on side `sd` (the earth 2 m
/// behind 0.5 m or more over the level 0.15 m off its open face).
pub(crate) fn holds_at(t: &SceneTerrain, w: &Wall, i: usize, f: f64, sd: f64) -> bool {
    use m7_physics::Terrain;
    let (a, b) = (w.pts[i], w.pts[i + 1]);
    let l = dist(a, b).max(1e-9);
    let nrm = [-(b[1] - a[1]) / l, (b[0] - a[0]) / l];
    let h = 0.5 * w.thick;
    let p = lerp2(a, b, f);
    let foot = w.foot[i] + f * (w.foot[i + 1] - w.foot[i]);
    let (bx, bz) = (
        p[0] + sd * (h + 2.0) * nrm[0],
        p[1] + sd * (h + 2.0) * nrm[1],
    );
    let behind = t.ground_at(bx, bz);
    let front = t.height_near(
        p[0] - sd * (h + 0.15) * nrm[0],
        p[1] - sd * (h + 0.15) * nrm[1],
        foot + 0.3,
    );
    behind > front + 0.5
}

pub(crate) fn backfill(t: &SceneTerrain, w: &Wall, pav: &Paving) -> Option<Backfill> {
    let n = w.pts.len();
    if n < 2 || !(wall::holds_ground(w.kind) || w.kind == wall::TERRACE) {
        return None;
    }
    let h = 0.5 * w.thick;
    let nrm: Vec<P2> = (0..n)
        .map(|i| {
            let (a, b) = (w.pts[i.saturating_sub(1)], w.pts[(i + 1).min(n - 1)]);
            let l = dist(a, b).max(1e-9);
            [-(b[1] - a[1]) / l, (b[0] - a[0]) / l]
        })
        .collect();
    let segs: Vec<(f64, bool)> = (0..n - 1)
        .map(|i| {
            let (a, b) = (w.pts[i], w.pts[i + 1]);
            let l = dist(a, b);
            let sn = [-(b[1] - a[1]) / l.max(1e-9), (b[0] - a[0]) / l.max(1e-9)];
            let m = l.ceil().max(1.0) as usize;
            let mut sum = 0.0;
            for j in 0..=m {
                let p = lerp2(a, b, j as f64 / m as f64);
                let g = |sd: f64| {
                    t.ground_at(p[0] + sd * (h + 2.0) * sn[0], p[1] + sd * (h + 2.0) * sn[1])
                };
                sum += g(1.0) - g(-1.0);
            }
            let sd = if sum >= 0.0 { 1.0 } else { -1.0 };
            let held = (0..=m).any(|j| holds_at(t, w, i, j as f64 / m as f64, sd));
            (sd, held)
        })
        .collect();
    // (the room behind the back face at each 0.5 m sample: walked out in 0.1 m steps to
    // the last point off paving)
    let room = (0..n - 1)
        .map(|i| {
            let (sd, held) = segs[i];
            if !held {
                return Vec::new();
            }
            let m = (dist(w.pts[i], w.pts[i + 1]) / 0.5).ceil().max(1.0) as usize;
            let r: Vec<f64> = (0..=m)
                .map(|j| {
                    let f = j as f64 / m as f64;
                    let p = lerp2(w.pts[i], w.pts[i + 1], f);
                    let nm = [
                        nrm[i][0] + f * (nrm[i + 1][0] - nrm[i][0]),
                        nrm[i][1] + f * (nrm[i + 1][1] - nrm[i][1]),
                    ];
                    let top = w.top[i] + f * (w.top[i + 1] - w.top[i]);
                    let free = |e: f64| {
                        !pav.at(
                            t,
                            p[0] + sd * (h + e) * nm[0],
                            p[1] + sd * (h + e) * nm[1],
                            top,
                        )
                    };
                    let mut d = 0.0;
                    if free(0.0) && free(0.02) {
                        while d < BACKFILL - 1e-9 {
                            let e = (d + 0.1).min(BACKFILL);
                            if !free(e) {
                                break;
                            }
                            d = e;
                        }
                    }
                    if d < BACKFILL - 1e-9 {
                        // (a step back off the paving's edge, never over it)
                        (d - 0.05).max(0.0)
                    } else {
                        BACKFILL
                    }
                })
                .collect();
            if r.iter().all(|&d| d >= BACKFILL) {
                Vec::new()
            } else {
                // (each sample no more than its neighbours': paving whose edge runs across
                // the strip between two samples stays uncovered)
                (0..r.len())
                    .map(|j| {
                        r[j.saturating_sub(1)]
                            .min(r[j])
                            .min(r[(j + 1).min(r.len() - 1)])
                    })
                    .collect()
            }
        })
        .collect();
    Some(Backfill {
        pts: (0..n).map(|i| (nrm[i], w.top[i])).collect(),
        segs,
        room,
    })
}

impl Backfill {
    /// The room behind the back face on segment `i` at fraction `f` (the lowest of the
    /// samples around it).
    pub(crate) fn room_at(&self, i: usize, f: f64) -> f64 {
        let r = &self.room[i];
        if r.is_empty() {
            return BACKFILL;
        }
        let m = r.len() - 1;
        let x = f.clamp(0.0, 1.0) * m as f64;
        let (j0, j1) = (x.floor() as usize, (x.ceil() as usize).min(m));
        if (x - j0 as f64).abs() < 1e-6 {
            r[j0]
        } else if (x - j1 as f64).abs() < 1e-6 {
            r[j1]
        } else {
            r[j0].min(r[j1])
        }
    }

    /// The strip's outer edge point and height on segment `i` at fraction `f`, straight
    /// between its nodes (`pieces`); `None` where less than `MIN_ROOM` lies between the
    /// back face and paving (the node sits on the wall's top at the back face).
    fn outer_node(&self, t: &SceneTerrain, w: &Wall, i: usize, f: f64) -> Option<(P2, f64)> {
        let h = 0.5 * w.thick;
        let (na, nb) = (self.pts[i].0, self.pts[i + 1].0);
        let nm = [na[0] + f * (nb[0] - na[0]), na[1] + f * (nb[1] - na[1])];
        let p = lerp2(w.pts[i], w.pts[i + 1], f);
        let sd = self.segs[i].0;
        let room = if crate::road_view::low_geometry() && !self.room[i].is_empty() {
            // (`low`: one piece; the least room along the segment)
            self.room[i].iter().copied().fold(BACKFILL, f64::min)
        } else {
            self.room_at(i, f)
        };
        if room < MIN_ROOM {
            return None;
        }
        let q = [
            p[0] + sd * (h + room) * nm[0],
            p[1] + sd * (h + room) * nm[1],
        ];
        // (the lowest ground within 0.3 m along the wall: under a step in the ground the
        // edge stays on its low side, covered, not over it; the segment's ends: their own
        // point, so neighbouring segments meet)
        let y = if f <= 0.0 || f >= 1.0 {
            t.ground_at(q[0], q[1])
        } else {
            let (a, b) = (w.pts[i], w.pts[i + 1]);
            let l = dist(a, b).max(1e-9);
            let u = [(b[0] - a[0]) / l * 0.3, (b[1] - a[1]) / l * 0.3];
            [-1.0, 0.0, 1.0]
                .iter()
                .map(|&k| t.ground_at(q[0] + k * u[0], q[1] + k * u[1]))
                .fold(f64::INFINITY, f64::min)
        } - 0.05;
        Some((q, y))
    }

    /// The node as drawn: the outer edge, or the wall's top at the back face.
    fn node(&self, t: &SceneTerrain, w: &Wall, i: usize, f: f64) -> (P2, f64) {
        self.outer_node(t, w, i, f).unwrap_or_else(|| {
            let h = 0.5 * w.thick;
            let (na, nb) = (self.pts[i].0, self.pts[i + 1].0);
            let nm = [na[0] + f * (nb[0] - na[0]), na[1] + f * (nb[1] - na[1])];
            let p = lerp2(w.pts[i], w.pts[i + 1], f);
            let sd = self.segs[i].0;
            (
                [p[0] + sd * h * nm[0], p[1] + sd * h * nm[1]],
                w.top[i] + f * (w.top[i + 1] - w.top[i]),
            )
        })
    }

    /// Pieces the strip of segment `i` is drawn in: one, or about every 1.5 m where the
    /// ground behind bends away under the straight outer edge by more than 0.1 m, or at
    /// the 0.5 m room samples where paving lies closer than `BACKFILL` behind.
    pub(crate) fn pieces(&self, t: &SceneTerrain, w: &Wall, i: usize) -> usize {
        // (`low`: one piece; its triangle budget)
        if crate::road_view::low_geometry() {
            return 1;
        }
        if !self.room[i].is_empty() {
            return self.room[i].len() - 1;
        }
        let y = |f: f64| self.node(t, w, i, f).1;
        let (ya, yb) = (y(0.0), y(1.0));
        let bends = [0.25, 0.5, 0.75]
            .iter()
            .any(|&f| ya + f * (yb - ya) > y(f) + 0.1);
        if !bends {
            return 1;
        }
        // (1.5 m pieces, or 0.5 m where the ground still bends away within one)
        let len = dist(w.pts[i], w.pts[i + 1]);
        let k = (len / 1.5).ceil().max(1.0) as usize;
        let ok = (0..k).all(|j| {
            let (f0, f1) = (j as f64 / k as f64, (j + 1) as f64 / k as f64);
            let (y0, y1) = (y(f0), y(f1));
            [0.25, 0.5, 0.75]
                .iter()
                .all(|&u| y(f0 + u * (f1 - f0)) + 0.1 >= y0 + u * (y1 - y0))
        });
        if ok {
            k
        } else {
            (len / 0.5).ceil().max(1.0) as usize
        }
    }

    /// The strip's quads as drawn on segment `i` (none if it holds no ground): per piece
    /// the inner edge (wall's top at the back face) at its start and end, then the outer
    /// edge at its end and start; a piece with both outer nodes on the wall's top (no
    /// room) is left out.
    pub(crate) fn quads(&self, t: &SceneTerrain, w: &Wall, i: usize) -> Vec<[(P2, f64); 4]> {
        let (s, held) = self.segs[i];
        if !held {
            return Vec::new();
        }
        let h = 0.5 * w.thick;
        let at = |i: usize, d: f64| {
            [
                w.pts[i][0] + s * d * self.pts[i].0[0],
                w.pts[i][1] + s * d * self.pts[i].0[1],
            ]
        };
        let (a0, b0) = (at(i, h), at(i + 1, h));
        let k = self.pieces(t, w, i);
        let mut out = Vec::with_capacity(k);
        for j in 0..k {
            let (f0, f1) = (j as f64 / k as f64, (j + 1) as f64 / k as f64);
            let (o0, o1) = (self.outer_node(t, w, i, f0), self.outer_node(t, w, i, f1));
            if o0.is_none() && o1.is_none() {
                continue;
            }
            let (p0, p1) = (lerp2(a0, b0, f0), lerp2(a0, b0, f1));
            let (y0, y1) = (
                w.top[i] + f0 * (w.top[i + 1] - w.top[i]),
                w.top[i] + f1 * (w.top[i + 1] - w.top[i]),
            );
            out.push([
                (p0, y0),
                (p1, y1),
                o1.unwrap_or((p1, y1)),
                o0.unwrap_or((p0, y0)),
            ]);
        }
        out
    }

    /// The strip's outer edge on segment `i` at fraction `f` as drawn (point, height), or
    /// `None` where no strip is drawn (no room behind the wall at either piece end).
    #[cfg(test)]
    pub(crate) fn outer_at(
        &self,
        t: &SceneTerrain,
        w: &Wall,
        i: usize,
        f: f64,
    ) -> Option<(P2, f64)> {
        let k = self.pieces(t, w, i);
        let j = ((f * k as f64).floor() as usize).min(k - 1);
        let (f0, f1) = (j as f64 / k as f64, (j + 1) as f64 / k as f64);
        let (o0, o1) = (self.outer_node(t, w, i, f0), self.outer_node(t, w, i, f1));
        if o0.is_none() && o1.is_none() {
            return None;
        }
        let ((q0, y0), (q1, y1)) = (self.node(t, w, i, f0), self.node(t, w, i, f1));
        let u = (f - f0) / (f1 - f0);
        Some((lerp2(q0, q1, u), y0 + u * (y1 - y0)))
    }
}

/// The earth behind a wall that holds ground, on its high side (see `backfill`): a strip
/// from the wall's top at its back face down (or up) to the drawn ground `BACKFILL` m
/// behind (or at the edge of paving closer behind), over the terrain mesh (pulled down to
/// the foot within `road_view::WALL_REACH` where `wall_pulls_terrain`), so no slot opens
/// between the wall's top and the earth (seen over the wall from the road: its back face
/// or nothing) and the earth reads as filled up to the coping. Two triangles per wall
/// segment over 0.3 m tall (more where the ground bends or paving lies behind).
fn wall_backfill(tiles: &mut Tiles, t: &SceneTerrain, w: &Wall, pav: &Paving) {
    const EARTH: [f32; 4] = [0.55, 0.50, 0.41, 1.0];
    let Some(bf) = backfill(t, w, pav) else {
        return;
    };
    // (the strip's ends, where it does not run on into the next piece, are closed by a face
    // down from its edge into the ground: where the earth falls away behind a tall wall,
    // e.g. a railway abutment, the strip's underside showed past the wall's end, survey
    // shot deck93_undera)
    let all: Vec<(usize, [(P2, f64); 4])> = (0..w.pts.len() - 1)
        .flat_map(|i| bf.quads(t, w, i).into_iter().map(move |q| (i, q)))
        .collect();
    let same = |a: (P2, f64), b: (P2, f64)| dist(a.0, b.0) < 1e-6 && (a.1 - b.1).abs() < 1e-6;
    for (j, (i, q)) in all.iter().enumerate() {
        let start = j == 0 || !(same(all[j - 1].1[1], q[0]) && same(all[j - 1].1[2], q[3]));
        let end = j + 1 == all.len() || !(same(all[j + 1].1[0], q[1]) && same(all[j + 1].1[3], q[2]));
        for (on, (a, b), other) in [(start, (q[0], q[3]), (q[1], q[2])), (end, (q[1], q[2]), (q[0], q[3]))] {
            let g = |p: P2| t.ground_at(p[0], p[1]) - 0.3;
            // (only where the strip stands over the ground at the wall: elsewhere the earth
            // rises behind the wall and the face would stand in the open beside it)
            if !on || dist(a.0, b.0) < 1e-6 || a.1 < g(a.0) + 0.8 {
                continue;
            }
            let (ga, gb) = (g(a.0).min(a.1 - 0.3), g(b.0).min(b.1 - 0.3));
            let inside = v3(
                0.5 * (other.0 .0[0] + other.1 .0[0]),
                0.5 * (a.1 + b.1) - 0.5,
                0.5 * (other.0 .0[1] + other.1 .0[1]),
            );
            let bld = tiles.at(w.pts[*i][0], w.pts[*i][1], LAYER_WALLS);
            bld.colour = shade(EARTH, 0.9);
            bld.quad(
                v3(a.0[0], a.1, a.0[1]),
                v3(b.0[0], b.1, b.0[1]),
                v3(b.0[0], gb, b.0[1]),
                v3(a.0[0], ga, a.0[1]),
                Some(inside),
            );
        }
    }
    for i in 0..w.pts.len() - 1 {
        let quads = bf.quads(t, w, i);
        if quads.is_empty() {
            continue;
        }
        let bld = tiles.at(w.pts[i][0], w.pts[i][1], LAYER_WALLS);
        bld.colour = shade(
            EARTH,
            0.95 + 0.08 * hash(i as i64, (w.pts[0][0] * 3.0) as i64),
        );
        for [(p0, y0), (p1, y1), (q1, z1), (q0, z0)] in quads {
            let below = v3(
                0.25 * (p0[0] + p1[0] + q0[0] + q1[0]),
                0.25 * (y0 + y1 + z0 + z1) - 50.0,
                0.25 * (p0[1] + p1[1] + q0[1] + q1[1]),
            );
            if dist(q0, p0) < 1e-6 {
                bld.tri(
                    v3(p0[0], y0, p0[1]),
                    v3(p1[0], y1, p1[1]),
                    v3(q1[0], z1, q1[1]),
                    Some(below),
                );
            } else if dist(q1, p1) < 1e-6 {
                bld.tri(
                    v3(p0[0], y0, p0[1]),
                    v3(p1[0], y1, p1[1]),
                    v3(q0[0], z0, q0[1]),
                    Some(below),
                );
            } else {
                bld.quad(
                    v3(p0[0], y0, p0[1]),
                    v3(p1[0], y1, p1[1]),
                    v3(q1[0], z1, q1[1]),
                    v3(q0[0], z0, q0[1]),
                    Some(below),
                );
            }
        }
    }
}

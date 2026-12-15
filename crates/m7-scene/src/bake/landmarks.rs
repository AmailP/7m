//! Landmarks along the route digitised by hand from the orthophotos and the lidar (no OSM
//! detail for them): Camping Lo Scoglio, Torre Selichente with its houses and drive, the
//! castle on the Castel di Tusa headland (tall tower, outer bastion, wall), the boulder
//! breakwater at the fishing beach, the rock islets off the headland's tip, beached and
//! moored fishing boats, and the dark conifers on the headland's slope. Positions in the
//! local frame (x = E - 424250.79, z = 4208385.46 - N), read off orthophoto crops with
//! the lidar's heights over the ground (DSM - DTM) drawn on them. The points the
//! landmarks are placed by are data (`Landmarks`, from the scene's feature file
//! `features/<scene>.ron`); their shapes, sizes and colours are still set here.

use super::features::yaw_of;
use super::line::{self, P2};
use super::input::Way;
use crate::format::{paint, prop, roof, Building, Cover, CoverGrid, Paint, Place, Prop, Tree, Wall, wall};
use crate::terrain::SceneTerrain;
pub use super::feature_file::Landmarks;


/// The ribbon of the camping's access lane (the road other than the route nearest a point
/// on it), if it was built.
fn camping_lane(lm: &Landmarks, t: &SceneTerrain) -> Option<usize> {
    (1..t.road_count()).filter_map(|ri| t.nearest_on(ri, lm.camping_lane[0], lm.camping_lane[1]).map(|(_, d, _)| (ri, d.abs()))).filter(|x| x.1 < 4.0).min_by(|a, b| a.1.total_cmp(&b.1)).map(|x| x.0)
}

/// A rectangle `w` x `l` (along `ang`, radians from +X towards +Z) about `c`,
/// counter-clockwise seen from above.
fn rect(c: P2, w: f64, l: f64, ang: f64) -> Vec<P2> {
    let (u, v) = ([ang.cos(), ang.sin()], [-ang.sin(), ang.cos()]);
    let mut pts: Vec<P2> = [(-1.0, -1.0), (1.0, -1.0), (1.0, 1.0), (-1.0, 1.0)].iter().map(|(a, b)| [c[0] + a * 0.5 * l * u[0] + b * 0.5 * w * v[0], c[1] + a * 0.5 * l * u[1] + b * 0.5 * w * v[1]]).collect();
    ccw(&mut pts);
    pts
}

fn ccw(pts: &mut [P2]) {
    let n = pts.len();
    let a: f64 = (0..n).map(|i| pts[i][1] * pts[(i + 1) % n][0] - pts[i][0] * pts[(i + 1) % n][1]).sum();
    if a < 0.0 {
        pts.reverse();
    }
}

/// An irregular rock outline: `n` corners at radius `r` (+-30 %) about `c`.
fn rock(c: P2, r: f64, seed: u64) -> Vec<P2> {
    let mut s = seed.wrapping_mul(0x9E37_79B9_7F4A_7C15) | 1;
    let mut rnd = || {
        s ^= s << 13;
        s ^= s >> 7;
        s ^= s << 17;
        (s >> 11) as f64 / (1u64 << 53) as f64
    };
    let n = 6;
    let mut pts: Vec<P2> = (0..n)
        .map(|k| {
            let a = std::f64::consts::TAU * (k as f64 + 0.3 * rnd()) / n as f64;
            let rr = r * (0.7 + 0.6 * rnd());
            [c[0] + rr * a.cos(), c[1] + rr * a.sin()]
        })
        .collect();
    ccw(&mut pts);
    pts
}

fn building(t: &SceneTerrain, pts: Vec<P2>, height: f64, rf: u8, roof_h: f64, ridge: f64, wall: [u8; 3], top: [u8; 3]) -> Building {
    let gs: Vec<f64> = pts.iter().map(|p| t.ground_at(p[0], p[1])).chain(std::iter::once({
        let c = centroid(&pts);
        t.ground_at(c[0], c[1])
    })).collect();
    let foot = gs.iter().copied().fold(f64::INFINITY, f64::min);
    let floor = gs.iter().copied().fold(f64::NEG_INFINITY, f64::max);
    Building { pts, foot: foot - 0.3, floor, height, roof: rf, roof_h, ridge, wall_rgb: wall, roof_rgb: top }
}

/// A rock standing out of the sea or the beach: its foot below the seabed, its top
/// `above` over the sea level (or the ground, whichever is higher).
fn rock_building(t: &SceneTerrain, pts: Vec<P2>, above: f64, shade: u8) -> Building {
    let c = centroid(&pts);
    let sl = t.sea_level();
    let g = t.ground_at(c[0], c[1]).max(sl - 4.0);
    let base = g.max(sl);
    let wall = [shade, shade.saturating_sub(6), shade.saturating_sub(16)];
    let top = [shade.saturating_add(8), shade, shade.saturating_sub(10)];
    Building { pts, foot: g - 1.0, floor: base, height: 0.45 * above, roof: roof::ROCK, roof_h: 0.55 * above, ridge: 0.0, wall_rgb: wall, roof_rgb: top }
}

/// The castle's parts: [bastion, keep, wing, house against the keep, hut on the terrace].
/// Heights are absolute, from the lidar surface model (2 m, flown 2008): the bastion's
/// top reads 28.3-29.2 m over its 9 x 9 m square of the orthophoto (the merlons to 29.6 m,
/// the crenels' sills a metre lower), its seaward foot about 19.5 m; the keep's flat top
/// 43.0-43.4 m over 29.5 m ground; the house beside it 41-42 m; the wing 33-35 m.
///
/// Colours: rough rubble masonry, a warm brown with a reddish cast and darker than the
/// house walls, as photographs of the village from the hill and the breakwater show the
/// ruin (the keep a shade darker than the bastion).
fn castle_parts(t: &SceneTerrain) -> Vec<Building> {
    let stone = [152, 113, 83];
    let mut out = Vec::new();
    // Bastion: 8.6 m square on the tip (the orthophoto's crenellated square, OSM's city wall
    // tracing its east and north faces). Its floor is set low in the shaft (the bare-earth
    // model holds the tower itself as ground: 27.7 m at its centre), so the drawn solid is
    // closed from the foot of the cliff face to the parapet.
    let pts = rect([9939.0, 1085.5], 8.6, 8.6, 0.03);
    let mut b = building(t, pts, 0.0, roof::BASTION, 1.0, 0.03, stone, [196, 188, 150]);
    let sill = 28.6;
    b.floor = b.foot + 1.0;
    b.height = sill - b.floor;
    out.push(b);
    // Keep: the tall plain tower with the flat top (43.3 m).
    let mut k = building(t, rect([9930.8, 1145.3], 8.5, 8.5, 0.10), 0.0, roof::KEEP, 0.0, 0.10, [140, 102, 74], [150, 132, 104]);
    k.height = 43.3 - k.floor;
    out.push(k);
    // The low tiled wing along the west cliff between them.
    let mut wing = vec![[9919.2, 1135.6], [9925.9, 1110.3], [9931.0, 1111.4], [9925.4, 1136.2]];
    ccw(&mut wing);
    out.push(building(t, wing, 3.6, roof::GABLE, 1.5, 1.833, [154, 118, 88], [168, 98, 68]));
    // The flat-roofed house against the keep's west side (pale, a roof terrace).
    let mut h = building(t, rect([9919.6, 1139.5], 6.0, 12.4, 0.10), 0.0, roof::FLAT, 0.0, 0.0, [218, 204, 164], [186, 176, 156]);
    h.height = 41.4 - h.floor;
    out.push(h);
    // The low dark stone hut on the bastion's terrace.
    out.push(building(t, rect([9934.2, 1094.6], 3.4, 4.4, 0.05), 1.8, roof::FLAT, 0.0, 0.0, [112, 102, 88], [96, 90, 80]));
    out
}


/// Distance from `p` to the polyline `pts`.
fn dist_poly(pts: &[P2], p: P2) -> f64 {
    pts.windows(2)
        .map(|w| {
            let (a, b) = (w[0], w[1]);
            let (dx, dz) = (b[0] - a[0], b[1] - a[1]);
            let f = (((p[0] - a[0]) * dx + (p[1] - a[1]) * dz) / (dx * dx + dz * dz).max(1e-12)).clamp(0.0, 1.0);
            line::dist(p, [a[0] + f * dx, a[1] + f * dz])
        })
        .fold(f64::INFINITY, f64::min)
}

/// Whether `p` lies on the sea side (north, -z) of the seawall's line.
fn seaward_of_seawall(lm: &Landmarks, p: P2) -> bool {
    let mut best = (f64::INFINITY, 0.0);
    for w in lm.seawall.windows(2) {
        let (a, b) = (w[0], w[1]);
        let (dx, dz) = (b[0] - a[0], b[1] - a[1]);
        let l2 = dx * dx + dz * dz;
        let f = (((p[0] - a[0]) * dx + (p[1] - a[1]) * dz) / l2).clamp(0.0, 1.0);
        let q = [a[0] + f * dx, a[1] + f * dz];
        let d = line::dist(p, q);
        if d < best.0 {
            // (the line runs west to east: its left, -z, is the sea)
            best = (d, dx * (p[1] - a[1]) - dz * (p[0] - a[0]));
        }
    }
    best.1 < 0.0
}

/// The seawall along Viale Europa Unita: a low pale limestone parapet, 0.8 m over the
/// footpath on the land side (the face down to the beach as deep as the beach lies lower).
pub fn seafront_parapet(lm: &Landmarks, walls: &mut [Wall], t: &SceneTerrain) -> String {
    let mut n = 0;
    for w in walls.iter_mut() {
        if w.pts.len() < 2 || !w.pts.iter().all(|p| dist_poly(&lm.seawall, *p) < 1.0) {
            continue;
        }
        let m = w.pts.len();
        for i in 0..m {
            let (a, b) = (w.pts[i.saturating_sub(1)], w.pts[(i + 1).min(m - 1)]);
            let l = line::dist(a, b).max(1e-9);
            // (the land side: the normal with +z)
            let mut nn = [-(b[1] - a[1]) / l, (b[0] - a[0]) / l];
            if nn[1] < 0.0 {
                nn = [-nn[0], -nn[1]];
            }
            let p = w.pts[i];
            let land = t.ground_at(p[0] + 1.2 * nn[0], p[1] + 1.2 * nn[1]);
            w.top[i] = land + 0.8;
            w.foot[i] = w.foot[i].min(t.ground_at(p[0] - 1.2 * nn[0], p[1] - 1.2 * nn[1]) - 0.3);
        }
        w.kind = wall::PARAPET;
        w.thick = 0.45;
        n += 1;
    }
    format!("seafront (Viale Europa Unita): the seawall a low pale parapet ({n} pieces)")
}


/// The land-side footway along Viale Europa Unita (the square "seafront pavement", 5.2 to
/// 7.2 m off the carriageway's centre line): the kerbed garden islands the junction patch
/// left between the parking row and the house fronts taken back off it (their points
/// short of its outer edge moved out onto it; an island left thinner than 0.8 m dropped),
/// so the footway is paved and the gardens run from it to the facades.
/// `seafront_gardens`' report in a scene without the landmarks (no island touched).
pub const NO_SEAFRONT_GARDENS: &str = "seafront (Viale Europa Unita): the land-side footway paved, the garden islands taken back off it (0 points moved, 0 islands dropped)";

pub fn seafront_gardens(lm: &Landmarks, islands: &mut Vec<crate::format::Island>) -> String {
    const OUTER: f64 = 7.3;
    // (the offset on the land side, +z, from the carriageway's centre line, and the unit
    // normal there)
    let land = |p: P2| {
        let mut best = (f64::INFINITY, 0.0, [0.0, 1.0]);
        for w in lm.europa.windows(2) {
            let (a, b) = (w[0], w[1]);
            let (dx, dz) = (b[0] - a[0], b[1] - a[1]);
            let l = dx.hypot(dz);
            let f = (((p[0] - a[0]) * dx + (p[1] - a[1]) * dz) / (l * l)).clamp(0.0, 1.0);
            let q = [a[0] + f * dx, a[1] + f * dz];
            let d = line::dist(p, q);
            if d < best.0 {
                let mut nn = [-dz / l, dx / l];
                if nn[1] < 0.0 {
                    nn = [-nn[0], -nn[1]];
                }
                best = (d, (p[0] - q[0]) * nn[0] + (p[1] - q[1]) * nn[1], nn);
            }
        }
        (best.1, best.2)
    };
    let (mut moved, mut dropped) = (0, 0);
    islands.retain_mut(|isl| {
        let c = isl.pts.iter().fold([0.0, 0.0], |c, p| [c[0] + p[0], c[1] + p[1]]);
        let c = [c[0] / isl.pts.len() as f64, c[1] / isl.pts.len() as f64];
        if !(10500.0..10700.0).contains(&c[0]) || land(c).0 < 0.0 || land(c).0 > 25.0 {
            return true;
        }
        let mut far: f64 = 0.0;
        for p in isl.pts.iter_mut() {
            let (o, nn) = land(*p);
            far = far.max(o);
            if (0.0..OUTER).contains(&o) {
                *p = [p[0] + (OUTER - o) * nn[0], p[1] + (OUTER - o) * nn[1]];
                moved += 1;
            }
        }
        if far < OUTER + 0.8 {
            dropped += 1;
            return false;
        }
        // (consecutive points moved onto the same spot)
        isl.pts.dedup_by(|a, b| line::dist(*a, *b) < 0.05);
        isl.pts.len() >= 3
    });
    format!("seafront (Viale Europa Unita): the land-side footway paved, the garden islands taken back off it ({moved} points moved, {dropped} islands dropped)")
}

/// The hatched band on the asphalt between Viale Europa Unita's carriageway and the
/// footpath along the seawall: 2 m wide, its inner edge 0.1 m off the carriageway's.
pub fn seafront_hatch(lm: &Landmarks) -> (Vec<Paint>, String) {
    let pts: Vec<P2> = lm.europa
        .iter()
        .enumerate()
        .filter(|(_, p)| p[0] > 10520.0)
        .map(|(i, p)| {
            let (a, b) = (lm.europa[i.saturating_sub(1)], lm.europa[(i + 1).min(lm.europa.len() - 1)]);
            let l = line::dist(a, b);
            // (the sea side: the normal with -z)
            let mut nn = [-(b[1] - a[1]) / l, (b[0] - a[0]) / l];
            if nn[1] > 0.0 {
                nn = [-nn[0], -nn[1]];
            }
            [p[0] + 3.6 * nn[0], p[1] + 3.6 * nn[1]]
        })
        .collect();
    let n = pts.len();
    (vec![Paint { pts, width: 2.0, dash: [0.5, 3.0], kind: paint::HATCH }], format!("seafront (Viale Europa Unita): a hatched band along the carriageway's sea side ({n} points)"))
}

/// Street lamps on the seafront footpath along the parapet, about every 30 m, their arms
/// over the carriageway.
pub fn seafront_lamps(lm: &Landmarks, t: &SceneTerrain) -> (Vec<Prop>, String) {
    let mut out = Vec::new();
    let mut acc = 15.0;
    for w in lm.seawall.windows(2) {
        let (a, b) = (w[0], w[1]);
        let l = line::dist(a, b);
        let (dx, dz) = ((b[0] - a[0]) / l, (b[1] - a[1]) / l);
        let nn = if dx >= 0.0 { [-dz, dx] } else { [dz, -dx] };
        let mut s = acc;
        while s < l {
            let p = [a[0] + s * dx + 1.3 * nn[0], a[1] + s * dz + 1.3 * nn[1]];
            if dist_poly(&lm.europa, p) > 4.2 {
                // (yaw: game convention, 0 = +X, positive towards -Z: the arm points along +nn)
                out.push(Prop { kind: prop::LAMP, p: [p[0], t.ground_at(p[0], p[1]), p[1]], yaw: (-nn[1]).atan2(nn[0]), value: 0.0 });
            }
            s += 30.0;
        }
        acc = s - l;
    }
    let lamps = out.len();
    // The corner cafe's parasols on its terrace in front of it.
    for dx in [-8.0, -3.0, 2.0] {
        let p = [lm.cafe[0] + dx, lm.cafe[1] - 6.6];
        out.push(Prop { kind: prop::PARASOL, p: [p[0], t.ground_at(p[0], p[1]), p[1]], yaw: 0.0, value: 0.0 });
    }
    let msg = format!("seafront (Viale Europa Unita): {lamps} street lamps on the footpath, 3 parasols at the corner cafe");
    (out, msg)
}

/// The castle's bastion as `castle_parts` places it, grown by 1.2 m: OSM's city wall
/// traces its faces, and is left out there (the bastion's own walls stand in for it).
pub fn castle_walls(walls: &mut Vec<Wall>) -> String {
    let zone = rect([9939.0, 1085.5], 11.0, 11.0, 0.03);
    let mut out = Vec::new();
    let mut dropped = 0;
    for w in walls.drain(..) {
        if !w.pts.iter().any(|p| inside(&zone, *p)) {
            out.push(w);
            continue;
        }
        let mut run = Wall { pts: Vec::new(), foot: Vec::new(), top: Vec::new(), thick: w.thick, kind: w.kind };
        for i in 0..w.pts.len() {
            if inside(&zone, w.pts[i]) {
                dropped += 1;
                if run.pts.len() >= 2 {
                    out.push(run.clone());
                }
                run.pts.clear();
                run.foot.clear();
                run.top.clear();
                continue;
            }
            run.pts.push(w.pts[i]);
            run.foot.push(w.foot[i]);
            run.top.push(w.top[i]);
        }
        if run.pts.len() >= 2 {
            out.push(run);
        }
    }
    *walls = out;
    format!("castle: {dropped} points of the city wall along the bastion's faces left out")
}

/// The timber boardwalk across the boat beach east of the headland (OSM way 1088476805):
/// a plank deck 2 m wide a hand over the cobbles, a post each side every 4 m.
pub fn boardwalk(t: &SceneTerrain) -> (Vec<Wall>, String) {
    let line = [[10058.3, 1223.5], [10041.7, 1232.0], [10035.0, 1234.3], [10021.9, 1238.4]];
    let mut pts = Vec::new();
    for i in 0..line.len() - 1 {
        let (a, b) = (line[i], line[i + 1]);
        let n = (line::dist(a, b) / 2.0).ceil().max(1.0) as usize;
        for j in 0..n {
            let f = j as f64 / n as f64;
            pts.push([a[0] + f * (b[0] - a[0]), a[1] + f * (b[1] - a[1])]);
        }
    }
    pts.push(line[line.len() - 1]);
    // (it ends where the seafront's street begins: kept 1.5 m clear of every formation)
    pts.retain(|p| t.formation_gap(p[0], p[1]) > 1.5);
    let g: Vec<f64> = pts.iter().map(|p| t.ground_at(p[0], p[1])).collect();
    let deck = Wall { pts: pts.clone(), foot: g.iter().map(|y| y - 0.3).collect(), top: g.iter().map(|y| y + 0.3).collect(), thick: 2.0, kind: wall::BOARDWALK };
    let mut out = vec![deck];
    for (k, p) in pts.iter().enumerate().step_by(2) {
        let q = pts[(k + 1).min(pts.len() - 1)];
        let q0 = pts[k.saturating_sub(1)];
        let l = line::dist(q0, q).max(1e-6);
        let (d, nrm) = ([(q[0] - q0[0]) / l, (q[1] - q0[1]) / l], [-(q[1] - q0[1]) / l, (q[0] - q0[0]) / l]);
        for s in [-0.95, 0.95] {
            let c = [p[0] + s * nrm[0], p[1] + s * nrm[1]];
            let a = [c[0] - 0.06 * d[0], c[1] - 0.06 * d[1]];
            let b = [c[0] + 0.06 * d[0], c[1] + 0.06 * d[1]];
            out.push(Wall { pts: vec![a, b], foot: vec![g[k] - 0.2; 2], top: vec![g[k] + 1.1; 2], thick: 0.12, kind: wall::BOARDWALK });
        }
    }
    let msg = format!("boat beach: timber boardwalk {:.0} m with {} posts", line::length(&pts), out.len() - 1);
    (out, msg)
}

/// A big rounded boulder (8 corners, a low peak) of radius `r`, `above` over the sea or the
/// ground, pale stone.
fn boulder(t: &SceneTerrain, c: P2, r: f64, above: f64, seed: u64, rgb: [u8; 3]) -> Building {
    let mut s = seed.wrapping_mul(0x9E37_79B9_7F4A_7C15) | 1;
    let mut rnd = || {
        s ^= s << 13;
        s ^= s >> 7;
        s ^= s << 17;
        (s >> 11) as f64 / (1u64 << 53) as f64
    };
    let n = 8;
    let mut pts: Vec<P2> = (0..n)
        .map(|k| {
            let a = std::f64::consts::TAU * (k as f64 + 0.2 * rnd()) / n as f64;
            let rr = r * (0.88 + 0.24 * rnd());
            [c[0] + rr * a.cos(), c[1] + 0.85 * rr * a.sin()]
        })
        .collect();
    ccw(&mut pts);
    let sl = t.sea_level();
    let g = t.ground_at(c[0], c[1]).max(sl - 4.0);
    let top = [rgb[0].saturating_add(10), rgb[1].saturating_add(10), rgb[2].saturating_add(8)];
    Building { pts, foot: g - 1.0, floor: g.max(sl), height: 0.62 * above, roof: roof::ROCK, roof_h: 0.38 * above, ridge: 0.0, wall_rgb: rgb, roof_rgb: top }
}

/// Where the shore is going north (-z) from `z0` at `x`: the first z with the ground under
/// the sea level.
fn shore_z(t: &SceneTerrain, x: f64, z0: f64) -> Option<f64> {
    let sl = t.sea_level();
    let mut z = z0;
    let mut land = false;
    while z > z0 - 400.0 {
        let g = t.ground_at(x, z);
        if g > sl + 0.5 {
            land = true;
        } else if land && g < sl {
            return Some(z);
        }
        z -= 1.0;
    }
    None
}

/// A convex polygon moved in by `d` on every side.
fn inset_poly(pts: &[P2], d: f64) -> Vec<P2> {
    let n = pts.len();
    let c = centroid(pts);
    let lines: Vec<(P2, P2)> = (0..n)
        .map(|i| {
            let (a, b) = (pts[i], pts[(i + 1) % n]);
            let l = line::dist(a, b).max(1e-9);
            let mut nv = [-(b[1] - a[1]) / l, (b[0] - a[0]) / l];
            if (c[0] - a[0]) * nv[0] + (c[1] - a[1]) * nv[1] < 0.0 {
                nv = [-nv[0], -nv[1]];
            }
            ([a[0] + d * nv[0], a[1] + d * nv[1]], [(b[0] - a[0]) / l, (b[1] - a[1]) / l])
        })
        .collect();
    (0..n)
        .map(|i| {
            let (p, u) = lines[(i + n - 1) % n];
            let (q, v) = lines[i];
            // p + s u = q + r v
            let den = u[0] * v[1] - u[1] * v[0];
            if den.abs() < 1e-9 {
                return q;
            }
            let s = ((q[0] - p[0]) * v[1] - (q[1] - p[1]) * v[0]) / den;
            [p[0] + s * u[0], p[1] + s * u[1]]
        })
        .collect()
}

/// The direction (radians from +X towards +Z) and length of a polygon's longest edge.
fn long_edge(pts: &[P2]) -> (f64, f64) {
    let n = pts.len();
    (0..n)
        .map(|i| {
            let (a, b) = (pts[i], pts[(i + 1) % n]);
            ((b[1] - a[1]).atan2(b[0] - a[0]), line::dist(a, b))
        })
        .max_by(|a, b| a.1.total_cmp(&b.1))
        .unwrap_or((0.0, 0.0))
}


fn centroid(pts: &[P2]) -> P2 {
    let n = pts.len() as f64;
    [pts.iter().map(|p| p[0]).sum::<f64>() / n, pts.iter().map(|p| p[1]).sum::<f64>() / n]
}

fn inside(poly: &[P2], p: P2) -> bool {
    let mut c = false;
    let n = poly.len();
    for i in 0..n {
        let (a, b) = (poly[i], poly[(i + 1) % n]);
        if (a[1] > p[1]) != (b[1] > p[1]) && p[0] < a[0] + (p[1] - a[1]) * (b[0] - a[0]) / (b[1] - a[1]) {
            c = !c;
        }
    }
    c
}

fn overlaps(b: &Building, poly: &[P2]) -> bool {
    b.pts.iter().any(|p| inside(poly, *p)) || poly.iter().any(|p| inside(&b.pts, *p)) || inside(poly, centroid(&b.pts))
}

/// The buildings, rocks and other solid landmarks; existing buildings they replace are
/// removed. Returns report lines.
pub fn buildings(lm: &Landmarks, t: &SceneTerrain, out: &mut Vec<Building>) -> Vec<String> {
    let mut rep = Vec::new();
    let mut add: Vec<Building> = Vec::new();
    // --- Viale Europa Unita (the seafront east of the station): the beach kiosks and lido
    // cabins on the sea side of the seawall are single-storey and white (the lidar's boxes
    // took the palms round them for a storey and a tile roof), and the cafe at the corner of
    // the side street to the station is a low pavilion, its terrace under cream parasols.
    let mut kiosks = 0;
    for b in out.iter_mut() {
        let c = centroid(&b.pts);
        if c[0] > 10690.0 && c[0] < 10890.0 && seaward_of_seawall(lm, c) && dist_poly(&lm.seawall, c) < 40.0 {
            b.roof = roof::FLAT;
            b.height = 3.0;
            b.roof_h = 0.0;
            b.wall_rgb = [236, 234, 226];
            b.roof_rgb = [214, 210, 200];
            kiosks += 1;
        }
    }
    let mut cafe = false;
    if let Some(b) = out.iter_mut().find(|b| line::dist(centroid(&b.pts), lm.cafe) < 4.0) {
        b.roof = roof::FLAT;
        b.height = 3.3;
        b.roof_h = 0.0;
        b.wall_rgb = [234, 226, 204];
        b.roof_rgb = [206, 198, 182];
        cafe = true;
    }
    // White gazebos on the sand beside the kiosks (square canopies on posts).
    let mut gazebos = 0;
    for (k, c) in lm.gazebos.iter().enumerate() {
        let fp = rect(*c, 3.6, 3.6, -0.2);
        if seaward_of_seawall(lm, *c) && t.ground_at(c[0], c[1]) > t.sea_level() + 0.5 && !out.iter().chain(add.iter()).any(|b| line::dist(centroid(&b.pts), *c) < 5.0) {
            add.push(building(t, fp, 2.4, roof::SHELTER, 0.6, -0.2 + 0.1 * k as f64, [244, 244, 240], [246, 246, 242]));
            gazebos += 1;
        }
    }
    // --- The rock breakwater off the fishing beach's jetty (orthophoto): pale boulders
    // in a row out to the north-east, their tops 1-2 m over the sea.
    {
        let (a, z) = (lm.breakwater[0], lm.breakwater[1]);
        let l = line::dist(a, z);
        let n = (l / 2.8).round() as usize;
        for k in 0..=n {
            let f = k as f64 / n as f64;
            let j = frac(k as f64 * 0.618);
            let c = [a[0] + f * (z[0] - a[0]) + 0.8 * (j - 0.5), a[1] + f * (z[1] - a[1]) + 0.8 * (frac(k as f64 * 0.37) - 0.5)];
            let v = (j * 18.0) as u8;
            add.push(boulder(t, c, 1.6 + 0.6 * j, 1.1 + 0.8 * frac(k as f64 * 0.41), 900 + k as u64, [196 + v, 188 + v, 168 + v]));
        }
        rep.push(format!("fishing beach: the rock breakwater beyond the jetty, {} pale boulders", n + 1));
    }
    // --- The riverbed sculpture in the Tusa's gravel bed below the motorway viaduct: two
    // upright slabs (white behind, black in front), about 18 m, on a low base.
    {
        let mut b = building(t, rect(lm.sculpture, 3.2, 12.0, 0.0), 17.5, roof::SCULPTURE, 0.0, 0.0, [235, 235, 228], [20, 20, 22]);
        b.height = 17.5;
        rep.push(format!("riverbed sculpture at ({:.0}, {:.0}): floor {:.1} m, 17.5 m tall", lm.sculpture[0], lm.sculpture[1], b.floor));
        add.push(b);
    }
    rep.push(format!("seafront (Viale Europa Unita): {kiosks} beach kiosks low and white, {gazebos} white gazebos on the sand beside them; the corner cafe {}", if cafe { "a low pavilion" } else { "not found" }));
    // --- Torre Selichente: a square stone tower, about 12 m, its low annex to the east,
    // two houses (the lidar's and OSM's own: kept), drawn here only where missing.
    // (grey-ochre rubble masonry: the owner's photo's warm honey with some grey mixed in,
    // as a photo from the landward side shows it)
    let stone = [190, 166, 128];
    let tower = rect(lm.torre, 9.0, 9.0, 0.30);
    add.push(building(t, tower.clone(), 12.0, roof::TOWER, 0.0, 0.0, stone, [170, 146, 108]));
    add.push(building(t, rect([6338.8, 653.0], 6.0, 5.5, 0.30), 3.0, roof::GABLE, 1.1, 0.30 + std::f64::consts::FRAC_PI_2, [228, 220, 204], [176, 92, 62]));
    rep.push(format!(
        "Torre Selichente: tower at ({:.1}, {:.1}) from the lidar (14.1 m over the ground) and the orthophoto (its square roof); {:.1} m from the owner's point",
        lm.torre[0],
        lm.torre[1],
        line::dist(lm.torre, lm.torre_owner)
    ));
    // --- The castle on the headland (Castello di San Giorgio; OSM's one footprint of the
    // whole complex is replaced by its parts as the lidar surface model and the orthophoto
    // show them, and the owner's photos): the crenellated bastion on the seaward tip, the
    // tall plain keep up on the headland's south end, the low tiled wing between them along
    // the west cliff, the flat-roofed house against the keep's west side, a low stone hut
    // on the bastion's terrace. (The walls along the cliffs are OSM's city wall.)
    let castle = castle_parts(t);
    rep.push(format!(
        "castle: bastion {:.1} m square, crenel sills at {:.1} m, merlons to {:.1} m ({:.1} m over the foot of its seaward face); keep {:.1} m square, top at {:.1} m ({:.1} m over its floor)",
        line::dist(castle[0].pts[0], castle[0].pts[1]),
        castle[0].floor + castle[0].height,
        castle[0].floor + castle[0].height + castle[0].roof_h,
        castle[0].floor + castle[0].height + castle[0].roof_h - castle[0].foot,
        line::dist(castle[1].pts[0], castle[1].pts[1]),
        castle[1].floor + castle[1].height,
        castle[1].height
    ));
    add.extend(castle);
    // Boulders at the foot of the headland: one very large rounded one just off the tip,
    // smaller ones round it (orthophoto).
    let boulders: [(P2, f64, f64); 5] = [([9932.5, 1058.0], 4.0, 3.2), ([9920.5, 1058.5], 3.0, 2.3), ([9941.5, 1061.0], 2.3, 1.7), ([9926.0, 1052.5], 1.5, 1.1), ([9913.5, 1062.0], 1.8, 1.4)];
    for (k, (c, r, h)) in boulders.iter().enumerate() {
        add.push(boulder(t, *c, *r, *h, 500 + k as u64, [196, 184, 160]));
    }
    // Dark rocks standing in the shallows off the beach west of the headland, 20-60 m out
    // (where the seabed there is 0.4-2.5 m down).
    let mut shallows = 0;
    for (k, x) in [9868.0, 9842.0, 9806.0, 9771.0, 9733.0, 9690.0].iter().enumerate() {
        let Some(zs) = shore_z(t, *x, 1200.0) else { continue };
        let out_m = 22.0 + 8.0 * (k % 4) as f64;
        let c = [*x + 3.0 * ((k * 7) % 3) as f64, zs - out_m];
        let d = t.sea_level() - t.ground_at(c[0], c[1]);
        if !(0.4..2.5).contains(&d) {
            continue;
        }
        add.push(rock_building(t, rock(c, 1.0 + 0.5 * (k % 3) as f64, 700 + k as u64), 1.0 + 0.4 * (k % 2) as f64, 84));
        shallows += 1;
    }
    rep.push(format!("headland: {} boulders at its foot; {shallows} dark rocks in the shallows off the beach to the west", boulders.len()));
    // The seafront building on the fishing beach below the castle (the restaurant; OSM's
    // footprint, left out where it touches the street behind it; the lidar shows its top at
    // 13.5 m over 3.5 m ground): bare golden sandstone, two storeys, a plain parapet with
    // the low tile roof hidden behind it (drawn flat); its footprint pulled in until clear
    // of the street's formation.
    let front = [[9979.2, 1107.5], [9987.7, 1133.5], [9975.5, 1137.2], [9967.9, 1111.9]];
    let clear_of_streets = |fp: &[P2]| {
        (0..fp.len()).all(|i| {
            let (a, b) = (fp[i], fp[(i + 1) % fp.len()]);
            (0..=20).all(|j| {
                let f = j as f64 / 20.0;
                t.formation_gap(a[0] + f * (b[0] - a[0]), a[1] + f * (b[1] - a[1])) > 0.6
            })
        })
    };
    let mut seafront = false;
    // (its south end, where the street's turning circle touches it, cut back as needed)
    let along = [(front[0][0] - front[1][0]) / line::dist(front[0], front[1]), (front[0][1] - front[1][1]) / line::dist(front[0], front[1])];
    for cut in [0.0, 1.0, 2.0, 3.0, 4.0, 5.0, 6.0, 7.0, 8.0] {
        let mut fp = front.to_vec();
        for k in [1, 2] {
            fp[k] = [fp[k][0] + cut * along[0], fp[k][1] + cut * along[1]];
        }
        ccw(&mut fp);
        let fp = inset_poly(&fp, 0.5);
        if clear_of_streets(&fp) {
            let mut b = building(t, fp, 0.0, roof::RESTAURANT, 2.2, 0.0, [196, 156, 98], [178, 94, 62]);
            b.height = (13.4 - b.floor).max(7.0);
            add.push(b);
            rep.push(format!("seafront sandstone building on the fishing beach: its south end cut back {cut:.1} m off the street"));
            seafront = true;
            break;
        }
    }
    if !seafront {
        rep.push("seafront sandstone building: no room clear of the street".to_string());
    }
    // --- Rock islets off the headland's tip (orthophoto) and the boulder breakwater at
    // the west end of the fishing beach.
    let islets: [(P2, f64, f64); 9] = [
        ([9934.0, 1000.0], 9.0, 6.0),
        ([9948.0, 1020.0], 7.0, 5.0),
        ([9922.0, 1035.0], 3.5, 2.5),
        ([9910.0, 1045.0], 3.0, 2.0),
        ([9923.5, 1043.0], 2.5, 1.6),
        ([9970.0, 1041.5], 3.5, 2.2),
        ([9926.5, 1026.0], 2.2, 1.4),
        ([9942.0, 1032.5], 2.0, 1.2),
        ([9931.0, 1009.0], 4.0, 3.0),
    ];
    for (k, (c, r, h)) in islets.iter().enumerate() {
        // (warm ochre-tan sandstone, the headland's own rock, a little varied)
        let mut b = rock_building(t, rock(*c, *r, 100 + k as u64), *h, 118);
        let v = (k as u8 % 3) * 8;
        b.wall_rgb = [168 + v, 140 + v, 100 + v];
        b.roof_rgb = [186 + v, 158 + v, 116 + v];
        add.push(b);
    }
    // The big tilted slab at the east end of the west beach, where it meets the water:
    // about 15 m long and 8 m high, its long side along the shore.
    let slab = shore_z(t, 9902.0, 1200.0).map(|zs| {
        let c = [9902.0, zs - 3.0];
        let mut b = rock_building(t, rect(c, 7.0, 15.0, -0.55), 8.0, 120);
        b.height = 1.5;
        b.roof_h = 6.5;
        b.wall_rgb = [174, 146, 106];
        b.roof_rgb = [190, 162, 120];
        add.push(b);
        c
    });
    rep.push(match slab {
        Some(c) => format!("headland: the tilted rock slab at the west beach's east end at ({:.0}, {:.0})", c[0], c[1]),
        None => "headland: the tilted rock slab: no shore found".into(),
    });
    let bw = ([9962.0, 1072.0], [9950.0, 1052.0]);
    let n_bw = 12;
    for k in 0..n_bw {
        let f = k as f64 / (n_bw - 1) as f64;
        let c = [bw.0[0] + f * (bw.1[0] - bw.0[0]) + if k % 2 == 0 { 1.2 } else { -1.2 }, bw.0[1] + f * (bw.1[1] - bw.0[1])];
        add.push(rock_building(t, rock(c, 1.6 + 0.4 * ((k * 7) % 3) as f64, 300 + k as u64), 1.6 + 0.3 * (k % 3) as f64, 150 + (k as u8 % 4) * 8));
    }
    rep.push(format!("headland: {} islet rocks; breakwater of {n_bw} boulders", islets.len()));
    // --- Camping Lo Scoglio: caravans and tents on the pitches between the beach and the
    // SS113, round the existing buildings and clear of the roads.
    let pitches = [[8126.0, 1166.0], [8248.0, 1164.0], [8248.0, 1186.0], [8126.0, 1188.0]];
    let (mut caravans, mut tents, mut cars, mut awnings) = (0, 0, 0, 0);
    let mut k = 0u64;
    let hash = |k: u64, salt: u64| ((k.wrapping_mul(2654435761) ^ salt.wrapping_mul(0x9E37_79B9)).wrapping_mul(0x2545_F491_4F6C_DD1D) >> 40) as f64 / (1u64 << 24) as f64;
    let mut z = 1169.0;
    while z < 1186.0 {
        let mut x = 8130.0 + if (z as i64) % 2 == 0 { 0.0 } else { 4.0 };
        while x < 8246.0 {
            k += 1;
            let h = hash(k, 1);
            // (up to 1.5 m off the row, turned up to 20 degrees either way)
            let c = [x + 3.0 * (hash(k, 2) - 0.5), z + 3.0 * (hash(k, 3) - 0.5)];
            x += 7.5 + 2.0 * hash(k, 4);
            let g = t.ground_at(c[0], c[1]);
            if !inside(&pitches, c) || !(3.5..12.0).contains(&g) || t.formation_gap(c[0], c[1]) < 4.0 || h < 0.2 {
                continue;
            }
            let ang = 0.15 + 0.70 * (hash(k, 5) - 0.5) + if hash(k, 6) < 0.3 { std::f64::consts::FRAC_PI_2 } else { 0.0 };
            let caravan = hash(k, 7) < 0.55;
            let fp = if caravan { rect(c, 2.3, 6.5, ang) } else { rect(c, 2.6, 3.0, ang) };
            // (clear of the access lane's formation, and of each other)
            if fp.iter().any(|q| t.formation_gap(q[0], q[1]) < 1.5) || out.iter().chain(add.iter()).any(|b| overlaps(b, &fp) || b.pts.iter().any(|q| line::dist(*q, c) < 3.5)) {
                continue;
            }
            let side = [-ang.sin(), ang.cos()];
            if caravan {
                caravans += 1;
                add.push(building(t, fp, 2.5, roof::FLAT, 0.0, 0.0, [232, 230, 222], [214, 212, 206]));
                // An awning on the door side of some, a parked car beside others.
                let r = hash(k, 8);
                if r < 0.4 {
                    let ac = [c[0] + 2.3 * side[0], c[1] + 2.3 * side[1]];
                    let col = [[64, 112, 150], [176, 120, 64], [96, 128, 84]][(k % 3) as usize];
                    add.push(building(t, rect(ac, 2.2, 4.0, ang), 2.2, roof::SHELTER, 0.15, ang, col, col));
                    awnings += 1;
                } else if r < 0.7 {
                    let cc = [c[0] - 3.0 * side[0], c[1] - 3.0 * side[1]];
                    let cfp = rect(cc, 1.8, 4.2, ang + 0.1);
                    if !cfp.iter().any(|q| t.formation_gap(q[0], q[1]) < 1.5) && !out.iter().chain(add.iter()).any(|b| overlaps(b, &cfp)) {
                        let col = [[150, 150, 152], [40, 44, 52], [160, 40, 36], [220, 220, 216]][(k % 4) as usize];
                        add.push(building(t, cfp, 1.0, roof::HIP, 0.45, ang + 0.1, col, col));
                        cars += 1;
                    }
                }
            } else {
                tents += 1;
                let col = [[70, 110, 70], [200, 120, 50], [60, 90, 150]][(k % 3) as usize];
                add.push(building(t, fp, 0.25, roof::GABLE, 1.5, ang, col, col));
            }
        }
        z += 6.0 + 2.0 * hash(k, 9);
    }
    rep.push(format!("Camping Lo Scoglio: {caravans} caravans ({awnings} with awnings), {tents} tents, {cars} parked cars on its pitches"));
    // The restaurant's open pergola terrace running out from the building's sea end
    // towards the rocks (OSM's second footprint there; the lidar shows it 1-1.5 m over the
    // ground: a light roof): a flat dark roof on thin posts, and a line of pale quarry
    // boulders along the top of the beach in front of it as sea defence.
    let mut pergola = vec![[9968.9, 1089.6], [9981.4, 1098.5], [9979.0, 1102.6], [9966.0, 1094.6]];
    ccw(&mut pergola);
    if clear_of_streets(&pergola) {
        let (ridge, _) = long_edge(&pergola);
        add.push(building(t, pergola, 2.9, roof::SHELTER, 0.15, ridge, [64, 58, 50], [92, 80, 62]));
        rep.push("seafront: the restaurant's pergola terrace off the sandstone building's sea end".to_string());
    }
    let (q0, q1) = ([9971.0, 1085.0], [9988.0, 1097.5]);
    let mut defence = 0;
    for k in 0..8 {
        let f = (k as f64 + 0.5) / 8.0;
        let c = [q0[0] + f * (q1[0] - q0[0]) + 0.4 * (k % 2) as f64, q0[1] + f * (q1[1] - q0[1]) - 0.5 * (k % 2) as f64];
        let g = t.ground_at(c[0], c[1]);
        if g < t.sea_level() + 0.3 || t.formation_gap(c[0], c[1]) < 2.0 {
            continue;
        }
        add.push(boulder(t, c, 0.9 + 0.25 * (k % 3) as f64, 1.1 + 0.2 * (k % 2) as f64, 900 + k as u64, [214, 208, 194]));
        defence += 1;
    }
    rep.push(format!("seafront: {defence} pale quarry boulders along the top of the fishing beach"));
    // The steel pyramid on the hill east of the village: OSM's triangular footprint (a
    // building there, drawn as a house till now) becomes the sculpture.
    let mut pyr = 0;
    for b in out.iter_mut().filter(|b| b.pts.len() == 3 && line::dist(centroid(&b.pts), lm.pyramid) < 20.0) {
        b.roof = roof::PYRAMID;
        b.height = 30.0;
        b.roof_h = 0.0;
        b.wall_rgb = [122, 64, 36];
        b.roof_rgb = [168, 120, 88];
        pyr += 1;
        let c = centroid(&b.pts);
        // (the summit: the highest ground within 150 m)
        let mut top = (f64::NEG_INFINITY, c);
        for k in -15..=15 {
            for i in -15..=15 {
                let p = [c[0] + 10.0 * i as f64, c[1] + 10.0 * k as f64];
                let g = t.ground_at(p[0], p[1]);
                if g > top.0 {
                    top = (g, p);
                }
            }
        }
        rep.push(format!(
            "pyramid at ({:.1}, {:.1}): floor {:.1} m, apex {:.1} m; the highest ground within 150 m {:.1} m at ({:.0}, {:.0}), {:.0} m off",
            c[0],
            c[1],
            b.floor,
            b.floor + b.height,
            top.0,
            top.1[0],
            top.1[1],
            line::dist(c, top.1)
        ));
    }
    if pyr == 0 {
        rep.push("pyramid: OSM's footprint not found".to_string());
    }
    // --- Castel di Tusa station (owner's photos; lidar 2008; orthophoto 2019).
    let late = station_buildings(t, out, &mut rep);
    // Existing buildings under the new ones are replaced, in their slots (the buildings
    // after them keep their indices, which seed their details).
    let n_add = add.len();
    let gone: Vec<usize> = (0..out.len()).filter(|&i| add.iter().filter(|a| a.height > 3.0).any(|a| overlaps(&out[i], &a.pts))).collect();
    let mut add = add.into_iter();
    let mut drop = Vec::new();
    for &i in &gone {
        match add.next() {
            Some(a) => out[i] = a,
            None => drop.push(i),
        }
    }
    for i in drop.into_iter().rev() {
        out.remove(i);
    }
    rep.push(format!("landmarks: {} buildings and rocks added, {} existing buildings replaced", n_add, gone.len()));
    out.extend(add);
    // (the station's after them all: no other building's slot moves)
    out.extend(late);
    rep
}

/// The part of the convex polygon `pts` between `x0` and `x1` (counter-clockwise kept).
fn clip_x(pts: &[P2], x0: f64, x1: f64) -> Vec<P2> {
    let mut poly = pts.to_vec();
    for (bound, keep_hi) in [(x0, true), (x1, false)] {
        let inside = |p: P2| if keep_hi { p[0] >= bound } else { p[0] <= bound };
        let mut out = Vec::new();
        for i in 0..poly.len() {
            let (a, b) = (poly[i], poly[(i + 1) % poly.len()]);
            if inside(a) {
                out.push(a);
            }
            if inside(a) != inside(b) {
                let f = (bound - a[0]) / (b[0] - a[0]);
                out.push([bound, a[1] + f * (b[1] - a[1])]);
            }
        }
        poly = out;
    }
    poly
}

/// The station at Castel di Tusa. The building by the main road at the west end of the
/// yard (OSM 1088463745, one footprint, drawn as a 24 m row of town fronts till now) is a
/// brick tower and lower parts: the lidar surface (2 m, flown 2008) reads a 6-9 m plateau
/// at 24.2-24.4 m round (10738.5, 1416), the orthophoto (2019) a 10-11 m flat roof there,
/// the rest 20.5 m to its west (kept) and 21.6 m to its east. The owner's photos show the
/// tower octagonal, brick, on a sandstone base storey, under a hipped tile roof (newer
/// than the flight; its height here a judgement: 2.5 m over the lidar's top), and the part
/// east of it two storeys over the yard (its top taken as 15.8 m, against the lidar's). The station
/// building (OSM 406593751, industrial, left out for a road's verge at its north-east
/// corner; only a lidar box over its west half till now): 40 x 11 m, eaves 4.6 m and
/// ridge 6 m over the yard in the lidar; in the photos a two-storey main block with cream
/// walls under a hipped terracotta roof (drawn as a station: string course, arched doors,
/// tall shuttered windows) and a lower white wing toward the forecourt. Returns the
/// buildings to add after the others (`out` changed in place).
fn station_buildings(t: &SceneTerrain, out: &mut [Building], rep: &mut Vec<String>) -> Vec<Building> {
    const SANDSTONE: [u8; 3] = [208, 184, 140];
    const WHITE: [u8; 3] = [232, 230, 222];
    const BRICK: [u8; 3] = [176, 100, 70];
    const TILE: [u8; 3] = [180, 92, 62];
    const CREAM: [u8; 3] = [236, 226, 198];
    let mut late = Vec::new();
    let tower_c = [10738.5, 1416.0];
    let annex = [[10754.9, 1408.5], [10756.2, 1416.6], [10733.9, 1423.9], [10703.9, 1428.8], [10701.5, 1418.6]];
    let mut annex = annex.to_vec();
    ccw(&mut annex);
    match out.iter().position(|b| line::dist(centroid(&b.pts), centroid(&annex)) < 2.0 && b.pts.len() == annex.len()) {
        Some(i) => {
            // The tower: an octagon 10 m across its flats.
            let r = 5.0 / (std::f64::consts::PI / 8.0).cos();
            let mut oct: Vec<P2> = (0..8).map(|k| {
                let a = std::f64::consts::PI / 8.0 + k as f64 * std::f64::consts::PI / 4.0;
                [tower_c[0] + r * a.cos(), tower_c[1] + r * a.sin()]
            }).collect();
            ccw(&mut oct);
            let mut tower = building(t, oct, 0.0, roof::OCTAGON, 2.5, 0.0, BRICK, TILE);
            tower.height = 24.3 - tower.floor;
            // The lower parts, west and east of it (each under 18 m: drawn as one house).
            let part = |x0: f64, x1: f64, top: f64, wall: [u8; 3]| {
                let mut b = building(t, clip_x(&annex, x0, x1), 0.0, roof::FLAT, 0.0, 0.0, wall, [196, 190, 178]);
                b.height = (top - b.floor).max(3.0);
                b
            };
            out[i] = part(10701.0, 10718.0, 20.5, SANDSTONE);
            late.push(part(10718.0, 10733.6, 20.5, SANDSTONE));
            late.push(part(10743.4, 10757.0, 15.8, WHITE));
            rep.push(format!(
                "station: the building by the main road made an octagonal brick tower (eaves {:.1} m, floor {:.1} m) and three lower parts (tops 20.5 and 15.8 m)",
                tower.floor + tower.height,
                tower.floor
            ));
            late.push(tower);
        }
        None => rep.push("station: the building by the main road not found".to_string()),
    }
    // The station building: in place of the lidar box over its west half, or added.
    let mut fp = vec![[10809.0, 1399.6], [10848.8, 1399.8], [10848.8, 1410.6], [10808.9, 1410.4]];
    ccw(&mut fp);
    // (its north-east corner cut back off the verge)
    let mut cut = 0.0;
    while cut < 3.0 && fp.iter().any(|p| t.formation_gap(p[0], p[1]) < 0.5) {
        cut += 0.25;
        for p in fp.iter_mut().filter(|p| p[0] > 10840.0) {
            p[0] = 10848.8 - cut;
        }
    }
    if fp.iter().all(|p| t.formation_gap(p[0], p[1]) >= 0.5) {
        // The owner's photo from the forecourt: a two-storey main block under a hipped roof
        // and, toward the forecourt (west), a lower white wing with a flat roof. The lidar
        // reads 4.5-5.0 m eaves and a 5.5-6.1 m ridge over the whole footprint (single
        // storey in 2008): the photo is followed for the main block (eaves 8.6 m over the
        // ground, the photo's two storeys), the lidar for the wing (4.6 m).
        let main = clip_x(&fp, WING_END, 10860.0);
        let wing = clip_x(&fp, 10800.0, WING_END);
        let mut st = building(t, main.clone(), 0.0, roof::HIP, 2.2, 0.0, CREAM, TILE);
        let c = centroid(&main);
        st.height = (t.ground_at(c[0], c[1]) + 8.6 - st.floor).max(7.0);
        let mut wg = building(t, wing.clone(), 0.0, roof::FLAT, 0.0, 0.0, WHITE, [204, 200, 190]);
        let c = centroid(&wing);
        wg.height = (t.ground_at(c[0], c[1]) + 4.6 - wg.floor).max(3.0);
        let msg = format!(
            "station: the station building 40 x 11 m (its east end cut back {cut:.2} m): a two-storey main block {:.1} m long, cream under a hipped tile roof (eaves {:.1} m over its floor), and a white single-storey wing {:.1} m long with a flat roof",
            extent_x(&main),
            st.height,
            extent_x(&wing)
        );
        let box_at = out.iter().position(|b| inside(&fp, centroid(&b.pts)) && b.floor + b.height < 16.0);
        match box_at {
            Some(i) => out[i] = st,
            None => late.push(st),
        }
        late.push(wg);
        rep.push(msg);
    } else {
        rep.push("station: the station building on a road formation: left out".to_string());
    }
    late
}

/// Where the station's white wing (west) ends and its two-storey main block begins [x, m].
const WING_END: f64 = 10825.0;

/// A polygon's extent along x [m].
fn extent_x(pts: &[P2]) -> f64 {
    let (lo, hi) = pts.iter().fold((f64::INFINITY, f64::NEG_INFINITY), |a, p| (a.0.min(p[0]), a.1.max(p[0])));
    hi - lo
}

/// The station forecourt's white boundary wall on its track side (owner's photo from the
/// forecourt; the lidar reads a 1-1.7 m ridge along z 1410 from x 10794 to 10806, the 2 m
/// grid's blur of a thin wall; the orthophoto a thin line there): rendered and
/// whitewashed, 2.0 m high, from the road's verge to the station wing's south-west corner.
pub fn station_wall(t: &SceneTerrain) -> (Vec<Wall>, String) {
    let (a, b) = ([10797.5, 1410.15], [10808.9, 1410.35]);
    let n = line::dist(a, b).ceil() as usize;
    let pts: Vec<P2> = (0..=n).map(|k| {
        let f = k as f64 / n as f64;
        [a[0] + f * (b[0] - a[0]), a[1] + f * (b[1] - a[1])]
    }).collect();
    if pts.iter().any(|p| t.formation_gap(p[0], p[1]) < 0.2) {
        return (vec![], "station: the forecourt's boundary wall on a road formation: left out".to_string());
    }
    let g: Vec<f64> = pts.iter().map(|p| t.ground_at(p[0], p[1])).collect();
    let w = Wall { pts, foot: g.iter().map(|y| y - 0.3).collect(), top: g.iter().map(|y| y + 2.0).collect(), thick: 0.3, kind: wall::RENDERED };
    let msg = format!("station: the forecourt's white boundary wall, {:.1} m along its track side, 2.0 m high", line::dist(a, b));
    (vec![w], msg)
}

/// The ground cover of the landmarks: Torre Selichente's lawn and gravel forecourt, the
/// camping's gravel lane past the end of its asphalt one, the fishing beach's darker lower
/// part.
pub fn cover(lm: &Landmarks, cg: &mut CoverGrid, t: &SceneTerrain) -> Vec<String> {
    // Viale Europa Unita: the footpath along the seawall, paved, from the parapet to the
    // carriageway (up to 6 m).
    let mut paved = 0;
    {
        let mut x = 10500.0;
        while x < 10880.0 {
            let mut z = 1270.0;
            while z < 1360.0 {
                let p = [x, z];
                let d = dist_poly(&lm.seawall, p);
                if d < 6.0 && !seaward_of_seawall(lm, p) && t.formation_gap(x, z) > 0.0 && cg.at(x, z) != Cover::Sea {
                    let (i, k) = (((x - cg.x0) / cg.cell).floor(), ((z - cg.z0) / cg.cell).floor());
                    if i >= 0.0 && k >= 0.0 && (i as usize) < cg.nx && (k as usize) < cg.nz {
                        cg.set(i as usize, k as usize, Cover::Paved);
                        paved += 1;
                    }
                }
                z += 2.0;
            }
            x += 2.0;
        }
    }
    let mut lawn = vec![[6300.0, 652.0], [6318.0, 650.0], [6320.0, 665.0], [6302.0, 667.0]];
    ccw(&mut lawn);
    let mut n = 0;
    let paint = |cg: &mut CoverGrid, p: P2, c: Cover, n: &mut usize| {
        let (i, k) = (((p[0] - cg.x0) / cg.cell).round(), ((p[1] - cg.z0) / cg.cell).round());
        if i >= 0.0 && k >= 0.0 && (i as usize) < cg.nx && (k as usize) < cg.nz {
            cg.set(i as usize, k as usize, c);
            *n += 1;
        }
    };
    let step = cg.cell * 0.5;
    let mut z = 648.0;
    while z < 670.0 {
        let mut x = 6298.0;
        while x < 6322.0 {
            if inside(&lawn, [x, z]) {
                paint(cg, [x, z], Cover::Grass, &mut n);
            }
            x += step;
        }
        z += step;
    }
    // The green bank below the arch viaduct's west end: scrub.
    let mut bank = lm.bank.to_vec();
    ccw(&mut bank);
    let mut z = lm.bank_box[2];
    while z <= lm.bank_box[3] {
        let mut x = lm.bank_box[0];
        while x <= lm.bank_box[1] {
            if inside(&bank, [x, z]) {
                paint(cg, [x, z], Cover::Scrub, &mut n);
            }
            x += step;
        }
        z += step;
    }
    // Torre Selichente's gravel forecourt at the end of its drive (room to turn).
    let yard = lm.torre_lane[lm.torre_lane.len() - 1];
    let mut z = yard[1] - 7.0;
    while z <= yard[1] + 7.0 {
        let mut x = yard[0] - 7.0;
        while x <= yard[0] + 7.0 {
            if line::dist([x, z], yard) <= 6.5 {
                paint(cg, [x, z], Cover::Gravel, &mut n);
            }
            x += step;
        }
        z += step;
    }
    // The fishing beach below the castle (Lampare): coarse grey-brown sand low down (drawn
    // in the ballast's grey-brown), the pale cobbles only in a belt along its top.
    let mut beach = lm.lampare.to_vec();
    ccw(&mut beach);
    let mut dark = 0;
    let sl = t.sea_level();
    let mut z = 1060.0;
    while z <= 1222.0 {
        let mut x = 9940.0;
        while x <= 10062.0 {
            let (i, k) = (((x - cg.x0) / cg.cell).round(), ((z - cg.z0) / cg.cell).round());
            if inside(&beach, [x, z]) && i >= 0.0 && k >= 0.0 && (i as usize) < cg.nx && (k as usize) < cg.nz && cg.class(i as usize, k as usize) == Some(Cover::Sand) && t.ground_at(x, z) < sl + 1.3 {
                cg.set(i as usize, k as usize, Cover::Ballast);
                dark += 1;
            }
            x += step;
        }
        z += step;
    }
    let mut lines = Vec::new();
    // (the camping's lane on past the end of its asphalt access lane)
    lines.push(vec![[8172.0, 1188.0], [8196.0, 1187.5]]);
    for l in &lines {
        for p in line::resample(l, step) {
            for d in [-1.5, 0.0, 1.5] {
                paint(cg, [p[0], p[1] + d], Cover::Gravel, &mut n);
                paint(cg, [p[0] + d, p[1]], Cover::Gravel, &mut n);
            }
        }
    }
    vec![format!("landmarks: {n} ground-cover cells painted (Torre Selichente's lawn and forecourt, the camping's lane), {dark} of the fishing beach's lower part darker, {paved} of the footpath along Viale Europa Unita's seawall paved")]
}


/// The landmarks' made-up ways (Torre Selichente's drive), their first point snapped to the
/// route's OSM node there so the network joins them to it; none if that node is missing.
pub fn ways(lm: &Landmarks, ways: &[Way], route_ref: &str) -> Vec<Way> {
    let start = ways
        .iter()
        .filter(|w| w.tag("ref") == Some(route_ref))
        .flat_map(|w| w.pts.iter().copied())
        .filter(|p| line::dist(*p, lm.torre_lane[0]) < 1.0)
        .min_by(|a, b| line::dist(*a, lm.torre_lane[0]).total_cmp(&line::dist(*b, lm.torre_lane[0])));
    let Some(start) = start else { return Vec::new() };
    let mut pts = lm.torre_lane.to_vec();
    pts[0] = start;
    let tags = [("highway", "service"), ("surface", "gravel"), ("width", "3.5")].iter().map(|(k, v)| (k.to_string(), v.to_string())).collect();
    vec![Way { id: lm.torre_way, tags, pts }]
}

/// Torre Selichente's drive as built: where it leaves the SS113 and its ribbon's points.
pub fn drive(lm: &Landmarks, t: &SceneTerrain) -> Vec<P2> {
    lm.torre_lane.iter().map(|p| t.nearest_section(p[0], p[1]).map_or(*p, |(ri, s, _, _)| t.road_point(ri, s, 0.0).0)).collect()
}

/// Dark conifers (umbrella pines and cypresses) on the headland's slope below the castle:
/// the trees there become conifers, and a few are added where the slope is bare.
pub fn conifers(lm: &Landmarks, t: &SceneTerrain, trees: &mut Vec<Tree>, buildings: &[Building], rail: &[crate::format::Line3]) -> Vec<String> {
    let mut slope = vec![[9898.0, 1100.0], [9928.0, 1096.0], [9960.0, 1104.0], [9962.0, 1150.0], [9900.0, 1150.0]];
    ccw(&mut slope);
    let mut changed = 0;
    for (k, tr) in trees.iter_mut().enumerate() {
        if inside(&slope, [tr.p[0] as f64, tr.p[2] as f64]) && tr.kind != 3 {
            tr.kind = if k % 3 == 0 { 2 } else { 1 };
            tr.height = tr.height.max(7.0);
            changed += 1;
        }
    }
    let mut added = 0;
    let mut z: f64 = 1102.0;
    while z < 1148.0 {
        let mut x: f64 = 9900.0;
        while x < 9960.0 {
            let p = [x + 1.3 * ((z * 0.7).sin()), z + 1.1 * ((x * 0.9).cos())];
            x += 7.0;
            if !inside(&slope, p) || t.formation_gap(p[0], p[1]) < 3.0 || buildings.iter().any(|b| inside(&b.pts, p) || b.pts.iter().any(|q| line::dist(*q, p) < 3.0)) || trees.iter().any(|q| (q.p[0] as f64 - p[0]).hypot(q.p[2] as f64 - p[1]) < 4.0) {
                continue;
            }
            let g = t.ground_at(p[0], p[1]);
            if !(3.0..40.0).contains(&g) {
                continue;
            }
            trees.push(Tree { p: [p[0] as f32, g as f32, p[1] as f32], height: (8.0 + 3.0 * ((x + z) * 0.37).sin().abs()) as f32, kind: if added % 3 == 0 { 2 } else { 1 } });
            added += 1;
        }
        z += 7.0;
    }
    // Torre Selichente: scrub (round shrubs about 3 m, kind 0) on its landward (south)
    // side, so that from the SS113 the tower's upper two thirds stand over it, and umbrella
    // pines (kind 1) on its west side; the sea side stays open; none on the lane, its
    // forecourt or the buildings.
    let lane_end = lm.torre_lane[lm.torre_lane.len() - 1];
    let mut torre = 0;
    for k in 0..72 {
        if torre >= 14 {
            break;
        }
        // (from west-north-west round through south to south-east)
        let a = std::f64::consts::PI * (0.92 - 0.0225 * (k % 48) as f64);
        let r = if k < 48 { 8.5 + 3.0 * (k % 3) as f64 } else { 17.0 + 2.0 * (k % 2) as f64 };
        let p = [lm.torre[0] + r * a.cos(), lm.torre[1] + r * a.sin().abs()];
        if t.formation_gap(p[0], p[1]) < 2.5 || line::dist(p, lane_end) < 9.0 || buildings.iter().any(|b| inside(&b.pts, p) || b.pts.iter().any(|q| line::dist(*q, p) < 3.0)) || trees.iter().any(|q| (q.p[0] as f64 - p[0]).hypot(q.p[2] as f64 - p[1]) < 3.5) {
            continue;
        }
        let g = t.ground_at(p[0], p[1]);
        let pine = a.cos() < -0.55;
        trees.push(Tree { p: [p[0] as f32, g as f32, p[1] as f32], height: if pine { 9.0 + 2.0 * (k as f32 * 0.9).sin().abs() } else { 2.6 + 0.6 * (k as f32 * 1.3).sin().abs() }, kind: if pine { 1 } else { 0 } });
        torre += 1;
    }
    // (the tower's landward view: no tree over 4 m within 25 m on its south side, between
    // it and the SS113)
    let mut lowered = 0;
    for tr in trees.iter_mut() {
        let (dx, dz) = (tr.p[0] as f64 - lm.torre[0], tr.p[2] as f64 - lm.torre[1]);
        if dz > 4.0 && dx.abs() < 14.0 && dx.hypot(dz) < 25.0 && tr.height > 4.0 {
            tr.height = 3.2;
            tr.kind = 0;
            lowered += 1;
        }
    }
    let rail_near = |p: P2, r: f64| rail.iter().any(|l| l.pts.iter().any(|q| (q[0] - p[0]).hypot(q[2] - p[1]) < r));
    let free = |trees: &[Tree], p: P2, gap: f64, r: f64| {
        t.formation_gap(p[0], p[1]) >= gap
            && !rail_near(p, if gap <= 0.0 { 3.2 } else { 4.5 })
            && !buildings.iter().any(|b| inside(&b.pts, p) || b.pts.iter().any(|q| line::dist(*q, p) < r))
            && !trees.iter().any(|q| (q.p[0] as f64 - p[0]).hypot(q.p[2] as f64 - p[1]) < r)
    };
    // The green bank between the fishing beach and the west end of the arch viaduct:
    // shrubs and bushes (its cover is scrub, `cover`).
    let mut bank_poly = lm.bank.to_vec();
    ccw(&mut bank_poly);
    let mut bank = 0;
    for k in 0..400 {
        if bank >= 12 {
            break;
        }
        let p = [lm.bank_box[0] + (lm.bank_box[1] - lm.bank_box[0]) * frac(k as f64 * 0.618), lm.bank_box[2] + (lm.bank_box[3] - lm.bank_box[2]) * frac(k as f64 * 0.382 + 0.1)];
        if !inside(&bank_poly, p) || !free(trees, p, 0.0, 1.6) {
            continue;
        }
        let g = t.ground_at(p[0], p[1]);
        if g < t.sea_level() + 1.5 {
            continue;
        }
        let big = k % 3 == 0;
        trees.push(Tree { p: [p[0] as f32, g as f32, p[1] as f32], height: if big { 2.8 } else { 1.4 + 0.4 * (k % 2) as f32 }, kind: if big { 0 } else { 3 } });
        bank += 1;
    }
    // Palms (kind 8) on the SS113's sea side through the village, every 32 m or more where
    // there is room: beside the verge (or the pavement, where there is one) 0.8 m past its
    // edge, on ground within 0.8 m of the road's level; none within 9 m of another road
    // (the junction mouths), by a building's wall or over a structure.
    let ss = t.samples(0);
    let mut palms = 0;
    let mut last = f64::NEG_INFINITY;
    for (i, sm) in ss.iter().enumerate() {
        if !(lm.village_x[0]..lm.village_x[1]).contains(&sm.p[0]) || sm.s - last < 32.0 {
            continue;
        }
        // (the sea is north, -z: the side whose normal points there)
        let side = if sm.n[1] < 0.0 { 1usize } else { 0 };
        let edge = sm.hw[side] + sm.kerb[side].max(sm.verge);
        let d = (edge + 0.8) * if side == 1 { 1.0 } else { -1.0 };
        let p = [sm.p[0] + d * sm.n[0], sm.p[1] + d * sm.n[1]];
        let other = |q: P2| t.hits(q[0], q[1]).into_iter().flatten().any(|h| h.road != 0 || h.gap != crate::terrain::NO_GAP);
        let along = |u: f64| [p[0] - u * sm.n[1], p[1] + u * sm.n[0]];
        if other(p) || other(along(9.0)) || other(along(-9.0)) || [9.0f64, -9.0].iter().any(|&u| { let q = [along(u)[0] + 4.0 * d.signum() * sm.n[0], along(u)[1] + 4.0 * d.signum() * sm.n[1]]; other(q) }) {
            continue;
        }
        if buildings.iter().any(|b| inside(&b.pts, p) || b.pts.iter().any(|q| line::dist(*q, p) < 1.5)) || trees.iter().any(|q| (q.p[0] as f64 - p[0]).hypot(q.p[2] as f64 - p[1]) < 3.0) || i + 3 >= ss.len() {
            continue;
        }
        let g = t.height_at(p[0], p[1]);
        if (g - sm.y).abs() > 0.8 || t.formation_gap(p[0], p[1]) < 0.3 {
            continue;
        }
        trees.push(Tree { p: [p[0] as f32, g as f32, p[1] as f32], height: 6.5 + 1.2 * frac(i as f64 * 0.37) as f32, kind: 8 });
        palms += 1;
        last = sm.s;
    }
    // And 3-4 by the station (Tusa's: the ochre building with a hipped roof).
    let mut st_palms = 0;
    for b in buildings.iter().filter(|b| b.wall_rgb == [222, 176, 100] && b.roof == roof::HIP) {
        let c = centroid(&b.pts);
        let mut here = 0;
        for k in 0..24 {
            if here >= 4 {
                break;
            }
            let a = std::f64::consts::TAU * frac(k as f64 * 0.382);
            let r = 15.0 + 3.0 * (k % 2) as f64;
            let p = [c[0] + r * a.cos(), c[1] + r * a.sin()];
            if !free(trees, p, 1.0, 5.0) {
                continue;
            }
            let g = t.ground_at(p[0], p[1]);
            trees.push(Tree { p: [p[0] as f32, g as f32, p[1] as f32], height: 7.0 + 0.8 * (k % 3) as f32, kind: 8 });
            here += 1;
        }
        st_palms += here;
    }
    // Dense scrub with flowering broom (kind 9) round and below the castle's bastion, on the
    // slopes falling to the sea (not on its terrace, the beach or the rocks).
    let (bc, mut scrub, mut broom) = ([9939.0, 1085.5], 0, 0);
    for k in 0..160 {
        if scrub + broom >= 26 {
            break;
        }
        let a = std::f64::consts::TAU * frac(k as f64 * 0.618_034);
        let r = 6.4 + 12.0 * frac(k as f64 * 0.414_214 + 0.2);
        let p = [bc[0] + r * a.cos(), bc[1] + r * a.sin()];
        // (the terrace and the hut south of it stay bare)
        if p[1] > 1089.5 && (p[0] - 9934.0).abs() < 7.0 {
            continue;
        }
        if !free(trees, p, 1.0, 1.7) {
            continue;
        }
        let g = t.ground_at(p[0], p[1]);
        if g < t.sea_level() + 3.0 {
            continue;
        }
        let yellow = k % 4 == 1;
        trees.push(Tree { p: [p[0] as f32, g as f32, p[1] as f32], height: if yellow { 1.7 + 0.4 * frac(k as f64 * 0.3) as f32 } else { 2.2 + 1.2 * frac(k as f64 * 0.7) as f32 }, kind: if yellow { 9 } else { 0 } });
        if yellow {
            broom += 1;
        } else {
            scrub += 1;
        }
    }
    // A few tall umbrella pines among the upper-slope houses, on free ground.
    let mut upper = 0;
    let mut z = 1150.0;
    while z < 1520.0 && upper < 6 {
        let mut x = 9850.0;
        while x < 10450.0 && upper < 6 {
            let p = [x, z];
            x += 23.0;
            let g = t.ground_at(p[0], p[1]);
            if g < 38.0 || !free(trees, p, 4.0, 6.0) {
                continue;
            }
            trees.push(Tree { p: [p[0] as f32, g as f32, p[1] as f32], height: 11.0 + 2.0 * frac(x * 0.13) as f32, kind: 1 });
            upper += 1;
        }
        z += 23.0;
    }
    // A few very tall narrow conifers standing well above the old village's roofs (in
    // gardens: off the streets and the houses).
    let mut tall = 0;
    let mut z = 1185.0;
    while z < 1330.0 && tall < 5 {
        let mut x = 9885.0;
        while x < 10050.0 && tall < 5 {
            let p = [x + 9.0 * frac(z * 0.11), z];
            x += 29.0;
            let g = t.ground_at(p[0], p[1]);
            if g < 8.0 || t.formation_gap(p[0], p[1]) < 1.5 || !free(trees, p, 5.0, 5.0) || buildings.iter().any(|b| line::dist(centroid(&b.pts), p) < 6.0) {
                continue;
            }
            trees.push(Tree { p: [p[0] as f32, g as f32, p[1] as f32], height: 19.0 + 3.0 * frac(x * 0.07) as f32, kind: 2 });
            tall += 1;
        }
        z += 33.0;
    }
    // Viale Europa Unita: date palms and squat fan palms on the beach side of the seawall.
    let mut sea_palms = 0;
    let sl = t.sea_level();
    for (j, w) in lm.seawall.windows(2).enumerate() {
        let (a, b) = (w[0], w[1]);
        let l = line::dist(a, b);
        let (dx, dz) = ((b[0] - a[0]) / l, (b[1] - a[1]) / l);
        let nn = [dz, -dx];
        let mut s = 6.0 + 5.0 * frac(j as f64 * 0.37);
        while s < l {
            let p = [a[0] + s * dx + 2.6 * nn[0], a[1] + s * dz + 2.6 * nn[1]];
            s += 17.0;
            let g = t.ground_at(p[0], p[1]);
            if g < sl + 0.6 || !free(trees, p, 1.5, 3.0) || t.formation_gap(p[0], p[1]) < 1.0 {
                continue;
            }
            let fan = frac(p[0] * 0.071) < 0.4;
            trees.push(Tree { p: [p[0] as f32, g as f32, p[1] as f32], height: if fan { 2.8 } else { 8.5 + 2.0 * frac(p[1] * 0.11) as f32 }, kind: 8 });
            sea_palms += 1;
        }
    }
    vec![format!(
        "old village: {tall} tall conifers above the roofs; seafront (Viale Europa Unita): {sea_palms} palms on the beach side of the seawall; headland conifers: {changed} trees made pines or cypresses, {added} added; Torre Selichente: {torre} pines and shrubs on its west and landward sides, {lowered} trees on its landward side lowered to scrub; viaduct bank: {bank} shrubs; castle bastion: {scrub} shrubs and {broom} flowering broom; palms: {palms} on the SS113's sea-side pavement, {st_palms} by the station; {upper} umbrella pines among the upper-slope houses"
    )]
}

fn frac(v: f64) -> f64 {
    v - v.floor()
}



/// Places for the HUD and `--at`: Torre Selichente and Camping Lo Scoglio (station of the
/// nearest open point of road 0).
pub fn places(lm: &Landmarks, t: &SceneTerrain) -> Vec<Place> {
    // (`--at` starts at the place's station facing west, towards lower stations: the
    // station is set east of the landmark's way in, so it is ahead - Torre Selichente's
    // drive 70 m ahead; the camping's start is on its access lane above the pitches,
    // facing down it towards them)
    let drive_start = drive(lm, t)[0];
    let lane_start = camping_lane(lm, t).and_then(|ri| {
        let (s, _, _) = t.nearest_on(ri, lm.camping_lane[0], lm.camping_lane[1])?;
        let (a, _, _) = t.road_point(ri, s - 2.0, 0.0);
        let (b, _, _) = t.road_point(ri, s + 2.0, 0.0);
        // (facing the end with the lower x: west, down to the pitches; in the right-hand lane)
        let (from, to) = if a[0] < b[0] { (b, a) } else { (a, b) };
        let l = line::dist(from, to).max(1e-9);
        let f = [(to[0] - from[0]) / l, (to[1] - from[1]) / l];
        let (c, _, _) = t.road_point(ri, s, 0.0);
        Some([c[0] - 1.2 * f[1], c[1] + 1.2 * f[0], yaw_of(f)])
    });
    [("Torre Selichente", "tower", lm.torre, drive_start, 70.0, None), ("Camping Lo Scoglio", "camping", lm.camping, lm.camping_mouth, 30.0, lane_start)]
        .iter()
        .filter_map(|(name, kind, p, entry, ahead, start)| {
            let (s, _, _) = t.nearest_on(0, entry[0], entry[1])?;
            Some(Place { name: name.to_string(), kind: kind.to_string(), s: s + ahead, p: *p, start: *start })
        })
        .collect()
}

/// The camping's name sign by the SS113 at its entrance, and the fishing boats: beached on
/// the fishing beach below the arch viaduct and by the castle, moored in the bay (props:
/// not solid). `camping`: index of the camping's place.
pub fn props(lm: &Landmarks, t: &SceneTerrain, camping: Option<usize>) -> (Vec<Prop>, Vec<String>) {
    let mut out = Vec::new();
    if let Some(idx) = camping {
        if let Some((s0, _, _)) = t.nearest_on(0, lm.camping_mouth[0], lm.camping_mouth[1]) {
            // East of the lane's mouth (it turns off westwards), beside the carriageway on
            // the camping's side, the board across the road: read from either direction.
            let s = s0 + 12.0;
            let smp = &t.samples(0)[(s.round().max(0.0) as usize).min(t.samples(0).len() - 1)];
            let (c, _, _) = t.road_point(0, s, 0.0);
            // (the side the lane leaves on: its first metres off the carriageway)
            let right = t.nearest_on(0, lm.camping_mouth_out[0], lm.camping_mouth_out[1]).is_some_and(|x| x.1 > 0.0);
            let off = if right { smp.hw[1] } else { smp.hw[0] } + smp.verge + 1.2;
            let (side, _, _) = t.road_point(0, s, if right { off } else { -off });
            let (ahead, _, _) = t.road_point(0, s + 2.0, 0.0);
            let along = [ahead[0] - c[0], ahead[1] - c[1]];
            let l = along[0].hypot(along[1]).max(1e-9);
            out.push(Prop { kind: prop::NAME_SIGN, p: [side[0], t.height_at(side[0], side[1]).max(t.height_at(c[0], c[1]) - 0.3), side[1]], yaw: yaw_of([along[0] / l, along[1] / l]), value: idx as f32 });
        }
    }
    // Beached: in rows on the sand, bows up the beach.
    let mut beached = 0;
    for &(a, b, up) in &lm.beached_rows {
        let n = (line::dist(a, b) / 4.5) as usize;
        for k in 0..n {
            let f = (k as f64 + 0.5) / n as f64;
            let p = [a[0] + f * (b[0] - a[0]) + 0.8 * ((k * 5) % 3) as f64, a[1] + f * (b[1] - a[1]) + 1.2 * ((k * 7) % 3) as f64];
            let g = t.ground_at(p[0], p[1]);
            if g < t.sea_level() + 0.3 || g > 6.0 || t.formation_gap(p[0], p[1]) < 2.0 {
                continue;
            }
            let yaw = yaw_of(up) + 0.25 * (((k * 13) % 5) as f64 - 2.0) * 0.2;
            out.push(Prop { kind: prop::BOAT, p: [p[0], g, p[1]], yaw, value: (k % 4) as f32 });
            beached += 1;
        }
    }
    // Moored in the bay off the fishing beach (the orthophoto's boats).
    let moored = &lm.moored_boats;
    let mut n_moored = 0;
    for (k, p) in moored.iter().enumerate() {
        if t.ground_at(p[0], p[1]) > t.sea_level() - 0.8 {
            continue;
        }
        let yaw = 1.2 + 0.15 * k as f64;
        out.push(Prop { kind: prop::BOAT, p: [p[0], t.sea_level(), p[1]], yaw, value: 4.0 + (k % 4) as f32 });
        n_moored += 1;
    }
    let rep = vec![format!("fishing boats: {beached} beached, {n_moored} moored; camping sign: {}", if camping.is_some() { "by the SS113 at its entrance" } else { "none (no place)" })];
    (out, rep)
}

/// The station yard's retaining wall under the main road (the lot wall through
/// (10840, 1440)): a coping course on its top with a railing 1.0 m high on it along the
/// terrace above, pilasters on its face (owner's photos), and three street lamps on the terrace 1.2 m behind it, their arms over the
/// yard. Returns the railing walls and the lamps.
pub fn station_terrace(walls: &[Wall]) -> (Vec<Wall>, Vec<Prop>, String) {
    let Some(w) = station_wall_of(walls) else {
        return (vec![], vec![], "station terrace: the yard's retaining wall not found".to_string());
    };
    // A coping course on its top, a little proud of both faces and just over the terrace
    // (owner's photos: a pale course along the top), the railing on it.
    let coping = Wall { pts: w.pts.clone(), foot: w.top.iter().map(|y| y - COPING_DEEP).collect(), top: w.top.iter().map(|y| y + COPING_UP).collect(), thick: w.thick + 2.0 * COPING_PROUD, kind: wall::PARAPET };
    let rail = Wall { pts: w.pts.clone(), foot: coping.top.clone(), top: coping.top.iter().map(|y| y + 1.0).collect(), thick: 0.06, kind: wall::RAILING };
    let mut lamps = Vec::new();
    let n = w.pts.len();
    // Pilasters on its face over the yard every `PILASTER_EVERY` m (photos 42-44: shallow
    // piers up the face), from the yard's ground to the coping.
    let mut pilasters = Vec::new();
    let total = line::length(&w.pts);
    let count = (total / PILASTER_EVERY).floor() as usize;
    let mut acc = 0.0;
    // (none behind the stairs at its west end, `station_stairs`)
    let stairs = stair_run(w);
    let mut want: Vec<f64> = (1..count.max(1)).map(|k| k as f64 * total / count as f64).filter(|&u| u > stairs + 0.5 * PILASTER_WIDE).collect();
    want.reverse();
    for i in 0..n - 1 {
        let (a, b) = (w.pts[i], w.pts[i + 1]);
        let l = line::dist(a, b);
        while want.last().is_some_and(|&u| u <= acc + l) {
            let u = want.pop().unwrap() - acc;
            let (dx, dz) = ((b[0] - a[0]) / l, (b[1] - a[1]) / l);
            let yard = [dz, -dx];
            let f = u / l;
            let off = 0.5 * w.thick + 0.5 * PILASTER_PROUD;
            let c = [a[0] + u * dx + off * yard[0], a[1] + u * dz + off * yard[1]];
            let half = 0.5 * PILASTER_WIDE;
            let foot = w.foot[i] + f * (w.foot[i + 1] - w.foot[i]);
            let top = w.top[i] + f * (w.top[i + 1] - w.top[i]) - COPING_DEEP;
            pilasters.push(Wall { pts: vec![[c[0] - half * dx, c[1] - half * dz], [c[0] + half * dx, c[1] + half * dz]], foot: vec![foot; 2], top: vec![top; 2], thick: PILASTER_PROUD, kind: wall::FREE });
        }
        acc += l;
    }
    for target in [10815.0, 10845.0, 10875.0] {
        let Some(i) = (0..n - 1).find(|&i| w.pts[i][0] <= target && w.pts[i + 1][0] > target) else { continue };
        let (a, b) = (w.pts[i], w.pts[i + 1]);
        let f = (target - a[0]) / (b[0] - a[0]);
        let l = line::dist(a, b);
        let (dx, dz) = ((b[0] - a[0]) / l, (b[1] - a[1]) / l);
        // (the yard is north of the wall: its normal there [dz, -dx] when it runs east)
        let yard = [dz, -dx];
        let p = [a[0] + f * (b[0] - a[0]) - 1.2 * yard[0], a[1] + f * (b[1] - a[1]) - 1.2 * yard[1]];
        let y = w.top[i] + f * (w.top[i + 1] - w.top[i]);
        lamps.push(Prop { kind: prop::LAMP, p: [p[0], y, p[1]], yaw: (-yard[1]).atan2(yard[0]), value: 0.0 });
    }
    let msg = format!("station terrace: a coping course and a railing on the yard wall's top ({} points), {} pilasters on its face, {} lamps behind it", rail.pts.len(), pilasters.len(), lamps.len());
    let mut out = vec![coping, rail];
    out.extend(pilasters);
    (out, lamps, msg)
}

/// The flight of steps up the station yard wall's face at its west end (owner's photo 42: a
/// solid masonry flight against the face rising westward from the yard to a landing, on
/// to the terrace at the wall's end, a black railing on its open side): from the yard
/// level at the face's foot, `STAIR_RISE` risers of `STAIR_TREAD` treads, a landing
/// `STAIR_LANDING` long after `STAIR_FLIGHT1` of the rise, and one `STAIR_TOP` long at the
/// terrace's level at the wall's end. Drawn as plain stone blocks (`wall::FREE`, one per
/// tread) and a railing (`wall::RAILING`) 0.9 m over the nosings. Returns them and a line.
pub fn station_stairs(walls: &[Wall]) -> (Vec<Wall>, String) {
    let Some(w) = station_wall_of(walls) else {
        return (vec![], "station stairs: the yard's retaining wall not found".to_string());
    };
    let steps = stair_steps(w);
    let Some(&(_, u_bot, _)) = steps.last() else {
        return (vec![], "station stairs: no rise".to_string());
    };
    let off = 0.5 * w.thick + 0.5 * STAIR_W;
    let mut out = Vec::new();
    for &(u0, u1, y) in &steps {
        let (a, b) = (along_face(w, u0, off), along_face(w, u1, off));
        let foot = face_foot(w, u0).min(face_foot(w, u1)) - 0.1;
        out.push(Wall { pts: vec![a, b], foot: vec![foot; 2], top: vec![y; 2], thick: STAIR_W, kind: wall::FREE });
    }
    // The railing on the open side, over the nosings: up each flight, level on the landings.
    let rail_off = 0.5 * w.thick + STAIR_W - 0.05;
    let mut pts: Vec<(f64, f64)> = Vec::new();
    for (k, &(u0, u1, y)) in steps.iter().enumerate().rev() {
        let flat = u1 - u0 > STAIR_TREAD + 1e-6 || k == 0;
        if pts.is_empty() || flat {
            pts.push((u1, y));
        }
        if flat {
            pts.push((u0, y));
        }
    }
    pts.dedup_by(|a, b| (a.0 - b.0).abs() < 1e-6);
    let rail = Wall {
        pts: pts.iter().map(|&(u, _)| along_face(w, u, rail_off)).collect(),
        foot: pts.iter().map(|&(_, y)| y).collect(),
        top: pts.iter().map(|&(_, y)| y + 0.9).collect(),
        thick: 0.06,
        kind: wall::RAILING,
    };
    out.push(rail);
    let msg = format!(
        "station stairs: a flight up the yard wall's face at its west end, {} risers of {:.3} m from the yard ({:.2} m) to the terrace ({:.2} m), {:.1} m along the face, {STAIR_W} m wide (estimated from the photo), a landing and a railing",
        steps.len(),
        (steps[0].2 - face_foot(w, u_bot)) / steps.len() as f64,
        face_foot(w, u_bot),
        steps[0].2,
        u_bot
    );
    (out, msg)
}

/// The station yard's retaining wall (the lot wall through (10840, 1440)).
fn station_wall_of(walls: &[Wall]) -> Option<&Wall> {
    walls.iter().find(|w| w.kind == wall::RETAINING && w.pts.len() >= 10 && w.pts.iter().any(|p| line::dist(*p, [10840.0, 1440.2]) < 1.0))
}

/// How far along the station yard wall from its west end the stairs reach [m].
fn stair_run(w: &Wall) -> f64 {
    stair_steps(w).last().map_or(0.0, |s| s.1)
}

/// The stairs' treads and landings from the top: (distance along the wall's line from its
/// west end where it starts, where it ends further east, its level) [m]. The number of
/// risers is set by the rise from the yard at the flight's foot, found by a few rounds.
fn stair_steps(w: &Wall) -> Vec<(f64, f64, f64)> {
    let west = if w.pts[0][0] <= w.pts[w.pts.len() - 1][0] { 0 } else { w.pts.len() - 1 };
    if west != 0 {
        return vec![];
    }
    let top = w.top[0];
    let mut n = 1usize;
    for _ in 0..4 {
        let run = STAIR_TOP + STAIR_LANDING + (n - 1) as f64 * STAIR_TREAD;
        n = ((top - face_foot(w, run)) / STAIR_RISE).round().max(1.0) as usize;
    }
    let r = (top - face_foot(w, STAIR_TOP + STAIR_LANDING + (n - 1) as f64 * STAIR_TREAD)) / n as f64;
    if r <= 0.05 {
        return vec![];
    }
    // (risers above the landing; the landing itself is one tread's level)
    let upper = n - ((n as f64 * STAIR_FLIGHT1).round() as usize).clamp(1, n - 1);
    let mut v = vec![(0.0, STAIR_TOP, top)];
    let mut u = STAIR_TOP;
    for k in 1..n {
        let len = if k == upper { STAIR_LANDING } else { STAIR_TREAD };
        v.push((u, u + len, top - k as f64 * r));
        u += len;
    }
    v
}

/// The point `off` m out from the station yard wall's line on its yard side, `u` m along it
/// from its first point.
fn along_face(w: &Wall, u: f64, off: f64) -> P2 {
    let (i, f) = seg_along(w, u);
    let (a, b) = (w.pts[i], w.pts[i + 1]);
    let l = line::dist(a, b).max(1e-9);
    let (dx, dz) = ((b[0] - a[0]) / l, (b[1] - a[1]) / l);
    // (the yard is north of the wall: its normal [dz, -dx] when it runs east)
    [a[0] + f * (b[0] - a[0]) + off * dz, a[1] + f * (b[1] - a[1]) - off * dx]
}

/// The station yard wall's foot (the yard's level at its face) `u` m along it.
fn face_foot(w: &Wall, u: f64) -> f64 {
    let (i, f) = seg_along(w, u);
    w.foot[i] + f * (w.foot[i + 1] - w.foot[i])
}

/// The segment of a wall's line `u` m along it and the fraction along that segment.
fn seg_along(w: &Wall, u: f64) -> (usize, f64) {
    let mut acc = 0.0;
    for i in 0..w.pts.len() - 1 {
        let l = line::dist(w.pts[i], w.pts[i + 1]);
        if u <= acc + l || i + 2 == w.pts.len() {
            return (i, ((u - acc) / l.max(1e-9)).clamp(0.0, 1.0));
        }
        acc += l;
    }
    (0, 0.0)
}

/// The station stairs: width (an estimate from the owner's photo 42, not measured), riser
/// height and tread, the share of the rise below the landing, the landing's and the top
/// landing's lengths [m].
const STAIR_W: f64 = 1.2;
const STAIR_RISE: f64 = 0.17;
const STAIR_TREAD: f64 = 0.30;
const STAIR_FLIGHT1: f64 = 0.6;
const STAIR_LANDING: f64 = 1.2;
const STAIR_TOP: f64 = 1.0;

/// The station yard wall's coping: its depth down the faces, its rise over the top and how
/// far it stands out from each face [m].
const COPING_DEEP: f64 = 0.25;
const COPING_UP: f64 = 0.05;
const COPING_PROUD: f64 = 0.08;
/// Its pilasters: spacing, width, depth out from the face [m].
const PILASTER_EVERY: f64 = 7.5;
const PILASTER_WIDE: f64 = 0.7;
const PILASTER_PROUD: f64 = 0.2;

/// The palm by the station building's east end (owner's photo; its place from the
/// photo only, within a few metres).
pub fn station_palm(t: &SceneTerrain, trees: &mut Vec<Tree>) -> String {
    let p = [10853.0, 1413.0];
    if trees.iter().any(|q| ((q.p[0] as f64) - p[0]).hypot((q.p[2] as f64) - p[1]) < 2.0) {
        return "station: no room for the palm".to_string();
    }
    let g = t.ground_at(p[0], p[1]);
    trees.push(Tree { p: [p[0] as f32, g as f32, p[1] as f32], height: 8.0, kind: 8 });
    "station: a palm at the station building's east end".to_string()
}

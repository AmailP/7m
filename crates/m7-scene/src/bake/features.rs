//! Scenery from the OpenStreetMap extras (`osm_extra.json`): buildings, free-standing
//! walls, land use / natural areas (into the cover grid), vegetation that follows the
//! cover (orchard rows, reeds, tree rows) and roadside props (milestones, signs).
//!
//! Everything here samples the final surface (`SceneTerrain`), so it runs after the road
//! ribbons exist. Each function returns its data and a few report lines.

use super::ground::Rng;
use super::input::{Node, Way};
use super::line::{self, P2};
use crate::format::{prop, roof, wall, Building, Cover, CoverGrid, Prop, Tree, Wall};
use crate::terrain::{SceneTerrain, Surface};
use std::f64::consts::PI;

// ---------------------------------------------------------------------------------------
// Polygon helpers
// ---------------------------------------------------------------------------------------

/// Signed area, positive when the ring is counter-clockwise seen from above (X east,
/// Z south, Y up: counter-clockwise turns from +X towards -Z).
pub fn area_ccw(pts: &[P2]) -> f64 {
    let n = pts.len();
    let mut a = 0.0;
    for i in 0..n {
        let (p, q) = (pts[i], pts[(i + 1) % n]);
        a += p[1] * q[0] - p[0] * q[1];
    }
    0.5 * a
}

/// Even-odd point in polygon (ring not closed).
pub fn inside(pts: &[P2], p: P2) -> bool {
    let n = pts.len();
    let mut c = false;
    let mut j = n - 1;
    for i in 0..n {
        let (a, b) = (pts[i], pts[j]);
        if (a[1] > p[1]) != (b[1] > p[1]) && p[0] < (b[0] - a[0]) * (p[1] - a[1]) / (b[1] - a[1]) + a[0] {
            c = !c;
        }
        j = i;
    }
    c
}

/// Centroid of a polygon (area weighted; vertex mean for degenerate rings).
pub fn centroid(pts: &[P2]) -> P2 {
    let n = pts.len();
    let (mut cx, mut cz, mut a2) = (0.0, 0.0, 0.0);
    for i in 0..n {
        let (p, q) = (pts[i], pts[(i + 1) % n]);
        let c = p[0] * q[1] - q[0] * p[1];
        cx += (p[0] + q[0]) * c;
        cz += (p[1] + q[1]) * c;
        a2 += c;
    }
    if a2.abs() < 1e-9 {
        let m = pts.iter().fold([0.0, 0.0], |acc, p| [acc[0] + p[0], acc[1] + p[1]]);
        return [m[0] / n as f64, m[1] / n as f64];
    }
    [cx / (3.0 * a2), cz / (3.0 * a2)]
}

fn convex_hull(pts: &[P2]) -> Vec<P2> {
    let mut p: Vec<P2> = pts.to_vec();
    p.sort_by(|a, b| a[0].total_cmp(&b[0]).then(a[1].total_cmp(&b[1])));
    p.dedup();
    if p.len() < 3 {
        return p;
    }
    let cross = |o: P2, a: P2, b: P2| (a[0] - o[0]) * (b[1] - o[1]) - (a[1] - o[1]) * (b[0] - o[0]);
    let mut lower: Vec<P2> = Vec::new();
    for &q in &p {
        while lower.len() >= 2 && cross(lower[lower.len() - 2], lower[lower.len() - 1], q) <= 0.0 {
            lower.pop();
        }
        lower.push(q);
    }
    let mut upper: Vec<P2> = Vec::new();
    for &q in p.iter().rev() {
        while upper.len() >= 2 && cross(upper[upper.len() - 2], upper[upper.len() - 1], q) <= 0.0 {
            upper.pop();
        }
        upper.push(q);
    }
    lower.pop();
    upper.pop();
    lower.extend(upper);
    lower
}

/// Minimum-area bounding rectangle: (angle of its longer side in the game convention,
/// radians: 0 = +X, positive towards -Z; longer side length, shorter side length).
pub fn min_rect(pts: &[P2]) -> (f64, f64, f64) {
    let hull = convex_hull(pts);
    let mut best = (f64::INFINITY, 0.0, 0.0, 0.0);
    let n = hull.len();
    for i in 0..n {
        let (a, b) = (hull[i], hull[(i + 1) % n]);
        let e = [b[0] - a[0], b[1] - a[1]];
        let l = e[0].hypot(e[1]);
        if l < 1e-9 {
            continue;
        }
        let u = [e[0] / l, e[1] / l];
        let v = [-u[1], u[0]];
        let (mut u0, mut u1, mut v0, mut v1) = (f64::INFINITY, f64::NEG_INFINITY, f64::INFINITY, f64::NEG_INFINITY);
        for p in &hull {
            let pu = p[0] * u[0] + p[1] * u[1];
            let pv = p[0] * v[0] + p[1] * v[1];
            u0 = u0.min(pu);
            u1 = u1.max(pu);
            v0 = v0.min(pv);
            v1 = v1.max(pv);
        }
        let area = (u1 - u0) * (v1 - v0);
        if area < best.0 - 1e-9 {
            let (lu, lv) = (u1 - u0, v1 - v0);
            let dir = if lu >= lv { u } else { v };
            best = (area, (-dir[1]).atan2(dir[0]), lu.max(lv), lu.min(lv));
        }
    }
    let ang = best.1.rem_euclid(PI);
    (ang, best.2, best.3)
}

/// Unit vector (x, z) of a game-convention angle (0 = +X, positive towards -Z).
pub fn dir_of(yaw: f64) -> P2 {
    [yaw.cos(), -yaw.sin()]
}

/// Game-convention angle of a direction (x, z).
pub fn yaw_of(d: P2) -> f64 {
    (-d[1]).atan2(d[0])
}

/// The roof of a building as planes: each `[a, b, c]` gives a rise above the eaves of
/// `a x + b z + c` metres; the roof surface is the minimum over the planes (no planes:
/// flat at the eaves). Gable: two planes falling from the ridge (along `ridge`, through
/// the middle of the footprint's extent across it) to the eaves at the footprint's
/// extremes; hip adds two end planes with the same pitch.
pub fn roof_planes(b: &Building) -> Vec<[f64; 3]> {
    if !(b.roof == roof::GABLE || b.roof == roof::HIP) || b.roof_h <= 0.0 || b.pts.len() < 3 {
        return Vec::new();
    }
    let u = dir_of(b.ridge);
    let v = [-u[1], u[0]];
    let (mut u0, mut u1, mut v0, mut v1) = (f64::INFINITY, f64::NEG_INFINITY, f64::INFINITY, f64::NEG_INFINITY);
    for p in &b.pts {
        let pu = p[0] * u[0] + p[1] * u[1];
        let pv = p[0] * v[0] + p[1] * v[1];
        u0 = u0.min(pu);
        u1 = u1.max(pu);
        v0 = v0.min(pv);
        v1 = v1.max(pv);
    }
    let half = (0.5 * (v1 - v0)).max(0.1);
    let k = b.roof_h / half;
    // rise = k (v1 - v) and k (v - v0); hip: k (u1 - u), k (u - u0).
    let mut out = vec![[-k * v[0], -k * v[1], k * v1], [k * v[0], k * v[1], -k * v0]];
    if b.roof == roof::HIP {
        out.push([-k * u[0], -k * u[1], k * u1]);
        out.push([k * u[0], k * u[1], -k * u0]);
    }
    out
}

/// Roof rise above the eaves at (x, z) (see `roof_planes`).
pub fn roof_rise(planes: &[[f64; 3]], x: f64, z: f64) -> f64 {
    if planes.is_empty() {
        return 0.0;
    }
    planes.iter().map(|p| p[0] * x + p[1] * z + p[2]).fold(f64::INFINITY, f64::min)
}

/// Posts of an open shelter (`roof::SHELTER`), under its own footprint: one at each clear
/// convex corner (the outline turning by more than `POST_TURN_DEG`), 0.3 m in from both
/// edges, and more along each edge so that none is more than 8 m from the next (a choice: a
/// light roof's span). Posts stand at least `POST_GAP` apart (on a roof narrower than
/// that and the insets, its width less the insets, and 1 m at least), so a many-sided ring
/// (a round gazebo, bevelled corners) gets a few posts, not a fence of them, and a narrow
/// one keeps its four corners. Where fewer than two are left
/// (a sliver, a ring of shallow turns), more go near the footprint's extreme vertices along
/// and across its ridge. Every post is inside the footprint, so an L-shaped or bent
/// roof keeps its posts under it.
pub fn shelter_posts(b: &Building) -> Vec<P2> {
    let pts = &b.pts;
    let n = pts.len();
    let inset = 0.3;
    if n < 3 {
        return Vec::new();
    }
    // (the footprint's width: the least, over its edges' directions, of its extent across
    // one; the posts at the two ends of a narrow roof's short side stand that less twice
    // the inset apart)
    let width = (0..n)
        .filter_map(|i| {
            let (a, c) = (pts[i], pts[(i + 1) % n]);
            let len = line::dist(a, c);
            (len > 1e-6).then(|| {
                let nn = [-(c[1] - a[1]) / len, (c[0] - a[0]) / len];
                let (lo, hi) =
                    pts.iter()
                        .fold((f64::INFINITY, f64::NEG_INFINITY), |(lo, hi), p| {
                            let x = (p[0] - a[0]) * nn[0] + (p[1] - a[1]) * nn[1];
                            (lo.min(x), hi.max(x))
                        });
                hi - lo
            })
        })
        .fold(f64::INFINITY, f64::min);
    let gap = POST_GAP.min(width - 2.0 * inset - 0.01).max(1.0);
    // Each edge's unit direction and its normal into the footprint.
    let edge = |i: usize| -> Option<(P2, P2, f64)> {
        let (a, c) = (pts[i], pts[(i + 1) % n]);
        let len = line::dist(a, c);
        if len < 1e-6 {
            return None;
        }
        let d = [(c[0] - a[0]) / len, (c[1] - a[1]) / len];
        let mut nn = [-d[1], d[0]];
        let mid = [
            0.5 * (a[0] + c[0]) + 0.05 * nn[0],
            0.5 * (a[1] + c[1]) + 0.05 * nn[1],
        ];
        if !inside(pts, mid) {
            nn = [-nn[0], -nn[1]];
        }
        Some((d, nn, len))
    };
    let edges: Vec<Option<(P2, P2, f64)>> = (0..n).map(edge).collect();
    let mut out: Vec<P2> = Vec::new();
    let push = |p: P2, out: &mut Vec<P2>| {
        if inside(pts, p) && out.iter().all(|q| line::dist(*q, p) >= gap) {
            out.push(p);
        }
    };
    for i in 0..n {
        let (Some((_, n1, _)), Some((d2, n2, _))) = (edges[(i + n - 1) % n], edges[i]) else {
            continue;
        };
        // Convex where the next edge turns into the footprint's side of the last one; a
        // corner where it turns by more than POST_TURN_DEG. `m` is 1 + cos(turn): the inset
        // point lies 0.3 m * sqrt(2 / m) from the corner, so a corner sharper than about
        // 37 degrees (m <= 0.2) is left to the fallback below.
        let turn = n1[0] * d2[0] + n1[1] * d2[1];
        let m = 1.0 + n1[0] * n2[0] + n1[1] * n2[1];
        if turn > 1e-6 && m - 1.0 < POST_TURN_DEG.to_radians().cos() && m > 0.2 {
            let p = pts[i];
            push(
                [
                    p[0] + inset * (n1[0] + n2[0]) / m,
                    p[1] + inset * (n1[1] + n2[1]) / m,
                ],
                &mut out,
            );
        }
    }
    for i in 0..n {
        let Some((d, nn, len)) = edges[i] else {
            continue;
        };
        let k = (len / 8.0).ceil() as usize;
        for j in 1..k {
            let f = len * j as f64 / k as f64;
            let a = pts[i];
            push(
                [
                    a[0] + f * d[0] + inset * nn[0],
                    a[1] + f * d[1] + inset * nn[1],
                ],
                &mut out,
            );
        }
    }
    if out.len() < 2 {
        // The vertices farthest along and across the ridge, each moved towards the
        // centroid by 1 m or half the way there (a choice: clear of a sliver's two edges).
        let c = centroid(pts);
        let (u, v) = (dir_of(b.ridge), [-dir_of(b.ridge)[1], dir_of(b.ridge)[0]]);
        let along = |p: &P2, a: P2| p[0] * a[0] + p[1] * a[1];
        let by = |a: P2, sign: f64| {
            pts.iter()
                .copied()
                .max_by(|p, q| (sign * along(p, a)).total_cmp(&(sign * along(q, a))))
                .unwrap()
        };
        for e in [by(u, -1.0), by(u, 1.0), by(v, -1.0), by(v, 1.0)] {
            let d = line::dist(e, c);
            if d < 1e-6 {
                continue;
            }
            let t = (1.0 / d).min(0.5);
            push(
                [e[0] + t * (c[0] - e[0]), e[1] + t * (c[1] - e[1])],
                &mut out,
            );
        }
        if out.is_empty() && inside(pts, c) {
            out.push(c);
        }
    }
    out
}

/// A shelter's corner gets a post where its outline turns by more than this (a choice: a
/// 12-sided ring turns by 30 degrees at each vertex and is drawn round, an octagon's 45
/// degrees are corners).
pub const POST_TURN_DEG: f64 = 35.0;
/// The least distance between two posts of a shelter (a choice: a light roof's posts
/// stand a bay apart, not side by side).
pub const POST_GAP: f64 = 2.0;

fn closed_ring(w: &Way) -> Option<Vec<P2>> {
    if w.pts.len() < 4 || line::dist(w.pts[0], *w.pts.last().unwrap()) > 0.5 {
        return None;
    }
    let mut pts = w.pts[..w.pts.len() - 1].to_vec();
    pts.dedup_by(|a, b| line::dist(*a, *b) < 0.05);
    if pts.len() < 3 {
        return None;
    }
    Some(pts)
}

fn parse_num(s: &str) -> Option<f64> {
    let t: String = s.trim().chars().take_while(|c| c.is_ascii_digit() || *c == '.' || *c == '-').collect();
    t.parse::<f64>().ok().filter(|v| v.is_finite())
}

/// Ground sample points over a footprint: vertices, edge midpoints, centroid and a
/// 3 m grid inside.
fn footprint_samples(pts: &[P2]) -> Vec<P2> {
    let n = pts.len();
    let mut out: Vec<P2> = pts.to_vec();
    for i in 0..n {
        let (a, b) = (pts[i], pts[(i + 1) % n]);
        out.push([0.5 * (a[0] + b[0]), 0.5 * (a[1] + b[1])]);
    }
    out.push(centroid(pts));
    let (x0, x1) = pts.iter().fold((f64::INFINITY, f64::NEG_INFINITY), |a, p| (a.0.min(p[0]), a.1.max(p[0])));
    let (z0, z1) = pts.iter().fold((f64::INFINITY, f64::NEG_INFINITY), |a, p| (a.0.min(p[1]), a.1.max(p[1])));
    let mut x = x0 + 1.5;
    while x < x1 {
        let mut z = z0 + 1.5;
        while z < z1 {
            if inside(pts, [x, z]) {
                out.push([x, z]);
            }
            z += 3.0;
        }
        x += 3.0;
    }
    out
}

// ---------------------------------------------------------------------------------------
// Buildings
// ---------------------------------------------------------------------------------------

/// Sicilian coast palette (sRGB): plaster whites, creams, ochres, pale pinks.
const WALLS: [[u8; 3]; 10] = [
    [238, 234, 224],
    [232, 224, 204],
    [236, 222, 188],
    [226, 200, 150],
    [214, 180, 120],
    [232, 204, 186],
    [224, 186, 168],
    [218, 208, 190],
    [242, 238, 230],
    [206, 190, 160],
];
/// Peach and pale pink plaster (a few houses), and the stations' ochre-yellow.
const PEACH: [u8; 3] = [240, 196, 156];
const PALE_PINK: [u8; 3] = [238, 206, 200];
const STATION: [u8; 3] = [222, 176, 100];
/// Terracotta roof tiles (the village's coppi, as the orthophoto and photographs show
/// them: a warm orange-red, weathered a little differently roof by roof).
const TILES: [[u8; 3]; 5] = [[208, 112, 78], [202, 108, 74], [212, 118, 82], [204, 114, 80], [200, 106, 72]];
/// The minority of older or patched roofs: tan-brown tiles.
const TAN_TILES: [[u8; 3]; 3] = [[176, 132, 96], [168, 124, 90], [184, 140, 104]];
/// Footprint area from which a building is a large block that may have a flat roof [m2]
/// (the village's houses have pitched tile roofs; the flat grey and white roofs are the
/// blocks of flats, schools, the station, warehouses).
const FLAT_MIN_AREA: f64 = 150.0;
/// Flat roofs: light grey and cream.
const FLAT: [[u8; 3]; 3] = [[196, 194, 188], [214, 208, 192], [184, 180, 172]];
/// Ruins: rough stone.
const STONE: [[u8; 3]; 3] = crate::format::STONE_WALLS;

fn pick<T: Copy>(v: &[T], r: f64) -> T {
    v[((r * v.len() as f64) as usize).min(v.len() - 1)]
}

/// One building from an OSM footprint (no terrain): footprint CCW, height, roof, colours.
/// `foot` / `floor` are left at 0.
pub fn building_shape(w: &Way) -> Option<Building> {
    let kind = w.tag("building")?;
    let mut pts = closed_ring(w)?;
    if area_ccw(&pts) < 0.0 {
        pts.reverse();
    }
    let area = area_ccw(&pts);
    if area < HOUSE_AREA {
        return None;
    }
    let mut rng = Rng(w.id.wrapping_mul(0x9E37_79B9_7F4A_7C15) ^ 0xB01D_1265);
    for _ in 0..3 {
        rng.next();
    }
    let (ridge, _long, short) = min_rect(&pts);
    let tagged_h = w.tag("height").and_then(parse_num).filter(|h| *h > 1.0 && *h < 60.0);
    let levels = w.tag("building:levels").and_then(parse_num).filter(|l| *l >= 1.0 && *l < 20.0);
    let from_tags = tagged_h.or(levels.map(|l| 3.0 * l.round() + 0.5));
    let shape_tag = w.tag("roof:shape");
    let r1 = rng.next();
    // A castle, tower or ruin (OSM building or historic tag): bare stone, no tile roof.
    let historic = matches!(kind, "castle" | "tower" | "ruins") || matches!(w.tag("historic"), Some("castle" | "ruins" | "tower" | "fort"));
    // A cathedral (Cefalù's, the only one on the route): stone walls under a gabled tile
    // roof along its length (the nave), its height from the lidar.
    let cathedral = kind == "cathedral";
    let (mut height, mut rf) = match kind {
        "roof" => (2.8 + 0.4 * r1, roof::SHELTER),
        "ruins" => (1.6 + 1.6 * r1, roof::NONE),
        _ if historic => (6.0 + 1.0 * r1, roof::NONE),
        // (estimate; `buildings` sets it from the lidar where there is one)
        _ if cathedral => (12.0 + r1, roof::GABLE),
        // (the line's stations: two storeys under a hipped tile roof, as Tusa's)
        "train_station" => (6.4 + 0.2 * r1, roof::HIP),
        "transportation" | "industrial" | "warehouse" | "commercial" | "retail" if area >= FLAT_MIN_AREA => (4.2 + 1.0 * r1, roof::FLAT),
        _ if area < 20.0 => (2.6 + 0.4 * r1, roof::GABLE),
        _ if area < 90.0 => (3.1 + 0.4 * r1, roof::GABLE),
        _ if area < 250.0 => {
            if rng.next() < 0.6 {
                (6.1 + 0.5 * r1, roof::GABLE)
            } else {
                (3.3 + 0.4 * r1, roof::GABLE)
            }
        }
        _ => (6.3 + 0.6 * r1, roof::FLAT),
    };
    if let Some(h) = from_tags {
        // Tagged height is to the top: leave room for a pitched roof.
        height = if kind == "ruins" { 0.8 * h } else { h };
    }
    if rf == roof::FLAT && area < FLAT_MIN_AREA && shape_tag != Some("flat") {
        rf = roof::GABLE;
    }
    if rf != roof::NONE && rf != roof::SHELTER {
        if let Some(s) = shape_tag {
            rf = match s {
                "flat" => roof::FLAT,
                _ if historic => roof::NONE,
                "gabled" | "skillion" | "saltbox" | "gambrel" => roof::GABLE,
                "hipped" | "pyramidal" | "half-hipped" | "side_hipped" | "dome" => roof::HIP,
                _ => rf,
            };
        }
    }
    let roof_h = match rf {
        roof::GABLE | roof::HIP => (0.5 * short * 0.38).clamp(0.5, 2.4),
        roof::SHELTER => 0.25,
        _ => 0.0,
    };
    if tagged_h.is_some() && roof_h > 0.0 && rf != roof::SHELTER {
        height = (height - roof_h).max(2.2);
    }
    let (wall_rgb, roof_rgb) = match rf {
        roof::NONE => (pick(&STONE, rng.next()), pick(&STONE, rng.next())),
        roof::FLAT => (pick(&WALLS, rng.next()), pick(&FLAT, rng.next())),
        roof::SHELTER => (pick(&[[150u8, 146, 140], [170, 168, 162]], rng.next()), pick(&FLAT, rng.next())),
        _ => {
            let wall = pick(&WALLS, rng.next());
            let r = rng.next();
            (wall, if r < 0.15 { pick(&TAN_TILES, r / 0.15) } else { pick(&TILES, (r - 0.15) / 0.85) })
        }
    };
    let wall_rgb = if historic || cathedral || w.tag("historic").is_some() { pick(&STONE, rng.next()) } else { wall_rgb };
    // (a few houses peach or pale pink, as photos of the village show; drawn from the way's
    // id, so every other building keeps its colour)
    let tint = (w.id.wrapping_mul(0x2545_F491_4F6C_DD1D) >> 40) % 100;
    let wall_rgb = match () {
        _ if kind == "train_station" => STATION,
        _ if historic || cathedral || w.tag("historic").is_some() || rf == roof::SHELTER || rf == roof::NONE => wall_rgb,
        _ if tint < 6 => PEACH,
        _ if tint < 12 => PALE_PINK,
        _ => wall_rgb,
    };
    Some(Building { pts, foot: 0.0, floor: 0.0, height, roof: rf, roof_h, ridge, wall_rgb, roof_rgb })
}

/// Percentiles (10, 50, 90) of the lidar height above ground (surface model minus terrain
/// model, `ndsm`) on a 1 m grid inside the footprint, at least 1 m in from its edges (all
/// inside points for footprints too small for that); None with fewer than 3 points.
pub fn footprint_ndsm(pts: &[P2], ndsm: &dyn Fn(f64, f64) -> f64) -> Option<[f64; 3]> {
    let (x0, x1) = pts.iter().fold((f64::INFINITY, f64::NEG_INFINITY), |a, p| (a.0.min(p[0]), a.1.max(p[0])));
    let (z0, z1) = pts.iter().fold((f64::INFINITY, f64::NEG_INFINITY), |a, p| (a.0.min(p[1]), a.1.max(p[1])));
    let n = pts.len();
    let edge = |p: P2| (0..n).map(|i| seg_dist(pts[i], pts[(i + 1) % n], p)).fold(f64::INFINITY, f64::min);
    let (mut deep, mut all) = (Vec::new(), Vec::new());
    let mut x = x0 + 0.5;
    while x < x1 {
        let mut z = z0 + 0.5;
        while z < z1 {
            if inside(pts, [x, z]) {
                let v = ndsm(x, z);
                if v.is_finite() {
                    all.push(v);
                    if edge([x, z]) >= 1.0 {
                        deep.push(v);
                    }
                }
            }
            z += 1.0;
        }
        x += 1.0;
    }
    let mut v = if deep.len() >= 3 { deep } else { all };
    if v.len() < 3 {
        return None;
    }
    v.sort_by(|a, b| a.total_cmp(b));
    let q = |f: f64| v[((v.len() - 1) as f64 * f).round() as usize];
    Some([q(0.1), q(0.5), q(0.9)])
}

/// Heights from the lidar (when the footprint stands out in it: `above` = percentiles of
/// the height above the bare ground, its 90th at least 2 m). `q`: percentiles of the
/// surface model above the building's floor level. The roof top is the 90th percentile;
/// a pitched roof's rise is
/// what the spread between the 10th and 90th percentiles shows (at least 0.5 m, at most
/// 3 m), the walls the rest; nearly no spread on a footprint of a large block
/// (`FLAT_MIN_AREA`) makes the roof flat (a small house keeps its tiles: the photographs
/// and the orthophoto show pitched roofs or terraces behind parapets, drawn pitched). Below 2 m the lidar (flown 2008) does not show the building: defaults stay.
/// Returns whether the lidar heights were used.
pub fn lidar_heights(b: &mut Building, above: [f64; 3], q: [f64; 3]) -> bool {
    let top = q[2];
    if !(2.0..=25.0).contains(&above[2]) || !(2.2..=25.0).contains(&top) || b.roof == roof::SHELTER {
        return false;
    }
    if b.roof == roof::NONE {
        // A castle or tower ruin (stands 5 m or more by default): its walls to the top the
        // lidar shows; a low ruin keeps its default.
        if b.height < 5.0 {
            return false;
        }
        b.height = top.max(3.0);
        return true;
    }
    let spread = q[2] - q[0];
    if b.roof == roof::FLAT || (spread < 0.4 && area_ccw(&b.pts) >= FLAT_MIN_AREA) {
        b.roof = roof::FLAT;
        b.roof_h = 0.0;
        b.height = top;
        if b.roof_rgb == b.wall_rgb || TILES.contains(&b.roof_rgb) || TAN_TILES.contains(&b.roof_rgb) {
            b.roof_rgb = FLAT[(b.pts.len()) % FLAT.len()];
        }
    } else {
        let rise = (spread / 0.8).clamp(0.5, 3.0).min(0.5 * top);
        b.roof_h = rise;
        b.height = (top - rise).max(2.2);
    }
    true
}

/// A cathedral's towers (`building=cathedral`: Cefalù's, the only one on the route), which
/// the map does not draw: compact clusters of the lidar surface standing more than 8 m over
/// the median of the footprint (the nave), each a square stone tower (`roof::KEEP`) round
/// its cluster, set square to the church, its walls to the median top of the cluster (the
/// few points of a spire above it left out). A long cluster (a transept over the whole
/// width) is not a tower. Lidar: Cefalù's west towers stand 39-40 m over the ground at
/// their tops, the nave 24-25 m, the transept 31-33 m.
///
/// Where two towers stand at one end with a strip of the footprint beyond their inner faces
/// standing 3 m or more below the nave (the porch between them: 13 m on the lidar at
/// Cefalù), that strip is a flat-topped stone block of its own at its median lidar height,
/// and the nave ends at the towers' inner faces: the returned cuts (way, a point of the line
/// and the normal towards the nave) are for `buildings`.
///
/// The thresholds are chosen values, set from Cefalù's lidar so that its two west towers
/// pass and its transept does not, not measured constants: 8 m over the nave (the towers
/// stand 14-16 m over it, the transept 6-9 m: what of it passes is left out by its shape),
/// at least 20 cells of 1 m (a few stray points are not a tower), a long side at most 1.8
/// times the short one and at most 16 m (a tower, not a transept), 8 m the least side of
/// the square drawn, a tower's walls at least 10 m; a porch 3 m or more below the nave.
/// A second cathedral would need them checked.
pub fn cathedral_towers(ways: &[Way], t: &SceneTerrain, ndsm: &dyn Fn(f64, f64) -> f64) -> (Vec<Building>, Vec<String>, Vec<Cut>) {
    const CELL: f64 = 1.0;
    let (mut out, mut rep, mut cuts) = (Vec::new(), Vec::new(), Vec::new());
    for w in ways.iter().filter(|w| w.tag("building") == Some("cathedral")) {
        let Some(b) = building_shape(w) else { continue };
        let bb = b.pts.iter().fold([f64::INFINITY, f64::NEG_INFINITY, f64::INFINITY, f64::NEG_INFINITY], |q, p| [q[0].min(p[0]), q[1].max(p[0]), q[2].min(p[1]), q[3].max(p[1])]);
        // (only a cathedral the terrain reaches: outside it the lidar's samples are the
        // window edge's, not the building's)
        let g = t.grid();
        if bb[0] < g.x0 + 20.0 || bb[1] > g.x_max() - 20.0 || bb[2] < g.z0 + 20.0 || bb[3] > g.z_max() - 20.0 {
            continue;
        }
        let (nx, nz) = (((bb[1] - bb[0]) / CELL) as usize + 1, ((bb[3] - bb[2]) / CELL) as usize + 1);
        let at = |i: usize, k: usize| [bb[0] + (i as f64 + 0.5) * CELL, bb[2] + (k as f64 + 0.5) * CELL];
        let mut h = vec![f64::NAN; nx * nz];
        for k in 0..nz {
            for i in 0..nx {
                let p = at(i, k);
                if inside(&b.pts, p) {
                    h[k * nx + i] = ndsm(p[0], p[1]);
                }
            }
        }
        let mut all: Vec<f64> = h.iter().copied().filter(|v| v.is_finite()).collect();
        if all.is_empty() {
            continue;
        }
        all.sort_by(|a, b| a.total_cmp(b));
        let nave = all[all.len() / 2];
        let high = nave + 8.0;
        let mut towers: Vec<(P2, f64)> = Vec::new();
        let mut seen = vec![false; nx * nz];
        for start in 0..nx * nz {
            if seen[start] || !(h[start] >= high) {
                continue;
            }
            let mut cells = vec![start];
            seen[start] = true;
            let mut j = 0;
            while j < cells.len() {
                let c = cells[j];
                j += 1;
                let (i, k) = (c % nx, c / nx);
                for (di, dk) in [(-1i64, 0i64), (1, 0), (0, -1), (0, 1)] {
                    let (a, z) = (i as i64 + di, k as i64 + dk);
                    if a < 0 || z < 0 || a >= nx as i64 || z >= nz as i64 {
                        continue;
                    }
                    let n = z as usize * nx + a as usize;
                    if !seen[n] && h[n] >= high {
                        seen[n] = true;
                        cells.push(n);
                    }
                }
            }
            let pts: Vec<P2> = cells.iter().map(|&c| at(c % nx, c / nx)).collect();
            // (along and across the church)
            let (u, v) = ([b.ridge.cos(), b.ridge.sin()], [-b.ridge.sin(), b.ridge.cos()]);
            // (the mean of the cells: they are not a ring)
            let c = pts.iter().fold([0.0, 0.0], |m, p| [m[0] + p[0] / pts.len() as f64, m[1] + p[1] / pts.len() as f64]);
            let span = |d: [f64; 2]| {
                let s: Vec<f64> = pts.iter().map(|p| (p[0] - c[0]) * d[0] + (p[1] - c[1]) * d[1]).collect();
                s.iter().copied().fold(f64::NEG_INFINITY, f64::max) - s.iter().copied().fold(f64::INFINITY, f64::min) + CELL
            };
            let (su, sv) = (span(u), span(v));
            if cells.len() < 20 || su.max(sv) > 1.8 * su.min(sv) || su.max(sv) > 16.0 {
                continue;
            }
            // (a square of the cluster's larger side, at least 8 m: the cluster is the
            // tower's top seen from above, its walls no narrower)
            let half = 0.5 * su.max(sv).max(8.0);
            let sq: Vec<P2> = [(-1.0, -1.0), (1.0, -1.0), (1.0, 1.0), (-1.0, 1.0)].iter().map(|&(a, z)| [c[0] + half * (a * u[0] + z * v[0]), c[1] + half * (a * u[1] + z * v[1])]).collect();
            let mut sq = sq;
            if area_ccw(&sq) < 0.0 {
                sq.reverse();
            }
            let samples = footprint_samples(&sq);
            let hs: Vec<f64> = samples.iter().map(|p| t.height_at(p[0], p[1])).collect();
            let (foot, floor) = (hs.iter().copied().fold(f64::INFINITY, f64::min), hs.iter().copied().fold(f64::NEG_INFINITY, f64::max));
            let mut tops: Vec<f64> = pts.iter().map(|p| ndsm(p[0], p[1]) + t.height_at(p[0], p[1])).collect();
            tops.sort_by(|a, b| a.total_cmp(b));
            let height = (tops[tops.len() / 2] - floor).max(10.0);
            rep.push(format!("  {} tower at ({:.0}, {:.0}): {:.0} x {:.0} m on the lidar's top, walls {:.1} m over its floor (nave {:.1} m)", w.tag("name").unwrap_or("cathedral"), c[0], c[1], su, sv, height, nave));
            out.push(Building { pts: sq, foot, floor, height, roof: roof::KEEP, roof_h: 0.0, ridge: b.ridge, wall_rgb: b.wall_rgb, roof_rgb: b.wall_rgb });
            towers.push((c, half));
        }
        if let Some((cut, porch)) = west_front(&b, &towers, t, ndsm, nave, &mut rep) {
            // (the towers square to the façade too: its normal is `cut.1`)
            let (u, v) = (cut.1, [-cut.1[1], cut.1[0]]);
            let n = out.len();
            for (k, &(c, half)) in towers.iter().enumerate() {
                let mut sq: Vec<P2> = [(-1.0, -1.0), (1.0, -1.0), (1.0, 1.0), (-1.0, 1.0)].iter().map(|&(a, z)| [c[0] + half * (a * u[0] + z * v[0]), c[1] + half * (a * u[1] + z * v[1])]).collect();
                if area_ccw(&sq) < 0.0 {
                    sq.reverse();
                }
                let tw = &mut out[n - 2 + k];
                tw.pts = sq;
                tw.ridge = u[1].atan2(u[0]);
            }
            cuts.push(Cut { way: w.id, at: cut.0, toward: cut.1 });
            out.push(porch);
        }
    }
    if !out.is_empty() {
        rep.insert(0, format!("cathedral towers from the lidar: {}", out.len() - cuts.len()));
    }
    (out, rep, cuts)
}

/// Where `buildings` ends a footprint (`cathedral_towers`): the part of way `way`'s
/// footprint on the side of the line through `at` that `toward` points to is kept.
pub struct Cut {
    pub way: u64,
    pub at: P2,
    pub toward: [f64; 2],
}

/// The part of a polygon on the side of the line through `o` that `n` points to
/// (Sutherland-Hodgman against one half-plane).
pub fn clip_half(pts: &[P2], o: P2, n: [f64; 2]) -> Vec<P2> {
    let side = |p: &P2| (p[0] - o[0]) * n[0] + (p[1] - o[1]) * n[1];
    let mut out = Vec::new();
    for i in 0..pts.len() {
        let (a, b) = (pts[i], pts[(i + 1) % pts.len()]);
        let (sa, sb) = (side(&a), side(&b));
        if sa >= 0.0 {
            out.push(a);
        }
        if (sa >= 0.0) != (sb >= 0.0) {
            let f = sa / (sa - sb);
            out.push([a[0] + f * (b[0] - a[0]), a[1] + f * (b[1] - a[1])]);
        }
    }
    out
}

/// The porch between two towers at one end of a church (`cathedral_towers`): the part of
/// the footprint beyond the towers' inner faces and between them, if it stands 3 m or more
/// below the nave on the lidar (the median of its points). The façade is taken square to
/// the line through the towers, not to the footprint's long side (at Cefalù the two differ
/// by 8 degrees, 3.4 m over the 24 m between the towers). The footprint beyond the inner
/// faces and outside the two towers is left out (at Cefalù, slivers of the outline). Returns
/// the line where the nave ends (a point and the normal towards the nave) and the porch.
fn west_front(b: &Building, towers: &[(P2, f64)], t: &SceneTerrain, ndsm: &dyn Fn(f64, f64) -> f64, nave: f64, rep: &mut Vec<String>) -> Option<((P2, [f64; 2]), Building)> {
    if towers.len() != 2 {
        return None;
    }
    let ((p0, h0), (p1, h1)) = (towers[0], towers[1]);
    let gap = (p1[0] - p0[0]).hypot(p1[1] - p0[1]);
    // (beside each other, with room between them)
    if gap < h0 + h1 + 4.0 {
        return None;
    }
    let w = [(p1[0] - p0[0]) / gap, (p1[1] - p0[1]) / gap];
    let mid = [0.5 * (p0[0] + p1[0]), 0.5 * (p0[1] + p1[1])];
    let c = centroid(&b.pts);
    // (along the church, away from the nave: the towers stand at one end)
    let mut a = [-w[1], w[0]];
    if (mid[0] - c[0]) * a[0] + (mid[1] - c[1]) * a[1] < 0.0 {
        a = [-a[0], -a[1]];
    }
    let along = |p: P2| (p[0] - c[0]) * a[0] + (p[1] - c[1]) * a[1];
    if along(mid) < 0.25 * b.pts.iter().map(|&p| along(p)).fold(f64::NEG_INFINITY, f64::max) {
        return None;
    }
    let inner = 0.5 * (h0 + h1);
    let at = [mid[0] - inner * a[0], mid[1] - inner * a[1]];
    let toward = [-a[0], -a[1]];
    let mut pts = clip_half(&b.pts, at, a);
    pts = clip_half(&pts, [p0[0] + h0 * w[0], p0[1] + h0 * w[1]], w);
    pts = clip_half(&pts, [p1[0] - h1 * w[0], p1[1] - h1 * w[1]], [-w[0], -w[1]]);
    if area_ccw(&pts) < 0.0 {
        pts.reverse();
    }
    if pts.len() < 3 || area_ccw(&pts) < 10.0 {
        return None;
    }
    let samples = footprint_samples(&pts);
    let hs: Vec<f64> = samples.iter().map(|p| t.height_at(p[0], p[1])).collect();
    let (foot, floor) = (hs.iter().copied().fold(f64::INFINITY, f64::min), hs.iter().copied().fold(f64::NEG_INFINITY, f64::max));
    let bb = pts.iter().fold([f64::INFINITY, f64::NEG_INFINITY, f64::INFINITY, f64::NEG_INFINITY], |q, p| [q[0].min(p[0]), q[1].max(p[0]), q[2].min(p[1]), q[3].max(p[1])]);
    let (mut above, mut over_floor) = (Vec::new(), Vec::new());
    let mut z = bb[2] + 0.5;
    while z < bb[3] {
        let mut x = bb[0] + 0.5;
        while x < bb[1] {
            if inside(&pts, [x, z]) {
                let h = ndsm(x, z);
                if h.is_finite() {
                    above.push(h);
                    over_floor.push(h + t.height_at(x, z) - floor);
                }
            }
            x += 1.0;
        }
        z += 1.0;
    }
    if above.len() < 10 {
        return None;
    }
    above.sort_by(|a, b| a.total_cmp(b));
    over_floor.sort_by(|a, b| a.total_cmp(b));
    let (porch, height) = (above[above.len() / 2], over_floor[over_floor.len() / 2]);
    if porch > nave - 3.0 || height < 3.0 {
        return None;
    }
    rep.push(format!("  porch between the towers: {:.0} m2, {:.1} m on the lidar (nave {:.1} m), walls {:.1} m over its floor; the nave ends at the towers' inner faces", area_ccw(&pts), porch, nave, height));
    Some(((at, toward), Building { pts, foot, floor, height, roof: roof::FLAT, roof_h: 0.0, ridge: b.ridge, wall_rgb: b.wall_rgb, roof_rgb: b.wall_rgb }))
}

/// The OSM buildings a landmark stands for (`replaced`: way and the landmark's name, the
/// feature file's `replaced_buildings`) taken out of the ways `buildings` builds houses
/// from: the other ways, the taken-out footprints (kept as taken: the lidar adds no house
/// on them, `lidar_buildings`, `town_blocks`) and a report line for each entry.
pub fn without_replaced(ways: &[Way], replaced: &[(u64, &str)]) -> (Vec<Way>, Vec<Building>, Vec<String>) {
    let mut taken = Vec::new();
    let mut rep = Vec::new();
    for &(id, by) in replaced {
        // (Every piece: a footprint split to make room keeps its way id on each.)
        let pieces: Vec<Building> = ways.iter().filter(|w| w.id == id).filter_map(building_shape).collect();
        if pieces.is_empty() {
            rep.push(format!("buildings: OSM way {id} (replaced by {by}) is not a building in the map (or outside the region baked)"));
            continue;
        }
        let a: f64 = pieces.iter().map(|b| area_ccw(&b.pts)).sum();
        let c = centroid(&pieces[0].pts);
        rep.push(format!("buildings: OSM way {id} ({:.0}, {:.0}) {:.0} m2 not built: drawn as {by}", c[0], c[1], a));
        taken.extend(pieces);
    }
    let kept = ways.iter().filter(|w| !replaced.iter().any(|r| r.0 == w.id)).cloned().collect();
    (kept, taken, rep)
}

/// How far `p` is from the roads a house leaves free [m], negative on them. Houses stand
/// right at a road's formation edge; in a junction patch at the paved edge near a street and
/// in a drivable area (`area`), elsewhere past the patch's 1 m verge (`formation_gap`).
fn house_gap(t: &SceneTerrain, p: P2, area: bool) -> f64 {
    // (a main road among the streets of a village: `street_gap` knows the streets only)
    let main = || {
        t.hits(p[0], p[1]).iter().flatten().filter(|h| !t.is_street(h.road) && h.gap == crate::terrain::NO_GAP).fold(f64::INFINITY, |g, h| {
            let u = h.d.abs() - h.lat.formation(h.d);
            g.min(if h.beyond > 0.0 { u.max(0.0).hypot(h.beyond) } else { u })
        })
    };
    match t.street_gap(p[0], p[1]) {
        Some(g) => g.min(main()),
        None if area => t.patch_sdf(p[0], p[1]).map_or(f64::INFINITY, |(_, d)| d).min(main()),
        None => t.formation_gap(p[0], p[1]),
    }
}

/// The grid a footprint that lies on a road is cut on (`off_the_roads`) [m]: the coarse one, and
/// the fine one where that leaves a side on the road (a road's corner between two of its lines).
const CUT_GRID: [f64; 2] = [0.2, 0.05];
/// Steps along a footprint's sides where they are asked for a road [m].
const ROAD_STEP: f64 = 0.05;
/// A side cut along a road stands this far from its edge [m]; its line follows the edge
/// within half of that. Assumed: small beside a kerb, more than the line's own error.
const ROAD_CLEAR: f64 = 0.06;
/// Least depth of what a road leaves of a house [m]: anything thinner is a sliver.
/// Assumed, as `HOUSE_AREA`.
const HOUSE_DEPTH: f64 = 1.0;
/// Least area of it [m2], that of the smallest mapped footprint taken (`building_shape`).
const HOUSE_AREA: f64 = 3.0;
/// Spacing of the points inside a footprint that are asked for a road [m]: under the width of
/// the narrowest street.
const INSIDE_STEP: f64 = 2.0;

/// What the roads leave of a footprint.
#[derive(Debug, PartialEq)]
enum Left {
    /// No road lies on it: as mapped.
    Whole,
    /// A road lies wholly inside it, touching no side (a yard's, or one that passes under it):
    /// as mapped, and named in the report.
    RoundARoad,
    /// The pieces beside the roads: two or more where a road runs through it, none if nothing
    /// the size of a house is left.
    Pieces(Vec<Vec<P2>>),
}

/// A footprint (counter-clockwise) cut along the roads' edges where it lies on them (`gap`
/// negative), its corners off the roads as mapped. It looks at the footprint and the roads at
/// it alone, so a house comes out the same whatever is baked round it.
fn off_the_roads(pts: &[P2], gap: &dyn Fn(P2) -> f64) -> Left {
    let on_road = |r: &[P2]| {
        (0..r.len()).any(|i| {
            let (a, b) = (r[i], r[(i + 1) % r.len()]);
            let k = (line::dist(a, b) / ROAD_STEP).ceil().max(1.0) as usize;
            (0..k).any(|j| gap(lerp2(a, b, j as f64 / k as f64)) < 0.0)
        })
    };
    if !on_road(pts) {
        let b = pts.iter().fold([f64::INFINITY, f64::NEG_INFINITY, f64::INFINITY, f64::NEG_INFINITY], |a, p| [a[0].min(p[0]), a[1].max(p[0]), a[2].min(p[1]), a[3].max(p[1])]);
        let n = [b[1] - b[0], b[3] - b[2]].map(|l| (l / INSIDE_STEP) as usize);
        let road_inside = (0..=n[0]).any(|i| {
            (0..=n[1]).any(|j| {
                let p = [b[0] + (i as f64 + 0.5) * INSIDE_STEP, b[2] + (j as f64 + 0.5) * INSIDE_STEP];
                inside(pts, p) && gap(p) < 0.0
            })
        });
        return if road_inside { Left::RoundARoad } else { Left::Whole };
    }
    let free = |p: P2| inside(pts, p) && gap(p) >= ROAD_CLEAR;
    // The corners of what is left: the mapped ones, and where a mapped side meets a road's edge.
    let mut corners: Vec<P2> = pts.iter().copied().filter(|p| gap(*p) >= ROAD_CLEAR).collect();
    for (i, &a) in pts.iter().enumerate() {
        let b = pts[(i + 1) % pts.len()];
        let k = (line::dist(a, b) / CUT_GRID[0]).ceil().max(1.0) as usize;
        for j in 0..k {
            let (mut p, mut q) = (lerp2(a, b, j as f64 / k as f64), lerp2(a, b, (j + 1) as f64 / k as f64));
            if (gap(p) >= ROAD_CLEAR) == (gap(q) >= ROAD_CLEAR) {
                continue;
            }
            if gap(p) < ROAD_CLEAR {
                std::mem::swap(&mut p, &mut q);
            }
            for _ in 0..14 {
                let m = lerp2(p, q, 0.5);
                if gap(m) >= ROAD_CLEAR {
                    p = m;
                } else {
                    q = m;
                }
            }
            corners.push(p);
        }
    }
    let mut out = Vec::new();
    for step in CUT_GRID {
        out.clear();
        let mut clean = true;
        for ring in outlines(pts, &free, step) {
            // (a coarse line with the corners put back; if that touches a road, one nearer the
            // line as found; last without the corners)
            let tries = [(&corners[..], 0.5), (&corners[..], 0.1), (&[][..], 0.1)];
            let lines = tries.map(|(c, tol)| simplified(&ring, c, tol * ROAD_CLEAR, 1.5 * step));
            let good = lines.iter().position(|r| r.len() >= 3 && !on_road(r));
            let r = lines[good.unwrap_or(2)].clone();
            if r.len() >= 3 && area_ccw(&r) >= HOUSE_AREA && min_rect(&r).2 >= HOUSE_DEPTH {
                clean &= good.is_some();
                out.push(r);
            }
        }
        if clean {
            break;
        }
    }
    Left::Pieces(out)
}

fn lerp2(a: P2, b: P2, f: f64) -> P2 {
    [a[0] + f * (b[0] - a[0]), a[1] + f * (b[1] - a[1])]
}

/// The outer outlines, counter-clockwise, of the part of a footprint where `free` holds:
/// marching squares on a grid `step` fine along the footprint's own direction, each
/// crossing found by halving.
fn outlines(pts: &[P2], free: &dyn Fn(P2) -> bool, step: f64) -> Vec<Vec<P2>> {
    // (`min_rect`'s angle turns towards -Z)
    let (sin, cos) = (-min_rect(pts).0).sin_cos();
    let c = centroid(pts);
    let local = |p: P2| [(p[0] - c[0]) * cos + (p[1] - c[1]) * sin, (p[1] - c[1]) * cos - (p[0] - c[0]) * sin];
    let (mut lo, mut hi) = ([f64::INFINITY; 2], [f64::NEG_INFINITY; 2]);
    for p in pts {
        let q = local(*p);
        for k in 0..2 {
            lo[k] = lo[k].min(q[k]);
            hi[k] = hi[k].max(q[k]);
        }
    }
    // (half a step out, so that no straight side runs along the grid's lines)
    let n = [0, 1].map(|k| ((hi[k] - lo[k]) / step).ceil() as usize + 3);
    let at = |i: usize, j: usize| -> P2 {
        let q = [lo[0] + (i as f64 - 0.7) * step, lo[1] + (j as f64 - 0.7) * step];
        [c[0] + q[0] * cos - q[1] * sin, c[1] + q[0] * sin + q[1] * cos]
    };
    let is: Vec<bool> = (0..n[0] * n[1]).map(|k| free(at(k % n[0], k / n[0]))).collect();
    // Where the grid's line from a node in to a node out leaves the free part.
    let cross = |a: (usize, usize), b: (usize, usize)| -> P2 {
        let (mut p, mut q) = (at(a.0, a.1), at(b.0, b.1));
        for _ in 0..14 {
            let m = lerp2(p, q, 0.5);
            if free(m) {
                p = m;
            } else {
                q = m;
            }
        }
        p
    };
    // Each cell's sides, the free part on the side `area_ccw` counts as inside.
    let mut next: std::collections::BTreeMap<[usize; 4], [usize; 4]> = Default::default();
    let key = |a: (usize, usize), b: (usize, usize)| [a.0, a.1, b.0, b.1];
    for j in 0..n[1] - 1 {
        for i in 0..n[0] - 1 {
            let v = [(i, j), (i + 1, j), (i + 1, j + 1), (i, j + 1)];
            let f = v.map(|(a, b)| is[b * n[0] + a]);
            for k in 0..4 {
                // (a run of free corners round the cell, from b to k: one side between its ends)
                if f[k] && !f[(k + 1) % 4] {
                    let mut b = k;
                    while f[(b + 3) % 4] {
                        b = (b + 3) % 4;
                    }
                    next.insert(key(v[b], v[(b + 3) % 4]), key(v[k], v[(k + 1) % 4]));
                }
            }
        }
    }
    let mut out = Vec::new();
    while let Some((&start, _)) = next.iter().next() {
        let (mut ring, mut e) = (Vec::new(), start);
        while let Some(to) = next.remove(&e) {
            ring.push(cross((e[0], e[1]), (e[2], e[3])));
            e = to;
        }
        if ring.len() >= 3 && area_ccw(&ring) > 0.0 {
            out.push(ring);
        }
    }
    out
}

/// A closed outline with the points left out that lie within `tol` of the line through those
/// kept; each of `corners` that it passes within `near` is put back in it.
fn simplified(ring: &[P2], corners: &[P2], tol: f64, near: f64) -> Vec<P2> {
    let n = ring.len();
    let mut fixed: Vec<Option<P2>> = vec![None; n];
    for &c in corners {
        let k = (0..n).min_by(|&a, &b| line::dist(ring[a], c).total_cmp(&line::dist(ring[b], c))).unwrap();
        if line::dist(ring[k], c) < near && fixed[k].is_none() {
            fixed[k] = Some(c);
        }
    }
    let held: Vec<P2> = fixed.iter().flatten().copied().collect();
    let line_pts: Vec<(P2, bool)> = (0..n)
        .filter(|&k| fixed[k].is_some() || held.iter().all(|c| line::dist(*c, ring[k]) >= near))
        .map(|k| (fixed[k].unwrap_or(ring[k]), fixed[k].is_some()))
        .collect();
    let m = line_pts.len();
    if m < 3 {
        return Vec::new();
    }
    // Anchors: the corners put back; without two, the farthest two points of the outline.
    let mut keep: Vec<bool> = line_pts.iter().map(|p| p.1).collect();
    if keep.iter().filter(|k| **k).count() < 2 {
        let far = |a: usize| (0..m).max_by(|&x, &y| line::dist(line_pts[x].0, line_pts[a].0).total_cmp(&line::dist(line_pts[y].0, line_pts[a].0))).unwrap();
        let a = far(0);
        keep[a] = true;
        keep[far(a)] = true;
    }
    let anchors: Vec<usize> = (0..m).filter(|&k| keep[k]).collect();
    let mut spans: Vec<(usize, usize)> = anchors.iter().enumerate().map(|(i, &a)| (a, if i + 1 < anchors.len() { anchors[i + 1] } else { anchors[0] + m })).collect();
    while let Some((a, b)) = spans.pop() {
        let d = |k: usize| seg_dist(line_pts[a % m].0, line_pts[b % m].0, line_pts[k % m].0);
        if let Some(k) = (a + 1..b).max_by(|&x, &y| d(x).total_cmp(&d(y))).filter(|&k| d(k) > tol) {
            keep[k % m] = true;
            spans.extend([(a, k), (k, b)]);
        }
    }
    (0..m).filter(|&k| keep[k]).map(|k| line_pts[k].0).collect()
}

/// Buildings from the OSM footprints, standing on the final surface. A footprint that
/// reaches onto a road ends at the road's edge (`off_the_roads`); one that a road leaves
/// nothing of is skipped, counted and named. `ndsm`: height above ground from
/// the lidar surface and terrain models, if available (see `lidar_heights`).
/// `cuts` end footprints at a line (`cathedral_towers`).
pub fn buildings(ways: &[Way], t: &SceneTerrain, ndsm: Option<&dyn Fn(f64, f64) -> f64>, area: &dyn Fn(P2) -> bool, cuts: &[Cut]) -> (Vec<Building>, Vec<String>) {
    let mut out = Vec::new();
    let mut notes: Vec<String> = Vec::new();
    let mut n_lidar = 0;
    let (mut skipped, mut outside, mut trimmed, mut round_a_road) = (Vec::new(), 0, Vec::new(), Vec::new());
    let g = t.grid();
    for w in ways {
        let Some(mut b) = building_shape(w) else { continue };
        for c in cuts.iter().filter(|c| c.way == w.id) {
            b.pts = clip_half(&b.pts, c.at, c.toward);
        }
        if b.pts.iter().any(|p| p[0] < g.x0 + 2.0 || p[0] > g.x_max() - 2.0 || p[1] < g.z0 + 2.0 || p[1] > g.z_max() - 2.0) {
            outside += 1;
            continue;
        }
        // A footprint reaching onto a road ends at the road's edge (`off_the_roads`): the
        // mapped outline and the road's edge disagree by a hand or a metre.
        let gap = |p: P2| house_gap(t, p, area(p));
        let mut houses = Vec::new();
        let (a, c) = (area_ccw(&b.pts), centroid(&b.pts));
        let named = format!("{} ({:.0}, {:.0}) {a:.0} m2", w.id, c[0], c[1]);
        match off_the_roads(&b.pts, &gap) {
            Left::Whole => houses.push(b),
            Left::RoundARoad => {
                round_a_road.push(named);
                houses.push(b);
            }
            Left::Pieces(pieces) => {
                if pieces.is_empty() {
                    skipped.push(named);
                } else {
                    let left = pieces.iter().map(|p| area_ccw(p)).sum::<f64>();
                    trimmed.push(format!("{named}, {left:.1} m2 left in {}", pieces.len()));
                }
                for pts in pieces {
                    let (ridge, _, short) = min_rect(&pts);
                    let mut p = Building { pts, ridge, ..b.clone() };
                    if p.roof == roof::GABLE || p.roof == roof::HIP {
                        p.roof_h = p.roof_h.min((0.5 * short * 0.38).clamp(0.5, 2.4));
                    }
                    houses.push(p);
                }
            }
        }
        for mut b in houses {
            let samples = footprint_samples(&b.pts);
            let hs: Vec<f64> = samples.iter().map(|p| t.height_at(p[0], p[1])).collect();
            b.foot = hs.iter().copied().fold(f64::INFINITY, f64::min);
            b.floor = hs.iter().copied().fold(f64::NEG_INFINITY, f64::max);
            let mut note = String::from("defaults / tags");
            if let Some(f) = ndsm {
                let floor = b.floor;
                let over_floor = |x: f64, z: f64| f(x, z) + t.height_at(x, z) - floor;
                match (footprint_ndsm(&b.pts, f), footprint_ndsm(&b.pts, &over_floor)) {
                    (Some(above), Some(q)) => {
                        let (h0, r0) = (b.height, b.roof_h);
                        let untagged = w.tag("height").is_none() && w.tag("building:levels").is_none();
                        // (A cathedral stands above the houses' 25 m: the median of its footprint's
                        // tops is the nave's roof, the porch being apart, halfway up its rise.)
                        let used = if untagged && w.tag("building") == Some("cathedral") && q[1] > b.roof_h + 3.0 {
                            b.height = q[1] - 0.5 * b.roof_h;
                            true
                        } else {
                            untagged && lidar_heights(&mut b, above, q)
                        };
                        n_lidar += used as usize;
                        note = format!(
                            "lidar above ground p10 {:.1} / p50 {:.1} / p90 {:.1} m, above the floor p90 {:.1} m: {}",
                            above[0],
                            above[1],
                            above[2],
                            q[2],
                            if used { format!("used (default was walls {h0:.1} + roof {r0:.1})") } else { "not used (tagged, or nothing above 2 m: not there in 2008?)".into() }
                        );
                    }
                    _ => note = "no lidar points inside".into(),
                }
            }
            notes.push(note);
            out.push(b);
        }
    }
    let count = |r: u8| out.iter().filter(|b| b.roof == r).count();
    let mut rep = vec![format!(
        "buildings: {} built (gable {}, hip {}, flat {}, ruins {}, shelters {}), {} skipped (nothing the size of a house left beside the road: {:?}), {} outside the terrain",
        out.len(),
        count(roof::GABLE),
        count(roof::HIP),
        count(roof::FLAT),
        count(roof::NONE),
        count(roof::SHELTER),
        skipped.len(),
        skipped,
        outside
    )];
    rep.push(format!("  heights from the lidar for {n_lidar} of them; {} footprints end at a road's edge: {trimmed:?}; {} stand round a road: {round_a_road:?}", trimmed.len(), round_a_road.len()));
    for (b, note) in out.iter().zip(&notes) {
        let c = centroid(&b.pts);
        rep.push(format!(
            "  building at ({:.0}, {:.0}): {:.0} m2, foot {:.1} floor {:.1}, walls {:.1} m, roof {} +{:.1} m; {}",
            c[0],
            c[1],
            area_ccw(&b.pts),
            b.foot,
            b.floor,
            b.height,
            ["flat", "gable", "hip", "none (ruin)", "shelter"][b.roof as usize],
            b.roof_h,
            note
        ));
    }
    (out, rep)
}

/// Buildings the lidar shows but OSM does not have, within `reach` of `near` (the route):
/// connected areas of the 2 m grid that stand more than 2.5 m above the bare ground and
/// are locally planar in the surface model (second differences under 0.35 m: roofs, not
/// tree crowns), grown by one cell to their edges; kept when the area is 40-600 m2, the
/// area fills at least 60 % of its minimum bounding rectangle, at least 35 % of it is
/// planar, it is 1.5 m or more clear of every road formation and of the OSM buildings,
/// and nothing of it lies over a bridge or viaduct (no ground in the terrain model under a
/// level). The footprint is that rectangle; heights as for OSM buildings from the lidar.
#[allow(clippy::too_many_arguments)]
pub fn lidar_buildings(t: &SceneTerrain, dtm: &super::input::Dem, dsm: &super::input::Dem, near: &[P2], reach: f64, osm: &[Building], avoid: &[Vec<P2>]) -> (Vec<Building>, Vec<String>) {
    let (nx, nz, c) = (dtm.nx, dtm.nz, dtm.cell);
    let pos = |i: usize, k: usize| [dtm.x0 + i as f64 * c, dtm.z0 + k as f64 * c];
    let hag = |i: usize, k: usize| dsm.at(i, k) - dtm.at(i, k);
    let mut high = vec![false; nx * nz];
    let mut planar = vec![false; nx * nz];
    // Coarse corridor mask (every 5th route point).
    let route: Vec<P2> = near.iter().step_by(5).copied().collect();
    for k in 1..nz - 1 {
        for i in 1..nx - 1 {
            let h = hag(i, k);
            if !(h > 2.5) {
                continue;
            }
            let p = pos(i, k);
            if route.iter().all(|q| line::dist(*q, p) > reach) {
                continue;
            }
            high[k * nx + i] = true;
            let d2x = (dsm.at(i + 1, k) + dsm.at(i - 1, k) - 2.0 * dsm.at(i, k)).abs();
            let d2z = (dsm.at(i, k + 1) + dsm.at(i, k - 1) - 2.0 * dsm.at(i, k)).abs();
            planar[k * nx + i] = d2x.max(d2z) < 0.35;
        }
    }
    let mut seen = vec![false; nx * nz];
    let mut out: Vec<Building> = Vec::new();
    let (mut n_cand, mut rejected) = (0, [0usize; 6]);
    for start in 0..nx * nz {
        if !planar[start] || seen[start] {
            continue;
        }
        // Planar core, 4-connected.
        let mut core = vec![start];
        seen[start] = true;
        let mut q = 0;
        while q < core.len() {
            let j = core[q];
            q += 1;
            let (i, k) = (j % nx, j / nx);
            for (di, dk) in [(-1i64, 0i64), (1, 0), (0, -1), (0, 1)] {
                let (ii, kk) = (i as i64 + di, k as i64 + dk);
                if ii < 0 || kk < 0 || ii >= nx as i64 || kk >= nz as i64 {
                    continue;
                }
                let o = kk as usize * nx + ii as usize;
                if planar[o] && !seen[o] {
                    seen[o] = true;
                    core.push(o);
                }
            }
        }
        if core.len() < 6 {
            continue;
        }
        n_cand += 1;
        // Grow by one cell into the high (non-planar edge) cells.
        let mut cells = core.clone();
        let mut inset = std::collections::HashSet::new();
        for &j in &core {
            inset.insert(j);
        }
        for &j in &core {
            let (i, k) = (j % nx, j / nx);
            for (di, dk) in [(-1i64, 0i64), (1, 0), (0, -1), (0, 1)] {
                let o = (k as i64 + dk) as usize * nx + (i as i64 + di) as usize;
                if high[o] && inset.insert(o) {
                    cells.push(o);
                }
            }
        }
        let area = cells.len() as f64 * c * c;
        let planar_frac = core.len() as f64 / cells.len() as f64;
        // Rectangle from the cells' corners.
        let mut corners = Vec::with_capacity(cells.len() * 4);
        for &j in &cells {
            let p = pos(j % nx, j / nx);
            for (a, b) in [(-0.5, -0.5), (0.5, -0.5), (0.5, 0.5), (-0.5, 0.5)] {
                corners.push([p[0] + a * c, p[1] + b * c]);
            }
        }
        let (ang, long, short) = min_rect(&corners);
        let fill = area / (long * short).max(1e-9);
        if !(40.0..=600.0).contains(&area) {
            rejected[0] += 1;
            continue;
        }
        if fill < 0.6 || planar_frac < 0.35 || short < 4.0 {
            rejected[1] += 1;
            continue;
        }
        // The rectangle (shrunk 0.5 m: half a cell of the grown edge is not roof).
        let u = dir_of(ang);
        let v = [-u[1], u[0]];
        let cen = {
            let (mut u0, mut u1, mut v0, mut v1) = (f64::INFINITY, f64::NEG_INFINITY, f64::INFINITY, f64::NEG_INFINITY);
            for p in &corners {
                let (pu, pv) = (p[0] * u[0] + p[1] * u[1], p[0] * v[0] + p[1] * v[1]);
                u0 = u0.min(pu);
                u1 = u1.max(pu);
                v0 = v0.min(pv);
                v1 = v1.max(pv);
            }
            [0.5 * (u0 + u1), 0.5 * (v0 + v1), 0.5 * (u1 - u0) - 0.5, 0.5 * (v1 - v0) - 0.5]
        };
        let mut pts: Vec<P2> = [(-1.0, -1.0), (1.0, -1.0), (1.0, 1.0), (-1.0, 1.0)]
            .iter()
            .map(|(a, b)| {
                let (pu, pv) = (cen[0] + a * cen[2], cen[1] + b * cen[3]);
                [pu * u[0] + pv * v[0], pu * u[1] + pv * v[1]]
            })
            .collect();
        if area_ccw(&pts) < 0.0 {
            pts.reverse();
        }
        let samples = footprint_samples(&pts);
        if samples.iter().any(|p| t.formation_gap(p[0], p[1]) < 1.5) || samples.iter().any(|p| avoid.iter().any(|l| l.iter().any(|q| line::dist(*q, *p) < 3.0))) {
            rejected[2] += 1;
            continue;
        }
        if samples.iter().any(|p| t.level_at(p[0], p[1]).is_some_and(|l| l > t.ground_at(p[0], p[1]) + 1.0)) {
            rejected[3] += 1;
            continue;
        }
        let cc = centroid(&pts);
        if osm.iter().chain(out.iter()).any(|b| {
            let bc = centroid(&b.pts);
            line::dist(bc, cc) < 60.0 && (inside(&b.pts, cc) || pts.iter().any(|p| inside(&b.pts, *p)) || b.pts.iter().any(|p| inside(&pts, *p)) || b.pts.iter().any(|p| (0..4).any(|i| seg_dist(pts[i], pts[(i + 1) % 4], *p) < 1.5)))
        }) {
            rejected[4] += 1;
            continue;
        }
        let hs: Vec<f64> = samples.iter().map(|p| t.height_at(p[0], p[1])).collect();
        let foot = hs.iter().copied().fold(f64::INFINITY, f64::min);
        let floor = hs.iter().copied().fold(f64::NEG_INFINITY, f64::max);
        let ndsm = |x: f64, z: f64| dsm.sample(x, z) - dtm.sample(x, z);
        let over = |x: f64, z: f64| dsm.sample(x, z) - floor;
        let (Some(above), Some(qq)) = (footprint_ndsm(&pts, &ndsm), footprint_ndsm(&pts, &over)) else {
            rejected[5] += 1;
            continue;
        };
        let mut rng = Rng((cc[0] * 1000.0) as i64 as u64 ^ ((cc[1] * 1000.0) as i64 as u64).rotate_left(32) ^ 0x1DA2);
        let mut b = Building { pts, foot, floor, height: 3.0, roof: roof::GABLE, roof_h: 1.0, ridge: ang, wall_rgb: pick(&WALLS, rng.next()), roof_rgb: pick(&TILES, rng.next()) };
        if !lidar_heights(&mut b, above, qq) {
            rejected[5] += 1;
            continue;
        }
        out.push(b);
    }
    let area: f64 = out.iter().map(|b| area_ccw(&b.pts)).sum();
    let mut rep = vec![format!(
        "buildings from the lidar (not in OSM, within {reach:.0} m of the route): {} ({:.0} m2) from {} planar raised areas; rejected: {} by area, {} by shape (not a filled rectangle / not planar), {} on or next to a road / rail, {} over a bridge, {} overlapping an OSM building, {} without usable heights",
        out.len(),
        area,
        n_cand,
        rejected[0],
        rejected[1],
        rejected[2],
        rejected[3],
        rejected[4],
        rejected[5]
    )];
    for b in &out {
        let c = centroid(&b.pts);
        rep.push(format!("  lidar building at ({:.0}, {:.0}): {:.0} m2, walls {:.1} m, roof {} +{:.1} m", c[0], c[1], area_ccw(&b.pts), b.height, ["flat", "gable", "hip", "none", "shelter"][b.roof as usize], b.roof_h));
    }
    (out, rep)
}

/// Lot frontage along a block's street side [m]: drawn per lot between these. Estimate:
/// the old town's terraced houses, measured on the orthophoto as roof widths between the
/// party walls (most 5-8 m; the palazzi are wider and are their own OSM buildings).
const LOT_FRONT: [f64; 2] = [5.0, 8.0];
/// Depth beyond which a lot is two houses back to back [m] (the orthophoto shows the old
/// town's blocks two houses deep between parallel lanes, 20-30 m; a single house rarely
/// runs deeper than 15 m).
const LOT_DEEP: f64 = 16.0;

/// The houses of a town's built-up blocks that OSM does not have, from the lidar, for an
/// area drawn as an outline (`outline`, the local frame): Cefalù's old town has a few
/// hundred mapped buildings among more than a thousand houses, and its blocks would stand
/// empty. Cells of the 2 m grid inside the outline that stand more than 2.5 m above the
/// bare ground, 1 m or more clear of every road formation (bridges included),
/// of the rails and walls (`avoid`) and of the buildings already placed (`osm`), not
/// under the orthophoto's trees (`cover`) and not over a bridge, make blocks
/// (4-connected). A block is cut into lots along its longer side (frontage 5-8 m,
/// `LOT_FRONT`), and a deep one across it into houses back to back (`LOT_DEEP`); each lot
/// is the rectangle its cells span within its strip, trimmed clear of the roads. Heights
/// from the lidar as for the OSM buildings (`lidar_heights`); the ridge runs along the
/// block, so the roofs slope down to the lanes as the orthophoto shows. Lots of a block
/// share their party walls exactly.
///
/// Its thresholds are chosen values, not measured ones, set by looking at Cefalù's blocks
/// over the orthophoto: 2.5 m over the ground (under a storey; cars and walls stay below
/// it), 1 m clear of roads and buildings and 0.3 m of walls (a lane's width kept open),
/// raised patches under 30 m2 and lots under 15 m2 left out (sheds, cars, trees the cover
/// misses), lots at least 3 m deep, trimmed in 0.5 m steps.
#[allow(clippy::too_many_arguments)]
pub fn town_blocks(
    t: &SceneTerrain,
    dtm: &super::input::Dem,
    dsm: &super::input::Dem,
    name: &str,
    outline: &[P2],
    cover: &CoverGrid,
    osm: &[Building],
    avoid: &[Vec<P2>],
) -> (Vec<Building>, Vec<String>) {
    let (nx, nz, c) = (dtm.nx, dtm.nz, dtm.cell);
    let pos = |i: usize, k: usize| [dtm.x0 + i as f64 * c, dtm.z0 + k as f64 * c];
    // The distance to the nearest road formation, its bridges included (`formation_gap`
    // leaves structures out): a bridge's deck stands over the bare ground in the lidar like
    // a roof, and a house was built on Via Giovanni Meli's bridge at Cefalù. (Tunnels stay
    // out: a house over one is a real house.) The width is the deck's section at the point.
    let road_gap = |x: f64, z: f64| {
        t.hits(x, z)
            .iter()
            .flatten()
            .filter(|h| {
                h.gap != crate::terrain::NO_GAP
                    && t.gaps(h.road)[h.gap as usize].kind == crate::format::StructKind::Bridge
            })
            .map(|h| h.d.abs() - t.lateral(h.road, h.raw.0, h.raw.1).formation(h.d))
            .fold(t.formation_gap(x, z), f64::min)
    };
    let bb = outline.iter().fold(
        [
            f64::INFINITY,
            f64::NEG_INFINITY,
            f64::INFINITY,
            f64::NEG_INFINITY,
        ],
        |b, p| {
            [
                b[0].min(p[0]),
                b[1].max(p[0]),
                b[2].min(p[1]),
                b[3].max(p[1]),
            ]
        },
    );
    let ix = |x: f64| ((x - dtm.x0) / c).round().clamp(1.0, (nx - 2) as f64) as usize;
    let kz = |z: f64| ((z - dtm.z0) / c).round().clamp(1.0, (nz - 2) as f64) as usize;
    let (i0, i1, k0, k1) = (ix(bb[0]), ix(bb[1]), kz(bb[2]), kz(bb[3]));
    let w = i1 - i0 + 1;
    let at = |i: usize, k: usize| (k - k0) * w + (i - i0);
    let n = w * (k1 - k0 + 1);
    // What is already there: the placed buildings (grown 1 m) and the lines to keep clear
    // of, marked on the grid.
    let mut taken = vec![false; n];
    let mark = |p: P2, r: f64, taken: &mut Vec<bool>| {
        let (a0, a1) = (ix(p[0] - r - c), ix(p[0] + r + c));
        let (b0, b1) = (kz(p[1] - r - c), kz(p[1] + r + c));
        for k in b0.max(k0)..=b1.min(k1) {
            for i in a0.max(i0)..=a1.min(i1) {
                if line::dist(pos(i, k), p) <= r {
                    taken[at(i, k)] = true;
                }
            }
        }
    };
    for b in osm {
        let (x0, x1, z0, z1) = b.pts.iter().fold(
            (
                f64::INFINITY,
                f64::NEG_INFINITY,
                f64::INFINITY,
                f64::NEG_INFINITY,
            ),
            |a, p| (a.0.min(p[0]), a.1.max(p[0]), a.2.min(p[1]), a.3.max(p[1])),
        );
        if x1 < bb[0] || x0 > bb[1] || z1 < bb[2] || z0 > bb[3] {
            continue;
        }
        for k in kz(z0 - 1.0).max(k0)..=kz(z1 + 1.0).min(k1) {
            for i in ix(x0 - 1.0).max(i0)..=ix(x1 + 1.0).min(i1) {
                let p = pos(i, k);
                let m = b.pts.len();
                if inside(&b.pts, p)
                    || (0..m).any(|j| seg_dist(b.pts[j], b.pts[(j + 1) % m], p) < 1.0)
                {
                    taken[at(i, k)] = true;
                }
            }
        }
    }
    for l in avoid {
        for s in l.windows(2) {
            let len = line::dist(s[0], s[1]);
            let steps = (len / 0.5).ceil().max(1.0) as usize;
            for j in 0..=steps {
                let f = j as f64 / steps as f64;
                mark(
                    [
                        s[0][0] + f * (s[1][0] - s[0][0]),
                        s[0][1] + f * (s[1][1] - s[0][1]),
                    ],
                    1.5,
                    &mut taken,
                );
            }
        }
    }
    let green = |p: P2| {
        let (ci, ck) = (
            ((p[0] - cover.x0) / cover.cell).floor(),
            ((p[1] - cover.z0) / cover.cell).floor(),
        );
        ci >= 0.0
            && ck >= 0.0
            && matches!(
                cover.class(ci as usize, ck as usize),
                Some(Cover::Trees | Cover::Scrub | Cover::Orchard | Cover::Sea | Cover::Wetland)
            )
    };
    let mut built = vec![false; n];
    for k in k0..=k1 {
        for i in i0..=i1 {
            let p = pos(i, k);
            built[at(i, k)] = !taken[at(i, k)]
                && dsm.at(i, k) - dtm.at(i, k) > 2.5
                && inside(outline, p)
                && road_gap(p[0], p[1]) >= 1.0
                && !green(p)
                && t.level_at(p[0], p[1])
                    .is_none_or(|l| l <= t.ground_at(p[0], p[1]) + 1.0);
        }
    }
    let mut seen = vec![false; n];
    let mut out: Vec<Building> = Vec::new();
    let (mut n_blocks, mut small, mut no_h, mut trimmed_away) = (0, 0, 0, 0);
    let mut block_area = 0.0;
    for start in 0..n {
        if !built[start] || seen[start] {
            continue;
        }
        let mut cells = vec![start];
        seen[start] = true;
        let mut q = 0;
        while q < cells.len() {
            let j = cells[q];
            q += 1;
            let (i, k) = (i0 + j % w, k0 + j / w);
            for (di, dk) in [(-1i64, 0i64), (1, 0), (0, -1), (0, 1)] {
                let (ii, kk) = (i as i64 + di, k as i64 + dk);
                if ii < i0 as i64 || kk < k0 as i64 || ii > i1 as i64 || kk > k1 as i64 {
                    continue;
                }
                let o = at(ii as usize, kk as usize);
                if built[o] && !seen[o] {
                    seen[o] = true;
                    cells.push(o);
                }
            }
        }
        // (A block smaller than a small house: a car, a shed, a tree the photo calls paved.)
        if (cells.len() as f64) * c * c < 30.0 {
            small += 1;
            continue;
        }
        n_blocks += 1;
        block_area += cells.len() as f64 * c * c;
        let cps: Vec<P2> = cells.iter().map(|&j| pos(i0 + j % w, k0 + j / w)).collect();
        let mut corners = Vec::with_capacity(cps.len() * 4);
        for p in &cps {
            for (a, b) in [(-0.5, -0.5), (0.5, -0.5), (0.5, 0.5), (-0.5, 0.5)] {
                corners.push([p[0] + a * c, p[1] + b * c]);
            }
        }
        let (ang, _, _) = min_rect(&corners);
        let u = dir_of(ang);
        let v = [-u[1], u[0]];
        let uv: Vec<(f64, f64)> = cps
            .iter()
            .map(|p| (p[0] * u[0] + p[1] * u[1], p[0] * v[0] + p[1] * v[1]))
            .collect();
        let (u0, u1) = uv.iter().fold((f64::INFINITY, f64::NEG_INFINITY), |a, p| {
            (a.0.min(p.0), a.1.max(p.0))
        });
        let cen = centroid(&cps);
        let mut rng = Rng((cen[0] * 1000.0) as i64 as u64
            ^ ((cen[1] * 1000.0) as i64 as u64).rotate_left(32)
            ^ 0x70E1_B10C);
        // Strips along the block: frontages drawn between LOT_FRONT, the last one taking
        // what is left (merged into the one before when under the smaller frontage).
        let mut cuts = vec![u0 - 0.5 * c];
        loop {
            let last = *cuts.last().unwrap();
            let f = LOT_FRONT[0] + (LOT_FRONT[1] - LOT_FRONT[0]) * rng.next();
            if last + f + LOT_FRONT[0] > u1 + 0.5 * c {
                cuts.push(u1 + 0.5 * c);
                break;
            }
            cuts.push(last + f);
        }
        for s in cuts.windows(2) {
            let (ua, ub) = (s[0], s[1]);
            // The cells of the strip, as runs along v (a gap of a cell or more: a courtyard
            // or a lane the roads do not have).
            let mut vs: Vec<f64> = uv
                .iter()
                .filter(|p| p.0 >= ua && p.0 < ub)
                .map(|p| p.1)
                .collect();
            vs.sort_by(|a, b| a.total_cmp(b));
            vs.dedup_by(|a, b| (*a - *b).abs() < 0.5 * c);
            let mut runs: Vec<(f64, f64)> = Vec::new();
            for &x in &vs {
                match runs.last_mut() {
                    Some(r) if x - r.1 <= 1.5 * c => r.1 = x,
                    _ => runs.push((x, x)),
                }
            }
            for (va, vb) in runs {
                let (va, vb) = (va - 0.5 * c, vb + 0.5 * c);
                let parts = ((vb - va) / LOT_DEEP).ceil().max(1.0) as usize;
                for p in 0..parts {
                    let (mut a, mut b) = (
                        va + (vb - va) * p as f64 / parts as f64,
                        va + (vb - va) * (p + 1) as f64 / parts as f64,
                    );
                    let rect = |a: f64, b: f64| -> Vec<P2> {
                        let mut r: Vec<P2> = [(ua, a), (ub, a), (ub, b), (ua, b)]
                            .iter()
                            .map(|&(pu, pv)| [pu * u[0] + pv * v[0], pu * u[1] + pv * v[1]])
                            .collect();
                        if area_ccw(&r) < 0.0 {
                            r.reverse();
                        }
                        r
                    };
                    // Trimmed clear of the roads and the buildings already there: the
                    // end that clashes moves in by 0.5 m at a time.
                    let clash = |pts: &[P2], mid: f64| -> (bool, bool) {
                        let bad = |q: &P2| {
                            road_gap(q[0], q[1]) < 0.3
                                || osm.iter().any(|o| inside(&o.pts, *q))
                        };
                        let ss = footprint_samples(pts);
                        let (mut lo, mut hi) = (false, false);
                        for q in ss.iter().filter(|q| bad(q)) {
                            let qv = q[0] * v[0] + q[1] * v[1];
                            if qv < mid {
                                lo = true;
                            } else {
                                hi = true;
                            }
                        }
                        (lo, hi)
                    };
                    let mut pts = rect(a, b);
                    let mut ok = false;
                    for _ in 0..8 {
                        let (lo, hi) = clash(&pts, 0.5 * (a + b));
                        if !lo && !hi {
                            ok = true;
                            break;
                        }
                        if lo {
                            a += 0.5;
                        }
                        if hi {
                            b -= 0.5;
                        }
                        if b - a < 3.0 {
                            break;
                        }
                        pts = rect(a, b);
                    }
                    if !ok || (b - a) < 3.0 || (ub - ua) * (b - a) < 15.0 {
                        trimmed_away += 1;
                        continue;
                    }
                    let samples = footprint_samples(&pts);
                    let hs: Vec<f64> = samples.iter().map(|q| t.height_at(q[0], q[1])).collect();
                    let foot = hs.iter().copied().fold(f64::INFINITY, f64::min);
                    let floor = hs.iter().copied().fold(f64::NEG_INFINITY, f64::max);
                    let ndsm = |x: f64, z: f64| dsm.sample(x, z) - dtm.sample(x, z);
                    let over = |x: f64, z: f64| dsm.sample(x, z) - floor;
                    let (Some(above), Some(qq)) =
                        (footprint_ndsm(&pts, &ndsm), footprint_ndsm(&pts, &over))
                    else {
                        no_h += 1;
                        continue;
                    };
                    let wall_rgb = pick(&WALLS, rng.next());
                    let r = rng.next();
                    let roof_rgb = if r < 0.15 {
                        pick(&TAN_TILES, r / 0.15)
                    } else {
                        pick(&TILES, (r - 0.15) / 0.85)
                    };
                    let mut bl = Building {
                        pts,
                        foot,
                        floor,
                        height: 6.0,
                        roof: roof::GABLE,
                        roof_h: 1.5,
                        ridge: ang,
                        wall_rgb,
                        roof_rgb,
                    };
                    if !lidar_heights(&mut bl, above, qq) {
                        no_h += 1;
                        continue;
                    }
                    out.push(bl);
                }
            }
        }
    }
    let area: f64 = out.iter().map(|b| area_ccw(&b.pts)).sum();
    let rep = vec![format!(
        "houses of {name}'s blocks from the lidar (not in OSM): {} ({area:.0} m2) in {n_blocks} blocks ({block_area:.0} m2 of raised cells); {small} raised patches under 30 m2 left out, {trimmed_away} lots trimmed away by the roads or the buildings there, {no_h} without usable heights",
        out.len()
    )];
    (out, rep)
}

// ---------------------------------------------------------------------------------------
// Walls
// ---------------------------------------------------------------------------------------

/// Free-standing walls (`barrier=wall`, `barrier=retaining_wall`) draped on the surface,
/// points every 2 m or less. Pieces crossing a road formation are cut out. A way listed in
/// `heights` (the feature file's `wall_heights`) takes that height before its tag and the
/// default.
pub fn osm_walls(ways: &[Way], t: &SceneTerrain, heights: &[super::feature_file::WallHeight]) -> (Vec<Wall>, Vec<String>) {
    let mut out = Vec::new();
    let mut rep = Vec::new();
    let g = t.grid();
    for w in ways {
        let kind = match w.tag("barrier") {
            Some("wall") | Some("city_wall") => wall::FREE,
            Some("retaining_wall") => wall::RETAINING,
            _ => continue,
        };
        // (a city wall - the castle's curtain wall on the headland - stands a storey and more
        // high and is thicker than a garden wall)
        let city = w.tag("barrier") == Some("city_wall");
        // (in range, one a way: checked when the feature file is read)
        let set = heights.iter().find(|s| s.way == w.id).map(|s| s.height);
        let h = set.or_else(|| w.tag("height").and_then(parse_num).filter(|h| *h > 0.2 && *h < 10.0)).unwrap_or(if kind == wall::RETAINING { 2.0 } else if city { 4.2 } else { 1.8 });
        // Subdivide keeping the OSM vertices.
        let mut pts: Vec<P2> = vec![w.pts[0]];
        for s in w.pts.windows(2) {
            let n = (line::dist(s[0], s[1]) / 2.0).ceil().max(1.0) as usize;
            for k in 1..=n {
                let f = k as f64 / n as f64;
                pts.push([s[0][0] + f * (s[1][0] - s[0][0]), s[0][1] + f * (s[1][1] - s[0][1])]);
            }
        }
        pts.dedup_by(|a, b| line::dist(*a, *b) < 0.05);
        let mut runs: Vec<Vec<P2>> = vec![Vec::new()];
        let mut cut = 0;
        for p in pts {
            let ok = p[0] > g.x0 && p[0] < g.x_max() && p[1] > g.z0 && p[1] < g.z_max() && t.formation_gap(p[0], p[1]) > 0.3;
            if ok {
                runs.last_mut().unwrap().push(p);
            } else {
                cut += 1;
                if !runs.last().unwrap().is_empty() {
                    runs.push(Vec::new());
                }
            }
        }
        let mut len = 0.0;
        let mut pieces = 0;
        for r in runs.into_iter().filter(|r| r.len() >= 2) {
            let foot: Vec<f64> = r.iter().map(|p| t.height_at(p[0], p[1])).collect();
            let top: Vec<f64> = foot.iter().map(|f| f + h).collect();
            len += line::length(&r);
            pieces += 1;
            out.push(Wall { pts: r, foot, top, thick: if city { 0.8 } else { 0.35 }, kind });
        }
        rep.push(format!(
            "wall {} ({}): {:.0} m in {} piece(s), {:.1} m high{}, {} points dropped (on a road formation or off the terrain)",
            w.id,
            if kind == wall::FREE { "free" } else { "retaining" },
            len,
            pieces,
            h,
            if set.is_some() { " (the feature file's)" } else { "" },
            cut
        ));
    }
    for s in heights.iter().filter(|s| !ways.iter().any(|w| w.id == s.way && matches!(w.tag("barrier"), Some("wall" | "city_wall" | "retaining_wall")))) {
        rep.push(format!("wall height in the feature file for way {}: no such wall in the map data read (left out of a region, or a wrong id)", s.way));
    }
    (out, rep)
}

// ---------------------------------------------------------------------------------------
// Land cover
// ---------------------------------------------------------------------------------------

/// Cover class of a land-use / natural area way (None: not an area we draw).
pub fn area_cover(w: &Way) -> Option<Cover> {
    let lu = w.tag("landuse");
    let nat = w.tag("natural");
    Some(match (lu, nat) {
        (Some("orchard") | Some("vineyard"), _) => Cover::Orchard,
        (Some("grass") | Some("meadow") | Some("farmland"), _) | (_, Some("grassland")) => Cover::Grass,
        (Some("forest"), _) | (_, Some("wood")) => Cover::Trees,
        (_, Some("scrub") | Some("heath")) => Cover::Scrub,
        (_, Some("beach") | Some("sand")) => Cover::Sand,
        (_, Some("wetland") | Some("water")) | (Some("reservoir") | Some("basin"), _) => Cover::Wetland,
        _ => return None,
    })
}

/// Rasterise land-use / natural polygons (closed ways) into the cover grid, overriding the
/// orthophoto classification (larger areas first, so nested smaller ones win). Sea,
/// paved and ballast cells are never changed.
pub fn landcover(ways: &[Way], cover: &mut CoverGrid) -> Vec<String> {
    let mut areas: Vec<(f64, Cover, Vec<P2>)> = ways
        .iter()
        .filter_map(|w| {
            let c = area_cover(w)?;
            let pts = closed_ring(w)?;
            Some((area_ccw(&pts).abs(), c, pts))
        })
        .collect();
    areas.sort_by(|a, b| b.0.total_cmp(&a.0));
    let mut touched: std::collections::BTreeMap<(usize, usize), Cover> = Default::default();
    for (_, class, pts) in &areas {
        let (x0, x1) = pts.iter().fold((f64::INFINITY, f64::NEG_INFINITY), |a, p| (a.0.min(p[0]), a.1.max(p[0])));
        let (z0, z1) = pts.iter().fold((f64::INFINITY, f64::NEG_INFINITY), |a, p| (a.0.min(p[1]), a.1.max(p[1])));
        let i0 = ((x0 - cover.x0) / cover.cell).floor().max(0.0) as usize;
        let k0 = ((z0 - cover.z0) / cover.cell).floor().max(0.0) as usize;
        let i1 = (((x1 - cover.x0) / cover.cell).ceil().max(0.0) as usize).min(cover.nx);
        let k1 = (((z1 - cover.z0) / cover.cell).ceil().max(0.0) as usize).min(cover.nz);
        for k in k0..k1 {
            for i in i0..i1 {
                let c = [cover.x0 + (i as f64 + 0.5) * cover.cell, cover.z0 + (k as f64 + 0.5) * cover.cell];
                if !inside(pts, c) {
                    continue;
                }
                let Some(old) = cover.class(i, k) else { continue };
                if matches!(old, Cover::Sea | Cover::Paved | Cover::Ballast) || old == *class {
                    continue;
                }
                touched.entry((i, k)).or_insert(old);
                cover.set(i, k, *class);
            }
        }
    }
    let mut changed = [0usize; Cover::ALL.len()];
    for (&(i, k), &old) in &touched {
        let now = cover.class(i, k).unwrap_or(old);
        if now != old {
            changed[(now as usize).min(Cover::ALL.len() - 1)] += 1;
        }
    }
    let per: Vec<String> = Cover::ALL.iter().filter(|c| changed[**c as usize] > 0).map(|c| format!("{:?} {}", c, changed[*c as usize])).collect();
    vec![format!("land cover from {} OSM areas: cells changed: {} ({} m2 each)", areas.len(), if per.is_empty() { "none".into() } else { per.join(", ") }, cover.cell * cover.cell)]
}

// ---------------------------------------------------------------------------------------
// Vegetation
// ---------------------------------------------------------------------------------------

/// Where vegetation may stand: off every road formation (plus 3 m), rails / railway /
/// minor roads (4 m), buildings (1.5 m) and walls (1 m); above 1 m (0.3 m for reeds) and
/// on slopes below 45 degrees. Returns the ground height if clear.
struct Clear<'a> {
    t: &'a SceneTerrain,
    avoid: &'a [Vec<P2>],
    blocks: Vec<(Vec<P2>, [f64; 4])>,
    walls: Vec<P2>,
}

impl Clear<'_> {
    fn at(&self, x: f64, z: f64, min_y: f64) -> Option<f64> {
        let t = self.t;
        for h in t.hits(x, z).iter().flatten() {
            let lat = t.lateral(h.road, h.seg, h.t);
            if h.d.abs() < lat.formation(h.d) + 3.0 && h.beyond < 3.0 {
                return None;
            }
        }
        if self.avoid.iter().any(|l| l.iter().any(|q| line::dist(*q, [x, z]) < 4.0)) {
            return None;
        }
        for (pts, bb) in &self.blocks {
            if x > bb[0] - 1.5 && x < bb[1] + 1.5 && z > bb[2] - 1.5 && z < bb[3] + 1.5 {
                if inside(pts, [x, z]) || pts.iter().any(|q| line::dist(*q, [x, z]) < 1.5) {
                    return None;
                }
                let n = pts.len();
                if (0..n).any(|i| seg_dist(pts[i], pts[(i + 1) % n], [x, z]) < 1.5) {
                    return None;
                }
            }
        }
        if self.walls.iter().any(|q| line::dist(*q, [x, z]) < 1.5) {
            return None;
        }
        // The ground (not a bridge deck or the hill's top level); nothing under a deck.
        let y = t.ground_at(x, z);
        if t.level_at(x, z).is_some_and(|l| l > y) {
            return None;
        }
        let e = 1.5;
        let slope = ((t.ground_at(x + e, z) - t.ground_at(x - e, z)).hypot(t.ground_at(x, z + e) - t.ground_at(x, z - e))) / (2.0 * e);
        if y < min_y || slope > 1.0 {
            return None;
        }
        Some(y)
    }
}

pub fn seg_dist(a: P2, b: P2, p: P2) -> f64 {
    let d = [b[0] - a[0], b[1] - a[1]];
    let l2 = (d[0] * d[0] + d[1] * d[1]).max(1e-12);
    let u = (((p[0] - a[0]) * d[0] + (p[1] - a[1]) * d[1]) / l2).clamp(0.0, 1.0);
    (p[0] - a[0] - u * d[0]).hypot(p[1] - a[1] - u * d[1])
}

/// Trees and shrubs following the cover: jittered 5 m cells near the roads for trees,
/// scrub, grass and rock (as before), clumps of reeds on wetland, nothing on sand; orchard
/// polygons as regular rows of orchard trees along their longest edge; `natural=tree_row`
/// ways as a tree every 6 m. Clear of road formations, rails, railway, minor roads,
/// buildings and walls.
#[allow(clippy::too_many_arguments)]
pub fn trees(
    t: &SceneTerrain,
    cg: &CoverGrid,
    ways: &[Way],
    near: &[P2],
    reach: f64,
    avoid: &[Vec<P2>],
    buildings: &[Building],
    walls: &[Wall],
    chm: Option<&Chm>,
) -> (Vec<Tree>, Vec<String>) {
    let clear = Clear {
        t,
        avoid,
        blocks: buildings
            .iter()
            .map(|b| {
                let (x0, x1) = b.pts.iter().fold((f64::INFINITY, f64::NEG_INFINITY), |a, p| (a.0.min(p[0]), a.1.max(p[0])));
                let (z0, z1) = b.pts.iter().fold((f64::INFINITY, f64::NEG_INFINITY), |a, p| (a.0.min(p[1]), a.1.max(p[1])));
                (b.pts.clone(), [x0, x1, z0, z1])
            })
            .collect(),
        walls: walls.iter().flat_map(|w| w.pts.iter().copied()).collect(),
    };
    let near_road = |x: f64, z: f64| near.iter().step_by(4).map(|q| line::dist(*q, [x, z])).fold(f64::INFINITY, f64::min) <= reach;
    // (the 5 m cells on whole multiples in the scene's frame, each with draws of its own:
    // a cell is scattered alike by every bake whose ground holds it)
    let cell = 5.0;
    let g = t.grid();
    let mut out = Vec::new();
    {
        for (i, k) in super::ground::scatter_cells(g, cell) {
            let mut rng = super::ground::cell_rng(i, k, super::ground::SCATTER_SALT);
            let (r1, r2, r3, r4) = (rng.next(), rng.next(), rng.next(), rng.next());
            let x = (i as f64 + r1) * cell;
            let z = (k as f64 + r2) * cell;
            let class = cg.at(x, z);
            let p = match class {
                // With a canopy height model these come from it (below).
                Cover::Trees | Cover::Scrub | Cover::Grass | Cover::Rock if chm.is_some() => 0.0,
                Cover::Trees => 0.55,
                Cover::Scrub => 0.28,
                Cover::Grass => 0.04,
                Cover::Rock => 0.03,
                Cover::Wetland => 0.30,
                _ => 0.0,
            };
            if r3 >= p || !near_road(x, z) {
                continue;
            }
            if class == Cover::Wetland {
                // A clump of 3-5 reeds within 1.2 m.
                let n = 3 + (r4 * 3.0) as usize;
                for _ in 0..n {
                    let (a, r) = (rng.next() * std::f64::consts::TAU, 1.2 * rng.next().sqrt());
                    let (qx, qz) = (x + r * a.cos(), z + r * a.sin());
                    if cg.at(qx, qz) != Cover::Wetland {
                        continue;
                    }
                    if let Some(y) = clear.at(qx, qz, 0.3) {
                        out.push(Tree { p: [qx as f32, y as f32, qz as f32], height: (1.4 + 1.2 * rng.next()) as f32, kind: 5 });
                    }
                }
                continue;
            }
            let Some(y) = clear.at(x, z, 1.0) else { continue };
            let (kind, height) = match class {
                Cover::Trees => {
                    if r4 < 0.25 {
                        (1u8, 9.0 + 5.0 * rng.next())
                    } else if r4 < 0.33 {
                        (2, 8.0 + 4.0 * rng.next())
                    } else {
                        (0, 5.0 + 4.0 * rng.next())
                    }
                }
                Cover::Scrub => {
                    if r4 < 0.6 {
                        (3u8, 1.2 + 1.5 * rng.next())
                    } else {
                        (0, 3.5 + 3.0 * rng.next())
                    }
                }
                _ => (3u8, 0.8 + 1.0 * rng.next()),
            };
            out.push(Tree { p: [x as f32, y as f32, z as f32], height: height as f32, kind });
        }
    }
    let n_cells = out.len();
    let (mut n_chm_trees, mut n_chm_bush) = (0, 0);
    if let Some(chm) = chm {
        let t0 = out.len();
        chm_vegetation(chm, cg, &clear, &near_road, &mut out);
        n_chm_trees = out[t0..].iter().filter(|t| t.kind != 3).count();
        n_chm_bush = out[t0..].iter().filter(|t| t.kind == 3).count();
    }

    // Orchards: rows along the polygon's longest edge, 5.5 m apart, a tree every 5 m.
    let mut n_orchard = 0;
    for w in ways {
        if area_cover(w) != Some(Cover::Orchard) {
            continue;
        }
        let Some(pts) = closed_ring(w) else { continue };
        let n = pts.len();
        let (mut best, mut dir) = (0.0, [1.0, 0.0]);
        for i in 0..n {
            let (a, b) = (pts[i], pts[(i + 1) % n]);
            let l = line::dist(a, b);
            if l > best {
                best = l;
                dir = [(b[0] - a[0]) / l, (b[1] - a[1]) / l];
            }
        }
        let across = [-dir[1], dir[0]];
        let (mut u0, mut u1, mut v0, mut v1) = (f64::INFINITY, f64::NEG_INFINITY, f64::INFINITY, f64::NEG_INFINITY);
        for p in &pts {
            let (pu, pv) = (p[0] * dir[0] + p[1] * dir[1], p[0] * across[0] + p[1] * across[1]);
            u0 = u0.min(pu);
            u1 = u1.max(pu);
            v0 = v0.min(pv);
            v1 = v1.max(pv);
        }
        let mut prng = Rng(w.id ^ 0x0C17_7F00);
        let (row, step) = (5.5, 5.0);
        let off = [prng.next() * step, prng.next() * row];
        let mut v = v0 + 0.5 * row + off[1] * 0.3;
        while v < v1 {
            let mut u = u0 + 0.5 * step + off[0] * 0.3;
            while u < u1 {
                let (ju, jv) = (0.35 * (prng.next() - 0.5), 0.35 * (prng.next() - 0.5));
                let h = 3.0 + 1.5 * prng.next();
                let (pu, pv) = (u + ju, v + jv);
                let x = pu * dir[0] + pv * across[0];
                let z = pu * dir[1] + pv * across[1];
                u += step;
                if !inside(&pts, [x, z]) || cg.at(x, z) != Cover::Orchard || !near_road(x, z) {
                    continue;
                }
                if let Some(y) = clear.at(x, z, 1.0) {
                    out.push(Tree { p: [x as f32, y as f32, z as f32], height: h as f32, kind: 4 });
                    n_orchard += 1;
                }
            }
            v += row;
        }
    }

    // Tree rows: one kind per row (cypress or holm oak), a tree every 6 m.
    let mut n_rows = 0;
    for w in ways {
        if w.tag("natural") != Some("tree_row") {
            continue;
        }
        let mut prng = Rng(w.id ^ 0x7EE_0F0F);
        let cypress = prng.next() < 0.5;
        let len = line::length(&w.pts);
        if len < 1.0 {
            continue;
        }
        let n = (len / 6.0).round().max(1.0) as usize;
        for p in line::resample_n(&w.pts, n) {
            if let Some(y) = clear.at(p[0], p[1], 0.5) {
                let (kind, h) = if cypress { (2u8, 8.0 + 3.0 * prng.next()) } else { (0u8, 5.5 + 3.0 * prng.next()) };
                out.push(Tree { p: [p[0] as f32, y as f32, p[1] as f32], height: h as f32, kind });
                n_rows += 1;
            }
        }
    }
    let mut per = [0usize; 6];
    for tr in &out {
        per[(tr.kind as usize).min(5)] += 1;
    }
    let rep = vec![format!(
        "trees and shrubs: {} ({} from the cover cells{}, {} in orchard rows, {} in tree rows); by kind: shrub/holm oak {}, umbrella pine {}, cypress {}, bush {}, orchard {}, reeds {}",
        out.len(),
        n_cells,
        if chm.is_some() { format!(" (reeds only), {n_chm_trees} trees and {n_chm_bush} bushes from the lidar canopy height") } else { String::new() },
        n_orchard,
        n_rows,
        per[0],
        per[1],
        per[2],
        per[3],
        per[4],
        per[5]
    )];
    (out, rep)
}

/// The lidar canopy height model: surface model minus terrain model on the 2 m grid, and
/// where not to read it as vegetation (bridge decks and viaducts: centre lines with half
/// widths).
pub struct Chm<'a> {
    pub dtm: &'a super::input::Dem,
    pub dsm: &'a super::input::Dem,
    pub decks: Vec<(Vec<P2>, f64)>,
    /// The models' node (0, 0) as a node of the full scene's grid (a region bake's grid
    /// is a window of it, `bake::region`; (0, 0) otherwise), in a world frame as a node of
    /// the frame (its whole multiples of the cell): what is drawn by node is drawn as in the
    /// full bake, and in a world frame as in any area's.
    pub at: (i64, i64),
}

/// Trees and bushes where the canopy height model shows them (flown 2008): a tree at each of
/// its tops ([`m7_open::canopy::tops`]), as tall as the canopy there (up to 22 m), a bush at
/// each of its low ones. Positions jittered by up to 0.6 m (hashed). The cover decides the kind: in
/// woods umbrella pines (tall ones), cypresses and holm oaks, elsewhere holm oaks; no
/// trees on sand, sea, ballast or in orchards (they have their rows). Clear of roads,
/// rails, buildings and walls as the other vegetation, and of decks.
fn chm_vegetation(chm: &Chm, cg: &CoverGrid, clear: &Clear, near_road: &dyn Fn(f64, f64) -> bool, out: &mut Vec<Tree>) {
    let g = chm.dtm;
    let hash = |i: usize, k: usize, salt: u64| {
        let (i, k) = ((i as i64).wrapping_add(chm.at.0), (k as i64).wrapping_add(chm.at.1));
        let mut r = Rng((i as u64).wrapping_mul(0x9E37_79B9_7F4A_7C15) ^ (k as u64).wrapping_mul(0xC2B2_AE3D_27D4_EB4F) ^ salt);
        r.next();
        r.next()
    };
    let on_deck = |x: f64, z: f64| chm.decks.iter().any(|(l, half)| l.windows(2).any(|w| seg_dist(w[0], w[1], [x, z]) < half + 3.0));
    for m7_open::canopy::Top { i, k, h, low } in m7_open::canopy::tops(chm.dtm, chm.dsm, chm.at) {
        if !low {
            let x = g.x0 + i as f64 * g.cell + 1.2 * (hash(i, k, 1) - 0.5);
            let z = g.z0 + k as f64 * g.cell + 1.2 * (hash(i, k, 2) - 0.5);
            let class = cg.at(x, z);
            if matches!(class, Cover::Sand | Cover::Sea | Cover::Ballast | Cover::Orchard) || !near_road(x, z) || on_deck(x, z) {
                continue;
            }
            let Some(y) = clear.at(x, z, 0.5) else { continue };
            let height = h.min(22.0);
            let r4 = hash(i, k, 3);
            let kind = if class == Cover::Trees {
                if height > 9.0 && r4 < 0.45 {
                    1u8
                } else if r4 > 0.88 {
                    2
                } else {
                    0
                }
            } else {
                0
            };
            out.push(Tree { p: [x as f32, y as f32, z as f32], height: height as f32, kind });
        } else {
            let x = g.x0 + i as f64 * g.cell + 1.2 * (hash(i, k, 4) - 0.5);
            let z = g.z0 + k as f64 * g.cell + 1.2 * (hash(i, k, 5) - 0.5);
            let class = cg.at(x, z);
            if matches!(class, Cover::Sand | Cover::Sea | Cover::Ballast | Cover::Orchard | Cover::Wetland | Cover::Paved) || !near_road(x, z) || on_deck(x, z) {
                continue;
            }
            let Some(y) = clear.at(x, z, 0.5) else { continue };
            out.push(Tree { p: [x as f32, y as f32, z as f32], height: h.max(0.8) as f32, kind: 3 });
        }
    }
}

// ---------------------------------------------------------------------------------------
// Props
// ---------------------------------------------------------------------------------------

/// Distance from (x, z) outside road `ri`'s formation (negative inside; infinity when the
/// road does not reach the point).
fn road_gap(t: &SceneTerrain, ri: usize, x: f64, z: f64) -> f64 {
    match t.locate(ri, x, z) {
        Some(h) => {
            let lat = t.lateral(h.road, h.seg, h.t);
            let u = h.d.abs() - lat.formation(h.d);
            if h.beyond > 0.0 {
                u.max(0.0).hypot(h.beyond)
            } else {
                u
            }
        }
        None => f64::INFINITY,
    }
}

/// Formation gap to every road but `except`.
fn gap_except(t: &SceneTerrain, except: Option<usize>, x: f64, z: f64) -> f64 {
    (0..t.road_count()).filter(|r| Some(*r) != except).map(|r| road_gap(t, r, x, z)).fold(f64::INFINITY, f64::min)
}

/// The OSM highway way through a node (a vertex within 0.6 m), and the way's direction
/// there (unit, along the way).
fn host_way<'a>(ways: &'a [Way], p: P2) -> Option<(&'a Way, P2)> {
    let mut best: Option<(&Way, P2, f64, bool)> = None;
    for w in ways {
        if w.tag("highway").is_none() {
            continue;
        }
        let n = w.pts.len();
        for (i, q) in w.pts.iter().enumerate() {
            let d = line::dist(*q, p);
            if d > 0.6 {
                continue;
            }
            let (a, b) = (w.pts[i.saturating_sub(1)], w.pts[(i + 1).min(n - 1)]);
            let l = line::dist(a, b);
            if l < 1e-6 {
                continue;
            }
            let interior = i > 0 && i + 1 < n;
            // Prefer a way passing through the node over one ending there.
            if best.is_none_or(|bb| (interior && !bb.3) || (interior == bb.3 && d < bb.2)) {
                best = Some((w, [(b[0] - a[0]) / l, (b[1] - a[1]) / l], d, interior));
            }
        }
    }
    best.map(|b| (b.0, b.1))
}

/// Direction of traffic (unit (x, z)) from a compass bearing in degrees (0 = north,
/// clockwise).
pub fn bearing_dir(deg: f64) -> P2 {
    let b = deg.to_radians();
    [b.sin(), -b.cos()]
}

fn right_of(h: P2) -> P2 {
    [-h[1], h[0]]
}

/// Where one prop went (for the report).
struct Placed {
    p: P2,
    yaw: f64,
    road: usize,
    s: f64,
    side: f64,
    on: &'static str,
}

/// A point just outside road `ri`'s formation at station `s` on `side` (-1 left of
/// increasing s, +1 right), `extra` metres beyond the verge.
fn verge_point(t: &SceneTerrain, ri: usize, s: f64, side: f64, extra: f64) -> P2 {
    let ss = t.samples(ri);
    let ds = (ss[1].s - ss[0].s).max(1e-9);
    let i = (((s - ss[0].s) / ds).round().max(0.0) as usize).min(ss.len() - 1);
    let smp = &ss[i];
    let k = if side < 0.0 { 0 } else { 1 };
    let d = side * (smp.hw[k] + smp.verge + extra);
    t.road_point(ri, s, d).0
}

fn dist_to_line(pts: &[P2], p: P2) -> f64 {
    pts.windows(2).map(|w| seg_dist(w[0], w[1], p)).fold(f64::INFINITY, f64::min)
}

/// Whether the scene models the OSM way near `p`: at least 80 % of its line within 30 m
/// of `p` (sampled every 2 m) lies on or within 1 m of a scene road formation.
fn modelled_by_scene(t: &SceneTerrain, w: &Way, p: P2) -> bool {
    let pts = line::resample(&w.pts, 2.0);
    let near: Vec<&P2> = pts.iter().filter(|q| line::dist(**q, p) < 30.0).collect();
    if near.is_empty() {
        return false;
    }
    let on = near.iter().filter(|q| t.formation_gap(q[0], q[1]) <= 1.0).count();
    on as f64 >= 0.8 * near.len() as f64
}

/// Signs and milestones from the OSM nodes, on the correct side of the road just outside
/// the paved area, facing the traffic they are for. `minor` are the drawn minor roads:
/// away from the scene's roads a sign is kept only next to one of them.
///
/// Heading of the traffic a sign is for: a compass `direction` tag (the traffic's
/// heading), `direction=forward/backward` (relative to the OSM way through the node), a
/// one-way way through the node (its direction); otherwise, for stop / give-way, the
/// traffic approaching the junction along the road through the node (the direction in
/// which another road comes closer); a crossing gets a sign for each direction. The sign
/// stands on that traffic's right: on the verge of the scene road the traffic is on (the
/// one most nearly parallel to it), moved back along the road until clear of every
/// formation, or 3 m right of an OSM road's centre line. Where that finds no clear ground
/// within 30 m (a wide junction's paving, a second carriageway or a slip lane alongside),
/// the sign stands at the first clear ground straight out to the traffic's right of the
/// node, up to `SIGN_OUT` away; with none there either it is left out: no sign stands on a
/// carriageway. A milestone stands on the side of the scene road its node is on, facing
/// across the road. Both look for a spot `free` of walls too, up to 15 m on: a sign further
/// back along its road, a milestone either way along its own.
pub fn props(nodes: &[Node], ways: &[Way], minor: &[Vec<P2>], t: &SceneTerrain, free: &dyn Fn(P2) -> bool) -> (Vec<Prop>, Vec<String>) {
    /// How far to the right of its node a sign may stand [m].
    const SIGN_OUT: f64 = 20.0;
    // Ground a sign can stand on: clear of every formation and not a carriageway (near a
    // junction surface's border the formation distance alone does not tell).
    let clear = |q: P2| t.formation_gap(q[0], q[1]) >= 0.25 && !matches!(t.surface(q[0], q[1]).0, Surface::Asphalt | Surface::Paint | Surface::Stone);
    // The first clear ground straight out from `p` along the unit vector `right`, clear of
    // walls too where there is some.
    let out_to_clear = |p: P2, right: P2| first_free((1..=(SIGN_OUT / 0.5) as usize).map(|k| [p[0] + 0.5 * k as f64 * right[0], p[1] + 0.5 * k as f64 * right[1]]), 0.5, clear, free);
    let (mut moved_out, mut left_out) = (0usize, 0usize);
    let mut out = Vec::new();
    let mut rep = Vec::new();
    let names = ["milestone", "stop", "give way", "speed limit", "crossing"];
    let g = t.grid();
    for nd in nodes {
        let (kind, value) = match (nd.tag("highway"), nd.tag("traffic_sign")) {
            (Some("milestone"), _) => (prop::MILESTONE, nd.tag("distance").and_then(parse_num).unwrap_or(0.0)),
            (Some("stop"), _) => (prop::STOP, 0.0),
            (Some("give_way"), _) => (prop::GIVE_WAY, 0.0),
            (Some("crossing"), _) => (prop::CROSSING, 0.0),
            (_, Some(ts)) if ts.contains("maxspeed") || nd.tag("maxspeed").is_some() => (prop::SPEED_LIMIT, nd.tag("maxspeed").and_then(parse_num).unwrap_or(0.0)),
            _ => continue,
        };
        let p = nd.p;
        let label = format!("{} node {} at ({:.0}, {:.0})", names[kind as usize], nd.id, p[0], p[1]);
        if p[0] < g.x0 + 2.0 || p[0] > g.x_max() - 2.0 || p[1] < g.z0 + 2.0 || p[1] > g.z_max() - 2.0 {
            rep.push(format!("  {label}: skipped, outside the terrain"));
            continue;
        }
        let gap0 = gap_except(t, None, p[0], p[1]);
        let host = host_way(ways, p);
        // A sign node beside a road (not on it): the nearest highway way within 15 m.
        let beside = if host.is_none() {
            ways.iter().filter(|w| w.tag("highway").is_some()).map(|w| (dist_to_line(&w.pts, p), w)).filter(|(d, _)| *d < 15.0).min_by(|a, b| a.0.total_cmp(&b.0)).map(|x| x.1)
        } else {
            None
        };
        let road_way = host.map(|h| h.0).or(beside);
        let road_tag = road_way.and_then(|w| w.tag("highway")).unwrap_or("");
        // Is the road through (or beside) the node one the scene models (its line within
        // 30 m of the node runs on scene formations), or a drawn minor road?
        let modelled = match road_way {
            Some(w) => modelled_by_scene(t, w, p),
            None => gap0 <= 0.5,
        };
        let on_minor = minor.iter().any(|l| dist_to_line(l, p) < 3.0);
        if !modelled && !on_minor {
            let why = if matches!(road_tag, "motorway" | "motorway_link" | "trunk" | "trunk_link") && gap0 > 25.0 {
                "on / beside the motorway (not in the scene)".to_string()
            } else if gap0 > 25.0 {
                format!("not on a road of the scene (OSM '{road_tag}' way)")
            } else {
                format!("on an OSM '{road_tag}' way the scene does not model (slip road / link)")
            };
            rep.push(format!("  {label}: skipped, {why}"));
            continue;
        }
        let Some((r0, s0, d0, ryaw0)) = t.nearest_section(p[0], p[1]) else { continue };

        // Headings (unit (x, z)) of the traffic the prop is for; empty for milestones.
        let mut heads: Vec<P2> = Vec::new();
        let mut how = "";
        let oneway = host.and_then(|h| h.0.tag("oneway")).unwrap_or("no");
        if kind != prop::MILESTONE {
            if let Some(b) = nd.tag("direction").and_then(parse_num) {
                heads.push(bearing_dir(b));
                how = "compass direction";
            } else if let (Some(dir @ ("forward" | "backward")), Some((_, wd))) = (nd.tag("direction"), host) {
                let sg = if dir == "forward" { 1.0 } else { -1.0 };
                heads.push([sg * wd[0], sg * wd[1]]);
                how = "direction tag, OSM way direction";
            } else if let (true, Some((_, wd))) = (kind != prop::CROSSING && (oneway == "yes" || oneway == "-1"), host) {
                let sg = if oneway == "yes" { 1.0 } else { -1.0 };
                heads.push([sg * wd[0], sg * wd[1]]);
                how = "one-way OSM way";
            } else {
                // The line through the node: the OSM way, else the nearest scene road.
                let (line_dir, own) = match host {
                    Some((w, wd)) => (wd, Some(w.id)),
                    None => (dir_of(ryaw0), None),
                };
                if kind == prop::CROSSING {
                    heads.push(line_dir);
                    heads.push([-line_dir[0], -line_dir[1]]);
                    how = "both directions";
                } else {
                    // Towards the junction: where another road (scene formation or OSM
                    // highway way) comes closer.
                    let probe = |sg: f64| {
                        let mut best = f64::INFINITY;
                        for k in 1..=4 {
                            let q = [p[0] + sg * 5.0 * k as f64 * line_dir[0], p[1] + sg * 5.0 * k as f64 * line_dir[1]];
                            let scene = if own.is_some() { gap_except(t, None, q[0], q[1]) } else { gap_except(t, Some(r0), q[0], q[1]) };
                            let osm = ways
                                .iter()
                                .filter(|w| w.tag("highway").is_some() && Some(w.id) != own && dist_to_line(&w.pts, p) > 1.0)
                                .map(|w| dist_to_line(&w.pts, q))
                                .fold(f64::INFINITY, f64::min);
                            best = best.min(scene.min(osm));
                        }
                        best
                    };
                    let (gf, gb) = (probe(1.0), probe(-1.0));
                    heads.push(if gf <= gb { line_dir } else { [-line_dir[0], -line_dir[1]] });
                    how = "approaching the junction";
                }
            }
        }

        let mut placed: Vec<Placed> = Vec::new();
        if kind == prop::MILESTONE {
            let side = if d0 < 0.0 { -1.0 } else { 1.0 };
            // (along the road, either way, to a spot clear of walls, other roads and gaps)
            let at = |s: f64| verge_point(t, r0, s, side, 0.4);
            let along = (1..=(2.0 * WALL_REACH) as usize).flat_map(|k| [s0 + 0.5 * k as f64, s0 - 0.5 * k as f64]);
            let s0 = std::iter::once(s0).chain(along.filter(|s| clear(at(*s)) && !in_gap(t, r0, *s, 2.0))).find(|s| free(at(*s))).unwrap_or(s0);
            let q = at(s0);
            let rn = right_of(dir_of(t.road_point(r0, s0, 0.0).1));
            // Facing across the road (towards its centre line).
            placed.push(Placed { p: q, yaw: yaw_of([-side * rn[0], -side * rn[1]]), road: r0, s: s0, side, on: "scene road" });
            how = "side of the node";
        }
        for h in &heads {
            let right = right_of(*h);
            let yaw = yaw_of([-h[0], -h[1]]);
            // The scene road the traffic is on: formation at (or within 3 m of) the node,
            // most nearly parallel to the heading.
            let mut on_road: Option<(usize, f64, f64)> = None;
            for r in 0..t.road_count() {
                if !modelled || road_gap(t, r, p[0], p[1]) > 3.0 {
                    continue;
                }
                if let Some((s, _, ryaw)) = t.nearest_on(r, p[0], p[1]) {
                    let dd = dir_of(ryaw);
                    let c = (h[0] * dd[0] + h[1] * dd[1]).abs();
                    if c > 0.6 && on_road.is_none_or(|o| c > o.2) {
                        on_road = Some((r, s, c));
                    }
                }
            }
            if let Some((r, s, _)) = on_road {
                let (_, _, ryaw) = t.nearest_on(r, p[0], p[1]).unwrap();
                let (rdir, rn) = (dir_of(ryaw), right_of(dir_of(ryaw)));
                let side = if right[0] * rn[0] + right[1] * rn[1] >= 0.0 { 1.0 } else { -1.0 };
                let back = if h[0] * rdir[0] + h[1] * rdir[1] >= 0.0 { -1.0 } else { 1.0 };
                let backs = (0..=60).map(|k| s + back * 0.5 * k as f64);
                let at = |st: f64| verge_point(t, r, st, side, 0.3);
                let off = |q: P2| t.formation_gap(q[0], q[1]) >= 0.25;
                let mut st = first_free(backs, 0.5, |st| off(at(st)), |st| free(at(st)) && clear(at(st))).unwrap_or(s + back * 30.0);
                let mut q = at(st);
                if !clear(q) {
                    let Some(c) = out_to_clear(p, right) else {
                        left_out += 1;
                        rep.push(format!("  {label}: no clear ground on the traffic's right within 30 m back along road {r} or {SIGN_OUT} m out from the node, left out"));
                        continue;
                    };
                    moved_out += 1;
                    q = c;
                    st = s;
                }
                placed.push(Placed { p: q, yaw, road: r, s: st, side, on: "scene road" });
            } else {
                // An OSM road (or a node beside one): 3 m right of the node, moved back
                // along the approach until clear of the scene's formations.
                let mut q = [p[0] + 3.0 * right[0], p[1] + 3.0 * right[1]];
                if host.is_none() {
                    q = p;
                }
                let from = q;
                let back = |k: i32| [from[0] - 0.5 * k as f64 * h[0], from[1] - 0.5 * k as f64 * h[1]];
                q = first_free((0..=60).map(back), 0.5, |q| t.formation_gap(q[0], q[1]) >= 0.25, |q| free(q) && clear(q)).unwrap_or(back(60));
                if !clear(q) {
                    let Some(c) = out_to_clear(p, right) else {
                        left_out += 1;
                        rep.push(format!("  {label}: no clear ground on the traffic's right within 30 m back along its road or {SIGN_OUT} m out from the node, left out"));
                        continue;
                    };
                    moved_out += 1;
                    q = c;
                }
                let (rr, s2, d2, _) = t.nearest_section(q[0], q[1]).unwrap_or((r0, s0, d0, ryaw0));
                placed.push(Placed { p: q, yaw, road: rr, s: s2, side: if d2 < 0.0 { -1.0 } else { 1.0 }, on: "OSM road" });
            }
        }
        for pl in placed {
            let y = t.height_at(pl.p[0], pl.p[1]);
            out.push(Prop { kind, p: [pl.p[0], y, pl.p[1]], yaw: pl.yaw, value: value as f32 });
            rep.push(format!(
                "  {label}{}: {} (nearest scene road {} s {:.0}, {} side), at ({:.1}, {:.1}, {:.1}), facing {:.0} deg ({how})",
                if value > 0.0 { format!(" [{value}]") } else { String::new() },
                pl.on,
                pl.road,
                pl.s,
                if pl.side < 0.0 { "left" } else { "right" },
                pl.p[0],
                y,
                pl.p[1],
                pl.yaw.to_degrees().rem_euclid(360.0)
            ));
        }
    }
    let mut per = [0usize; 5];
    for p in &out {
        per[(p.kind as usize).min(4)] += 1;
    }
    let mut head = vec![format!(
        "props: {} (milestones {}, stop {}, give way {}, speed limit {}, crossing {}); yaw = the way the sign's face points; {moved_out} signs with no clear ground back along their road stand straight out from their node, {left_out} with none there either left out",
        out.len(),
        per[0],
        per[1],
        per[2],
        per[3],
        per[4]
    )];
    head.extend(rep);
    (out, head)
}

// ---------------------------------------------------------------------------------------
// Town items: town-name and speed-limit signs, zebra crossings, kerbed pavements
// ---------------------------------------------------------------------------------------

/// Italian general limits (Codice della Strada art. 142): 50 km/h inside a built-up area
/// (between its town-name signs), 90 km/h on the other extra-urban roads.
pub const URBAN_KMH: f64 = 50.0;
pub const RURAL_KMH: f64 = 90.0;
/// Zebra crossing: depth along the road, bar width and bar period across it [m].
pub const ZEBRA_DEPTH: f64 = 3.0;
pub const ZEBRA_BAR: f64 = 0.5;
pub const ZEBRA_PERIOD: f64 = 1.0;
/// Pavement width beyond the asphalt edge and kerb height [m].
pub const PAVEMENT_W: f64 = 1.6;
pub const KERB_H: f64 = 0.14;

/// Where an OSM `traffic_sign=city_limit` node meets a scene ribbon: station, and the
/// way the built-up area lies (`inward` +1: towards increasing s).
#[derive(Clone, Debug)]
pub struct CityLimit {
    pub road: usize,
    pub s: f64,
    pub inward: f64,
    pub name: String,
    pub id: u64,
}

/// The sample of ribbon `r` nearest station `s`.
fn sample_at(t: &SceneTerrain, r: usize, s: f64) -> &crate::format::RoadSample {
    let ss = t.samples(r);
    let ds = (ss[1].s - ss[0].s).max(1e-9);
    &ss[(((s - ss[0].s) / ds).round().max(0.0) as usize).min(ss.len() - 1)]
}

/// Station range of ribbon `r` that is open (not closed off beyond its barriers).
fn open_range(t: &SceneTerrain, r: usize) -> Option<(f64, f64)> {
    let ss = t.samples(r);
    let a = ss.iter().find(|q| q.flags & crate::format::flags::CLOSED == 0)?.s;
    let b = ss.iter().rev().find(|q| q.flags & crate::format::flags::CLOSED == 0)?.s;
    (b > a).then_some((a, b))
}

fn in_gap(t: &SceneTerrain, r: usize, s: f64, margin: f64) -> bool {
    t.gaps(r).iter().any(|g| s > g.s[0] - margin && s < g.s[1] + margin)
}

/// How far along its road a sign moves to stand clear of walls [m] (a choice: the speed signs
/// stand 15 m past the change they announce, so none moves to before it).
pub const WALL_REACH: f64 = 15.0;

/// The first of `spots` that is `ok`, or the first `free` of walls among the `ok` ones no
/// further than `WALL_REACH` from where the search starts (`step`: the spots' spacing [m]);
/// where none is, the first `ok` (it stands on the earth there: `stand`).
fn first_free<T: Copy>(spots: impl Iterator<Item = T>, step: f64, ok: impl Fn(T) -> bool, free: impl Fn(T) -> bool) -> Option<T> {
    let mut spots = spots.enumerate().filter(|q| ok(q.1));
    let first = spots.next()?;
    let near = spots.take_while(|q| q.0 as f64 * step <= WALL_REACH);
    Some(std::iter::once(first).chain(near).find(|q| free(q.1)).unwrap_or(first).1)
}

/// A sign for the traffic on ribbon `r` heading `dir` (+1: increasing s) at station `s`:
/// on that traffic's right just outside the formation, moved back towards the approaching
/// traffic (1 m steps, at most 60 m) until clear of every formation, bridge and tunnel, and
/// of walls (`free`) where the stretch has such a spot.
/// (point, yaw facing the traffic, station used).
fn sign_for(t: &SceneTerrain, free: &dyn Fn(P2) -> bool, r: usize, s: f64, dir: f64) -> Option<(P2, f64, f64)> {
    let (a, b) = open_range(t, r)?;
    let at = |st: f64| verge_point(t, r, st, dir, 0.3);
    let ok = |st: f64| !in_gap(t, r, st, 2.0) && t.formation_gap(at(st)[0], at(st)[1]) >= 0.25;
    let st = first_free((0..=60).map(|k| s - dir * k as f64).take_while(|st| (a..=b).contains(st)), 1.0, ok, |st| free(at(st)))?;
    let (_, ryaw, _) = t.road_point(r, st, 0.0);
    let h = dir_of(ryaw);
    Some((at(st), yaw_of([-dir * h[0], -dir * h[1]]), st))
}

/// Town-name signs: each OSM `traffic_sign=city_limit` node within 15 m of an open scene
/// ribbon's formation (one per name within 40 m along a ribbon). The built-up area lies
/// towards the OSM place node of the same name (comparing the road 80 m either side),
/// else towards the side with more buildings within 60 m of the next 150 m of road.
pub fn city_limits(nodes: &[Node], t: &SceneTerrain, buildings: &[Building]) -> (Vec<CityLimit>, Vec<String>) {
    let mut out: Vec<CityLimit> = Vec::new();
    let mut rep = Vec::new();
    let centres: Vec<P2> = buildings.iter().filter(|b| b.pts.len() >= 3).map(|b| centroid(&b.pts)).collect();
    for nd in nodes {
        if !nd.tag("traffic_sign").is_some_and(|v| v.contains("city_limit")) {
            continue;
        }
        let name = nd.tag("name").unwrap_or("").to_string();
        let p = nd.p;
        let mut best: Option<(usize, f64, f64)> = None;
        for r in 0..t.road_count() {
            let Some((s, _, _)) = t.nearest_on(r, p[0], p[1]) else { continue };
            let smp = sample_at(t, r, s);
            if smp.flags & crate::format::flags::CLOSED != 0 {
                continue;
            }
            let c = t.road_point(r, s, 0.0).0;
            let gap = line::dist(c, p) - (smp.hw[0].max(smp.hw[1]) + smp.verge);
            if gap < 15.0 && best.is_none_or(|b| gap < b.2) {
                best = Some((r, s, gap));
            }
        }
        let Some((r, s, gap)) = best else {
            rep.push(format!("  town sign node {} '{name}' at ({:.0}, {:.0}): skipped, not beside a scene road", nd.id, p[0], p[1]));
            continue;
        };
        if out.iter().any(|c| c.road == r && c.name == name && (c.s - s).abs() < 40.0) {
            rep.push(format!("  town sign node {} '{name}': same sign as a node nearby (road {r} s {s:.0})", nd.id));
            continue;
        }
        let (a, b) = open_range(t, r).unwrap_or((s, s));
        let at = |ds: f64| t.road_point(r, (s + ds).clamp(a, b), 0.0).0;
        let place = nodes
            .iter()
            .filter(|n| !name.is_empty() && n.tag("place").is_some() && n.tag("name") == Some(name.as_str()))
            .min_by(|x, y| line::dist(x.p, p).total_cmp(&line::dist(y.p, p)));
        let by_place = place.map(|pl| line::dist(at(-80.0), pl.p) - line::dist(at(80.0), pl.p)).filter(|d| d.abs() > 10.0);
        let (inward, how) = match by_place {
            Some(d) => (d.signum(), "towards the place node"),
            None => {
                let count = |sg: f64| {
                    let probes: Vec<P2> = (1..=6).map(|k| at(sg * 25.0 * k as f64)).collect();
                    centres.iter().filter(|c| probes.iter().any(|q| line::dist(**c, *q) < 60.0)).count()
                };
                let (f, bk) = (count(1.0), count(-1.0));
                (if f >= bk { 1.0 } else { -1.0 }, "towards more buildings")
            }
        };
        rep.push(format!(
            "  town sign node {} '{name}' at ({:.0}, {:.0}): road {r} s {s:.0} ({:.1} m off the formation), built-up area towards {} s ({how})",
            nd.id,
            p[0],
            p[1],
            gap.max(0.0),
            if inward > 0.0 { "increasing" } else { "decreasing" }
        ));
        out.push(CityLimit { road: r, s, inward, name, id: nd.id });
    }
    out.sort_by(|a, b| (a.road, a.s).partial_cmp(&(b.road, b.s)).unwrap());
    let mut head = vec![format!("town limits: {} on the scene's ribbons", out.len())];
    head.extend(rep);
    (out, head)
}

/// Whether station `s` of ribbon `r` lies in a built-up area: the nearest town limit
/// behind it (in increasing s) faces into the town, or, with none behind, the nearest
/// ahead faces out of it.
pub fn built_up(limits: &[CityLimit], r: usize, s: f64) -> bool {
    let on = limits.iter().filter(|c| c.road == r);
    if let Some(b) = on.clone().filter(|c| c.s <= s).max_by(|a, b| a.s.total_cmp(&b.s)) {
        return b.inward > 0.0;
    }
    on.filter(|c| c.s > s).min_by(|a, b| a.s.total_cmp(&b.s)).is_some_and(|a| a.inward < 0.0)
}

/// Town-name signs at each town limit (`value`: index of the name in `places`, which gets
/// the name if it has none of it yet): the entry sign for the traffic heading into the
/// built-up area and the end sign for the traffic leaving it, each on its right.
pub fn town_signs(limits: &[CityLimit], t: &SceneTerrain, free: &dyn Fn(P2) -> bool, places: &mut Vec<crate::format::Place>) -> (Vec<Prop>, Vec<String>) {
    // Names first (the index must be final), then the signs.
    for c in limits {
        if !c.name.is_empty() && !places.iter().any(|p| p.name == c.name) {
            let (q, _, _) = t.road_point(c.road, c.s, 0.0);
            let s0 = t.nearest_on(0, q[0], q[1]).map_or(0.0, |x| x.0);
            places.push(crate::format::Place { name: c.name.clone(), kind: "city_limit".into(), s: s0, p: q, start: None });
        }
    }
    places.sort_by(|a, b| a.s.total_cmp(&b.s).then(a.name.cmp(&b.name)));
    let mut out = Vec::new();
    let mut rep = Vec::new();
    for c in limits {
        let idx = places.iter().position(|p| p.name == c.name).map_or(-1.0, |i| i as f32);
        for (kind, dir) in [(prop::TOWN_IN, c.inward), (prop::TOWN_OUT, -c.inward)] {
            match sign_for(t, free, c.road, c.s, dir) {
                Some((q, yaw, st)) => {
                    out.push(Prop { kind, p: [q[0], t.height_at(q[0], q[1]), q[1]], yaw, value: idx });
                    rep.push(format!("  {} '{}': road {} s {st:.0}, {} side", if kind == prop::TOWN_IN { "entry" } else { "end" }, c.name, c.road, if dir > 0.0 { "right" } else { "left" }));
                }
                None => rep.push(format!("  '{}' road {} s {:.0}: no clear verge for the sign", c.name, c.road, c.s)),
            }
        }
    }
    let mut head = vec![format!("town-name signs: {} ({} entry, {} end)", out.len(), out.iter().filter(|p| p.kind == prop::TOWN_IN).count(), out.iter().filter(|p| p.kind == prop::TOWN_OUT).count())];
    head.extend(rep);
    (out, head)
}

/// km/h of an OSM `maxspeed` value (numbers, "IT:urban" / "IT:rural" / ..., mph).
pub fn kmh(v: &str) -> Option<f64> {
    match v.trim() {
        "IT:urban" => Some(50.0),
        "IT:rural" => Some(90.0),
        "IT:trunk" => Some(110.0),
        "IT:motorway" => Some(130.0),
        w => {
            let n = parse_num(w)?;
            let n = if w.ends_with("mph") { n * 1.609 } else { n };
            (n >= 5.0 && n <= 150.0).then_some(n)
        }
    }
}

/// Merge runs shorter than `min` items into the run before them (the first into the one
/// after), repeatedly, shortest first.
fn merge_short_runs(v: &[f64], min: usize) -> Vec<f64> {
    let mut runs: Vec<(f64, usize)> = Vec::new();
    for &x in v {
        match runs.last_mut() {
            Some(l) if l.0 == x => l.1 += 1,
            _ => runs.push((x, 1)),
        }
    }
    while runs.len() > 1 {
        let Some(i) = (0..runs.len()).filter(|&i| runs[i].1 < min).min_by_key(|&i| runs[i].1) else { break };
        let j = if i == 0 { 1 } else { i - 1 };
        runs[j].1 += runs[i].1;
        runs.remove(i);
        let mut k = 1;
        while k < runs.len() {
            if runs[k].0 == runs[k - 1].0 {
                runs[k - 1].1 += runs[k].1;
                runs.remove(k);
            } else {
                k += 1;
            }
        }
    }
    runs.iter().flat_map(|&(x, n)| std::iter::repeat_n(x, n)).collect()
}

/// Speed-limit signs where the limit changes along a ribbon. The limit for each direction
/// every 5 m: the `maxspeed[:forward|:backward]` of the ribbon's own OSM way there (within
/// 12 m), else 50 km/h in a built-up area and 90 km/h outside (runs under 60 m merged into
/// their neighbours). At each change a sign for each direction of traffic showing the limit
/// it enters, 15 m past the change, on its right (one-way ribbons: forward only); none
/// within 20 m of a ribbon's ends.
pub fn speed_signs(t: &SceneTerrain, free: &dyn Fn(P2) -> bool, roads: &[crate::format::Road], ways: &[Way], limits: &[CityLimit]) -> (Vec<Prop>, Vec<String>) {
    let mut out = Vec::new();
    let mut rep = Vec::new();
    const STEP: f64 = 5.0;
    for (r, road) in roads.iter().enumerate().take(t.road_count()) {
        let Some((a, b)) = open_range(t, r) else { continue };
        let own: Vec<&Way> = ways.iter().filter(|w| road.osm.contains(&w.id) && w.tag("highway").is_some()).collect();
        let idx = super::index::SegIndex::new(own.iter().map(|w| w.pts.clone()).collect(), 25.0);
        let n = ((b - a) / STEP).floor() as usize + 1;
        let mut vals = [Vec::with_capacity(n), Vec::with_capacity(n)];
        let mut explicit = 0usize;
        for k in 0..n {
            let s = a + k as f64 * STEP;
            let (c, ryaw, _) = t.road_point(r, s, 0.0);
            let rd = dir_of(ryaw);
            let dflt = if built_up(limits, r, s) { URBAN_KMH } else { RURAL_KMH };
            let (mut fwd, mut bwd) = (dflt, dflt);
            if let Some(nr) = idx.nearest(c, 12.0) {
                let w = own[nr.line];
                let wp = &w.pts;
                let wd = [wp[nr.seg + 1][0] - wp[nr.seg][0], wp[nr.seg + 1][1] - wp[nr.seg][1]];
                let same = wd[0] * rd[0] + wd[1] * rd[1] >= 0.0;
                let all = w.tag("maxspeed").and_then(kmh);
                let f = w.tag("maxspeed:forward").and_then(kmh).or(all);
                let bk = w.tag("maxspeed:backward").and_then(kmh).or(all);
                let (f, bk) = if same { (f, bk) } else { (bk, f) };
                if f.is_some() || bk.is_some() {
                    explicit += 1;
                }
                fwd = f.unwrap_or(dflt);
                bwd = bk.unwrap_or(dflt);
            }
            vals[0].push(fwd);
            vals[1].push(bwd);
        }
        let min_run = (60.0 / STEP) as usize;
        let dirs: &[(usize, f64)] = if road.oneway { &[(0, 1.0)] } else { &[(0, 1.0), (1, -1.0)] };
        let mut changes = 0;
        for &(di, dir) in dirs {
            let v = merge_short_runs(&vals[di], min_run);
            for k in 1..v.len() {
                if v[k] == v[k - 1] {
                    continue;
                }
                let sb = a + (k as f64 - 0.5) * STEP;
                if sb < a + 20.0 || sb > b - 20.0 {
                    continue;
                }
                // The limit the traffic enters.
                let lim = if dir > 0.0 { v[k] } else { v[k - 1] };
                changes += 1;
                match sign_for(t, free, r, sb + dir * 15.0, dir) {
                    Some((q, yaw, st)) => {
                        out.push(Prop { kind: prop::SPEED_LIMIT, p: [q[0], t.height_at(q[0], q[1]), q[1]], yaw, value: lim as f32 });
                        rep.push(format!(
                            "  road {r} s {st:.0}: {lim:.0} km/h for the traffic towards {} s (was {:.0}), {} side",
                            if dir > 0.0 { "increasing" } else { "decreasing" },
                            if dir > 0.0 { v[k - 1] } else { v[k] },
                            if dir > 0.0 { "right" } else { "left" }
                        ));
                    }
                    None => rep.push(format!("  road {r} s {sb:.0}: change to {lim:.0} km/h, no clear verge for the sign")),
                }
            }
        }
        if changes > 0 || explicit > 0 {
            rep.push(format!("  road {r} ({}): {} of {n} stations with an OSM maxspeed, {changes} changes", road.name, explicit));
        }
    }
    let mut head = vec![format!("speed-limit signs from the limits along the ribbons: {} (OSM maxspeed, else {URBAN_KMH:.0} km/h in built-up areas / {RURAL_KMH:.0} outside)", out.len())];
    head.extend(rep);
    (out, head)
}

/// No-exit signs (Italian "strada senza uscita") for the streets whose dead end has no
/// room to turn (`dead_end::dead_ends`), one for each: where the street leaves the road it
/// is reached from (walking back from the dead end, once 2 m clear of every other road's
/// formation, the first point within 1 m of one; else the end of its open stretch; never
/// further in than half-way to the dead end), on the right of the traffic going in, facing
/// it: 0.3 m off its verge, or where that is taken (a house at the street's edge in an old
/// town's lanes, a wall, another road) on its own verge, 0.15 m inside its edge (half the
/// verge where it is narrower). It stands at least 0.25 m from every other road's
/// formation, 0.2 m from every wall and never in a building; on a junction patch's paving,
/// which an old town's lanes run through, it may stand (a sign is drawn, not felt).
/// `value`: the street's road index. `cut`: a region bake's box; the ends outside it
/// (among them the streets cut at the region's edge) get no sign.
pub fn no_exit_signs(scene: &crate::format::Scene, t: &SceneTerrain, cut: Option<[f64; 4]>) -> (Vec<Prop>, Vec<String>) {
    use crate::format::flags;
    let mut out: Vec<Prop> = Vec::new();
    let mut rep = Vec::new();
    let ends: Vec<_> = super::dead_end::dead_ends(scene, t).into_iter().filter(|e| cut.is_none_or(|b| e.p[0] >= b[0] && e.p[0] <= b[2] && e.p[1] >= b[1] && e.p[1] <= b[3])).collect();
    let in_building = |q: P2| scene.buildings.iter().any(|b| b.pts.iter().any(|v| line::dist(*v, q) < 40.0) && inside(&b.pts, q));
    let mut skipped = 0;
    for e in ends.iter().filter(|e| !e.room_to_turn()) {
        let ss = t.samples(e.road);
        let name = &scene.roads[e.road].name;
        // The mouth: from the dead end along the street.
        let mut k = e.i as i64;
        let last = if e.back > 0 { ss.len() as i64 - 1 } else { 0 };
        let mut clear = false;
        while k != last {
            let nk = k + e.back;
            if ss[nk as usize].flags & flags::CLOSED != 0 {
                break;
            }
            k = nk;
            let p = ss[k as usize].p;
            let near = gap_except(t, Some(e.road), p[0], p[1]);
            if clear && near < 1.0 {
                break;
            }
            clear |= near > 2.0;
        }
        let mouth = k as usize;
        // Going in: towards the dead end (index direction -back); its right is the right
        // of increasing s when that runs towards the dead end.
        let side = -(e.back as f64);
        let (s_end, s_mouth) = (ss[e.i].s, ss[mouth].s);
        let into = (s_end - s_mouth).signum();
        // (the walls between the mouth and the dead end, as segments)
        let reach = (s_end - s_mouth).abs() + 20.0;
        let walls: Vec<(P2, P2)> = scene.walls.iter().filter(|w| w.kind != wall::KERB).flat_map(|w| w.pts.windows(2).map(|p| (p[0], p[1])).collect::<Vec<_>>()).filter(|(a, _)| line::dist(*a, ss[mouth].p) < reach).collect();
        let ok = |q: P2| gap_except(t, Some(e.road), q[0], q[1]) >= 0.25 && !in_building(q) && walls.iter().all(|&(a, b)| seg_dist(a, b, q) >= 0.2);
        let ds = (ss[1].s - ss[0].s).max(1e-9);
        let mut placed = None;
        let mut st = s_mouth;
        while (st - s_mouth).abs() <= 0.5 * (s_end - s_mouth).abs() {
            let off = verge_point(t, e.road, st, side, 0.3);
            let verge = ss[(((st - ss[0].s) / ds).round().max(0.0) as usize).min(ss.len() - 1)].verge;
            let on = verge_point(t, e.road, st, side, -(0.15f64.min(0.5 * verge)));
            if ok(off) {
                placed = Some((off, st));
                break;
            }
            if ok(on) {
                placed = Some((on, st));
                break;
            }
            st += into * 0.5;
        }
        let Some((q, st)) = placed else {
            skipped += 1;
            rep.push(format!("  {name} (road {}): dead end at ({:.0}, {:.0}) without room to turn ({:.0} m²), no room for its sign near its mouth at ({:.0}, {:.0})", e.road, e.p[0], e.p[1], e.paved, ss[mouth].p[0], ss[mouth].p[1]));
            continue;
        };
        // (one sign a street: a street with two such dead ends reached from one mouth)
        if out.iter().any(|o| o.value as usize == e.road && line::dist([o.p[0], o.p[2]], q) < 3.0) {
            rep.push(format!("  {name} (road {}): dead end at ({:.0}, {:.0}): its sign is the one placed for its other end", e.road, e.p[0], e.p[1]));
            continue;
        }
        // The heading of the traffic going in, from the street's line at the sign.
        let (a, _, _) = t.road_point(e.road, st, 0.0);
        let (b, _, _) = t.road_point(e.road, st + into * 1.0, 0.0);
        let l = line::dist(a, b).max(1e-9);
        let h = [(b[0] - a[0]) / l, (b[1] - a[1]) / l];
        out.push(Prop { kind: prop::NO_EXIT, p: [q[0], t.height_at(q[0], q[1]), q[1]], yaw: yaw_of([-h[0], -h[1]]), value: e.road as f32 });
        rep.push(format!("  {name} (road {}): dead end at ({:.0}, {:.0}), {:.1} m wide, {:.0} m² to turn in: sign at ({:.1}, {:.1}), {:.0} m in from its mouth", e.road, e.p[0], e.p[1], e.width, e.paved, q[0], q[1], (st - s_mouth).abs()));
    }
    rep.insert(0, format!("no-exit signs: {} for {} dead ends without room to turn (of {}); {skipped} without room for the sign", out.len(), ends.iter().filter(|e| !e.room_to_turn()).count(), ends.len()));
    (out, rep)
}

/// Zebra crossings (`paint::ZEBRA`) where a crossing lies on a scene ribbon's asphalt: OSM
/// `highway=crossing` nodes (not `crossing=unmarked` / `no` or `crossing:markings=no`)
/// and `footway=crossing` (or `highway=footway` with a `crossing` tag) ways where they
/// cross a ribbon's centre line. Across the road between the edge lines, `ZEBRA_DEPTH`
/// deep, bars `ZEBRA_BAR` wide every `ZEBRA_PERIOD` m, centred; one per 6 m of a ribbon;
/// none on bridges or in tunnels.
pub fn zebras(nodes: &[Node], ways: &[Way], t: &SceneTerrain) -> (Vec<crate::format::Paint>, Vec<String>) {
    let mut cands: Vec<(P2, String)> = Vec::new();
    for nd in nodes {
        if nd.tag("highway") != Some("crossing") {
            continue;
        }
        if matches!(nd.tag("crossing"), Some("unmarked" | "no" | "informal")) || nd.tag("crossing:markings") == Some("no") {
            continue;
        }
        cands.push((nd.p, format!("crossing node {}", nd.id)));
    }
    for w in ways {
        let is = w.tag("footway") == Some("crossing") || (matches!(w.tag("highway"), Some("footway" | "path" | "cycleway")) && w.tag("crossing").is_some_and(|c| !matches!(c, "unmarked" | "no")));
        if !is {
            continue;
        }
        // Where the way crosses a ribbon's centre line.
        for q in line::resample(&w.pts, 0.5) {
            for h in t.hits(q[0], q[1]).iter().flatten() {
                if h.beyond == 0.0 && h.d.abs() < 0.3 {
                    cands.push((q, format!("crossing way {}", w.id)));
                }
            }
        }
    }
    let mut out: Vec<crate::format::Paint> = Vec::new();
    let mut placed: Vec<(usize, f64)> = Vec::new();
    let mut rep = Vec::new();
    for (p, label) in cands {
        let best = t
            .hits(p[0], p[1])
            .into_iter()
            .flatten()
            .filter(|h| h.beyond == 0.0 && h.d.abs() <= h.lat.asphalt(h.d) + 0.5)
            .min_by(|x, y| (x.d.abs() / x.lat.asphalt(x.d)).total_cmp(&(y.d.abs() / y.lat.asphalt(y.d))));
        let Some(h) = best else {
            rep.push(format!("  {label} at ({:.0}, {:.0}): not on a scene ribbon", p[0], p[1]));
            continue;
        };
        let (r, s) = (h.road, h.s);
        if sample_at(t, r, s).flags & crate::format::flags::CLOSED != 0 || in_gap(t, r, s, 2.0) {
            rep.push(format!("  {label}: road {r} s {s:.0} closed off / on a bridge or in a tunnel, skipped"));
            continue;
        }
        if placed.iter().any(|&(pr, ps)| pr == r && (ps - s).abs() < 6.0) {
            continue;
        }
        let smp = sample_at(t, r, s);
        let el = |hw: f64| (hw - crate::terrain::shoulder(hw)).max(1.0);
        let (d0, d1) = (-el(smp.hw[0]), el(smp.hw[1]));
        // Whole bars, centred between the edge lines.
        let span = d1 - d0;
        let nb = ((span + ZEBRA_PERIOD - ZEBRA_BAR) / ZEBRA_PERIOD).floor().max(1.0);
        let used = nb * ZEBRA_PERIOD - (ZEBRA_PERIOD - ZEBRA_BAR);
        let off = 0.5 * (span - used);
        let (pa, pb) = (t.road_point(r, s, d0 + off).0, t.road_point(r, s, d0 + off + used).0);
        out.push(crate::format::Paint { pts: vec![pa, pb], width: ZEBRA_DEPTH, dash: [ZEBRA_BAR, ZEBRA_PERIOD], kind: crate::format::paint::ZEBRA });
        placed.push((r, s));
        rep.push(format!("  {label}: road {r} s {s:.0}, {nb:.0} bars over {used:.1} m"));
    }
    let mut head = vec![format!("zebra crossings: {}", out.len())];
    head.extend(rep);
    (out, head)
}

/// Kerbed pavements (`wall::KERB`) along the ribbons in town: on each side, `PAVEMENT_W`
/// wide from the asphalt edge, the kerb `KERB_H` above it, where the asphalt edge lies
/// inside `landuse=residential` or has a building within 8 m of it (within 2 m of the
/// station, so each house counts along its frontage), holes under 10 m filled, runs of at
/// least 30 m. Broken at bridges and tunnels (2 m margin), junction patches, other ribbons
/// (within 1 m), guard rails (1.5 m), retaining walls, a building in the way, and where the
/// ground at its outer edge is over 1 m below or 0.6 m above the asphalt edge.
pub fn pavements(t: &SceneTerrain, ways: &[Way], buildings: &[Building], rails: &[crate::format::Line3]) -> (Vec<Wall>, Vec<String>) {
    const STEP: f64 = 2.0;
    let res: Vec<(Vec<P2>, [f64; 4])> = ways
        .iter()
        .filter(|w| w.tag("landuse") == Some("residential"))
        .filter_map(closed_ring)
        .map(|pts| {
            let bb = pts.iter().fold([f64::INFINITY, f64::NEG_INFINITY, f64::INFINITY, f64::NEG_INFINITY], |b, p| [b[0].min(p[0]), b[1].max(p[0]), b[2].min(p[1]), b[3].max(p[1])]);
            (pts, bb)
        })
        .collect();
    let in_res = |p: P2| res.iter().any(|(pts, bb)| p[0] >= bb[0] && p[0] <= bb[1] && p[1] >= bb[2] && p[1] <= bb[3] && inside(pts, p));
    let bidx = super::index::SegIndex::new(
        buildings
            .iter()
            .filter(|b| b.pts.len() >= 3)
            .map(|b| {
                let mut r = b.pts.clone();
                r.push(b.pts[0]);
                r
            })
            .collect(),
        20.0,
    );
    let ridx = super::index::SegIndex::new(rails.iter().map(|l| l.pts.iter().map(|p| [p[0], p[2]]).collect()).collect(), 20.0);
    let mut out = Vec::new();
    let mut rep = Vec::new();
    let (mut total, mut by_res, mut by_bld) = (0.0, 0usize, 0usize);
    for r in 0..t.road_count() {
        // Streets have their kerbs in the physics surface (`street_kerbs` draws them).
        if t.is_street(r) {
            continue;
        }
        let Some((a, b)) = open_range(t, r) else { continue };
        let n = ((b - a) / STEP).floor() as usize + 1;
        for side in [-1.0f64, 1.0] {
            let k_side = if side < 0.0 { 0 } else { 1 };
            let wall_flag = if side < 0.0 { crate::format::flags::WALL_LEFT } else { crate::format::flags::WALL_RIGHT };
            let mut want = vec![false; n];
            let mut block = vec![false; n];
            let mut geo: Vec<(P2, f64, f64)> = Vec::with_capacity(n);
            for k in 0..n {
                let s = a + k as f64 * STEP;
                let smp = sample_at(t, r, s);
                let hw = smp.hw[k_side];
                let (edge, _, y_edge) = t.road_point(r, s, side * hw);
                let (mid, _, _) = t.road_point(r, s, side * (hw + 0.5 * PAVEMENT_W));
                let (outer, _, _) = t.road_point(r, s, side * (hw + PAVEMENT_W));
                let (probe, _, _) = t.road_point(r, s, side * (hw + 4.0));
                let g_out = t.height_at(outer[0], outer[1]);
                geo.push((mid, y_edge, g_out));
                let r_hit = in_res(edge);
                let b_hit = bidx.nearest(probe, 4.0).is_some_and(|nr| {
                    // On this side and along this station (not a house ahead or behind).
                    let (_, rd, _) = t.road_point(r, s, 0.0);
                    let u = dir_of(rd);
                    ((nr.p[0] - edge[0]) * u[0] + (nr.p[1] - edge[1]) * u[1]).abs() < 2.0 + STEP
                });
                want[k] = r_hit || b_hit;
                if r_hit {
                    by_res += 1;
                } else if b_hit {
                    by_bld += 1;
                }
                let other = |q: P2| t.hits(q[0], q[1]).iter().flatten().any(|h| h.road != r && h.beyond < 1.0 && h.d.abs() <= h.lat.formation(h.d) + 1.0);
                block[k] = in_gap(t, r, s, 2.0)
                    || smp.flags & (crate::format::flags::CLOSED | wall_flag) != 0
                    || t.patch_sdf(mid[0], mid[1]).is_some()
                    || t.patch_sdf(outer[0], outer[1]).is_some()
                    || other(mid)
                    || other(outer)
                    || ridx.within(mid, 1.5 + 0.5 * PAVEMENT_W)
                    || bidx.within(mid, 0.5 * PAVEMENT_W - 0.1)
                    || g_out < y_edge - 1.0
                    || g_out > y_edge + 0.6;
            }
            // Fill holes under 10 m in the wish (not in the blocks).
            let hole = (10.0 / STEP) as usize;
            let mut k = 0;
            while k < n {
                if want[k] {
                    k += 1;
                    continue;
                }
                let j = (k..n).find(|&j| want[j]).unwrap_or(n);
                if k > 0 && j < n && j - k < hole {
                    want[k..j].iter_mut().for_each(|w| *w = true);
                }
                k = j;
            }
            let ok: Vec<bool> = (0..n).map(|k| want[k] && !block[k]).collect();
            let min_run = (30.0 / STEP) as usize;
            let mut k = 0;
            while k < n {
                if !ok[k] {
                    k += 1;
                    continue;
                }
                let j = (k..n).find(|&j| !ok[j]).unwrap_or(n);
                if j - k >= min_run {
                    let pts: Vec<P2> = (k..j).map(|i| geo[i].0).collect();
                    let top: Vec<f64> = (k..j).map(|i| geo[i].1 + KERB_H).collect();
                    let foot: Vec<f64> = (k..j).map(|i| geo[i].1.min(geo[i].2) - 0.05).collect();
                    total += (j - k - 1) as f64 * STEP;
                    rep.push(format!("  road {r} {} side s {:.0}-{:.0} m", if side < 0.0 { "left" } else { "right" }, a + k as f64 * STEP, a + (j - 1) as f64 * STEP));
                    out.push(Wall { pts, foot, top, thick: PAVEMENT_W, kind: wall::KERB });
                }
                k = j;
            }
        }
    }
    let mut head = vec![format!(
        "kerbed pavements: {} runs, {total:.0} m ({PAVEMENT_W} m wide, kerb {KERB_H} m; drawn only); stations wanting one: {by_res} in residential land use, {by_bld} more by buildings within 8 m",
        out.len()
    )];
    head.extend(rep);
    (out, head)
}

/// Heading of traffic a sign faces (unit (x, z)): the opposite of its yaw.
pub fn faced_traffic(p: &Prop) -> P2 {
    let f = dir_of(p.yaw);
    [-f[0], -f[1]]
}

/// Footways, steps, paths and pedestrian ways closed to vehicles that open onto a street of
/// a drivable area: a row of bollards (solid, 0.9 m) across the way where it leaves the
/// street's formation (or its junction paving), so the car cannot follow them. Returns
/// (bollards as short free-standing walls, report).
pub fn bollards(ways: &[Way], t: &SceneTerrain, area: &dyn Fn(P2) -> bool) -> (Vec<Wall>, Vec<String>) {
    let mut out = Vec::new();
    let mut n = 0;
    let gap = |p: P2| t.street_gap(p[0], p[1]);
    for w in ways {
        let Some(hwy) = w.tag("highway") else { continue };
        let foot = matches!(hwy, "footway" | "steps" | "path" | "cycleway" | "bridleway") || (hwy == "pedestrian" && !super::network::is_street(w));
        if !foot || w.pts.len() < 2 || w.tag("area").is_some() || !w.pts.iter().any(|p| area(*p)) {
            continue;
        }
        let pts = line::resample(&w.pts, 0.25);
        if pts.len() < 3 {
            continue;
        }
        // Each place where the way goes from on a street (gap < 0) to off it, walking from
        // either end: the bollards stand 0.4 m past the edge.
        for rev in [false, true] {
            let seq: Vec<P2> = if rev { pts.iter().rev().copied().collect() } else { pts.clone() };
            let mut on = gap(seq[0]).is_some_and(|g| g < 0.0);
            for i in 1..seq.len() {
                let now = gap(seq[i]).is_some_and(|g| g < 0.0);
                if on && !now {
                    // Past the edge by 0.4 m along the way.
                    let j = (i + 2).min(seq.len() - 1);
                    let (a, b) = (seq[i - 1], seq[j]);
                    let d = line::dist(a, b).max(1e-6);
                    let u = [(b[0] - a[0]) / d, (b[1] - a[1]) / d];
                    let c = seq[j];
                    if gap(c).is_some_and(|g| g < 0.0) {
                        on = now;
                        continue;
                    }
                    let across = [-u[1], u[0]];
                    for off in [-1.0f64, 0.0, 1.0] {
                        let q = [c[0] + off * across[0], c[1] + off * across[1]];
                        if gap(q).is_some_and(|g| g < 0.1) {
                            continue;
                        }
                        // (Each post on its own ground: on steps across a slope the row's
                        // middle height buried the upper post and floated the lower one.)
                        let yq = t.height_at(q[0], q[1]);
                        out.push(Wall { pts: vec![[q[0] - 0.08 * u[0], q[1] - 0.08 * u[1]], [q[0] + 0.08 * u[0], q[1] + 0.08 * u[1]]], foot: vec![yq - 0.1; 2], top: vec![yq + 0.9; 2], thick: 0.16, kind: wall::FREE });
                    }
                    n += 1;
                }
                on = now;
            }
        }
    }
    let rep = vec![format!("bollard rows where footways, steps and paths open onto a street: {n} ({} bollards)", out.len())];
    (out, rep)
}

#[cfg(test)]
pub(super) mod tests {
    use super::*;
    use crate::format::{flags, CoverGrid, Grid, Road, RoadKind, RoadSample, RoughSpec, Scene};

    fn way(id: u64, tags: &[(&str, &str)], pts: &[P2]) -> Way {
        Way { id, tags: tags.iter().map(|(k, v)| (k.to_string(), v.to_string())).collect(), pts: pts.to_vec() }
    }

    fn ring(pts: &[P2]) -> Vec<P2> {
        let mut v = pts.to_vec();
        v.push(pts[0]);
        v
    }

    /// A shelter's posts stand under its own roof: at the convex corners and along the
    /// edges, never at the corner of a rectangle around it (an L-shaped canopy round a
    /// building's corner put its posts in the street and inside the building), whichever
    /// way the ring turns and whatever its ridge.
    #[test]
    fn shelter_posts_stand_under_the_roof() {
        let shelter = |pts: Vec<P2>, ridge: f64| Building {
            pts,
            foot: 0.0,
            floor: 0.0,
            height: 2.9,
            roof: roof::SHELTER,
            roof_h: 0.15,
            ridge,
            wall_rgb: [0; 3],
            roof_rgb: [0; 3],
        };
        // An L, 3 m wide, arms 20 m and 12 m; then the same ring reversed.
        let l = vec![
            [0.0, 0.0],
            [20.0, 0.0],
            [20.0, 3.0],
            [3.0, 3.0],
            [3.0, 12.0],
            [0.0, 12.0],
        ];
        let mut rev = l.clone();
        rev.reverse();
        for (pts, ridge) in [(l, 0.0), (rev, 1.1)] {
            let b = shelter(pts, ridge);
            let posts = shelter_posts(&b);
            for p in &posts {
                assert!(inside(&b.pts, *p), "post {p:?} outside the roof");
            }
            // Five convex corners (the inner one has none), and no gap over 8 m along the
            // 20 m arm's outer edge.
            for c in [
                [0.3, 0.3],
                [19.7, 0.3],
                [19.7, 2.7],
                [2.7, 11.7],
                [0.3, 11.7],
            ] {
                assert!(
                    posts.iter().any(|p| line::dist(*p, c) < 1e-6),
                    "no post at the corner {c:?}: {posts:?}"
                );
            }
            let mut xs: Vec<f64> = posts
                .iter()
                .filter(|p| (p[1] - 0.3).abs() < 1e-6)
                .map(|p| p[0])
                .collect();
            xs.sort_by(f64::total_cmp);
            assert!(xs.windows(2).all(|w| w[1] - w[0] <= 8.0 + 1e-9), "{xs:?}");
        }
        // The seafront pergola at Castel di Tusa (a quadrilateral): a post at each corner.
        let q = shelter(
            vec![
                [9968.9, 1089.6],
                [9981.4, 1098.5],
                [9979.0, 1102.6],
                [9966.0, 1094.6],
            ],
            0.0,
        );
        let posts = shelter_posts(&q);
        for c in &q.pts {
            assert!(
                posts.iter().any(|p| line::dist(*p, *c) < 0.6),
                "no post near the corner {c:?}: {posts:?}"
            );
        }
        // A round gazebo, 12 sides of 3 m radius (turns of 30 degrees): a few posts under
        // it, POST_GAP apart, not one at every vertex.
        let ring: Vec<P2> = (0..12)
            .map(|k| {
                let a = k as f64 * std::f64::consts::TAU / 12.0;
                [3.0 * a.cos(), 3.0 * a.sin()]
            })
            .collect();
        let g = shelter(ring, 0.3);
        let posts = shelter_posts(&g);
        assert!((2..=4).contains(&posts.len()), "{posts:?}");
        for (i, p) in posts.iter().enumerate() {
            assert!(inside(&g.pts, *p), "post {p:?} outside the roof");
            assert!(
                posts[..i].iter().all(|q| line::dist(*p, *q) >= POST_GAP),
                "{posts:?}"
            );
        }
        // An octagon of the same size: its 45-degree corners carry posts.
        let oct: Vec<P2> = (0..8)
            .map(|k| {
                let a = k as f64 * std::f64::consts::TAU / 8.0;
                [3.0 * a.cos(), 3.0 * a.sin()]
            })
            .collect();
        assert_eq!(shelter_posts(&shelter(oct, 0.0)).len(), 8);
        // A rectangle with 0.5 m bevels at its corners: one post per corner, not two.
        let bev = vec![
            [0.5, 0.0],
            [9.5, 0.0],
            [10.0, 0.5],
            [10.0, 3.5],
            [9.5, 4.0],
            [0.5, 4.0],
            [0.0, 3.5],
            [0.0, 0.5],
        ];
        assert_eq!(
            shelter_posts(&shelter(bev, 0.0)).len(),
            6,
            "four corners and the long sides' middles"
        );
        // A bus shelter, 4 m by 2.2 m, and a canopy 21 m by 1.8 m: a post at every corner.
        let bus = vec![[0.0, 0.0], [4.0, 0.0], [4.0, 2.2], [0.0, 2.2]];
        assert_eq!(shelter_posts(&shelter(bus, 0.0)).len(), 4);
        let long = vec![[0.0, 0.0], [21.0, 0.0], [21.0, 1.8], [0.0, 1.8]];
        assert_eq!(
            shelter_posts(&shelter(long, 0.0)).len(),
            8,
            "four corners, two more along each side"
        );
        // A thin triangle, 10 m long and 0.5 m at its wide end: no corner clears the inset,
        // so the posts stand near its two ends, inside it.
        let thin = shelter(vec![[0.0, 0.0], [10.0, 0.0], [10.0, 0.5]], 0.0);
        let posts = shelter_posts(&thin);
        assert_eq!(posts.len(), 2, "{posts:?}");
        for p in &posts {
            assert!(inside(&thin.pts, *p), "post {p:?} outside the roof");
        }
        assert!(line::dist(posts[0], posts[1]) > 6.0, "{posts:?}");
    }

    #[test]
    fn clip_half_keeps_the_side_the_normal_points_to() {
        let sq = [[0.0, 0.0], [10.0, 0.0], [10.0, 10.0], [0.0, 10.0]];
        let east = clip_half(&sq, [4.0, 0.0], [1.0, 0.0]);
        assert!((area_ccw(&east).abs() - 60.0).abs() < 1e-9, "{east:?}");
        let west = clip_half(&sq, [4.0, 0.0], [-1.0, 0.0]);
        assert!((area_ccw(&west).abs() - 40.0).abs() < 1e-9, "{west:?}");
        assert!(clip_half(&sq, [20.0, 0.0], [1.0, 0.0]).len() < 3);
        assert_eq!(clip_half(&sq, [-5.0, 0.0], [1.0, 0.0]).len(), 4);
    }

    /// Flat ground at 10 m (200 x 200 m around the origin), a main road along +X through
    /// the origin and a side road from the origin to the south (+Z).
    pub fn scene() -> Scene {
        let n = 101;
        let grid = Grid::dense(-100.0, -100.0, 2.0, n, n, vec![10.0; n * n]);
        let cover = CoverGrid::dense(-100.0, -100.0, 4.0, 50, 50, vec![Cover::Scrub as u8; 2500]);
        let mk = |p: P2, dir: P2, s: f64| RoadSample { s, p, n: [-dir[1], dir[0]], y: 10.0, dy: 0.0, hw: [3.5, 3.5], verge: 0.5, crown: 0.0, slope: 0.0, median: 0.0, flags: 0, kerb: [0.0, 0.0], surf: 0 };
        let main: Vec<RoadSample> = (0..=180).map(|i| mk([-90.0 + i as f64, 0.0], [1.0, 0.0], i as f64)).collect();
        let side: Vec<RoadSample> = (0..=90).map(|i| mk([0.0, i as f64], [0.0, 1.0], i as f64)).collect();
        let _ = flags::CLOSED;
        Scene {
            name: "t".into(),
            title: "t".into(),
            attribution: vec![],
            notes: vec![],
            zone: 33,
            origin_utm: [0.0, 0.0],
            origin_latlon: [0.0, 0.0],
            start: [0.0, 0.0, 0.0],
            sea_level: 0.0,
            drawing: 0,
            waters: Vec::new(),
            water: Default::default(),
            grid,
            cover,
            roads: vec![
                Road { name: "main".into(), kind: RoadKind::Main, osm: vec![], lanes: 2, oneway: false, samples: main },
                Road { name: "side".into(), kind: RoadKind::Side, osm: vec![], lanes: 2, oneway: false, samples: side },
            ],
            rails: vec![],
            barriers: vec![],
            railway: vec![],
            minor: vec![],
            trees: vec![],
            structures: vec![],
            patches: vec![],
            islands: vec![],
            paint: vec![],
            buildings: vec![],
            walls: vec![],
            props: vec![],
            scenery: vec![],
            bridge_groups: vec![],
            places: vec![],
            panorama: Default::default(),
            rough: RoughSpec::default(),
            world: Default::default(),
        }
    }

    #[test]
    fn building_heights_defaults_and_roofs() {
        // 10 x 6 m house, long side along Z: gable, ridge along Z, one storey.
        let house = way(1, &[("building", "yes")], &ring(&[[0.0, 0.0], [6.0, 0.0], [6.0, 10.0], [0.0, 10.0]]));
        let b = building_shape(&house).unwrap();
        assert_eq!(b.roof, roof::GABLE);
        assert!(area_ccw(&b.pts) > 0.0, "footprint made counter-clockwise");
        assert!(b.height > 2.9 && b.height < 3.6, "one storey: {}", b.height);
        let d = dir_of(b.ridge);
        assert!(d[0].abs() < 1e-6, "ridge along the long side (Z): {:?}", d);
        assert!(b.roof_h > 0.5 && b.roof_h < 2.4);
        // Roof: eaves at the long sides, ridge in the middle.
        let pl = roof_planes(&b);
        assert!(roof_rise(&pl, 0.0, 5.0).abs() < 1e-9 && roof_rise(&pl, 6.0, 5.0).abs() < 1e-9);
        assert!((roof_rise(&pl, 3.0, 5.0) - b.roof_h).abs() < 1e-9);
        // Levels and height tags.
        let tall = way(2, &[("building", "yes"), ("building:levels", "3")], &ring(&[[0.0, 0.0], [10.0, 0.0], [10.0, 10.0], [0.0, 10.0]]));
        assert!((building_shape(&tall).unwrap().height - 9.5).abs() < 1e-9);
        let h = way(3, &[("building", "yes"), ("height", "7 m"), ("roof:shape", "flat")], &ring(&[[0.0, 0.0], [10.0, 0.0], [10.0, 10.0], [0.0, 10.0]]));
        let hb = building_shape(&h).unwrap();
        assert_eq!(hb.roof, roof::FLAT);
        assert!((hb.height - 7.0).abs() < 1e-9);
        let hip = way(4, &[("building", "yes"), ("roof:shape", "hipped")], &ring(&[[0.0, 0.0], [12.0, 0.0], [12.0, 8.0], [0.0, 8.0]]));
        let hb = building_shape(&hip).unwrap();
        assert_eq!(hb.roof, roof::HIP);
        let pl = roof_planes(&hb);
        assert!(roof_rise(&pl, 0.0, 4.0).abs() < 1e-9, "hip end at the eaves");
        assert!((roof_rise(&pl, 6.0, 4.0) - hb.roof_h).abs() < 1e-9);
        // Shed, ruin, shelter, big flat building.
        let shed = way(5, &[("building", "yes")], &ring(&[[0.0, 0.0], [3.0, 0.0], [3.0, 4.0], [0.0, 4.0]]));
        let sb = building_shape(&shed).unwrap();
        assert!(sb.height >= 2.6 && sb.height <= 3.0);
        let ruin = way(6, &[("building", "ruins")], &ring(&[[0.0, 0.0], [8.0, 0.0], [8.0, 8.0], [0.0, 8.0]]));
        let rb = building_shape(&ruin).unwrap();
        assert_eq!((rb.roof, rb.roof_h), (roof::NONE, 0.0));
        assert!(rb.height < 3.3);
        let shelter = way(7, &[("building", "roof")], &ring(&[[0.0, 0.0], [8.0, 0.0], [8.0, 5.0], [0.0, 5.0]]));
        assert_eq!(building_shape(&shelter).unwrap().roof, roof::SHELTER);
        let big = way(8, &[("building", "yes")], &ring(&[[0.0, 0.0], [30.0, 0.0], [30.0, 20.0], [0.0, 20.0]]));
        assert_eq!(building_shape(&big).unwrap().roof, roof::FLAT);
        let station = way(9, &[("building", "transportation")], &ring(&[[0.0, 0.0], [12.0, 0.0], [12.0, 6.0], [0.0, 6.0]]));
        // (Small: flat roofs are only for blocks of at least FLAT_MIN_AREA, unless tagged.)
        assert_eq!(building_shape(&station).unwrap().roof, roof::GABLE);
        // Deterministic colours per id.
        assert_eq!(building_shape(&house).unwrap(), building_shape(&house).unwrap());
        // Rotated rectangle: ridge along its long side.
        let a = 0.4f64;
        let rot = |p: P2| [p[0] * a.cos() - p[1] * a.sin(), p[0] * a.sin() + p[1] * a.cos()];
        let r = way(10, &[("building", "house")], &ring(&[rot([0.0, 0.0]), rot([14.0, 0.0]), rot([14.0, 7.0]), rot([0.0, 7.0])]));
        let rb = building_shape(&r).unwrap();
        let d = dir_of(rb.ridge);
        let long = rot([1.0, 0.0]);
        assert!((d[0] * long[0] + d[1] * long[1]).abs() > 0.999, "ridge {:?} vs long side {:?}", d, long);
    }

    fn square(id: u64, x: [f64; 2], z: [f64; 2]) -> Way {
        way(id, &[("building", "yes")], &ring(&[[x[0], z[0]], [x[1], z[0]], [x[1], z[1]], [x[0], z[1]]]))
    }

    /// The main road runs along z = 0, 3.5 m of paving and 0.5 m of verge to either side.
    #[test]
    fn a_building_that_reaches_onto_a_road_ends_at_its_edge() {
        let s = scene();
        let t = SceneTerrain::new(&s);
        let clear = square(1, [20.0, 28.0], [-30.0, -22.0]);
        let (bs, _) = buildings(std::slice::from_ref(&clear), &t, None, &|_| false, &[]);
        assert_eq!(bs[0].pts, building_shape(&clear).unwrap().pts, "clear of the road: as mapped");
        assert!((bs[0].foot - 10.0).abs() < 0.05 && (bs[0].floor - 10.0).abs() < 0.05);
        // One centimetre, a metre and three metres onto it: kept, less what lies on the road.
        for onto in [0.01, 1.0, 3.0] {
            let (bs, rep) = buildings(&[square(2, [40.0, 52.0], [-14.0, -4.0 + onto])], &t, None, &|_| false, &[]);
            assert_eq!(bs.len(), 1, "{rep:?}");
            let b = &bs[0].pts;
            assert_eq!(b.len(), 4, "{b:?}");
            let front = b.iter().map(|p| p[1]).fold(f64::NEG_INFINITY, f64::max);
            assert!((front + 4.0 + ROAD_CLEAR).abs() < 0.005, "front at {front}");
            for far in [[40.0, -14.0], [52.0, -14.0]] {
                assert!(b.contains(&far), "the corner {far:?} stays as mapped: {b:?}");
            }
            assert!((area_ccw(b) - 12.0 * (10.0 - ROAD_CLEAR)).abs() < 0.1);
        }
        // 20 cm from the verge: untouched.
        let near = square(3, [40.0, 52.0], [-14.0, -4.2]);
        assert_eq!(buildings(std::slice::from_ref(&near), &t, None, &|_| false, &[]).0[0].pts, building_shape(&near).unwrap().pts);
    }

    /// A road through a building leaves a house on either side of it; one that lies on the
    /// road whole is not built, and named.
    #[test]
    fn a_road_through_a_building_leaves_both_sides() {
        let s = scene();
        let t = SceneTerrain::new(&s);
        let (bs, rep) = buildings(&[square(1, [40.0, 52.0], [-12.0, 10.0]), square(77, [60.0, 65.0], [-2.0, 2.0])], &t, None, &|_| false, &[]);
        let mut areas: Vec<f64> = bs.iter().map(|b| area_ccw(&b.pts)).collect();
        areas.sort_by(f64::total_cmp);
        assert_eq!(areas.len(), 2, "{rep:?}");
        assert!((areas[0] - 12.0 * 5.94).abs() < 0.2 && (areas[1] - 12.0 * 7.94).abs() < 0.2, "{areas:?}");
        assert!(rep[0].contains("1 skipped") && rep[0].contains("77 ("), "{}", rep[0]);
    }

    /// A yard's road wholly inside a building: the building stays as mapped, and is named.
    #[test]
    fn a_building_round_a_road_stays_and_is_named() {
        let pts = building_shape(&square(1, [0.0, 30.0], [0.0, 30.0])).unwrap().pts;
        let yard = |p: P2| (p[0] - 22.0).hypot(p[1] - 9.0) - 3.0;
        assert_eq!(off_the_roads(&pts, &yard), Left::RoundARoad);
        assert_eq!(off_the_roads(&pts, &|_| 1.0), Left::Whole);
    }

    /// Two roads meet in a sharp corner that reaches into a house: no side is left on them,
    /// looked at every centimetre, and the house's far corners stay as mapped.
    #[test]
    fn a_sharp_road_corner_in_a_house_leaves_no_side_on_the_road() {
        let pts = building_shape(&square(1, [0.0, 12.0], [0.0, 9.0])).unwrap().pts;
        for k in 0..40 {
            // (the roads fill the wedge with its tip at `tip`, 40 to 80 degrees wide)
            let (tip, half) = ([4.0 + 0.031 * k as f64, 3.0 + 0.017 * k as f64], (20.0 + 0.5 * k as f64).to_radians());
            let gap = |p: P2| {
                let d = [p[0] - tip[0], p[1] - tip[1]];
                let side = |s: f64| s * d[0] * half.cos() + d[1] * half.sin();
                side(1.0).max(side(-1.0))
            };
            let Left::Pieces(out) = off_the_roads(&pts, &gap) else { panic!("cut") };
            assert_eq!(out.len(), 1);
            let r = &out[0];
            for i in 0..r.len() {
                let (a, b) = (r[i], r[(i + 1) % r.len()]);
                let n = (line::dist(a, b) / 0.01).ceil() as usize;
                let worst = (0..=n).map(|j| gap(lerp2(a, b, j as f64 / n as f64))).fold(f64::INFINITY, f64::min);
                assert!(worst > -0.01, "tip {tip:?}: {:.3} m on the road", -worst);
            }
            assert!(r.contains(&[0.0, 9.0]) && r.contains(&[12.0, 9.0]), "{r:?}");
        }
    }

    /// A house set at an angle, its corner on the road: the corner is cut off along the edge.
    #[test]
    fn a_corner_on_a_road_is_cut_off() {
        let s = scene();
        let t = SceneTerrain::new(&s);
        let w = way(1, &[("building", "yes")], &ring(&[[50.0, -3.0], [58.0, -11.0], [50.0, -19.0], [42.0, -11.0]]));
        let (bs, rep) = buildings(&[w], &t, None, &|_| false, &[]);
        assert_eq!(bs.len(), 1, "{rep:?}");
        let b = &bs[0].pts;
        assert_eq!(b.len(), 5, "{b:?}");
        assert!(b.iter().all(|p| p[1] < -4.0) && b.contains(&[50.0, -19.0]));
    }

    /// A footprint 0.5 m from a junction patch's paving: inside a drivable area a house
    /// may stand at the paved edge, so it stays as mapped; outside one it ends at the
    /// patch's 1 m verge.
    #[test]
    fn a_house_at_a_patch_paving_ends_at_its_verge_outside_a_drivable_area() {
        let mut s = scene();
        // A patch 40 m square at (20..60, -60..-20), paved within 8 m of its middle.
        let (n, cell) = (81, 0.5);
        let sdf: Vec<f32> = (0..n * n)
            .map(|k| {
                let (x, z) = (20.0 + cell * (k % n) as f64, -60.0 + cell * (k / n) as f64);
                ((x - 40.0).hypot(z + 40.0) - 8.0) as f32
            })
            .collect();
        let mut p = crate::format::Patch { x0: 20.0, z0: -60.0, cell, nx: n, nz: n, h: vec![10.0; n * n], sdf, blend: 3.0, kerb: vec![0.0; n * n] };
        p.quantise();
        s.patches.push(p);
        let t = SceneTerrain::new(&s);
        assert!(t.patch_sdf(48.5, -40.0).is_some_and(|(_, d)| (d - 0.5).abs() < 0.06));
        // Its near side 0.5 m from the paving's edge at (48, -40).
        let house = || way(1, &[("building", "yes")], &ring(&[[48.5, -41.0], [54.5, -41.0], [54.5, -39.0], [48.5, -39.0]]));
        let (bs, rep) = buildings(&[house()], &t, None, &|_| true, &[]);
        assert_eq!(bs.len(), 1, "kept in a drivable area: {rep:?}");
        let (bs, rep) = buildings(&[house()], &t, None, &|_| false, &[]);
        assert_eq!(bs.len(), 1, "{rep:?}");
        let near = bs[0].pts.iter().map(|p| p[0]).fold(f64::INFINITY, f64::min);
        assert!((near - 49.0 - ROAD_CLEAR).abs() < 0.08, "it begins at {near}");
    }

    /// An OSM building a landmark stands for is not built, wherever it stands; its footprint
    /// is handed back as taken and the report names it. A way the map lacks is reported.
    #[test]
    fn a_replaced_building_is_not_built_and_is_handed_back_as_taken() {
        let s = scene();
        let t = SceneTerrain::new(&s);
        let ways = [
            way(1, &[("building", "yes")], &ring(&[[20.0, 30.0], [30.0, 30.0], [30.0, 40.0], [20.0, 40.0]])),
            way(2, &[("building", "yes")], &ring(&[[40.0, 30.0], [50.0, 30.0], [50.0, 40.0], [40.0, 40.0]])),
        ];
        let (bs, _) = buildings(&ways, &t, None, &|_| false, &[]);
        assert_eq!(bs.len(), 2);
        let (kept, taken, rep) = without_replaced(&ways, &[(2, "the pergola"), (9, "a tower")]);
        assert_eq!(kept.iter().map(|w| w.id).collect::<Vec<_>>(), vec![1]);
        assert_eq!(taken.len(), 1);
        assert!((centroid(&taken[0].pts)[0] - 45.0).abs() < 1e-9, "{:?}", taken[0].pts);
        assert!(rep[0].contains("OSM way 2") && rep[0].contains("drawn as the pergola"), "{rep:?}");
        assert!(rep[1].contains("OSM way 9") && rep[1].contains("not a building"), "{rep:?}");
        let (bs, _) = buildings(&kept, &t, None, &|_| false, &[]);
        assert_eq!(bs.len(), 1);
        assert!((centroid(&bs[0].pts)[0] - 25.0).abs() < 1e-9);
    }

    #[test]
    fn walls_are_draped_with_short_segments() {
        let s = scene();
        let t = SceneTerrain::new(&s);
        // A wall crossing the side road: cut in two.
        let w = way(5, &[("barrier", "wall")], &[[-30.0, 40.0], [30.0, 40.0]]);
        let (ws, _) = osm_walls(&[w], &t, &[]);
        assert_eq!(ws.len(), 2);
        for wl in &ws {
            assert_eq!(wl.kind, wall::FREE);
            assert!(wl.pts.windows(2).all(|p| line::dist(p[0], p[1]) <= 2.0 + 1e-9));
            assert!(wl.top.iter().zip(&wl.foot).all(|(t, f)| (t - f - 1.8).abs() < 1e-9));
            assert!(wl.pts.iter().all(|p| t.formation_gap(p[0], p[1]) > 0.3));
        }
        // A height from the feature file comes before the tag; an entry for a way that is no
        // wall is reported.
        let w = way(6, &[("barrier", "wall"), ("height", "2.5")], &[[-30.0, 70.0], [30.0, 70.0]]);
        let set = |id| [super::super::feature_file::WallHeight { way: id, height: 0.6 }];
        let (ws, _) = osm_walls(&[w.clone()], &t, &set(6));
        assert!(!ws.is_empty() && ws.iter().all(|wl| wl.top.iter().zip(&wl.foot).all(|(t, f)| (t - f - 0.6).abs() < 1e-9)));
        let (ws, rep) = osm_walls(&[w], &t, &set(7));
        assert!(ws.iter().all(|wl| wl.top.iter().zip(&wl.foot).all(|(t, f)| (t - f - 2.5).abs() < 1e-9)));
        assert!(rep.iter().any(|l| l.contains("no such wall")));
    }

    #[test]
    fn landcover_rasterises_polygons_but_keeps_sea_and_paved() {
        let mut cg = CoverGrid::dense(0.0, 0.0, 4.0, 20, 20, vec![Cover::Scrub as u8; 400]);
        cg.set(5, 5, Cover::Sea);
        cg.set(6, 6, Cover::Paved);
        let orchard = way(1, &[("landuse", "orchard")], &ring(&[[0.0, 0.0], [40.0, 0.0], [40.0, 40.0], [0.0, 40.0]]));
        // A smaller wetland inside the orchard wins; reef is ignored; open ways are ignored.
        let wet = way(2, &[("natural", "wetland")], &ring(&[[8.0, 8.0], [16.0, 8.0], [16.0, 16.0], [8.0, 16.0]]));
        let reef = way(3, &[("natural", "reef")], &ring(&[[40.0, 40.0], [80.0, 40.0], [80.0, 80.0]]));
        let open = way(4, &[("landuse", "grass")], &[[40.0, 0.0], [80.0, 0.0], [80.0, 40.0]]);
        let rep = landcover(&[orchard, wet, reef, open], &mut cg);
        assert_eq!(cg.class(5, 5), Some(Cover::Sea));
        assert_eq!(cg.class(6, 6), Some(Cover::Paved));
        assert_eq!(cg.at(2.0, 2.0), Cover::Orchard);
        assert_eq!(cg.at(10.0, 10.0), Cover::Wetland);
        assert_eq!(cg.at(14.0, 14.0), Cover::Wetland);
        assert_eq!(cg.at(50.0, 2.0), Cover::Scrub);
        assert_eq!(cg.at(70.0, 50.0), Cover::Scrub);
        // 100 orchard cells minus the 4 wetland cells, sea and paved.
        assert!(rep[0].contains("Orchard 94") && rep[0].contains("Wetland 4"), "{}", rep[0]);
    }

    #[test]
    fn orchards_grow_in_rows_and_reeds_in_wetland() {
        let mut s = scene();
        let orchard = way(1, &[("landuse", "orchard")], &ring(&[[20.0, -80.0], [80.0, -80.0], [80.0, -30.0], [20.0, -30.0]]));
        let wet = way(2, &[("natural", "wetland")], &ring(&[[-80.0, -80.0], [-32.0, -80.0], [-32.0, -32.0], [-80.0, -32.0]]));
        let sand = way(3, &[("natural", "beach")], &ring(&[[-80.0, 32.0], [-32.0, 32.0], [-32.0, 80.0], [-80.0, 80.0]]));
        let row = way(4, &[("natural", "tree_row")], &[[20.0, 30.0], [80.0, 30.0]]);
        let ways = [orchard, wet, sand, row];
        landcover(&ways, &mut s.cover);
        let t = SceneTerrain::new(&s);
        let near: Vec<P2> = (0..200).map(|i| [-100.0 + i as f64, 0.0]).collect();
        let (trees, rep) = trees(&t, &s.cover, &ways, &near, 500.0, &[], &[], &[], None);
        let orch: Vec<&Tree> = trees.iter().filter(|t| t.kind == 4).collect();
        // 60 x 50 m at 5 x 5.5 m: about 100 trees, all inside, 3-4.5 m.
        assert!(orch.len() > 80 && orch.len() < 130, "{} orchard trees; {rep:?}", orch.len());
        assert!(orch.iter().all(|t| t.p[0] > 20.0 && t.p[0] < 80.0 && t.p[2] > -80.0 && t.p[2] < -30.0));
        assert!(orch.iter().all(|t| t.height >= 3.0 && t.height <= 4.5));
        // Rows: the Z coordinates cluster on a 5.5 m pitch.
        let z0 = orch[0].p[2] as f64;
        assert!(orch.iter().all(|t| {
            let f = ((t.p[2] as f64 - z0) / 5.5).rem_euclid(1.0);
            !(0.1..=0.9).contains(&f)
        }));
        assert!(trees.iter().filter(|t| t.kind == 5).count() > 30, "reeds");
        assert!(trees.iter().filter(|t| t.kind == 5).all(|t| t.p[0] < -32.0 && t.p[2] < -32.0));
        assert!(!trees.iter().any(|t| t.p[0] > -80.0 && t.p[0] < -32.0 && t.p[2] > 32.0 && t.p[2] < 80.0), "nothing on the beach");
        let row_trees = trees.iter().filter(|t| (t.p[2] - 30.0).abs() < 0.01).count();
        assert!((9..=11).contains(&row_trees), "tree row: {row_trees}");
        // Nothing on or next to a formation.
        assert!(trees.iter().all(|tr| t.formation_gap(tr.p[0] as f64, tr.p[2] as f64) > 2.9));
    }

    #[test]
    fn stop_sign_on_a_side_road_faces_traffic_heading_to_the_main_road() {
        let s = scene();
        let t = SceneTerrain::new(&s);
        // Stop node on the side road's centre line 12 m from the main road.
        let stop = Node { id: 1, tags: vec![("highway".into(), "stop".into())], p: [0.0, 12.0] };
        let (ps, rep) = props(&[stop], &[], &[], &t, &|_| true);
        assert_eq!(ps.len(), 1, "{rep:?}");
        let p = &ps[0];
        // Traffic heads north (-Z) towards the main road: the sign faces south (+Z), and
        // stands on that traffic's right (east, +X), just outside the side road.
        let f = dir_of(p.yaw);
        assert!(f[1] > 0.99, "faces {f:?}");
        assert!(p.p[0] > 3.9 && p.p[0] < 5.0, "x {}", p.p[0]);
        assert!(t.formation_gap(p.p[0], p.p[2]) > 0.2);
        assert!((p.p[1] - 10.0).abs() < 0.1);
        let tr = faced_traffic(p);
        assert!(tr[1] < -0.99);

        // A give-way on a minor (OSM) road joining from the north at x = 30.
        let minor = way(7, &[("highway", "unclassified")], &[[30.0, -60.0], [30.0, -20.0], [30.0, -7.0]]);
        let gw = Node { id: 2, tags: vec![("highway".into(), "give_way".into())], p: [30.0, -7.0] };
        let (ps, rep) = props(&[gw], &[minor.clone()], &[minor.pts.clone()], &t, &|_| true);
        assert_eq!(ps.len(), 1, "{rep:?}");
        let f = dir_of(ps[0].yaw);
        // Traffic heads south (+Z): the sign faces north and stands on the west side.
        assert!(f[1] < -0.99, "faces {f:?} {rep:?}");
        assert!(ps[0].p[0] < 30.0 && ps[0].p[2] < -4.0, "{:?}", ps[0].p);

        // direction=forward on the same way: as the way runs (south), same answer;
        // backward: faces south.
        let fw = Node { id: 3, tags: vec![("highway".into(), "give_way".into()), ("direction".into(), "backward".into())], p: [30.0, -20.0] };
        let (ps, _) = props(&[fw], &[minor.clone()], &[minor.pts.clone()], &t, &|_| true);
        assert!(dir_of(ps[0].yaw)[1] > 0.99);
        // The same give-way on a link the scene does not draw: skipped.
        let gw2 = Node { id: 6, tags: vec![("highway".into(), "give_way".into())], p: [30.0, -7.0] };
        let (ps, rep) = props(&[gw2], &[minor], &[], &t, &|_| true);
        assert!(ps.is_empty() && rep[1].contains("skipped"), "{rep:?}");

        // Compass bearing 270 (traffic heading west) on the main road: faces east, on the
        // north verge (traffic's right).
        let sl = Node { id: 4, tags: vec![("traffic_sign".into(), "maxspeed".into()), ("maxspeed".into(), "80".into()), ("direction".into(), "270".into())], p: [-50.0, 1.0] };
        let (ps, _) = props(&[sl], &[], &[], &t, &|_| true);
        assert_eq!(ps[0].kind, prop::SPEED_LIMIT);
        assert_eq!(ps[0].value, 80.0);
        assert!(dir_of(ps[0].yaw)[0] > 0.99);
        assert!(ps[0].p[2] < -4.0 && ps[0].p[2] > -5.0, "{:?}", ps[0].p);

        // Milestone south of the main road: on the south verge, facing north across it.
        let ms = Node { id: 5, tags: vec![("distance".into(), "165".into()), ("highway".into(), "milestone".into())], p: [-40.0, 2.5] };
        let (ps, _) = props(&[ms], &[], &[], &t, &|_| true);
        assert_eq!(ps[0].value, 165.0);
        assert!(ps[0].p[2] > 4.0, "{:?}", ps[0].p);
        assert!(dir_of(ps[0].yaw)[1] < -0.99);
    }

    fn node(id: u64, tags: &[(&str, &str)], p: P2) -> Node {
        Node { id, tags: tags.iter().map(|(k, v)| (k.to_string(), v.to_string())).collect(), p }
    }

    #[test]
    fn zebra_across_the_road_reads_as_paint() {
        let mut sc = scene();
        let t = SceneTerrain::new(&sc);
        let (z, _) = zebras(&[node(1, &[("highway", "crossing"), ("crossing", "zebra")], [-40.0, 1.0]), node(2, &[("highway", "crossing"), ("crossing", "unmarked")], [40.0, 0.0])], &[], &t);
        assert_eq!(z.len(), 1);
        let zb = z[0].clone();
        assert_eq!(zb.kind, crate::format::paint::ZEBRA);
        // Across the road (along Z) at x = -40, within the edge lines, whole bars.
        assert!(zb.pts.iter().all(|q| (q[0] + 40.0).abs() < 1e-6 && q[1].abs() < 3.5), "{:?}", zb.pts);
        let len = line::dist(zb.pts[0], zb.pts[1]);
        assert!(((len + ZEBRA_PERIOD - ZEBRA_BAR) / ZEBRA_PERIOD).fract().abs() < 1e-6, "{len}");
        assert_eq!(zb.width, ZEBRA_DEPTH);
        sc.paint = z;
        let t = SceneTerrain::new(&sc);
        let u = [(zb.pts[1][0] - zb.pts[0][0]) / len, (zb.pts[1][1] - zb.pts[0][1]) / len];
        let at = |a: f64, dx: f64| t.surface(zb.pts[0][0] + a * u[0] + dx, zb.pts[0][1] + a * u[1]).0;
        assert_eq!(at(0.25, 0.0), crate::terrain::Surface::Paint);
        assert_eq!(at(0.25, 1.4), crate::terrain::Surface::Paint);
        assert_eq!(at(0.75, 0.0), crate::terrain::Surface::Asphalt);
        assert_eq!(at(1.25, 1.6), crate::terrain::Surface::Asphalt);
    }

    #[test]
    fn town_and_speed_signs_at_the_town_limit() {
        let sc = scene();
        let t = SceneTerrain::new(&sc);
        // Town limit at x = -30 (s = 60), the village east of it.
        let nodes = [node(1, &[("traffic_sign", "city_limit"), ("name", "Borgo")], [-30.0, 5.0]), node(2, &[("place", "village"), ("name", "Borgo")], [60.0, 40.0])];
        let (lim, _) = city_limits(&nodes, &t, &[]);
        assert_eq!(lim.len(), 1);
        assert_eq!(lim[0].road, 0);
        assert!((lim[0].s - 60.0).abs() < 1.0 && lim[0].inward > 0.0, "{:?}", lim[0]);
        assert!(!built_up(&lim, 0, 40.0) && built_up(&lim, 0, 80.0));
        let mut places = Vec::new();
        let (signs, _) = town_signs(&lim, &t, &|_| true, &mut places);
        assert_eq!(places.len(), 1);
        assert_eq!(signs.len(), 2);
        let entry = signs.iter().find(|p| p.kind == prop::TOWN_IN).unwrap();
        let end = signs.iter().find(|p| p.kind == prop::TOWN_OUT).unwrap();
        assert_eq!(entry.value, 0.0);
        // Entry: for the traffic heading +X, on its right (+Z), facing -X; end: the other way.
        assert!(entry.p[2] > 3.5 && faced_traffic(entry)[0] > 0.99, "{entry:?}");
        // With a wall along the verge there it stands before the wall; with no clear spot
        // within reach it stays where it was.
        let (past, _) = town_signs(&lim, &t, &|p| p[0] < -40.0 || p[1] < 0.0, &mut places);
        assert!((-42.0..-40.0).contains(&past[0].p[0]) && past[1] == signs[1], "{past:?}");
        assert_eq!(town_signs(&lim, &t, &|_| false, &mut places).0, signs);
        assert_eq!(town_signs(&lim, &t, &|p| p[0] < -50.0 || p[1] < 0.0, &mut places).0, signs, "too far");
        assert!(end.p[2] < -3.5 && faced_traffic(end)[0] < -0.99, "{end:?}");
        let (sp, _) = speed_signs(&t, &|_| true, &sc.roads, &[], &lim);
        assert_eq!(sp.len(), 2, "{sp:?}");
        let into = sp.iter().find(|p| faced_traffic(p)[0] > 0.99).unwrap();
        let out = sp.iter().find(|p| faced_traffic(p)[0] < -0.99).unwrap();
        assert_eq!((into.value, out.value), (URBAN_KMH as f32, RURAL_KMH as f32));
        assert!(into.p[0] > -30.0 && out.p[0] < -30.0);
        assert!(into.p[2] > 3.5 && out.p[2] < -3.5);
        // An OSM maxspeed on the road's own way wins.
        let mut sc2 = scene();
        sc2.roads[0].osm = vec![7];
        let t2 = SceneTerrain::new(&sc2);
        let w = way(7, &[("highway", "primary"), ("maxspeed", "70")], &[[-90.0, 0.0], [0.0, 0.0]]);
        let w2 = way(8, &[("highway", "primary")], &[[0.0, 0.0], [90.0, 0.0]]);
        sc2.roads[0].osm = vec![7, 8];
        let (sp, _) = speed_signs(&t2, &|_| true, &sc2.roads, &[w, w2], &[]);
        let vals: Vec<f32> = sp.iter().map(|p| p.value).collect();
        assert!(vals.contains(&90.0) && vals.contains(&70.0), "{vals:?}");
    }

    #[test]
    fn pavement_where_houses_line_the_road() {
        let sc = scene();
        let t = SceneTerrain::new(&sc);
        // Houses 2-3 m off the right (+Z) asphalt edge from x = -80 to -20.
        let houses: Vec<Building> = (0..6)
            .map(|k| {
                let x = -80.0 + 10.0 * k as f64;
                building_shape(&way(100 + k, &[("building", "yes")], &ring(&[[x, 6.0], [x, 13.0], [x + 8.0, 13.0], [x + 8.0, 6.0]]))).unwrap()
            })
            .collect();
        let (pv, _) = pavements(&t, &[], &houses, &[]);
        assert_eq!(pv.len(), 1, "{pv:?}");
        let k = &pv[0];
        assert_eq!(k.kind, wall::KERB);
        assert!(k.pts.iter().all(|q| (q[1] - (3.5 + 0.5 * PAVEMENT_W)).abs() < 1e-6), "right side, from the asphalt edge");
        assert!(line::length(&k.pts) >= 30.0);
        assert!(k.pts.iter().all(|q| q[0] > -92.0 && q[0] < -10.0));
        assert!(k.top.iter().all(|y| (y - (10.0 + KERB_H)).abs() < 0.02), "{:?}", &k.top[..3]);
        // The side road's mouth at x = 0 breaks nothing here; no pavement on the left.
        assert!(pv.iter().all(|w| w.pts.iter().all(|q| q[1] > 0.0)));
    }
}


/// Houses lining the roads of a drivable area stand at the road's level: the lidar's bare
/// earth under and in front of them (interpolated across the removed houses, it runs up the
/// slope from the road's edge to the hill behind) is cut down to just under the road's edge
/// level under the footprint (grown by 1 m) and in the strip between it and the road (up to
/// `STRIP`), by at most `CUT_MAX`; the house hides the cut behind it (run before the junction
/// patches, which bake the ground round them). Returns a report line.
pub fn seat_buildings(grid: &mut crate::format::Grid, t: &SceneTerrain, ways: &[Way], in_area: &dyn Fn(P2) -> bool) -> String {
    const CUT_MAX: f64 = 4.0;
    const STRIP: f64 = 6.5;
    let mut target: std::collections::HashMap<(usize, usize), f64> = std::collections::HashMap::new();
    let mut seated = 0;
    let mut houses: Vec<(Vec<P2>, [f64; 4], f64)> = Vec::new();
    let cell = grid.fine.cell;
    for w in ways {
        let Some(b) = building_shape(w) else { continue };
        if !b.pts.iter().any(|p| in_area(*p)) {
            continue;
        }
        // The road's edge level in front of it (the lowest of the edges within the strip).
        let mut front = f64::INFINITY;
        for p in footprint_samples(&b.pts) {
            for h in t.hits(p[0], p[1]).into_iter().flatten() {
                if h.beyond > 0.0 || h.gap != u16::MAX {
                    continue;
                }
                let f = h.lat.formation(h.d);
                let u = h.d.abs() - f;
                if !(-0.5..=STRIP).contains(&u) {
                    continue;
                }
                front = front.min(t.road_point(h.road, h.s, h.d.signum() * f).2);
            }
        }
        if !front.is_finite() {
            continue;
        }
        let dpoly = |q: P2| {
            if inside(&b.pts, q) {
                return 0.0;
            }
            (0..b.pts.len()).map(|e| seg_dist(b.pts[e], b.pts[(e + 1) % b.pts.len()], q)).fold(f64::INFINITY, f64::min)
        };
        let bb = b.pts.iter().fold([f64::INFINITY, f64::NEG_INFINITY, f64::INFINITY, f64::NEG_INFINITY], |a, p| [a[0].min(p[0]), a[1].max(p[0]), a[2].min(p[1]), a[3].max(p[1])]);
        let (x0, z0) = (grid.fine.x0, grid.fine.z0);
        let i0 = (((bb[0] - STRIP - x0) / cell).floor().max(0.0)) as usize;
        let i1 = (((bb[1] + STRIP - x0) / cell).ceil().max(0.0)) as usize;
        let k0 = (((bb[2] - STRIP - z0) / cell).floor().max(0.0)) as usize;
        let k1 = (((bb[3] + STRIP - z0) / cell).ceil().max(0.0)) as usize;
        let mut any = false;
        for i in i0..=i1.min(grid.fine.nx - 1) {
            for k in k0..=k1.min(grid.fine.nz - 1) {
                let q = [x0 + i as f64 * cell, z0 + k as f64 * cell];
                let dp = dpoly(q);
                // Under the house, or between it and the road (nearer the road than the
                // house is far, by a metre).
                let fg = t.formation_gap(q[0], q[1]);
                if !(dp <= 1.0 || (dp <= STRIP && fg.is_finite() && fg >= 0.0 && fg <= STRIP - dp + 1.0)) {
                    continue;
                }
                let e = target.entry((i, k)).or_insert(f64::INFINITY);
                *e = e.min(front - 0.1);
                any = true;
            }
        }
        seated += any as usize;
        if any {
            houses.push((b.pts.clone(), bb, front));
        }
    }
    // The gaps under GAP_MAX between two seated houses (a node nearer the two than GAP_MAX
    // together, up to 18 m from a road's edge): the lower of their road levels, so no bank
    // of ground bulges between two house fronts onto the pavement.
    const GAP_MAX: f64 = 6.0;
    let mut gaps = 0usize;
    let bin = |x: f64, z: f64| ((x / 32.0).floor() as i64, (z / 32.0).floor() as i64);
    let mut bins: std::collections::HashMap<(i64, i64), Vec<usize>> = std::collections::HashMap::new();
    for (hi, h) in houses.iter().enumerate() {
        let (a, b) = (bin(h.1[0] - GAP_MAX, h.1[2] - GAP_MAX), bin(h.1[1] + GAP_MAX, h.1[3] + GAP_MAX));
        for x in a.0..=b.0 {
            for z in a.1..=b.1 {
                bins.entry((x, z)).or_default().push(hi);
            }
        }
    }
    let dist_to = |pts: &[P2], q: P2| {
        if inside(pts, q) {
            0.0
        } else {
            (0..pts.len()).map(|e| seg_dist(pts[e], pts[(e + 1) % pts.len()], q)).fold(f64::INFINITY, f64::min)
        }
    };
    let (x0, z0) = (grid.fine.x0, grid.fine.z0);
    for (ha, a) in houses.iter().enumerate() {
        let bb = a.1;
        let i0 = (((bb[0] - GAP_MAX - x0) / cell).floor().max(0.0)) as usize;
        let i1 = (((bb[1] + GAP_MAX - x0) / cell).ceil().max(0.0)) as usize;
        let k0 = (((bb[2] - GAP_MAX - z0) / cell).floor().max(0.0)) as usize;
        let k1 = (((bb[3] + GAP_MAX - z0) / cell).ceil().max(0.0)) as usize;
        for i in i0..=i1.min(grid.fine.nx - 1) {
            for k in k0..=k1.min(grid.fine.nz - 1) {
                let q = [x0 + i as f64 * cell, z0 + k as f64 * cell];
                let da = dist_to(&a.0, q);
                if da <= 0.0 || da >= GAP_MAX {
                    continue;
                }
                let Some(near) = bins.get(&bin(q[0], q[1])) else { continue };
                let other = near.iter().filter(|&&hb| hb != ha).map(|&hb| (dist_to(&houses[hb].0, q), houses[hb].2)).filter(|(db, _)| *db > 0.0 && da + db < GAP_MAX).fold(None::<f64>, |m, (_, f)| Some(m.map_or(f, |m| m.min(f))));
                let Some(fb) = other else { continue };
                let fg = t.formation_gap(q[0], q[1]);
                if !(fg.is_finite() && (0.0..=18.0).contains(&fg)) {
                    continue;
                }
                let e = target.entry((i, k)).or_insert(f64::INFINITY);
                let y = a.2.min(fb) - 0.1;
                if y < *e {
                    *e = y;
                    gaps += 1;
                }
            }
        }
    }
    let (mut n, mut worst) = (0usize, 0.0f64);
    for ((i, k), y) in target {
        let h = grid.fine.get(i, k) as f64;
        if h.is_finite() && h > y {
            let v = y.max(h - CUT_MAX);
            worst = worst.max(h - v);
            grid.fine.set(i, k, v as f32);
            n += 1;
        }
    }
    format!("houses seated at the level of the road in front of them: {seated} (and {gaps} ground nodes in gaps under {GAP_MAX} m between two of them); {n} ground nodes cut down (by up to {worst:.1} m, at most {CUT_MAX} m)")
}

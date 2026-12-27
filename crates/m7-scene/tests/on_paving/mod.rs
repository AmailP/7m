//! What stands on the paving of a scene's roads and junctions, worked out from the scene alone.

use m7_scene::format::{scenery, wall, Scene};
use m7_scene::terrain::SceneTerrain;
use std::collections::HashMap;

pub type P2 = [f64; 2];

/// A place where a wall's or a rail's body stands on paving.
#[derive(Clone, Copy, Debug)]
#[allow(dead_code)]
pub struct Stands {
    pub at: P2,
    /// `wall::*`; a guard rail: [`RAIL`].
    pub kind: u8,
    pub thick: f64,
    /// How far in from the paving's edge it reaches, and how long the piece is [m].
    pub deep: f64,
    pub long: f64,
    /// The road; `None`: a junction's or a square's paving.
    pub road: Option<usize>,
}

pub const RAIL: u8 = 100;

#[allow(dead_code)]
/// Every quarter metre of the scene's walls and rails that stands more than 6 cm inside paving at
/// a car's height over it.
pub fn standing(s: &Scene) -> Vec<Stands> {
    const CELL: f64 = 16.0;
    let cell = |p: P2| ((p[0] / CELL).floor() as i32, (p[1] / CELL).floor() as i32);
    // (the roads' paving between each two points)
    let mut near: HashMap<(i32, i32), Vec<(usize, usize)>> = HashMap::new();
    for (r, road) in s.roads.iter().enumerate() {
        for (i, w) in road.samples.windows(2).enumerate() {
            let c = cell([0, 1].map(|d| 0.5 * (w[0].p[d] + w[1].p[d])));
            (-1..=1).flat_map(|a| (-1..=1).map(move |b| (c.0 + a, c.1 + b))).for_each(|c| near.entry(c).or_default().push((r, i)));
        }
    }
    let mut patches: HashMap<(i32, i32), Vec<usize>> = HashMap::new();
    for (n, p) in s.patches.iter().enumerate() {
        let (lo, hi) = (cell([p.x0, p.z0]), cell([p.x0 + (p.nx - 1) as f64 * p.cell, p.z0 + (p.nz - 1) as f64 * p.cell]));
        (lo.0..=hi.0).flat_map(|a| (lo.1..=hi.1).map(move |b| (a, b))).for_each(|c| patches.entry(c).or_default().push(n));
    }
    let mut out = Vec::new();
    let mut piece = |a: P2, b: P2, y: [[f64; 2]; 2], kind: u8, thick: f64| {
        let long = (a[0] - b[0]).hypot(a[1] - b[1]);
        let n = (long / 0.25).ceil().max(1.0) as usize;
        for k in 0..n {
            let f = (k as f64 + 0.5) / n as f64;
            let p = [0, 1].map(|d| a[d] + f * (b[d] - a[d]));
            let y = [0, 1].map(|d| y[0][d] + f * (y[1][d] - y[0][d]));
            let level = |road: f64| y[1] > road + 0.16 && y[0] < road + 1.3;
            let mut most: Option<(f64, Option<usize>)> = None;
            let mut found = |deep: f64, road: f64, who: Option<usize>| {
                if deep > 0.06 && level(road) && most.is_none_or(|m| deep > m.0) {
                    most = Some((deep, who));
                }
            };
            for &(r, i) in near.get(&cell(p)).into_iter().flatten() {
                let (a, b) = (&s.roads[r].samples[i], &s.roads[r].samples[i + 1]);
                let from = |q: P2, n: P2| ((p[0] - q[0]) * n[0] + (p[1] - q[1]) * n[1], (p[1] - q[1]) * n[0] - (p[0] - q[0]) * n[1]);
                let ((d0, u), (d1, v)) = (from(a.p, a.n), from(b.p, b.n));
                if u * v <= 0.0 && (u - v).abs() > 1e-9 {
                    let mix = |a: f64, b: f64| a + u / (u - v) * (b - a);
                    let (d, k) = (mix(d0, d1), (d0 >= 0.0) as usize);
                    found(mix(a.hw[k], b.hw[k]) + 0.5 * thick - d.abs(), mix(a.y, b.y) - a.crown * d.abs() + a.slope * d, Some(r));
                }
            }
            for &n in patches.get(&cell(p)).into_iter().flatten() {
                let t = &s.patches[n];
                // (`within` are the junction's rectangles, wider than the piece)
                let on = |a: f64, from: f64, n: usize| (from..from + (n - 1) as f64 * t.cell).contains(&a);
                if on(p[0], t.x0, t.nx) && on(p[1], t.z0, t.nz) && t.within.iter().any(|b| (b[0]..=b[1]).contains(&p[0]) && (b[2]..=b[3]).contains(&p[1])) {
                    found(0.5 * thick - t.sample(&t.sdf, p[0], p[1]), t.sample(&t.h, p[0], p[1]), None);
                }
            }
            out.extend(most.map(|(deep, road)| Stands { at: p, kind, thick, deep, long: long / n as f64, road }));
        }
    };
    for w in s.walls.iter().filter(|w| w.kind != wall::KERB) {
        (1..w.pts.len()).for_each(|i| piece(w.pts[i - 1], w.pts[i], [i - 1, i].map(|i| [w.foot[i], w.top[i]]), w.kind, w.thick));
    }
    for w in s.rails.iter().flat_map(|l| l.pts.windows(2)) {
        piece([w[0][0], w[0][2]], [w[1][0], w[1][2]], [w[0], w[1]].map(|p| [p[1] + 0.4, p[1] + 0.8]), RAIL, 0.24);
    }
    out
}

/// The places where a railway's line crosses a road and neither is on a bridge or in a tunnel:
/// road, the place, and whether the scene's ground knows it as a level crossing; the largest step
/// a wheel meets in 10 cm along the road there [m].
#[allow(dead_code)]
pub fn crossings(s: &Scene, t: &SceneTerrain) -> Vec<(usize, P2, bool, f64)> {
    let mut out = Vec::new();
    let off = |r: usize, at: f64| s.structures.iter().any(|q| q.road as usize == r && (q.s[0]..=q.s[1]).contains(&at));
    let decks: Vec<&[[f64; 3]]> = s.scenery.iter().filter(|q| matches!(q.kind, scenery::RAIL_GIRDER | scenery::RAIL_ARCH)).map(|q| &q.pts[..]).collect();
    // (on a bridge over the road, which may go on past the map's: no crossing)
    let bridged = |p: P2| {
        decks.iter().flat_map(|d| d.windows(2)).any(|w| {
            let u = [w[1][0] - w[0][0], w[1][2] - w[0][2]];
            let f = (((p[0] - w[0][0]) * u[0] + (p[1] - w[0][2]) * u[1]) / (u[0] * u[0] + u[1] * u[1]).max(1e-9)).clamp(0.0, 1.0);
            (p[0] - w[0][0] - f * u[0]).hypot(p[1] - w[0][2] - f * u[1]) < 1.0
        })
    };
    for l in &s.railway {
        for (r, road) in s.roads.iter().enumerate() {
            for (w, q) in l.pts.windows(2).flat_map(|w| road.samples.windows(2).map(move |q| (w, q))) {
                let (a, u) = ([w[0][0], w[0][2]], [w[1][0] - w[0][0], w[1][2] - w[0][2]]);
                let (b, v) = (q[0].p, [q[1].p[0] - q[0].p[0], q[1].p[1] - q[0].p[1]]);
                let (det, e) = (v[0] * u[1] - v[1] * u[0], [b[0] - a[0], b[1] - a[1]]);
                let (f, g) = ((v[0] * e[1] - v[1] * e[0]) / det, (u[0] * e[1] - u[1] * e[0]) / det);
                if det.abs() < 1e-9 || !(0.0..1.0).contains(&f) || !(0.0..1.0).contains(&g) || off(r, q[0].s) {
                    continue;
                }
                let p = [b[0] + g * v[0], b[1] + g * v[1]];
                if bridged(p) {
                    continue;
                }
                let known = t.crossings().iter().any(|c| c.road == r && (c.centre[0] - p[0]).hypot(c.centre[1] - p[1]) < 6.0);
                let step = |d: f64| {
                    let y = |k: i32| {
                        let ([x, z], _, y) = t.road_point(r, q[0].s + 0.1 * k as f64, d);
                        t.level_height(x, z, y + 0.7)
                    };
                    (-60..60).map(|k| (y(k + 1) - y(k)).abs()).fold(0.0, f64::max)
                };
                out.push((r, p, known, step(-0.75).max(step(0.75))));
            }
        }
    }
    out
}

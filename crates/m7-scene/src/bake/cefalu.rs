//! Cefalù's own pieces the map does not hold: the cathedral terrace's stair, railing and
//! palms. Their places come from the terrace's OSM ring (way 316419981) and the lidar
//! ground; what stands where (the stair on the north half of the terrace's west face, the
//! railing along its front, the palms) from public photos and aerial pictures, look
//! references only, placed by eye within a few metres. Nothing is built where the
//! terrain does not reach (a region bake elsewhere).

use super::line::P2;
use crate::format::{wall, Tree, Wall};
use crate::SceneTerrain;

/// The terrace's west edge, north and south ends (OSM way 316419981: UTM (414253.2,
/// 4210709.3) and (414248.5, 4210676.5), in the local frame).
const EDGE_N: P2 = [-9997.6, -2323.8];
const EDGE_S: P2 = [-10002.3, -2291.0];
/// The stair takes the edge's north half, its last metre at either end left to the wall
/// (photos: a broad flight on the left of the front seen from the square).
const STAIR_FROM: f64 = 1.0;
const STAIR_TO: f64 = 16.0;
/// Riser and tread [m] (estimates: an outdoor flight of shallow steps, from the photo's
/// count of about 25 steps over the 3.7 m the lidar shows between square and terrace).
const RISE: f64 = 0.15;
const TREAD: f64 = 0.35;
/// The railing over the terrace's front [m] (estimate), and the opening at the stair's
/// head (photo: gates in the middle of the flight).
const RAIL_H: f64 = 1.0;
const GATE: f64 = 4.0;
/// Palms (`Tree` kind 8): on the terrace in front of the porch and of the south tower, and
/// in the square's south-east part (photos; heights estimated from the façade behind).
const PALMS: [(P2, f64); 3] = [([-9984.0, -2305.0], 11.0), ([-9984.0, -2292.0], 9.0), ([-10022.0, -2296.0], 13.0)];

fn at_d(p: P2, n: [f64; 2], d: f64) -> P2 {
    [p[0] + d * n[0], p[1] + d * n[1]]
}

/// The stair, the terrace's face, the railing and the palms. Returns the walls, the trees and
/// a line for the report (none outside the terrain: the scenes that do not reach Cefalù
/// keep their bytes).
pub fn duomo_terrace(t: &SceneTerrain) -> (Vec<Wall>, Vec<Tree>, String) {
    let g = t.grid();
    let reach = |p: P2| p[0] > g.x0 + 20.0 && p[0] < g.x_max() - 20.0 && p[1] > g.z0 + 20.0 && p[1] < g.z_max() - 20.0;
    if !reach(EDGE_N) || !reach(EDGE_S) {
        return (vec![], vec![], String::new());
    }
    let len = (EDGE_S[0] - EDGE_N[0]).hypot(EDGE_S[1] - EDGE_N[1]);
    let e = [(EDGE_S[0] - EDGE_N[0]) / len, (EDGE_S[1] - EDGE_N[1]) / len];
    // (outward, towards the square: west)
    let mut n = [e[1], -e[0]];
    if n[0] > 0.0 {
        n = [-n[0], -n[1]];
    }
    let at = |u: f64, d: f64| [EDGE_N[0] + u * e[0] + d * n[0], EDGE_N[1] + u * e[1] + d * n[1]];
    let ground = |p: P2| t.ground_at(p[0], p[1]);
    // The terrace's level at the stair's head: the median ground 1.5 m inside the edge.
    let mut inside: Vec<f64> = (0..=15).map(|k| ground(at(STAIR_FROM + (STAIR_TO - STAIR_FROM) * k as f64 / 15.0, -1.5))).collect();
    inside.sort_by(|a, b| a.total_cmp(b));
    let top = inside[inside.len() / 2];
    // Down from the head one tread at a time until a step's top meets the ground outside.
    let mut walls = Vec::new();
    let mut k = 0;
    loop {
        let y = top - k as f64 * RISE;
        let d = (k as f64 + 0.5) * TREAD;
        let (a, b) = (at(STAIR_FROM, d), at(STAIR_TO, d));
        let low = ground(a).min(ground(b)).min(ground(at(0.5 * (STAIR_FROM + STAIR_TO), d)));
        if y < low + 0.5 * RISE || k > 60 {
            break;
        }
        walls.push(Wall { pts: vec![a, b], foot: vec![low - 0.1; 2], top: vec![y; 2], thick: TREAD, kind: wall::FREE });
        k += 1;
    }
    let steps = walls.len();
    // The terrace's face beyond the stair (photo: a plastered retaining wall on the right
    // of the front), from the ground outside it to the terrace's level, and the railing
    // along the whole front at that level, open at the gates.
    let m = ((len - STAIR_TO) / 2.0).ceil().max(1.0) as usize;
    let face: Vec<P2> = (0..=m).map(|i| at(STAIR_TO + (len - STAIR_TO) * i as f64 / m as f64, 0.25)).collect();
    let foot: Vec<f64> = face.iter().map(|&p| ground(at_d(p, n, 0.5)).min(top) - 0.1).collect();
    walls.push(Wall { top: vec![top; face.len()], foot, pts: face, thick: 0.5, kind: wall::FREE });
    let mid = 0.5 * (STAIR_FROM + STAIR_TO);
    for (u0, u1) in [(0.0, mid - 0.5 * GATE), (mid + 0.5 * GATE, len)] {
        let m = ((u1 - u0) / 2.0).ceil().max(1.0) as usize;
        let pts: Vec<P2> = (0..=m).map(|i| at(u0 + (u1 - u0) * i as f64 / m as f64, 0.1)).collect();
        walls.push(Wall { foot: vec![top; pts.len()], top: vec![top + RAIL_H; pts.len()], pts, thick: 0.06, kind: wall::RAILING });
    }
    let trees: Vec<Tree> = PALMS.iter().map(|&(p, h)| Tree { p: [p[0] as f32, ground(p) as f32, p[1] as f32], height: h as f32, kind: 8 }).collect();
    let msg = format!(
        "Cefalù cathedral terrace: a stair of {steps} steps of {RISE} m (estimate) from the terrace ({top:.2} m) down to the square, {:.1} m wide, on the west face's north half; a railing along the front, open {GATE} m at the stair's head; {} palms",
        STAIR_TO - STAIR_FROM,
        trees.len()
    );
    (walls, trees, msg)
}

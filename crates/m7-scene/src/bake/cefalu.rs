//! Cefalù's own pieces the map does not hold: the cathedral terrace's stair, railing and
//! palms. Their places come from the terrace's OSM ring (way 316419981) and the lidar
//! ground and the mapped stair; what OSM leaves out (the stair's width, the railing along
//! the terrace's front, the palms) from public photos and aerial pictures, look references
//! only, placed by eye within a few metres. Nothing is built where the
//! terrain does not reach (a region bake elsewhere).

use super::line::P2;
use crate::format::{wall, Tree, Wall};
use crate::SceneTerrain;

/// The terrace's west edge, north and south ends (OSM way 316419981: UTM (414253.2,
/// 4210709.3) and (414248.5, 4210676.5), in the local frame).
const EDGE_N: P2 = [-9997.6, -2323.8];
const EDGE_S: P2 = [-10002.3, -2291.0];
/// The stair (OSM: steps 425988644, 18 steps, from its foot in the square, then footway
/// 1212882693 with 5 steps and steps 1212882694 with 3 to the terrace's edge): its foot
/// and its head on the edge, and its step count. Its width is not mapped: 12 m (estimate,
/// from the photo from the square, the flight between the railing's statue posts).
const FOOT: P2 = [-10012.0, -2308.8];
const HEAD: P2 = [-9999.9, -2307.6];
const STEPS: usize = 18 + 5 + 3;
const STAIR_W: f64 = 12.0;
/// The railing over the terrace's front [m] (estimate), open over the stair's width.
const RAIL_H: f64 = 1.0;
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
    // (the stair's head along the edge)
    let u_head = (HEAD[0] - EDGE_N[0]) * e[0] + (HEAD[1] - EDGE_N[1]) * e[1];
    let (u0, u1) = (u_head - 0.5 * STAIR_W, u_head + 0.5 * STAIR_W);
    // The terrace's level: the median ground 1.5 m inside the edge along the stair's head.
    let mut inside: Vec<f64> = (0..=12).map(|k| ground(at(u0 + STAIR_W * k as f64 / 12.0, -1.5))).collect();
    inside.sort_by(|a, b| a.total_cmp(b));
    let top = inside[inside.len() / 2];
    // The flight from the head down to the foot: the mapped steps, each riser the lidar's rise
    // over their count, each tread the mapped run over it.
    let run = (HEAD[0] - FOOT[0]).hypot(HEAD[1] - FOOT[1]);
    let ax = [(FOOT[0] - HEAD[0]) / run, (FOOT[1] - HEAD[1]) / run];
    let side = [-ax[1], ax[0]];
    let bottom = ground(FOOT);
    let (rise, tread) = ((top - bottom) / STEPS as f64, run / STEPS as f64);
    // (Each tread at least 3 cm over the ground across it: the model's ground is the
    // lidar's, which smooths the flight into a ramp bulging over a straight line; a step
    // never higher than the one above it.)
    let mut walls = Vec::new();
    let mut above = top;
    let mut lifted = 0;
    for k in 0..STEPS {
        let d = (k as f64 + 0.5) * tread;
        let c = [HEAD[0] + d * ax[0], HEAD[1] + d * ax[1]];
        let (a, b) = (at_d(c, side, -0.5 * STAIR_W), at_d(c, side, 0.5 * STAIR_W));
        let across: Vec<f64> = (0..=12).map(|i| ground(at_d(a, side, STAIR_W * i as f64 / 12.0))).collect();
        let (low, high) = (across.iter().copied().fold(f64::INFINITY, f64::min), across.iter().copied().fold(f64::NEG_INFINITY, f64::max));
        let even = top - k as f64 * rise;
        let y = even.max(high + 0.03).min(above);
        lifted += (y > even + 1e-9) as usize;
        above = y;
        walls.push(Wall { pts: vec![a, b], foot: vec![low.min(bottom) - 0.1; 2], top: vec![y; 2], thick: tread, kind: wall::FREE });
    }
    // The terrace's face either side of the stair (photo: plastered retaining walls), from
    // the ground outside it to the terrace's level, and the railing along the front at that
    // level, open over the stair.
    for (f0, f1) in [(0.0, u0), (u1, len)] {
        let m = ((f1 - f0) / 2.0).ceil().max(1.0) as usize;
        let face: Vec<P2> = (0..=m).map(|i| at(f0 + (f1 - f0) * i as f64 / m as f64, 0.25)).collect();
        let foot: Vec<f64> = face.iter().map(|&p| ground(at_d(p, n, 0.5)).min(top) - 0.1).collect();
        walls.push(Wall { top: vec![top; face.len()], foot, pts: face, thick: 0.5, kind: wall::FREE });
        let rail: Vec<P2> = (0..=m).map(|i| at(f0 + (f1 - f0) * i as f64 / m as f64, -0.1)).collect();
        walls.push(Wall { foot: vec![top; rail.len()], top: vec![top + RAIL_H; rail.len()], pts: rail, thick: 0.06, kind: wall::RAILING });
    }
    let trees: Vec<Tree> = PALMS.iter().map(|&(p, h)| Tree { p: [p[0] as f32, ground(p) as f32, p[1] as f32], height: h as f32, kind: 8 }).collect();
    let msg = format!(
        "Cefalù cathedral terrace: the mapped stair, {STEPS} steps of {rise:.3} m and {tread:.2} m from the square ({bottom:.2} m) to the terrace ({top:.2} m), {STAIR_W} m wide (estimate), {lifted} of them raised to clear the lidar's ground; the terrace's face either side, a railing along the front; {} palms",
        trees.len()
    );
    (walls, trees, msg)
}

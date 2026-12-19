//! Cefalù's own pieces the map does not hold: the cathedral terrace's stair, railing and
//! palms, and the Lungomare's line of trees. Their places come from OSM (the terrace's ring,
//! way 316419981, its mapped stair, the Lungomare's walkways) and the lidar ground; what OSM
//! leaves out (the stair's width, the railing along the terrace's front, the palms, the
//! trees) from the orthophoto and public photos and aerial pictures, look references only,
//! placed by eye within a few metres. Nothing is built where the terrain does not reach (a
//! region bake elsewhere).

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
/// The terrace's south edge, west to east (the same ring: (414248.5, 4210676.5),
/// (414263.5, 4210674.4), (414277.7, 4210672.3)), over the lane at Via Passafiume's foot.
const SOUTH: [P2; 3] = [[-10002.3, -2291.0], [-9987.3, -2288.9], [-9973.1, -2286.8]];
/// The flight from the terrace's south edge down to the lane (OSM steps 1212882674, 5
/// steps, (414263.5, 4210674.4) to (414263.3, 4210672.9)), 2 m wide (estimate).
const LANE_HEAD: P2 = [-9987.3, -2288.9];
const LANE_FOOT: P2 = [-9987.5, -2287.4];
/// The flight from the square up to the lane (OSM steps 294867373, 5 steps, from
/// (414246.2, 4210673.5) on the square's ring towards Via Passafiume's end at (414255.9,
/// 4210669.4)): the steps at its foot, the rest a slope (photo from the square); 0.35 m
/// treads and 5 m wide (estimates, from the photo).
const UP_FOOT: P2 = [-10004.6, -2288.0];
const UP_TO: P2 = [-9994.9, -2284.0];
const UP_TREAD: f64 = 0.35;
const UP_W: f64 = 5.0;
/// The railing over the terrace's edges [m] (estimate), open over its stairs.
const RAIL_H: f64 = 1.0;
/// Palms (`Tree` kind 8): on the terrace in front of the porch and of the south tower, and
/// in the square's south-east part (photos; heights estimated from the façade behind).
const PALMS: [(P2, f64); 3] = [([-9984.0, -2305.0], 11.0), ([-9984.0, -2292.0], 9.0), ([-10022.0, -2296.0], 13.0)];

fn at_d(p: P2, n: [f64; 2], d: f64) -> P2 {
    [p[0] + d * n[0], p[1] + d * n[1]]
}

/// The z of the segment a-b at x.
fn lerp_z(a: P2, b: P2, x: f64) -> f64 {
    a[1] + (b[1] - a[1]) * (x - a[0]) / (b[0] - a[0])
}

/// A flight of `n` steps `width` wide from `head` (its top tread's level `top`) down to
/// `foot`, as stone blocks (`wall::FREE`, one per tread): each riser the ground's rise over
/// the count, each tread the run over it, and each tread at least 3 cm over the ground
/// across it (the model's ground is the lidar's, which smooths a flight into a ramp
/// bulging over a straight line), never higher than the one above it. Returns the blocks,
/// the even riser and tread and how many were raised.
fn flight(t: &SceneTerrain, head: P2, foot: P2, n: usize, width: f64, top: f64) -> (Vec<Wall>, f64, f64, usize) {
    let ground = |p: P2| t.ground_at(p[0], p[1]);
    let run = (head[0] - foot[0]).hypot(head[1] - foot[1]);
    let ax = [(foot[0] - head[0]) / run, (foot[1] - head[1]) / run];
    let side = [-ax[1], ax[0]];
    let bottom = ground(foot);
    let (rise, tread) = ((top - bottom) / n as f64, run / n as f64);
    let (mut out, mut above, mut lifted) = (Vec::new(), top, 0);
    for k in 0..n {
        let c = at_d(head, ax, (k as f64 + 0.5) * tread);
        let (a, b) = (at_d(c, side, -0.5 * width), at_d(c, side, 0.5 * width));
        let across: Vec<f64> = (0..=12).map(|i| ground(at_d(a, side, width * i as f64 / 12.0))).collect();
        let (low, high) = (across.iter().copied().fold(f64::INFINITY, f64::min), across.iter().copied().fold(f64::NEG_INFINITY, f64::max));
        let even = top - k as f64 * rise;
        let y = even.max(high + 0.03).min(above);
        lifted += (y > even + 1e-9) as usize;
        above = y;
        out.push(Wall { pts: vec![a, b], foot: vec![low.min(bottom) - 0.1; 2], top: vec![y; 2], thick: tread, kind: wall::FREE });
    }
    (out, rise, tread, lifted)
}

/// A stretch of the terrace's edge along `pts`: its stone face just outside it, from the
/// ground beyond to the terrace's level `level` (photo: plastered retaining walls), and a
/// railing along it at that level. `out`: outward, away from the terrace.
fn edge(t: &SceneTerrain, pts: &[P2], out: [f64; 2], level: &dyn Fn(P2) -> f64) -> Vec<Wall> {
    let ground = |p: P2| t.ground_at(p[0], p[1]);
    let mut line = Vec::new();
    for w in pts.windows(2) {
        let l = (w[1][0] - w[0][0]).hypot(w[1][1] - w[0][1]);
        let m = (l / 2.0).ceil().max(1.0) as usize;
        for i in 0..m {
            let f = i as f64 / m as f64;
            line.push([w[0][0] + f * (w[1][0] - w[0][0]), w[0][1] + f * (w[1][1] - w[0][1])]);
        }
    }
    line.push(pts[pts.len() - 1]);
    let tops: Vec<f64> = line.iter().map(|&p| level(p)).collect();
    let face: Vec<P2> = line.iter().map(|&p| at_d(p, out, 0.25)).collect();
    let foot: Vec<f64> = face.iter().zip(&tops).map(|(&p, &y)| ground(at_d(p, out, 0.5)).min(y) - 0.1).collect();
    let rail: Vec<P2> = line.iter().map(|&p| at_d(p, out, -0.1)).collect();
    vec![
        Wall { top: tops.clone(), foot, pts: face, thick: 0.5, kind: wall::FREE },
        Wall { foot: tops.clone(), top: tops.iter().map(|y| y + RAIL_H).collect(), pts: rail, thick: 0.06, kind: wall::RAILING },
    ]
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
    let (mut walls, rise, tread, lifted) = flight(t, HEAD, FOOT, STEPS, STAIR_W, top);
    let bottom = ground(FOOT);
    // The terrace's face either side of the stair (photo: plastered retaining walls), from
    // the ground outside it to the terrace's level, and the railing along the front at that
    // level, open over the stair.
    walls.extend(edge(t, &[at(0.0, 0.0), at(u0, 0.0)], n, &|_| top));
    walls.extend(edge(t, &[at(u1, 0.0), at(len, 0.0)], n, &|_| top));
    // The south edge over the lane, at the terrace's own level there (it rises eastward),
    // open over the flight down to the lane.
    let level = |p: P2| ground([p[0], p[1] - 1.5]);
    let (lw, sw) = (2.0, [0.0, 1.0]);
    let west = [SOUTH[0], [LANE_HEAD[0] - 0.5 * lw, lerp_z(SOUTH[0], SOUTH[1], LANE_HEAD[0] - 0.5 * lw)]];
    let east = [[LANE_HEAD[0] + 0.5 * lw, lerp_z(SOUTH[1], SOUTH[2], LANE_HEAD[0] + 0.5 * lw)], SOUTH[2]];
    walls.extend(edge(t, &west, sw, &level));
    walls.extend(edge(t, &east, sw, &level));
    let (lane, ..) = flight(t, LANE_HEAD, LANE_FOOT, 5, lw, level(LANE_HEAD));
    walls.extend(lane);
    // The square's flight up to the lane: its 5 steps at its foot.
    let l = (UP_TO[0] - UP_FOOT[0]).hypot(UP_TO[1] - UP_FOOT[1]);
    let up_head = [UP_FOOT[0] + 5.0 * UP_TREAD * (UP_TO[0] - UP_FOOT[0]) / l, UP_FOOT[1] + 5.0 * UP_TREAD * (UP_TO[1] - UP_FOOT[1]) / l];
    let (up, up_rise, ..) = flight(t, up_head, UP_FOOT, 5, UP_W, ground(up_head));
    walls.extend(up);
    let trees: Vec<Tree> = PALMS.iter().map(|&(p, h)| Tree { p: [p[0] as f32, ground(p) as f32, p[1] as f32], height: h as f32, kind: 8 }).collect();
    let msg = format!(
        "Cefalù cathedral terrace: the mapped stair, {STEPS} steps of {rise:.3} m and {tread:.2} m from the square ({bottom:.2} m) to the terrace ({top:.2} m), {STAIR_W} m wide (estimate), {lifted} of them raised to clear the lidar's ground; the terrace's face and a railing along its west and south edges; 5 steps from its south edge down to the lane; 5 steps of {up_rise:.3} m from the square up towards Via Passafiume; {} palms",
        trees.len()
    );
    (walls, trees, msg)
}

/// The line of trees on the Lungomare's sea side at its west end, between the inner walkway
/// (OSM pedestrian way 244696235) and the one along the beach's edge (244696244): their
/// line is midway between the two, from (-10681.1, -1773.0)/(-10686.7, -1782.4) to
/// (-10594.6, -1828.1)/(-10600.5, -1836.0) in the local frame. On the orthophoto broad
/// round crowns about 5 m across, about 8.5 m apart (measured, to a metre or two; the
/// species not told from above, drawn as kind 0). Their height, 7 m, is an estimate.
const PROMENADE_TREES: [P2; 2] = [[-10683.9, -1777.7], [-10597.6, -1832.0]];
const PROMENADE_TREE_GAP: f64 = 8.5;
const PROMENADE_TREE_H: f64 = 7.0;

/// The Lungomare's line of trees (`PROMENADE_TREES`), with a line for the report (none
/// outside the terrain).
pub fn lungomare_trees(t: &SceneTerrain) -> (Vec<Tree>, String) {
    let g = t.grid();
    let reach = |p: P2| p[0] > g.x0 + 20.0 && p[0] < g.x_max() - 20.0 && p[1] > g.z0 + 20.0 && p[1] < g.z_max() - 20.0;
    let [a, b] = PROMENADE_TREES;
    if !reach(a) || !reach(b) {
        return (vec![], String::new());
    }
    let len = (b[0] - a[0]).hypot(b[1] - a[1]);
    let n = (len / PROMENADE_TREE_GAP).round() as usize;
    let trees: Vec<Tree> = (0..=n)
        .map(|k| {
            let f = k as f64 / n as f64;
            let p = [a[0] + f * (b[0] - a[0]), a[1] + f * (b[1] - a[1])];
            Tree { p: [p[0] as f32, t.ground_at(p[0], p[1]) as f32, p[1] as f32], height: PROMENADE_TREE_H as f32, kind: 0 }
        })
        .collect();
    let msg = format!("Lungomare, Cefalù: {} trees in a line {len:.0} m long between the walkways at its west end", trees.len());
    (trees, msg)
}

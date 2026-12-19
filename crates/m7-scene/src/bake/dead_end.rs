//! The dead ends of a scene's streets and the room to turn at each, shared by the baker
//! (which signs the ones without room, `features::no_exit_signs`) and the scene checks.
//!
//! A dead end is an open end of a street (`RoadKind::Street`) attached to nothing and not
//! inside a junction patch. Its room to turn is the paved ground (asphalt, setts, paint,
//! ground the orthophoto shows paved; a gravel street's gravel) free of buildings and
//! walls in a 7 m disc round its last 3 m. A car of this size turns in three moves in a
//! 5 m x 9 m paved bay (45 m², the bay's area: an estimate, not a measured figure); an
//! end with less is one reversed out of.

use super::features::inside;
use crate::format::{flags, wall, RoadKind, Scene};
use crate::terrain::{SceneTerrain, Surface};

/// Paved area within `REACH` of a dead end that is room to turn [m²] (see the module).
pub const TURN_ROOM: f64 = 45.0;
/// Radius of the disc round a dead end counted as its room [m]: about the half-diagonal of
/// a 5 m x 9 m bay (5.1 m) with room beside it, so the disc holds such a bay at any
/// heading next to the end (an estimate).
pub const REACH: f64 = 7.0;
/// Spacing of the points counted in the disc [m].
const STEP: f64 = 0.5;

/// One dead end.
#[derive(Clone, Debug)]
pub struct DeadEnd {
    /// The street (index into `Scene::roads`).
    pub road: usize,
    /// Its sample index at the end, and +1 if the street goes on in increasing index
    /// from there (the end is its start), -1 if it is its far end.
    pub i: usize,
    pub back: i64,
    /// The end's point and carriageway width [m].
    pub p: [f64; 2],
    pub width: f64,
    /// Free paved ground within `REACH` of its last 3 m [m²].
    pub paved: f64,
}

impl DeadEnd {
    pub fn room_to_turn(&self) -> bool {
        self.paved >= TURN_ROOM
    }
}

fn seg_d(q: [f64; 2], a: [f64; 2], b: [f64; 2]) -> f64 {
    let (ab, aq) = ([b[0] - a[0], b[1] - a[1]], [q[0] - a[0], q[1] - a[1]]);
    let u = ((ab[0] * aq[0] + ab[1] * aq[1]) / (ab[0] * ab[0] + ab[1] * ab[1]).max(1e-12))
        .clamp(0.0, 1.0);
    (aq[0] - u * ab[0]).hypot(aq[1] - u * ab[1])
}

/// Every street's dead ends, with their room to turn.
pub fn dead_ends(scene: &Scene, t: &SceneTerrain) -> Vec<DeadEnd> {
    let mut out = Vec::new();
    for ri in (0..scene.roads.len()).filter(|&ri| scene.roads[ri].kind == RoadKind::Street) {
        let ss = t.samples(ri);
        let open: Vec<usize> = (0..ss.len())
            .filter(|&i| ss[i].flags & flags::CLOSED == 0)
            .collect();
        let (Some(&i0), Some(&i1)) = (open.first(), open.last()) else {
            continue;
        };
        // (a gravel street's gravel counts as its paving)
        let gravel = ss.iter().any(|q| q.surf == crate::format::surf::GRAVEL);
        for (i, back) in [(i0, 1i64), (i1, -1)] {
            if ss[i].flags & flags::ATTACHED != 0 {
                continue;
            }
            // (Ends inside a junction patch are junctions, not dead ends.)
            if t.patch_sdf(ss[i].p[0], ss[i].p[1])
                .is_some_and(|d| d.1 > 0.0)
            {
                continue;
            }
            let j = (i as i64 + 3 * back).clamp(0, ss.len() as i64 - 1) as usize;
            let c = [
                0.5 * (ss[i].p[0] + ss[j].p[0]),
                0.5 * (ss[i].p[1] + ss[j].p[1]),
            ];
            // (Free of buildings and walls: the footprints and the walls near it.)
            let near_b: Vec<&Vec<[f64; 2]>> = scene
                .buildings
                .iter()
                .map(|b| &b.pts)
                .filter(|p| p.iter().any(|q| (q[0] - c[0]).hypot(q[1] - c[1]) < 40.0))
                .collect();
            let near_w: Vec<([f64; 2], [f64; 2])> = scene
                .walls
                .iter()
                .filter(|w| w.kind != wall::KERB)
                .flat_map(|w| w.pts.windows(2).map(|p| (p[0], p[1])).collect::<Vec<_>>())
                .filter(|(a, _)| (a[0] - c[0]).hypot(a[1] - c[1]) < 30.0)
                .collect();
            let free = |q: [f64; 2]| {
                !near_b.iter().any(|p| inside(p, q))
                    && !near_w.iter().any(|&(a, b)| seg_d(q, a, b) < 0.4)
            };
            let mut paved = 0.0;
            let n = (REACH / STEP).ceil() as i64;
            for gx in -n..=n {
                for gz in -n..=n {
                    let q = [c[0] + STEP * gx as f64, c[1] + STEP * gz as f64];
                    if (q[0] - c[0]).hypot(q[1] - c[1]) <= REACH && free(q) {
                        let s = t.surface(q[0], q[1]).0;
                        if matches!(
                            s,
                            Surface::Asphalt
                                | Surface::Stone
                                | Surface::Paint
                                | Surface::Ground(crate::format::Cover::Paved)
                        ) || (gravel && s == Surface::Ground(crate::format::Cover::Gravel))
                        {
                            paved += STEP * STEP;
                        }
                    }
                }
            }
            out.push(DeadEnd {
                road: ri,
                i,
                back,
                p: ss[i].p,
                width: ss[i].hw[0] + ss[i].hw[1],
                paved,
            });
        }
    }
    out
}

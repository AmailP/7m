//! Nothing stands on the paving a car drives on: every wall and rail the join makes is cut where
//! its body lies on a road, a junction or a car park at that level, whichever rule or map line made
//! it. A wall the map draws on a paved square stays, but for the streets that cross it.

use super::meets::{square_of, Plan, Square};
use super::plan::{dist, P2};
use super::roads::Roads;
use crate::format::{wall, Line3, Patch, Wall};
use std::collections::HashMap;
use std::sync::Arc;

/// So far in from the paving's edge a body still counts as beside it [m] (the edge is stored in
/// steps of this).
const TOUCH: f64 = 0.05;
/// What reaches less than this over the paving, or begins higher over it than a car reaches, is not
/// in the way [m] (the second is chosen: a van's height; a deck that crosses a road is higher).
const LOW: f64 = 0.15;
const HIGH: f64 = 2.0;
/// The steps a wall is cut in, and the shortest piece kept [m].
const STEP: f64 = 0.125;
const LEAST: f64 = 0.5;
/// A guard rail's half thickness, and its beam over the road [m].
const RAIL: f64 = 0.12;
const BEAM: [f64; 2] = [0.4, 0.8];

/// The paving round a brick.
pub struct Clear<'a> {
    roads: &'a Roads,
    plan: &'a Plan,
    patches: HashMap<Square, &'a Patch>,
}

/// A place on a line: after which point, and how far on to the next one (0 to 1).
type Place = (usize, f64);

impl<'a> Clear<'a> {
    pub fn new(roads: &'a Roads, plan: &'a Plan, patches: &'a [Arc<Patch>]) -> Clear<'a> {
        let middle = |p: &Patch| [p.x0 + 0.5 * p.cell, p.z0 + 0.5 * p.cell];
        Clear { roads, plan, patches: patches.iter().map(|p| (square_of(middle(p)), &**p)).collect() }
    }

    /// Whether a body of half thickness `r` that reaches from `y[0]` to `y[1]` stands on paving.
    /// `mapped`: a wall of the map's, which may stand on a square and on a car park's edge.
    fn on(&self, p: P2, r: f64, y: [f64; 2], mapped: bool) -> bool {
        let level = |road: f64| y[1] > road + LOW && y[0] < road + HIGH;
        let patch = |t: &&Patch| {
            t.within.iter().any(|b| (b[0]..=b[1]).contains(&p[0]) && (b[2]..=b[3]).contains(&p[1]))
                && t.sample(&t.sdf, p[0], p[1]) < r - TOUCH
                && level(t.sample(&t.h, p[0], p[1]))
        };
        self.roads.standing(p, r - TOUCH).any(|(_, _, road)| level(road))
            || self.patches.get(&square_of(p)).is_some_and(patch) && !(mapped && self.plan.stands_on(p, r + TOUCH))
    }

    /// The parts of a line that are clear; `None`: all of it.
    fn parts(&self, pts: &[P2], on: impl Fn(P2, Place) -> bool) -> Option<Vec<Vec<Place>>> {
        let mut out: Vec<Vec<Place>> = Vec::new();
        let (mut part, mut whole): (Vec<Place>, bool) = (Vec::new(), true);
        for (i, w) in pts.windows(2).enumerate() {
            let n = (dist(w[0], w[1]) / STEP).ceil().max(1.0) as usize;
            for k in usize::from(i > 0)..=n {
                let f = k as f64 / n as f64;
                if on([0, 1].map(|d| w[0][d] + f * (w[1][d] - w[0][d])), (i, f)) {
                    whole = false;
                    out.push(std::mem::take(&mut part));
                    continue;
                }
                // (between its ends a part has the line's own points alone)
                if part.len() > 1 && part[part.len() - 1].1 < 1.0 {
                    part.pop();
                }
                part.push((i, f));
            }
        }
        out.push(part);
        (!whole).then_some(out)
    }

    /// The walls without what stands on paving.
    pub fn walls(&self, walls: Vec<Wall>, mapped: bool) -> Vec<Wall> {
        let one = |w: Wall| {
            let mapped = mapped && w.kind != wall::TERRACE;
            let mix = |v: &[f64], (i, f): Place| v[i] + f * (v[i + 1] - v[i]);
            let place = |(i, f): Place| [0, 1].map(|d| w.pts[i][d] + f * (w.pts[i + 1][d] - w.pts[i][d]));
            match self.parts(&w.pts, |p, at| self.on(p, 0.5 * w.thick, [mix(&w.foot, at), mix(&w.top, at)], mapped)) {
                None => vec![w],
                Some(parts) => parts
                    .into_iter()
                    .map(|p| Wall { pts: p.iter().map(|q| place(*q)).collect(), foot: p.iter().map(|q| mix(&w.foot, *q)).collect(), top: p.iter().map(|q| mix(&w.top, *q)).collect(), ..w })
                    .filter(|w| long(&w.pts))
                    .collect(),
            }
        };
        walls.into_iter().flat_map(one).collect()
    }

    /// The guard rails without what stands on paving.
    pub fn rails(&self, rails: Vec<Line3>) -> Vec<Line3> {
        let one = |l: Line3| {
            let place = |(i, f): Place| [0, 1, 2].map(|d| l.pts[i][d] + f * (l.pts[i + 1][d] - l.pts[i][d]));
            let plan: Vec<P2> = l.pts.iter().map(|p| [p[0], p[2]]).collect();
            match self.parts(&plan, |p, at| self.on(p, RAIL, BEAM.map(|b| place(at)[1] + b), false)) {
                None => vec![l],
                Some(parts) => parts.into_iter().filter(|p| long(&p.iter().map(|q| place(*q)).map(|p| [p[0], p[2]]).collect::<Vec<_>>())).map(|p| Line3 { pts: p.into_iter().map(place).collect() }).collect(),
            }
        };
        rails.into_iter().flat_map(one).collect()
    }
}

fn long(pts: &[P2]) -> bool {
    pts.windows(2).map(|w| dist(w[0], w[1])).sum::<f64>() >= LEAST
}

//! The ground of a brick in metres: the measured heights, its holes filled, and the beds of
//! the sea and the lakes the map outlines.

use super::plan::{fill, Win, P2};
use m7_cells::s2cell::Cell;
use m7_cells::s2frame::S2Frame;
use super::near::Near;
use m7_open_format::{frame_of, Ground, NODE, POSTS};
use m7_osm_format::{line, Brick};
use std::collections::BTreeSet;
use std::sync::Arc;

/// Where nothing was measured beyond the coast's line it is sea up to this height [m] (estimate) ...
const SEA_MOST: f32 = 1.0;
/// ... and at any height this near to such water [m]: the coarse model's posts, up to 31 m apart, carry
/// the shore's height out over it. Further off it is a hill the map's coast does not reach.
const CARRIED: f32 = 40.0;
/// A measured node inside a lake's outline is water up to this over its level [m] (the survey's
/// flights differ by about a decimetre over one lake; its stated height accuracy is 0.25 m) ...
const AT_LEVEL: f32 = 0.3;
/// ... and one that joins it from outside up to this [m], this far from the outline [m].
const JOIN: f32 = 0.15;
const JOINED: f64 = 60.0;
/// How deep a bed lies at its shore, how much deeper a metre further out, and the most [m]
/// (estimates: nothing measures a bed here, and it is seen through the shallows alone). The most is
/// reached 63 m out, within [`super::MARGIN`]: two bricks see the same shore from the line between them.
pub(super) const BED: [f64; 3] = [0.4, 0.06, 4.2];

/// What lies over a node: nothing, the sea, or a lake (its number in [`Land::lakes`] + 2).
pub const DRY: u8 = 0;
pub const SEA: u8 = 1;

/// How far from its level ground a bank's edge is looked for [nodes] (an estimate: the surface ends a
/// node or two past the ground's own edge, and the square of three nodes has its middle one further in).
const BESIDE: i64 = 3;
/// How much three nodes of level ground may differ [m] (an estimate: a road of 10 % over 4 m, and the
/// lidar's own scatter of 0.1 m).
const ROADLIKE: f64 = 0.6;

pub struct Land {
    /// The nodes of the 2 m grid it holds, the frame's own.
    pub win: Win,
    /// [m]; NaN outside the brick and its margin.
    pub h: Vec<f32>,
    pub wet: Vec<u8>,
    /// The lakes' numbers in the map and their levels [m].
    pub lakes: Vec<(u64, f64)>,
    /// Whether the map or the ground shows a sea here.
    pub sea: bool,
    /// The brick's ground with what lies round it ([`super::round::ground`]).
    pub ground: Ground,
    /// That of bricks further off, on which a bridge ends.
    past: Vec<Arc<Ground>>,
    frame: S2Frame,
    pub near: Near,
}

impl Land {
    /// `bricks`: those there are, of `c` and those beside it. Where there is none, nothing is known.
    pub fn new(c: Cell, map: &Brick, ground: Ground, past: Vec<Arc<Ground>>, bricks: &BTreeSet<Cell>) -> Land {
        let (near, frame) = (&Near::of(c), &frame_of(c));
        let own = &ground.nodes;
        let post = &ground.posts;
        let win = Win { i0: own.i0, k0: own.k0, ni: own.ni, nk: own.nk, cell: NODE, off: 0.0 };
        let mut land = Land { h: vec![f32::NAN; win.len()], wet: vec![DRY; win.len()], win, lakes: Vec::new(), sea: false, ground: Ground::default(), past, frame: frame_of(c), near: Near::of(c) };
        let mut holes = vec![false; land.h.len()];
        for n in 0..land.h.len() {
            let (i, k) = land.win.node(n);
            if let Some(h) = own.get(i, k) {
                land.h[n] = h as f32 * 0.01;
                continue;
            }
            let p = [i as f64 * NODE, k as f64 * NODE];
            holes[n] = near.distance(p) == 0.0 || near.holds(p) && bricks.contains(&frame.cell(p[0], p[1], c.level));
        }
        // The coarser model's height in a hole, between its posts.
        let at_posts = Posts::new(frame, &land.win);
        for n in (0..holes.len()).filter(|&n| holes[n]) {
            let [u, v] = at_posts.of(n % land.win.ni, n / land.win.ni);
            // (no post either: open water, as the coarse model leaves it out)
            land.h[n] = between(post, [u, v]).unwrap_or(0.0) as f32;
        }
        land.ground = ground;
        land.find_sea(map, &holes);
        land.find_lakes(map, &holes);
        land.lay_beds();
        land
    }

    /// The sea: what lies low and is joined to the water side of the coast's lines (the map
    /// has the land on their left); where the brick holds none of them, holes at sea level.
    fn find_sea(&mut self, map: &Brick, holes: &[bool]) {
        let w = self.win;
        let coast: Vec<Vec<P2>> = map.lines.iter().filter(|l| l.kind == line::COAST).map(|l| super::plan::metres(&l.pts)).collect();
        if coast.is_empty() {
            let any = |n: usize| holes[n] && self.h[n] <= 0.0;
            for n in 0..self.h.len() {
                if any(n) {
                    self.wet[n] = SEA;
                    self.sea = true;
                }
            }
            return;
        }
        self.sea = true;
        // (the lidar has the sea's surface under 0, which is where it is drawn: what was measured
        // above that is a beach or a shelf)
        let water = super::plan::seaward(&w, &coast, |n| holes[n] || self.h[n] < 0.0);
        let mut far: Vec<f32> = (0..w.len()).map(|n| if water[n] && self.h[n] < SEA_MOST { 0.0 } else { 1e9 }).collect();
        w.spread(&mut far);
        for n in (0..w.len()).filter(|n| water[*n] && far[*n] <= CARRIED) {
            self.wet[n] = SEA;
        }
    }

    /// The lakes, each at the level of what was measured of it: its own surface, or else the
    /// lowest of its shore.
    fn find_lakes(&mut self, map: &Brick, holes: &[bool]) {
        // (one lake's parts, a brick's each, stand together)
        for parts in map.waters.chunk_by(|a, b| a.id == b.id).take(250) {
            let mut inside = Vec::new();
            parts.iter().for_each(|l| fill(&super::plan::rings(&l.rings), &self.win, |n| inside.push(n)));
            inside.sort_unstable();
            inside.dedup();
            inside.retain(|&n| self.h[n].is_finite() && self.wet[n] == DRY);
            if inside.is_empty() {
                continue;
            }
            let mine = self.lakes.len() as u8 + 2;
            inside.iter().for_each(|&n| self.wet[n] = mine);
            let mut seen: Vec<f32> = inside.iter().filter(|&&n| !holes[n]).map(|&n| self.h[n]).collect();
            let of_surface = seen.len() >= 25;
            if !of_surface {
                seen.clear();
                for &n in &inside {
                    let (wet, h) = (&self.wet, &self.h);
                    self.win.beside(n, |m| if wet[m] == DRY && h[m].is_finite() && !holes[m] { seen.push(h[m]) });
                }
                if seen.is_empty() {
                    seen.extend(inside.iter().map(|&n| self.h[n]));
                }
            }
            seen.sort_by(f32::total_cmp);
            // (to 10 cm, so that two bricks that each see a part of one lake say the same)
            let level = seen[(seen.len() - 1) / if of_surface { 2 } else { 10 }] as f64;
            let level = (level * 10.0).round() / 10.0;
            self.lakes.push((parts[0].id, level));
            if of_surface {
                self.find_shore(mine, &inside, level as f32, holes);
            }
        }
    }

    /// A lake's shore is where the ground rises from its level, its outline a drawing: what stands
    /// above the level inside stays dry, and what lies at it outside and joins it is water too.
    fn find_shore(&mut self, lake: u8, inside: &[usize], level: f32, holes: &[bool]) {
        let mut front = Vec::new();
        for &n in inside {
            if !holes[n] && self.h[n] > level + AT_LEVEL {
                self.wet[n] = DRY;
            } else {
                front.push(n);
            }
        }
        for _ in 0..(JOINED / NODE) as usize {
            let mut next = Vec::new();
            for n in std::mem::take(&mut front) {
                let (wet, h) = (&mut self.wet, &self.h);
                self.win.beside(n, |m| {
                    if wet[m] == DRY && !holes[m] && h[m] <= level + JOIN {
                        wet[m] = lake;
                        next.push(m);
                    }
                });
            }
            front = next;
        }
    }

    /// The beds: under the water's level, deeper away from the shore.
    fn lay_beds(&mut self) {
        if self.wet.iter().all(|w| *w == DRY) {
            return;
        }
        let mut far: Vec<f32> = self.wet.iter().zip(&self.h).map(|(w, h)| if *w == DRY && h.is_finite() { 0.0 } else { 1e9 }).collect();
        self.win.spread(&mut far);
        for n in 0..self.h.len() {
            let level = match self.wet[n] {
                DRY => continue,
                SEA => 0.0,
                l => self.lakes[l as usize - 2].1,
            };
            let deep = (BED[0] + BED[1] * far[n] as f64).min(BED[2]);
            self.h[n] = self.h[n].min((level - deep) as f32);
        }
    }

    /// The height of a node of the frame's 2 m grid [m].
    fn node(&self, i: i64, k: i64) -> f64 {
        match self.win.index(i, k).map(|n| self.h[n]).filter(|h| h.is_finite()) {
            Some(h) => h as f64,
            None => self.past.iter().find_map(|g| g.nodes.get(i, k)).map(|h| h as f64 * 0.01).or_else(|| self.coarse(i, k)).unwrap_or(f64::NAN),
        }
    }

    /// The coarser model's height at a node of the bricks further off, in a hole of theirs.
    fn coarse(&self, i: i64, k: i64) -> Option<f64> {
        if self.past.is_empty() {
            return None;
        }
        let p = post_of(&self.frame, i as f64 * NODE, k as f64 * NODE);
        self.past.iter().find_map(|g| between(&g.posts, p))
    }

    /// The ground at a place, between its nodes; NaN where no brick at hand has any.
    pub fn at(&self, p: P2) -> f64 {
        let (x, z) = (p[0] / NODE, p[1] / NODE);
        let (i, k) = (x.floor(), z.floor());
        let (u, v) = (x - i, z - k);
        let (mut sum, mut all) = (0.0, 0.0);
        for (di, dk, w) in [(0, 0, (1.0 - u) * (1.0 - v)), (1, 0, u * (1.0 - v)), (0, 1, (1.0 - u) * v), (1, 1, u * v)] {
            let h = self.node(i as i64 + di, k as i64 + dk);
            if h.is_finite() {
                sum += w * h;
                all += w;
            }
        }
        if all > 1e-6 { sum / all } else { f64::NAN }
    }

    /// What `layer` has at the node nearest a place.
    fn nearest(&self, p: P2, layer: impl Fn(&Ground) -> &m7_open_format::Nodes) -> Option<i32> {
        let (i, k) = ((p[0] / NODE).round() as i64, (p[1] / NODE).round() as i64);
        std::iter::once(&self.ground).chain(self.past.iter().map(|g| &**g)).find_map(|g| layer(g).get(i, k))
    }

    /// Whether level ground lies at the height `y` within [`BESIDE`] nodes of a place, as measured:
    /// three by three nodes as level as a road.
    pub fn level_beside(&self, p: P2, y: f64) -> bool {
        let at = |i: i64, k: i64| self.nearest([p[0] + i as f64 * NODE, p[1] + k as f64 * NODE], |g| &g.nodes).map(|h| h as f64 * 0.01);
        let level = |i: i64, k: i64| {
            let ends = (0..9).try_fold((f64::MAX, f64::MIN), |(lo, hi), j| at(i + j % 3 - 1, k + j / 3 - 1).map(|h| (h.min(lo), h.max(hi))));
            ends.is_some_and(|(lo, hi)| hi - lo < ROADLIKE && (0.5 * (lo + hi) - y).abs() < 0.5)
        };
        (-BESIDE..=BESIDE).any(|i| (-BESIDE..=BESIDE).any(|k| level(i, k)))
    }

    /// Whether the ground at a place is the lidar's own, not carried across a hole.
    pub fn measured(&self, p: P2) -> bool {
        self.nearest(p, |g| &g.nodes).is_some()
    }

    /// The surface where it is flat over the ground [m]: a deck, or a roof.
    pub fn flat(&self, p: P2) -> Option<f64> {
        self.nearest(p, |g| &g.flat).map(|h| h as f64 * 0.01)
    }

    /// How high what stands there reaches over the ground [m]; 0 where that is under 2.5 m.
    pub fn stands(&self, p: P2) -> f64 {
        self.nearest(p, |g| &g.stands).map_or(0.0, |q| q as f64 * 0.25)
    }

    /// The steepest of the ground round a place (rise over run).
    pub fn slope(&self, p: P2) -> f64 {
        let e = 2.0;
        let d = |a: P2| self.at([p[0] + a[0], p[1] + a[1]]) - self.at([p[0] - a[0], p[1] - a[1]]);
        d([e, 0.0]).hypot(d([0.0, e])) / (2.0 * e)
    }

    pub fn wet(&self, p: P2) -> u8 {
        self.win.nearest(p).map_or(DRY, |n| self.wet[n])
    }
}

/// Where a place of the frame [m] lies among the coarse model's posts.
fn post_of(f: &S2Frame, x: f64, z: f64) -> P2 {
    let ll = m7_cells::s2cell::latlon_of_xyz(f.xyz(x, z));
    [ll[1] * POSTS, -ll[0] * POSTS]
}

/// The height of a node of the frame's 2 m grid as brick ground `g` alone has it [m]: measured, or in a hole the coarser
/// model's, by the rule of [`Land::new`]. None where neither has one (open water). Of a hole at a brick's side the posts past
/// it are the brick's beside it, and not asked.
pub fn height_of(g: &Ground, f: &S2Frame, i: i64, k: i64) -> Option<f64> {
    let measured = g.nodes.get(i, k).map(|h| h as f64 * 0.01);
    measured.or_else(|| between(&g.posts, post_of(f, i as f64 * NODE, k as f64 * NODE)))
}

/// The height between the posts at hand round a place among them [m].
fn between(posts: &m7_open_format::Nodes, [u, v]: P2) -> Option<f64> {
    let (i, k) = (u.floor(), v.floor());
    let (mut sum, mut all) = (0.0, 0.0);
    for (di, dk) in [(0.0, 0.0), (1.0, 0.0), (0.0, 1.0), (1.0, 1.0)] {
        let w = (1.0 - (u - i - di).abs()) * (1.0 - (v - k - dk).abs());
        if let Some(h) = posts.get((i + di) as i64, (k + dk) as i64) {
            sum += w * h as f64 * 0.01;
            all += w;
        }
    }
    (all > 0.0).then(|| sum / all)
}

/// Where the nodes of a window lie among the coarse model's posts: worked out at every 64th
/// node and drawn straight between (within 1 cm: the frame bends that little over 128 m).
struct Posts {
    along: usize,
    at: Vec<P2>,
}

impl Posts {
    fn new(f: &S2Frame, w: &Win) -> Posts {
        let along = w.ni / 64 + 2;
        let one = |n: usize| post_of(f, (w.i0 + 64 * (n % along) as i64) as f64 * w.cell, (w.k0 + 64 * (n / along) as i64) as f64 * w.cell);
        Posts { along, at: (0..along * (w.nk / 64 + 2)).map(one).collect() }
    }

    fn of(&self, i: usize, k: usize) -> P2 {
        let n = k / 64 * self.along + i / 64;
        let (u, v) = ((i % 64) as f64 / 64.0, (k % 64) as f64 / 64.0);
        let q = [n, n + 1, n + self.along, n + self.along + 1].map(|n| self.at[n]);
        [0, 1].map(|d| (q[0][d] * (1.0 - u) + q[1][d] * u) * (1.0 - v) + (q[2][d] * (1.0 - u) + q[3][d] * u) * v)
    }
}

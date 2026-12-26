//! The ground of a brick in metres: the measured heights, its holes filled, and the beds of
//! the sea and the lakes the map outlines.

use super::plan::{fill, Win, P2};
use m7_cells::s2cell::Cell;
use m7_cells::s2frame::S2Frame;
use m7_open_format::{frame_of, Ground, Near, MARGIN, NODE, POSTS};
use m7_osm_format::{line, Brick};

/// Ground this high is never sea, whichever side of the coast's line it lies on [m] (a pier, a
/// rock; estimate).
const SEA_MOST: f64 = 1.0;
/// How deep a bed lies at its shore, how much deeper a metre further out, and the most [m]
/// (estimates: nothing measures a bed here, and it is seen through the shallows alone).
const BED: [f64; 3] = [0.4, 0.06, 8.0];

/// What lies over a node: nothing, the sea, or a lake (its number in [`Land::lakes`] + 2).
pub const DRY: u8 = 0;
pub const SEA: u8 = 1;

pub struct Land<'a> {
    /// The nodes of the 2 m grid it holds, the frame's own.
    pub win: Win,
    /// [m]; NaN outside the brick and its margin.
    pub h: Vec<f32>,
    pub wet: Vec<u8>,
    /// The lakes' numbers in the map and their levels [m].
    pub lakes: Vec<(u64, f64)>,
    /// Whether the map or the ground shows a sea here.
    pub sea: bool,
    /// The brick's own ground first, then its neighbours' as far as they are at hand.
    grounds: &'a [&'a Ground],
}

impl<'a> Land<'a> {
    pub fn new(c: Cell, map: &Brick, grounds: &'a [&'a Ground]) -> Land<'a> {
        let (near, frame) = (&Near::of(c), &frame_of(c));
        let own = &grounds[0].nodes;
        let post = &grounds[0].posts;
        let grow = |a: [i64; 4], b: [i64; 4]| [a[0].min(b[0]), a[1].min(b[1]), a[2].max(b[2]), a[3].max(b[3])];
        // (the window of the cell with its margin: a brick at sea may have no node at all)
        let b = crate::world::grow(frame.bbox(c), MARGIN).map(|v| v / NODE);
        let mut r = [b[0].ceil() as i64, b[2].ceil() as i64, b[1].floor() as i64 + 1, b[3].floor() as i64 + 1];
        if !own.is_empty() {
            r = grow(r, [own.i0, own.k0, own.i0 + own.ni as i64, own.k0 + own.nk as i64]);
        }
        let win = Win { i0: r[0], k0: r[1], ni: (r[2] - r[0]) as usize, nk: (r[3] - r[1]) as usize, cell: NODE, off: 0.0 };
        let mut land = Land { h: vec![f32::NAN; win.len()], wet: vec![DRY; win.len()], win, lakes: Vec::new(), sea: false, grounds };
        let mut holes = vec![false; land.h.len()];
        for n in 0..land.h.len() {
            let (i, k) = land.win.node(n);
            if let Some(h) = own.get(i, k) {
                land.h[n] = h as f32 * 0.01;
            } else if near.holds([i as f64 * NODE, k as f64 * NODE]) {
                holes[n] = true;
            }
        }
        // The coarser model's height in a hole, between its posts.
        let mut at_posts = Posts::new(frame, &land.win);
        for n in (0..holes.len()).filter(|&n| holes[n]) {
            let [u, v] = at_posts.of(n % land.win.ni, n / land.win.ni);
            let (i, k) = (u.floor(), v.floor());
            let (mut sum, mut all) = (0.0, 0.0);
            for (di, dk) in [(0.0, 0.0), (1.0, 0.0), (0.0, 1.0), (1.0, 1.0)] {
                let w = (1.0 - (u - i - di).abs()) * (1.0 - (v - k - dk).abs());
                if let Some(h) = post.get((i + di) as i64, (k + dk) as i64) {
                    sum += w * h as f64 * 0.01;
                    all += w;
                }
            }
            // (no post either: open water, as the coarse model leaves it out)
            land.h[n] = if all > 0.0 { (sum / all) as f32 } else { 0.0 };
        }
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
        let low: Vec<bool> = (0..self.h.len()).map(|n| (self.h[n] as f64) < SEA_MOST).collect();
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
        let mut shore = vec![false; self.h.len()];
        let mut next = Vec::new();
        for l in &coast {
            super::plan::along(l, 1.0, |p, _| {
                if let Some(n) = w.nearest(p) {
                    shore[n] = true;
                }
            });
        }
        for l in &coast {
            super::plan::along(l, 4.0, |p, d| {
                if let Some(n) = w.nearest([p[0] - 3.0 * d[1], p[1] + 3.0 * d[0]]) {
                    next.push(n);
                }
            });
        }
        while let Some(n) = next.pop() {
            if self.wet[n] == SEA || shore[n] || !low[n] {
                continue;
            }
            self.wet[n] = SEA;
            w.beside(n, |m| next.push(m));
        }
    }

    /// The lakes, each at the level of what was measured of it: its own surface, or else the
    /// lowest of its shore.
    fn find_lakes(&mut self, map: &Brick, holes: &[bool]) {
        for l in map.waters.iter().take(250) {
            let mut inside = Vec::new();
            fill(&super::plan::rings(&l.rings), &self.win, |n| inside.push(n));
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
            self.lakes.push((l.id, (level * 10.0).round() / 10.0));
        }
    }

    /// The beds: under the water's level, deeper away from the shore.
    fn lay_beds(&mut self) {
        let mut far: Vec<f32> = self.wet.iter().map(|w| if *w == DRY { 0.0 } else { 1e9 }).collect();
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
            None => self.grounds[1..].iter().find_map(|g| g.nodes.get(i, k)).map_or(f64::NAN, |h| h as f64 * 0.01),
        }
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

    /// What `layer` has at the node nearest a place, the brick's own first.
    fn nearest(&self, p: P2, layer: impl Fn(&Ground) -> &m7_open_format::Nodes) -> Option<i32> {
        let (i, k) = ((p[0] / NODE).round() as i64, (p[1] / NODE).round() as i64);
        self.grounds.iter().find_map(|g| layer(g).get(i, k))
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

/// Where the nodes of a window lie among the coarse model's posts: worked out at every 64th
/// node and drawn straight between (within 1 cm: the frame bends that little over 128 m).
struct Posts<'a> {
    frame: &'a S2Frame,
    win: Win,
    at: std::collections::HashMap<(usize, usize), P2>,
}

impl<'a> Posts<'a> {
    fn new(frame: &'a S2Frame, win: &Win) -> Posts<'a> {
        Posts { frame, win: *win, at: Default::default() }
    }

    fn corner(&mut self, a: usize, b: usize) -> P2 {
        let (f, w) = (self.frame, self.win);
        *self.at.entry((a, b)).or_insert_with(|| {
            let ll = m7_cells::s2cell::latlon_of_xyz(f.xyz((w.i0 + 64 * a as i64) as f64 * w.cell, (w.k0 + 64 * b as i64) as f64 * w.cell));
            [ll[1] * POSTS, -ll[0] * POSTS]
        })
    }

    fn of(&mut self, i: usize, k: usize) -> P2 {
        let (a, b) = (i / 64, k / 64);
        let (u, v) = ((i % 64) as f64 / 64.0, (k % 64) as f64 / 64.0);
        let q = [self.corner(a, b), self.corner(a + 1, b), self.corner(a, b + 1), self.corner(a + 1, b + 1)];
        [0, 1].map(|d| (q[0][d] * (1.0 - u) + q[1][d] * u) * (1.0 - v) + (q[2][d] * (1.0 - u) + q[3][d] * u) * v)
    }
}

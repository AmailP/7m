//! Steep rock drawn in beds: where the lines between them run, how far each row stands out, and its tone
//! (docs/superpowers/specs/2026-12-31-rock-faces-design.md). All of it comes from the place alone, so two triangles, two chunks
//! and two bricks that share an edge cut it at the same points. Drawing only: nothing that is driven on asks here.
//!
//! Every tone, share and strength here is by eye, from two photographs of the contributor's of December 2026: the cliff over
//! Linfano seen from the road, and the castle rock seen from the river.

use crate::area_look::AreaLook;
use crate::blend::{hash, mix, smooth01};
use crate::road_view::{self, shade, value_noise, ChunkGround, Shared};
use bevy::prelude::*;
use m7_scene::placed::{self, Beds};
use m7_scene::SceneTerrain;
use std::cell::RefCell;
use std::collections::HashMap;
use std::sync::Arc;

type P2 = [f64; 2];
type Rgba = [f32; 4];

/// The farthest a row stands out or in from the ground [m].
pub(crate) const DEEPEST: f32 = 0.72;

/// A corner of a triangle of the ground.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Corner {
    /// Where it is drawn, and its place in the region's frame.
    pub at: Vec3,
    pub x: f64,
    pub z: f64,
    /// The way out of the rock there, level and of length 1.
    pub out: Vec3,
    /// How much of the rock's look it has, and of the push, each 0 to 1: none of the push where it has none of the look.
    pub share: f32,
    pub push: f32,
}

/// A piece of a row, wound as the triangle it was cut from.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Row {
    pub tri: [Vec3; 3],
    pub colour: Rgba,
}

/// The slopes from which ground has the look of rock, none of it and all of it [deg].
const FROM_DEG: f32 = 60.0;
const FULL_DEG: f32 = 68.0;
/// The mean push of a row to either side [m], and the most of it one row has.
const PUSH: f32 = 0.6;
const MOST: f32 = DEEPEST / PUSH;
/// The tones laid over the ground's own colour, as shares of the steep ground's there. In the photographs, over the steep ground of
/// the Busa (B9B5AA): DBD4BF, C4AD87 and 80807D.
const PALE: [f32; 3] = [1.185, 1.169, 1.125];
const OCHRE: [f32; 3] = [1.061, 0.958, 0.795];
const GREY: [f32; 3] = [0.689, 0.704, 0.735];
/// The share of a bed that its ledge has where the ledges do not vary.
const LEDGE: f32 = 0.3;
/// The highest ledge where they vary all they can [m].
const LEDGE_MOST: f32 = 3.5;
/// Beds in a stretch of the stack: thin ones and a thick one share out its height.
const BEDS: usize = 12;
/// The mean height of a row [m]; a bed with its ledge is two.
const ROW: f32 = placed::ROW_M as f32;

/// Beds as an area gives them, ready to draw.
#[derive(Clone, Debug)]
pub(crate) struct Rock {
    thick: f32,
    /// How much the ledges' share of a bed varies, 0 to 1.
    ledges: f32,
    /// What a metre towards the east and one towards the south add to the level [m].
    slant: P2,
    from: P2,
    jagged: f32,
    blocks: f32,
    /// How far the beds and their tones are moved up the face [m].
    lift: f32,
}

impl Rock {
    /// `from`: the place the slant is measured from, one of the area's own.
    pub fn of(b: Beds, from: P2) -> Rock {
        let (sin, cos) = b.falls_to_deg.to_radians().sin_cos();
        let dip = b.slant_deg.to_radians().tan();
        Rock {
            thick: b.thick_m as f32,
            // (by eye, from the two rocks we have drawn: the one whose beds are all thin has ledges alike)
            ledges: if b.thick_m == 0.0 { 0.0 } else { 1.0 },
            slant: [dip * sin, -dip * cos],
            from,
            jagged: b.jagged_m as f32,
            // (by eye: twice as far as the teeth in both rocks we have drawn)
            blocks: (2.0 * b.jagged_m) as f32,
            lift: b.lift_m as f32,
        }
    }

    /// How much of the rock's look ground of this slope (rise over run) has.
    pub fn weight(slope: f32) -> f32 {
        let [from, full] = [FROM_DEG, FULL_DEG].map(|d| d.to_radians().tan());
        smooth01((slope - from) / (full - from))
    }

    /// The height over a plane that lies as the beds do, moved up with them.
    fn aslant(&self, x: f64, z: f64, y: f32) -> f32 {
        y - self.lift + ((x - self.from[0]) * self.slant[0] + (z - self.from[1]) * self.slant[1]) as f32
    }

    /// The height that the beds go by at a place [m]: they lie aslant, and wander a little along the face.
    fn level(&self, x: f64, z: f64, y: f32) -> f32 {
        self.aslant(x, z, y) + 11.0 * (value_noise(x, z, 80.0, 301) - 0.5) + 5.0 * (value_noise(x, z, 19.0, 307) - 0.5)
    }

    /// The level of the foot of bed `p`, before any bed pinches out.
    fn foot(&self, p: i64) -> f32 {
        let bed = 2.0 * ROW;
        if self.thick == 0.0 {
            return p as f32 * bed + 0.35 * bed * (hash(p, 311) - 0.5);
        }
        let (n, k) = (p.div_euclid(BEDS as i64), p.rem_euclid(BEDS as i64) as usize);
        n as f32 * BEDS as f32 * bed + self.stretch(n)[k]
    }

    /// The feet of the beds of stretch `n`, from its own foot: mostly thin ones, and in two stretches of three a thick one.
    fn stretch(&self, n: i64) -> [f32; BEDS] {
        type Feet = HashMap<(u32, i64), [f32; BEDS]>;
        thread_local!(static FEET: RefCell<Feet> = Default::default());
        let make = || {
            let h = |i: usize, k: i64| hash(n * BEDS as i64 + i as i64, 601 + k);
            let mut tall: [f32; BEDS] = std::array::from_fn(|i| 0.35 + 2.4 * h(i, 0).powi(3));
            let thick = (h(0, 1) < 0.67).then(|| ((h(0, 2) * BEDS as f32) as usize, self.thick * (0.85 + 0.3 * h(0, 3))));
            let thin: f32 = (0..BEDS).filter(|i| thick.is_none_or(|m| m.0 != *i)).map(|i| tall[i]).sum();
            let k = (BEDS as f32 * 2.0 * ROW - thick.map_or(0.0, |m| m.1)) / thin;
            for (i, t) in tall.iter_mut().enumerate() {
                *t = thick.filter(|m| m.0 == i).map_or(*t * k, |m| m.1);
            }
            let mut at = 0.0;
            tall.map(|t| {
                at += t;
                at - t
            })
        };
        FEET.with_borrow_mut(|m| *m.entry((self.thick.to_bits(), n)).or_insert_with(make))
    }

    /// The share of bed `p` that its ledge has: where they vary, most next to none and some half.
    fn ledge(&self, p: i64) -> f32 {
        LEDGE + self.ledges * (0.03 + 0.52 * hash(p, 617).powi(2) - LEDGE)
    }

    /// How much of the ledge of bed `p` there is at a place: they begin and end along the face.
    fn there(&self, p: i64, x: f64, z: f64) -> f32 {
        smooth01((value_noise(x, z, 21.0, 563 + p) - 0.42) / 0.22) * (0.35 + 0.65 * hash(p, 557))
    }

    /// The first bed of the three that the level `g` lies in: the outer lines of a three stay where the stack has them.
    fn three(&self, g: f32) -> i64 {
        let mut p = 3 * (g / (6.0 * ROW)).floor() as i64;
        while self.foot(p) > g {
            p -= 3;
        }
        while self.foot(p + 3) <= g {
            p += 3;
        }
        p
    }

    /// The levels of the lines at a place, from bed `p0` to the foot of bed `p1`, both the first of a three: a bed's foot and
    /// its ledge's, for each.
    fn lines(&self, p0: i64, p1: i64, x: f64, z: f64) -> Vec<f32> {
        let mut out = Vec::with_capacity(2 * (p1 - p0) as usize + 1);
        let most = LEDGE_MOST / self.ledges;
        for q in (p0..p1).step_by(3) {
            let foot: [f32; 4] = std::array::from_fn(|i| self.foot(q + i as i64));
            let mut tall: [f32; 3] = std::array::from_fn(|i| foot[i + 1] - foot[i]);
            // (the two thinner of three give way to the thickest, over some half of the face)
            let thickest = (0..3).max_by(|a, b| tall[*a].total_cmp(&tall[*b])).unwrap();
            for i in (0..3).filter(|i| *i != thickest) {
                let gone = smooth01((value_noise(x, z, 55.0, 631 + q + i as i64) - (1.0 - 0.52)) / 0.16);
                tall[thickest] += gone * tall[i];
                tall[i] *= 1.0 - gone;
            }
            let mut at = foot[0];
            for (i, t) in tall.into_iter().enumerate() {
                out.push(at.min(foot[3]));
                out.push((at + t - (self.ledge(q + i as i64) * t).min(most)).min(foot[3]));
                at += t;
            }
        }
        out.push(self.foot(p1));
        self.jitter(&mut out, x, z);
        out
    }

    /// The lines at a place moved up or down. How far is held at knots of the level and runs straight between them, never by
    /// as much as the knots are apart: lines keep their order, and those that meet stay together.
    fn jitter(&self, lines: &mut [f32], x: f64, z: f64) {
        let by = self.jagged + self.blocks;
        if by == 0.0 {
            return;
        }
        let apart = (3.0 * by).max(4.0);
        let knot = |k: i64| self.teeth(k, x, z) + self.block(k, x, z);
        let mut have: Option<(i64, f32, f32)> = None;
        for y in lines {
            let k = (*y / apart).floor() as i64;
            let (lo, hi) = match have {
                Some((h, lo, hi)) if h == k => (lo, hi),
                Some((h, _, hi)) if h + 1 == k => (hi, knot(k + 1)),
                _ => (knot(k), knot(k + 1)),
            };
            have = Some((k, lo, hi));
            *y += lo + (hi - lo) * (*y / apart - k as f32);
        }
    }

    /// Small teeth, as fine as the ground's 2 m nodes show, at knot `k` [m].
    fn teeth(&self, k: i64, x: f64, z: f64) -> f32 {
        if self.jagged == 0.0 {
            return 0.0;
        }
        let n = k * 13;
        let v = 0.6 * value_noise(x, z, 2.7, 801 + n) + 0.4 * value_noise(x, z, 8.0, 807 + n) - 0.5;
        self.jagged * (3.2 * v).clamp(-1.0, 1.0)
    }

    /// Blocks some 9 m wide, each at a height of its own, at knot `k` [m]: the nearest of strewn points gives it.
    fn block(&self, k: i64, x: f64, z: f64) -> f32 {
        const WIDE: f64 = 9.0;
        if self.blocks == 0.0 {
            return 0.0;
        }
        let n = k * 13;
        let (i, j) = ((x / WIDE).floor() as i64, (z / WIDE).floor() as i64);
        let mut best = (f64::INFINITY, 0.0);
        for (a, b) in (-1..=1).flat_map(|a| (-1..=1).map(move |b| (i + a, j + b))) {
            let h = |k: i64| hash(a, b * 37 + k + n);
            let d = (x - (a as f64 + h(811) as f64) * WIDE).powi(2) + (z - (b as f64 + h(821) as f64) * WIDE).powi(2);
            if d < best.0 {
                best = (d, 2.0 * h(823) - 1.0);
            }
        }
        self.blocks * best.1
    }

    /// How far out line `k` stands at a place [m], `thin` the thinner of the rows beside it: a bed leans out to its top and
    /// its ledge goes back in. Nothing where a row has run out, so that lines that meet stay together.
    fn stands_out(&self, k: i64, thin: f32, x: f64, z: f64) -> f32 {
        let p = k.div_euclid(2);
        let foot = k.rem_euclid(2) == 0;
        let has = |p: i64| self.there(p, x, z) * (0.4 + 0.6 * self.ledge(p) / LEDGE);
        let has = if foot { 0.5 * (has(p) + has(p - 1)) } else { has(p) };
        let here = value_noise(x, z, 11.0, 401 + k * 7);
        let far = PUSH * (0.4 * here + 1.1 * has).min(MOST) * (thin / 0.8).min(1.0);
        if foot { -far } else { far }
    }

    /// The colour of a piece of row `k` whose middle is at a place and level `g`, over the ground's own; `bare`: the steep ground's there.
    fn tone(&self, [own, bare]: [Rgba; 2], k: i64, g: f32, [x, z]: P2, y: f32) -> Rgba {
        let p = k.div_euclid(2);
        let lie = self.aslant(x, z, y);
        let pale = 0.5 * value_noise(g as f64, 0.0, 15.0, 501) + 0.5 * noise3(x, lie, z, [34.0, 14.0], 503);
        let ochre = noise3(x, lie, z, [24.0, 13.0], 509);
        let c = mix(own, over(bare, PALE), 0.75 * smooth01((pale - 0.45) / 0.15));
        let c = mix(c, over(bare, GREY), 0.55 * smooth01((0.44 - pale) / 0.14));
        let c = mix(c, over(bare, OCHRE), 0.55 * smooth01((ochre - 0.58) / 0.12));
        // (streaks run down the face, whatever the beds do)
        let streak = smooth01((value_noise(x, z, 3.6, 521) - 0.60) / 0.12) * smooth01((noise3(x, y, z, [15.0, 45.0], 523) - 0.42) / 0.16);
        let bed = 0.90 + 0.18 * (0.5 * hash(p, 541) + 0.5 * value_noise(x, z, 9.0, 547 + p));
        // (a ledge: shade, and what grows there)
        let ledge = if k.rem_euclid(2) == 0 { 0.0 } else { self.there(p, x, z) };
        shade(c, (1.0 - 0.30 * streak) * bed * (1.0 - 0.36 * ledge))
    }

    /// Where the lines cross the ground between two corners that are not pushed, from `a` to `b`: the points that a triangle in rows has
    /// on that side (`rows`, to the bit).
    fn crossed(&self, a: Corner, b: Corner) -> Vec<Vec3> {
        let (g, h) = (self.level(a.x, a.z, a.at.y), self.level(b.x, b.z, b.at.y));
        let by = self.jagged + self.blocks;
        let (p0, p1) = (self.three(g.min(h) - by) - 3, self.three(g.max(h) + by) + 6);
        let at = [a, b].map(|c| self.lines(p0, p1, c.x, c.z));
        let row = [(&at[0], g), (&at[1], h)].map(|(l, g)| l.partition_point(|y| *y <= g) - 1);
        let first = (a.at.x, a.at.z) < (b.at.x, b.at.z);
        let point = |r: usize| {
            let (from, to) = (g - at[0][r], h - at[1][r]);
            if first { a.at.lerp(b.at, from / (from - to)) } else { b.at.lerp(a.at, to / (to - from)) }
        };
        let mut all: Vec<Vec3> = (row[0].min(row[1]) + 1..=row[0].max(row[1])).map(point).collect();
        if row[0] > row[1] {
            all.reverse();
        }
        all
    }

    /// The triangle in rows, added to `out`; false: nothing of it is rock. `slope` is its own, `own` its colour without them,
    /// `bare` that of steep ground there.
    pub fn rows(&self, c: [Corner; 3], slope: f32, own: Rgba, bare: Rgba, out: &mut Vec<Row>) -> bool {
        // (by its corners alone, however steep it is itself: the triangle beside it cuts the edge between them too)
        let most = c.iter().map(|c| c.share).fold(0.0, f32::max);
        if most == 0.0 {
            return false;
        }
        let share = Rock::weight(slope) * most;
        let g = c.map(|c| self.level(c.x, c.z, c.at.y));
        let (lo, hi) = (g[0].min(g[1]).min(g[2]), g[0].max(g[1]).max(g[2]));
        // The lines at each corner, and the row it is in; a line runs straight from corner to corner. (Three beds more than the
        // jitter can bring in on either side: how thin the rows beside a line are is then the same from every triangle.)
        let by = self.jagged + self.blocks;
        let (p0, p1) = (self.three(lo - by) - 3, self.three(hi + by) + 6);
        let at = c.map(|c| self.lines(p0, p1, c.x, c.z));
        let row: [usize; 3] = std::array::from_fn(|e| at[e].partition_point(|y| *y <= g[e]) - 1);
        let (r0, r1) = (row[0].min(row[1]).min(row[2]), row[0].max(row[1]).max(row[2]));
        let line = |r: usize| 2 * p0 + r as i64;
        let far = |e: usize, r: usize| {
            let y = &at[e];
            if c[e].push == 0.0 { 0.0 } else { self.stands_out(line(r), (y[r] - y[r - 1]).min(y[r + 1] - y[r]), c[e].x, c[e].z) }
        };
        let outs: [Vec<f32>; 3] = std::array::from_fn(|e| (r0..=r1 + 1).map(|r| far(e, r)).collect());
        // Each point: where it is on the ground, where it is drawn, its level.
        let corner = |e: usize| {
            let (r, y) = (row[e], &at[e]);
            let f = ((g[e] - y[r]) / (y[r + 1] - y[r]).max(1e-6)).clamp(0.0, 1.0);
            let o = outs[e][r - r0] * (1.0 - f) + outs[e][r + 1 - r0] * f;
            (c[e].at, c[e].at + c[e].out * c[e].push * o, g[e])
        };
        // (where line r crosses the edge between two corners, the same from both its ends)
        let crossing = |e: usize, d: usize, r: usize| {
            let (a, d) = if (c[e].at.x, c[e].at.z) < (c[d].at.x, c[d].at.z) { (e, d) } else { (d, e) };
            let (ha, hd) = (g[a] - at[a][r], g[d] - at[d][r]);
            let f = ha / (ha - hd);
            let mix = |a: f32, d: f32| a + (d - a) * f;
            let p = c[a].at.lerp(c[d].at, f);
            let o = c[a].out.lerp(c[d].out, f) * mix(c[a].push, c[d].push) * mix(outs[a][r - r0], outs[d][r - r0]);
            (p, p + o, mix(g[a], g[d]))
        };
        for r in r0..=r1 {
            let mut poly: Vec<(Vec3, Vec3, f32)> = Vec::with_capacity(6);
            for e in 0..3 {
                let d = (e + 1) % 3;
                if row[e] == r {
                    poly.push(corner(e));
                }
                let ends = if row[d] > row[e] { [r, r + 1] } else { [r + 1, r] };
                poly.extend(ends.into_iter().filter(|l| (row[e] >= *l) != (row[d] >= *l)).map(|l| crossing(e, d, l)));
            }
            if poly.len() < 3 {
                continue;
            }
            let n = poly.len() as f32;
            let m = poly.iter().map(|p| p.0).sum::<Vec3>() / n;
            let level = poly.iter().map(|p| p.2).sum::<f32>() / n;
            let place = [crate::meshes::wx(m.x), crate::meshes::wz(m.z)];
            let colour = if share == 0.0 { own } else { mix(own, self.tone([own, bare], line(r), level, place, m.y), share) };
            for e in 1..poly.len() - 1 {
                let tri = [poly[0].1, poly[e].1, poly[e + 1].1];
                // (lines that meet leave nothing between them)
                if tri[0] != tri[1] && tri[1] != tri[2] && tri[2] != tri[0] {
                    out.push(Row { tri, colour });
                }
            }
        }
        true
    }
}

/// Within the first distance of a road's formation the ground has nothing of the look, from the second on all of it [m]: the
/// road's meshes end on the ground's own edges. (Our choice: the finest ground has a node every 2 m.)
const ROAD: [f32; 2] = [2.0, 5.0];

/// How far into the rock a skirt hangs from the edge it is under [m]: more than from the farthest that one row stands out to the
/// deepest that another goes in.
const BEHIND: f32 = 1.5;
const _: () = assert!(BEHIND > 2.0 * DEEPEST);

/// The rise of the measured ground at a place towards the east and the south, over 6 m: the place's own, whichever triangle or
/// chunk asks.
fn rise(t: &SceneTerrain, x: f64, z: f64) -> Vec2 {
    let h = |dx: f64, dz: f64| t.grid().sample(x + dx, z + dz);
    let of = |a: f64, b: f64| Some(((a - b) / 6.0) as f32).filter(|v| v.is_finite()).unwrap_or(0.0);
    Vec2::new(of(h(3.0, 0.0), h(-3.0, 0.0)), of(h(0.0, 3.0), h(0.0, -3.0)))
}

/// How far from a point of the drawn ground a skirt under it hangs, into the rock: nothing where the ground is not steep, or no area
/// gives it a rock. It sinks as the ground behind the point does, so that it stays under a cliff's top that falls away from the edge.
pub(crate) fn behind(t: &SceneTerrain, sh: &Shared, v: Vec3) -> Vec3 {
    let (x, z) = (crate::meshes::wx(v.x), crate::meshes::wz(v.z));
    if road_view::area_look().is_none_or(|l| l.rock_at([x, z]).is_none()) {
        return Vec3::ZERO;
    }
    let r = rise(t, x, z);
    let slope = r.length();
    let w = Rock::weight(slope);
    if w == 0.0 {
        return Vec3::ZERO;
    }
    let (way, far) = (r / slope, BEHIND * w);
    let over = |d: f32| road_view::terrain_y(t, sh, x + (way.x * d) as f64, z + (way.y * d) as f64) as f32 - road_view::GROUND_BOUND as f32;
    // (the point stands on a row, out of the ground or in it: from where the ground has its height)
    let from = ((v.y - over(0.0)) / slope).clamp(-DEEPEST, DEEPEST);
    // The steepest fall from there to the ground over the way in. (The rows behind are pushed too: the ground that much farther on counts
    // with it, and a tenth is the margin.)
    const STEPS: usize = 6;
    let sinks = |d: f32| (over(from + d).min(over(from + d + DEEPEST)) - v.y) / d - 0.1;
    let falls = (1..=STEPS).map(|n| sinks(far * n as f32 / STEPS as f32)).fold(0.0, f32::min);
    Vec3::new(way.x, falls, way.y) * far
}

/// The nodes of the ground of one chunk as corners of its rock, each worked out once.
pub(crate) struct Nodes<'a> {
    t: &'a SceneTerrain,
    sh: &'a Shared,
    ground: &'a ChunkGround,
    look: Arc<AreaLook>,
    /// The rock of each of its areas, by the area's number.
    rocks: Vec<Option<Rock>>,
    kept: RefCell<HashMap<(i64, i64), Corner>>,
}

impl<'a> Nodes<'a> {
    /// None where no area gives a rock: steep ground is drawn as all ground is.
    pub fn new(t: &'a SceneTerrain, sh: &'a Shared, ground: &'a ChunkGround) -> Option<Nodes<'a>> {
        let look = road_view::area_look().filter(|l| l.rocks().any(|r| r.is_some()))?;
        let rocks = look.rocks().map(|r| r.map(|(placed::Rock::Layered(b), from)| Rock::of(b, from))).collect();
        Some(Nodes { t, sh, ground, look, rocks, kept: Default::default() })
    }

    /// The node drawn at `at`.
    pub fn corner(&self, at: Vec3) -> Corner {
        let (x, z) = (crate::meshes::wx(at.x), crate::meshes::wz(at.z));
        let key = (x.round() as i64, z.round() as i64);
        let c = *self.kept.borrow_mut().entry(key).or_insert_with(|| self.made(at, x, z));
        Corner { at, ..c }
    }

    fn made(&self, at: Vec3, x: f64, z: f64) -> Corner {
        let none = Corner { at, x, z, out: Vec3::ZERO, share: 0.0, push: 0.0 };
        if self.look.rock_at([x, z]).is_none() {
            return none;
        }
        let rise = rise(self.t, x, z);
        let slope = rise.length();
        let steep = Rock::weight(slope);
        if steep == 0.0 {
            return none;
        }
        let gap = self.t.formation_gap(x, z).min(1e6) as f32;
        let share = steep * smooth01((gap - ROAD[0]) / (ROAD[1] - ROAD[0]));
        let push = if share == 0.0 || self.still(x, z) { 0.0 } else { share };
        Corner { out: Vec3::new(-rise.x, 0.0, -rise.y) / slope, share, push, ..none }
    }

    /// Whether a node stays where it is, as the triangles round it would part: where pieces of ground of different resolution
    /// meet, near a tunnel's mouth, by a wall that cuts them, and along an area's outline, where its beds
    /// meet another area's or plain rock.
    fn still(&self, x: f64, z: f64) -> bool {
        let res = |(px, pz): (f64, f64)| self.ground.lod(px, pz).map_or_else(|| road_view::piece_res(self.t, self.sh, px, pz), |l| l.res);
        let mut all = road_view::pieces_at(x, z).map(res);
        let r = all.next().expect("a piece at every place");
        if all.any(|o| o != r) || road_view::near_portal(self.sh, x, z) || road_view::wall_by(self.sh, x, z, r) {
            return true;
        }
        // (the middles of the six triangles that meet in a node: a triangle has the beds of its middle)
        const MIDDLES: [P2; 6] = [[2.0, 1.0], [1.0, 2.0], [-1.0, 1.0], [-2.0, -1.0], [-1.0, -2.0], [1.0, -1.0]];
        let of = |m: P2| self.look.rock_at([x + m[0] * r / 3.0, z + m[1] * r / 3.0]);
        let areas = MIDDLES.map(of);
        if areas[1..].iter().all(|a| *a == areas[0]) {
            return false;
        }
        // (said once for each area, by the first node of its seam that is drawn)
        for says in areas.into_iter().flatten().filter_map(|n| self.look.seam(n, [x, z])) {
            bevy::log::info!("{says}");
        }
        true
    }

    /// Whether any triangle of the piece of ground with corner (ax, az), of `n` cells of `res` metres to a side, is rock or lies
    /// beside one that is.
    pub fn in_piece(&self, [ax, az]: P2, res: f64, n: usize) -> bool {
        let at = |i: usize| (i as f64 - 1.0) * res;
        if !self.look.rock_near([ax + at(0), ax + at(n + 2), az + at(0), az + at(n + 2)]) {
            return false;
        }
        (0..n + 3).any(|k| (0..n + 3).any(|i| self.corner(road_view::v3(ax + at(i), 0.0, az + at(k))).share > 0.0))
    }

    /// The rock of a triangle: that of its middle, where an area gives one. With the middle's place.
    fn rock(&self, tri: [Vec3; 3]) -> Option<(&Rock, P2)> {
        let m = (tri[0] + tri[1] + tri[2]) / 3.0;
        let p = [crate::meshes::wx(m.x), crate::meshes::wz(m.z)];
        Some((self.rocks[self.look.rock_at(p)?].as_ref()?, p))
    }

    /// The triangle of the ground in rows, added to `out`, each wound with its front out of the rock; false: nothing of it is
    /// rock, nor cut by any beside it. `tri` is wound as the ground's are, its front down.
    pub fn rows(&self, tri: [Vec3; 3], slope: f32, own: Rgba, out: &mut Vec<Row>) -> bool {
        // (no row could be found for a corner without a height)
        if tri.iter().any(|v| !v.is_finite()) {
            return false;
        }
        let c = [tri[0], tri[2], tri[1]].map(|v| self.corner(v));
        let Some((rock, p)) = self.rock(tri).filter(|_| c.iter().any(|c| c.share > 0.0)) else {
            return self.beside(&c.map(|c| c.at), tri, own, out);
        };
        rock.rows(c, slope, own, road_view::steep_earth(p), out)
    }

    /// The points that the triangle across the side from `a` to `b` has on it, where that one is cut in rows: whatever is drawn on
    /// this side, whose third corner is `third`, takes them too. Else sky shows between the two in single pixels, as a point lies a
    /// hair off the straight side.
    fn across(&self, a: Vec3, b: Vec3, third: Vec3) -> Vec<Vec3> {
        // (its third corner: the ground's nodes are a lattice)
        let mut over = a + b - third;
        let c = [a, b, over].map(|v| self.corner(v));
        if c.iter().all(|c| c.share == 0.0) {
            return Vec::new();
        }
        // (a wall's cut, which has no rows, goes before them)
        over.y = self.ground.drawn_y(self.t, self.sh, c[2].x, c[2].z) as f32;
        if !over.is_finite() {
            return Vec::new();
        }
        if road_view::wall_cut_tri(self.t, self.sh, [a, b, over]).is_some() {
            return Vec::new();
        }
        self.rock([a, b, over]).map_or(Vec::new(), |(r, _)| r.crossed(c[0], c[1]))
    }

    /// A polygon of the ground, all of the triangle `tri` or a part of it that a wall has cut off, with the points that the triangles
    /// beside it have on its sides, as triangles added to `out`, wound as it is. False: there are none.
    pub fn beside(&self, poly: &[Vec3], tri: [Vec3; 3], own: Rgba, out: &mut Vec<Row>) -> bool {
        let mut round = Vec::new();
        for (n, a) in poly.iter().enumerate() {
            let b = poly[(n + 1) % poly.len()];
            round.push(*a);
            // (a side that a wall crosses is cut by it from both sides, and has no rows)
            if tri.contains(a) && tri.contains(&b) {
                let third = tri.into_iter().find(|v| v != a && *v != b).expect("a triangle's third corner");
                round.extend(self.across(*a, b, third));
            }
        }
        if round.len() == poly.len() {
            return false;
        }
        let m = poly.iter().copied().sum::<Vec3>() / poly.len() as f32;
        out.extend((0..round.len()).map(|n| Row { tri: [m, round[n], round[(n + 1) % round.len()]], colour: own }));
        true
    }

    /// Whether the edge between two nodes has moved with the rows on it.
    pub fn moved(&self, a: Vec3, b: Vec3) -> bool {
        [a, b].iter().any(|v| self.corner(*v).push > 0.0)
    }
}

/// A tone on this ground.
fn over(bare: Rgba, tone: [f32; 3]) -> Rgba {
    let [r, g, b] = std::array::from_fn(|k| (bare[k] * tone[k]).min(1.0));
    [r, g, b, 1.0]
}

/// Smooth noise in space, 0 to 1: `across` and `up` say how far apart its nodes are [m].
fn noise3(x: f64, y: f32, z: f64, [across, up]: P2, seed: i64) -> f32 {
    let f = y as f64 / up;
    let (k, u) = (f.floor() as i64, smooth01(f.fract().rem_euclid(1.0) as f32));
    let at = |k: i64| value_noise(x, z, across, seed + 1009 * k);
    at(k) + (at(k + 1) - at(k)) * u
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::blend::hash;

    const OWN: Rgba = [0.7, 0.7, 0.65, 1.0];
    /// The steep ground of the Busa, whose photographs the tones are from (`assets/overrides/ours/busa.ron`: B9B5AA).
    const BARE: Rgba = [185.0 / 255.0, 181.0 / 255.0, 170.0 / 255.0, 1.0];
    const FROM: P2 = [101_000.0, -13_000.0];

    fn castle() -> Beds {
        Beds { thick_m: 0.0, slant_deg: 33.0, falls_to_deg: 261.0, jagged_m: 1.5, ..Beds::default() }
    }

    /// The default settings, the castle rock's, and every setting at an end of its bounds.
    fn all() -> Vec<Rock> {
        let least = Beds { thick_m: 0.0, slant_deg: 0.0, falls_to_deg: 0.0, jagged_m: 0.0, lift_m: -500.0 };
        let most = Beds { thick_m: 18.0, slant_deg: 60.0, falls_to_deg: 359.0, jagged_m: 5.0, lift_m: 500.0 };
        let mixed = Beds { thick_m: 6.0, ..most };
        [Beds::default(), castle(), least, most, mixed].map(|b| Rock::of(b, FROM)).to_vec()
    }

    /// Numbers from 0 to 1, always the same.
    fn dice() -> impl FnMut() -> f64 {
        let mut n = 0;
        move || {
            n += 1;
            hash(n, 4242) as f64
        }
    }

    /// A sheet of steep ground on nodes 2 m apart, rough, at height `y`, pushed but on its border.
    fn sheet(y: f64, n: usize, pushed: f32) -> Vec<[Corner; 3]> {
        let node = |i: usize, k: usize| {
            let (x, z) = (2.0 * i as f64, 2.0 * k as f64);
            let h = y + 3.7 * z + 1.5 * hash(i as i64, 77 + k as i64) as f64;
            let edge = i == 0 || k == 0 || i == n || k == n;
            let at = Vec3::new(x as f32, h as f32, z as f32);
            Corner { at, x: FROM[0] + x, z: FROM[1] + z, out: Vec3::NEG_Z, share: 1.0, push: if edge { 0.0 } else { pushed } }
        };
        let cells = (0..n).flat_map(|k| (0..n).map(move |i| (i, k)));
        cells.flat_map(|(i, k)| [[node(i, k), node(i + 1, k), node(i + 1, k + 1)], [node(i, k), node(i + 1, k + 1), node(i, k + 1)]]).collect()
    }

    fn slope(c: &[Corner; 3]) -> f32 {
        let n = (c[1].at - c[0].at).cross(c[2].at - c[0].at).normalize();
        (1.0 - n.y * n.y).sqrt() / n.y.abs()
    }

    fn cut(r: &Rock, c: [Corner; 3]) -> Vec<Row> {
        let mut out = Vec::new();
        assert!(r.rows(c, slope(&c), OWN, BARE, &mut out));
        out
    }

    fn area(t: [Vec3; 3]) -> f32 {
        0.5 * (t[1] - t[0]).cross(t[2] - t[0]).length()
    }

    #[test]
    fn under_sixty_degrees_there_is_no_row() {
        let w = |deg: f32| Rock::weight(deg.to_radians().tan());
        assert_eq!([0.0, 45.0, 59.9].map(w), [0.0; 3]);
        assert!(w(62.0) > 0.0 && w(62.0) < w(66.0) && w(66.0) < 1.0);
        assert_eq!([68.1, 89.0].map(w), [1.0; 2]);
        let r = Rock::of(Beds::default(), FROM);
        let steep = sheet(100.0, 2, 1.0)[0];
        let mut out = Vec::new();
        assert!(!r.rows(steep.map(|c| Corner { share: 0.0, push: 0.0, ..c }), 3.7, OWN, BARE, &mut out) && out.is_empty());
        // Flat ground beside a cliff follows the corner that the cliff's own triangles push, in its own colour.
        assert!(steep.iter().any(|c| c.push > 0.0));
        assert!(r.rows(steep, 0.5, OWN, BARE, &mut out) && out.iter().all(|r| r.colour == OWN));
        // And one that is not pushed is cut all the same, as the triangles beside it are.
        let mut out = Vec::new();
        assert!(r.rows(steep.map(|c| Corner { push: 0.0, ..c }), 0.5, OWN, BARE, &mut out) && out.iter().all(|r| r.colour == OWN));
    }

    /// At any height and place and with any settings: no line stands over the one after it.
    #[test]
    fn lines_keep_their_order() {
        let mut d = dice();
        for (n, r) in all().iter().enumerate() {
            for _ in 0..2000 {
                let (x, z) = (FROM[0] + 9000.0 * (d() - 0.5), FROM[1] + 9000.0 * (d() - 0.5));
                let g = r.level(x, z, (-500.0 + 9500.0 * d()) as f32);
                let p = r.three(g);
                let l = r.lines(p, p + 6, x, z);
                assert_eq!(l.len(), 13, "settings {n}");
                assert!(l.windows(2).all(|w| w[0] <= w[1]), "settings {n} at {x}, {z}: {l:?}");
            }
        }
    }

    /// Every edge between two pieces is run along once each way: no gap, no piece turned over. What is left open is the
    /// sheet's own border.
    #[test]
    fn a_sheet_of_rock_has_no_hole() {
        for (n, r) in all().iter().enumerate() {
            for y in [-500.0, 0.0, 180.0, 9000.0] {
                let mut open: HashMap<[[u32; 3]; 2], i32> = HashMap::new();
                let mut rows = 0;
                for c in sheet(y, 6, 1.0) {
                    for row in cut(r, c) {
                        rows += 1;
                        let k = row.tri.map(|p| p.to_array().map(|v| (v + 0.0).to_bits()));
                        for e in 0..3 {
                            let (a, b) = (k[e], k[(e + 1) % 3]);
                            *open.entry([a, b]).or_default() += 1;
                            *open.entry([b, a]).or_default() -= 1;
                        }
                    }
                }
                open.retain(|_, v| *v != 0);
                assert!(rows >= 72 && !open.is_empty(), "settings {n}: {rows} rows");
                for (e, v) in open {
                    let [a, b] = e.map(|p| p.map(f32::from_bits));
                    let on = |k: usize, at: f32| (a[k] - at).abs() < 1e-3 && (b[k] - at).abs() < 1e-3;
                    assert!(v.abs() == 1 && (on(0, 0.0) || on(0, 12.0) || on(2, 0.0) || on(2, 12.0)), "settings {n}, height {y}: open at {a:?} to {b:?}");
                }
            }
        }
    }

    #[test]
    fn without_a_push_the_rows_are_the_triangle() {
        for r in all() {
            for c in sheet(180.0, 4, 0.0) {
                let whole = area(c.map(|c| c.at));
                let sum: f32 = cut(&r, c).iter().map(|r| area(r.tri)).sum();
                assert!((sum - whole).abs() < 1e-3 * whole, "{sum} for {whole}");
            }
        }
    }

    /// The same pieces come with the push and without it, each corner at most `DEEPEST` from where it was, and level.
    #[test]
    fn no_row_goes_deeper_than_deepest() {
        for (n, r) in all().iter().enumerate() {
            let mut most = 0.0f32;
            for (a, b) in sheet(180.0, 8, 1.0).into_iter().zip(sheet(180.0, 8, 0.0)) {
                let (a, b) = (cut(r, a), cut(r, b));
                let far = |a: &Vec<Row>, b: &Vec<Row>| a.iter().zip(b).flat_map(|(a, b)| (0..3).map(|k| a.tri[k] - b.tri[k]).collect::<Vec<_>>()).collect::<Vec<_>>();
                if a.len() == b.len() {
                    for d in far(&a, &b) {
                        assert!(d.length() <= DEEPEST + 1e-3 && d.y.abs() < 1e-3, "settings {n}: {d:?}");
                        most = most.max(d.length());
                    }
                }
            }
            assert!(most > 0.1, "settings {n}: pushed {most} m at the most");
        }
    }

    #[test]
    fn the_slant_falls_where_it_says() {
        // (level for level, a kilometre off; the beds wander by some 8 m to either side of it)
        let r = Rock::of(castle(), FROM);
        let g = |bearing: f64| {
            let (s, c) = bearing.to_radians().sin_cos();
            r.level(FROM[0] + 1000.0 * s, FROM[1] - 1000.0 * c, 0.0) - r.level(FROM[0], FROM[1], 0.0)
        };
        // A bed that lies at one level is lower where the level of the ground is higher.
        let fall = 1000.0 * 33f32.to_radians().tan();
        for (bearing, want) in [(261.0, fall), (81.0, -fall), (171.0, 0.0), (351.0, 0.0)] {
            assert!((g(bearing) - want).abs() < 17.0, "{bearing}: {} for {want}", g(bearing));
        }
    }

    /// Beds that are lifted are the same beds, so much higher up the face.
    #[test]
    fn a_lift_moves_the_beds_up() {
        let level = |lift_m: f64| Rock::of(Beds { lift_m, ..castle() }, FROM).level(FROM[0] + 40.0, FROM[1], 200.0);
        assert!((level(0.0) - level(12.5) - 12.5).abs() < 1e-3, "{} and {}", level(0.0), level(12.5));
    }

    /// The beds' heights, before any pinches out.
    fn beds(r: &Rock) -> Vec<f32> {
        (0..300).map(|p| r.foot(p + 1) - r.foot(p)).collect()
    }

    #[test]
    fn a_thick_bed_stands_now_and_then_among_thin_ones() {
        let of = |thick_m: f64| beds(&Rock::of(Beds { thick_m, ..Beds::default() }, FROM));
        let (with, without) = (of(18.0), of(0.0));
        let thick = with.iter().filter(|t| **t > 15.0).count();
        assert!((8..=25).contains(&thick), "{thick} thick beds of {}", with.len());
        assert!(with.iter().all(|t| *t < 21.0) && without.iter().all(|t| *t < 9.0));
        let mean = |b: &[f32]| b.iter().sum::<f32>() / b.len() as f32;
        // (the ledges have one share of every bed where none is thick, else each its own)
        let shares = |thick_m: f64| (0..300).map(|p| Rock::of(Beds { thick_m, ..Beds::default() }, FROM).ledge(p)).fold((1.0f32, 0.0f32), |w, l| (w.0.min(l), w.1.max(l)));
        assert_eq!(shares(0.0), (LEDGE, LEDGE));
        assert!(shares(6.0).0 < 0.05 && shares(6.0).1 > 0.5, "{:?}", shares(6.0));
        assert!((mean(&with) - 6.0).abs() < 0.2 && (mean(&without) - 6.0).abs() < 0.2, "{}, {}", mean(&with), mean(&without));
    }

    /// An edge goes up or down by `jagged_m` in teeth and by twice that in blocks.
    #[test]
    fn blocks_go_twice_as_far_as_teeth() {
        let r = Rock::of(Beds { jagged_m: 1.5, ..Beds::default() }, FROM);
        let far = |of: &dyn Fn(i64, f64, f64) -> f32| (0..5000).map(|k| of(k % 7, FROM[0] + 3.7 * k as f64, FROM[1] - 1.3 * k as f64).abs()).fold(0.0, f32::max);
        let (teeth, blocks) = (far(&|k, x, z| r.teeth(k, x, z)), far(&|k, x, z| r.block(k, x, z)));
        assert!((1.45..=1.5).contains(&teeth) && (2.9..=3.0).contains(&blocks), "teeth {teeth} m, blocks {blocks} m");
    }

    /// On other rock the tones are that rock's: as much lighter, darker or warmer than it as they are at the Busa, where they are the
    /// photographs' own.
    #[test]
    fn the_tones_follow_the_rock_they_lie_on() {
        let near = |a: Rgba, b: Rgba| a.iter().zip(b).all(|(a, b)| (a - b).abs() < 0.002);
        assert!(near(over(BARE, PALE), [0.86, 0.83, 0.75, 1.0]) && near(over(BARE, OCHRE), [0.77, 0.68, 0.53, 1.0]) && near(over(BARE, GREY), [0.50, 0.50, 0.49, 1.0]));
        let r = Rock::of(Beds::default(), FROM);
        let light = |own: Rgba| {
            let mut out = Vec::new();
            sheet(180.0, 8, 1.0).into_iter().for_each(|c| assert!(r.rows(c, slope(&c), own, own, &mut out)));
            let all: Vec<f32> = out.iter().map(|r| r.colour[0]).collect();
            (all.iter().fold(9.0f32, |a, b| a.min(*b)), all.iter().fold(0.0f32, |a, b| a.max(*b)))
        };
        let (dark, half) = (light([0.4, 0.4, 0.4, 1.0]), light([0.2, 0.2, 0.2, 1.0]));
        assert!((dark.0 - 2.0 * half.0).abs() < 1e-3 && (dark.1 - 2.0 * half.1).abs() < 1e-3, "{dark:?} and {half:?}");
        // (never brighter than white)
        assert!(light([1.0; 4]).1 <= 1.08);
    }

    #[test]
    fn the_rows_have_tones() {
        let r = Rock::of(Beds::default(), FROM);
        let tones: Vec<Rgba> = sheet(180.0, 8, 1.0).into_iter().flat_map(|c| cut(&r, c)).map(|r| r.colour).collect();
        let light: Vec<f32> = tones.iter().map(|c| c[0] + c[1] + c[2]).collect();
        let (lo, hi) = light.iter().fold((9.0f32, 0.0f32), |w, v| (w.0.min(*v), w.1.max(*v)));
        assert!(hi - lo > 0.3, "from {lo} to {hi}");
        assert!(tones.iter().flatten().all(|v| (0.0..=1.0).contains(v)));
    }
}

//! The CC Baker: open data under CC BY and like terms in, the scene bricks' folder `open/` out
//! (format v12, `m7_open_format`; docs/superpowers/specs/2026-12-25-sources-apart-design.md).
//!
//! **Nothing of the map can come in.** The baker reads one input folder through one door
//! ([`m7_inputs::Inputs`]), which stops on a file that is not on the reviewed list, whose source
//! is under a licence it does not take or whose content is not what its folder holds ([`TAKES`]); its crate depends on no reader or format of the map
//! (`outside.rs`, `crates/m7-cells/tests/walls.rs`). What needs a line of the map is the game's.
//!
//! - **It knows no source.** Which there are, under which licence, and what each folder holds is
//!   said in `packaging/inputs/open-sources.ron`; where a file lies, in which coordinates, how
//!   close its pixels are and how its numbers are heights, by the file itself (`heights.rs`).
//! - **What it is told beside its sources** ([`rules`]): a file given at each run, with pieces of
//!   ground by their coordinates and what is switched on there. A brick has the part in its cell.
//! - **As measured.** No road is cut into the ground and no lake or sea has a bed: both take
//!   the map. A small hole in the ground is closed from the ground round it (`holes.rs`) before
//!   anything else is made; a wide one is left a hole, but for what a surveyed map near it gives.
//! - **What stands on the ground**, its tops and its flat parts are the surface model over the ground
//!   (`canopy.rs`); terrace walls are the ground's own steps (`steps.rs`). Houses are the outlines of an open technical
//!   map (`houses.rs`), all it has: whether a place shows them is the game's to say, since that takes the map.
//! - **Which bricks**: those with a height in their cell, or of them the ones asked for: a brick is
//!   the same bytes either way. A cell of the far ground is there when its box meets a
//!   brick's, grown by [`REACH`].
//! - **A level platform** a rule puts somewhere is an object of its own in each brick it lies in. Such a brick
//!   is there also where nothing was measured: its ground is one wide hole.
//! - **Regions that meet are one ground**: at each node the region named first on the list has
//!   the word, for the ground and for what stands on it, and the rest is found on that.
//! - **Where no lidar was flown** the ground can be made from a surveyed map's heights and the coarse model
//!   ([`survey`]). It has no word where there is a measured height, and changes nothing found on those.
//! - **What the tops are** (a tree, a roof, a bridge) takes the map too.

mod canopy;
mod coarse;
mod heights;
mod holes;
mod houses;
mod lidar;
mod mosaic;
mod nodes;
#[cfg(test)]
mod outside;
pub mod rules;
mod shapes;
mod steps;
mod survey;
mod system;
mod tiff;

use coarse::Coarse;
use lidar::{Dem, Files, Region};
use m7_cells::cut::{Cutter, Part};
use m7_cells::object::{write_set, LEVEL};
use m7_cells::s2cell::{latlon_of_xyz, Cell};
use m7_cells::s2frame::S2Frame;
use m7_cells::{geo, geo::FRAME_LEVEL};
use m7_inputs::{Form, Inputs, Takes};
use m7_open_format::{frame_of, platform, Area, Far, Ground, Nodes, Object, Platform, Step, Top, FAR_LEVEL, FAR_NODE, FOLDER, LICENCE, NODE, NONE, POSTS};
use rules::Rules;
use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;

/// What this baker takes: heights as GeoTIFFs and as a map's, and outlines as text, under a licence that asks for the credit alone. A
/// folder of it holds the ground of a region, what stands on it as seen from above, its houses, the coarse
/// model (ground seen from far, and posts in the lidar's holes), or a surveyed map with heights, as shapefiles,
/// from which ground is made where no lidar is (`survey.rs`). A source's name is the same in its
/// description, in the input folder's list and in the bricks, and its credit goes out in the licence.
pub const TAKES: Takes = Takes {
    licences: &["CC BY 4.0", "Copernicus DEM licence"],
    roles: &[("ground", Form::HeightTiff), ("surface", Form::HeightTiff), ("coarse", Form::HeightTiff), ("outlines", Form::Outlines), ("surveyed", Form::Shapes)],
    keys: &["copied_cells_m", "copied_cells_on", heights::KEYS[0], heights::KEYS[1], heights::KEYS[2], heights::KEYS[3], heights::KEYS[4], heights::KEYS[5], heights::KEYS[6], houses::CODES, survey::KEYS[0], survey::KEYS[1], survey::KEYS[2], survey::KEYS[3], survey::KEYS[4], survey::KEYS[5], survey::KEYS[6]],
};
/// How far round a brick the coarse model's far ground goes [m] (as far as the game's far
/// view reaches past a region).
pub const REACH: f64 = 32_000.0;
/// Whole centimetres of a height [m] (through `f32`, as the baked scenes keep heights).
fn cm(h: f64) -> Option<i32> {
    h.is_finite().then(|| (h as f32 as f64 * 100.0).round() as i32)
}

/// The nodes of a box [x0, x1, z0, z1] every `step` metres: [i0, k0, i1, k1], one more all round.
fn window([x0, x1, z0, z1]: [f64; 4], step: f64) -> [i64; 4] {
    [(x0 / step).floor() as i64 - 1, (z0 / step).floor() as i64 - 1, (x1 / step).ceil() as i64 + 1, (z1 / step).ceil() as i64 + 1]
}

/// The coarse model's posts in brick `c` round each node that has no height, its own or not.
fn posts_round(f: &S2Frame, c: Cell, m: &Models, coarse: &Coarse) -> Nodes {
    /// (as far as two posts along a meridian and across, and a node)
    const FAR: f64 = 100.0;
    let t = geo::Tangent::of_cell(c.parent(FRAME_LEVEL));
    let b = f.bbox(c);
    let [i0, k0, i1, k1] = window([b[0] - FAR, b[1] + FAR, b[2] - FAR, b[3] + FAR], NODE);
    let mut near = BTreeSet::new();
    let mut last = None;
    for k in k0..=k1 {
        for i in i0..=i1 {
            if m.at(i, k).is_some_and(|a| m.height(a).is_finite()) {
                continue;
            }
            let ll = t.local_to_latlon(i as f64 * NODE, k as f64 * NODE);
            let at = ((ll[0] * POSTS).floor() as i64, (ll[1] * POSTS).floor() as i64);
            // (the four posts round the node and the ones past them, which the nodes beside
            // a hole need)
            if last.replace(at) != Some(at) {
                near.extend((-1..=2).flat_map(|a| (-1..=2).map(move |b| (at.1 + b, -(at.0 + a)))));
            }
        }
    }
    near.retain(|p| Cell::of_latlon(-p.1 as f64 / POSTS, p.0 as f64 / POSTS, LEVEL) == c);
    if near.is_empty() {
        return Nodes::default();
    }
    let box_of = near.iter().fold([i64::MAX, i64::MAX, i64::MIN, i64::MIN], |b, p| [b[0].min(p.0), b[1].min(p.1), b[2].max(p.0), b[3].max(p.1)]);
    Nodes::of(box_of, |i, k| near.contains(&(i, k)).then(|| coarse.post(-k, i)).flatten().and_then(cm))
}

/// The parts of a step in a cell. (A cut is put on the whole numbers a step is kept to, the same in
/// both parts.)
fn cut_step(s: &Step, c: &Cutter) -> Vec<Step> {
    let pts: Vec<[f64; 2]> = s.pts.iter().map(|p| p.map(|v| v as f64 / 100.0)).collect();
    let whole = |v: f64, of: i64| ((v / of as f64).round() as i64 * of) as i32;
    let between = |v: &[i32], at: f64| {
        let n = at.floor() as usize;
        let t = at - n as f64;
        if t == 0.0 { v[n] } else { whole(v[n] as f64 + t * (v[n + 1] - v[n]) as f64, steps::LEVEL) }
    };
    let one = |p: Part| Step {
        pts: p.pts.iter().map(|q| q.map(|v| whole(v * 100.0, steps::PLACE))).collect(),
        foot: p.at.iter().map(|a| between(&s.foot, *a)).collect(),
        top: p.at.iter().map(|a| between(&s.top, *a)).collect(),
    };
    c.line(&pts).into_iter().map(one).filter(|p| p.pts.windows(2).any(|w| w[0] != w[1])).collect()
}

/// The part of an area of the rules in a cell; None: none of it.
fn cut_area(a: &rules::Area, f: &S2Frame, c: &Cutter) -> Option<Area> {
    cut_outline(&a.outline, f, c).map(|outline| Area { outline, houses_from_lidar: a.houses_from_lidar })
}

/// The part of a rule's outline in a cell [cm]; None: none of it.
fn cut_outline(ring: &[m7_cells::outline::Corner], f: &S2Frame, c: &Cutter) -> Option<Vec<[i32; 2]>> {
    let xyz: Vec<[f64; 3]> = ring.iter().map(|p| m7_cells::s2cell::xyz_of_latlon(p[0] as f64 / 1e7, p[1] as f64 / 1e7)).collect();
    // (a frame is good for its own side of the earth alone)
    if xyz.iter().any(|p| (0..3).map(|k| p[k] * f.p0[k]).sum::<f64>() < 0.9) {
        return None;
    }
    let ring: Vec<[f64; 2]> = xyz.iter().map(|p| f.local_of(*p)).collect();
    let mut outline: Vec<[i32; 2]> = c.ring(&ring).iter().map(|p| p.map(|v| (v * 100.0).round() as i32)).collect();
    outline.dedup();
    if outline.len() > 1 && outline.first() == outline.last() {
        outline.pop();
    }
    (outline.len() >= 3).then_some(outline)
}

/// The platforms of the rules by brick, those of `asked`; and of each platform whether it is in one.
fn platforms(all: &[rules::Platform], asked: impl Fn(&Cell) -> bool) -> (BTreeMap<Cell, Vec<Platform>>, Vec<bool>) {
    let mut by: BTreeMap<Cell, Vec<Platform>> = BTreeMap::new();
    let mut met = vec![false; all.len()];
    for (p, met) in all.iter().zip(&mut met) {
        let at: Vec<[f64; 2]> = p.outline.iter().map(|q| [q[0] as f64 / 1e7, q[1] as f64 / 1e7]).collect();
        for c5 in at.iter().map(|q| Cell::of_latlon(q[0], q[1], FRAME_LEVEL)).collect::<BTreeSet<_>>() {
            let f = frame_of(c5);
            let pts = at.iter().map(|q| f.local_of(m7_cells::s2cell::xyz_of_latlon(q[0], q[1])));
            let b = pts.fold([f64::MAX, f64::MIN, f64::MAX, f64::MIN], |b, q| [b[0].min(q[0]), b[1].max(q[0]), b[2].min(q[1]), b[3].max(q[1])]);
            for c in f.cells_meeting(b, LEVEL, 1000.0).into_iter().filter(|c| c.parent(FRAME_LEVEL) == c5 && asked(c)) {
                if let Some(outline) = cut_outline(&p.outline, &f, &Cutter::new(&f, c)) {
                    by.entry(c).or_default().push(Platform { outline, top: p.top, thick: p.thick, surface: p.surface });
                    *met = true;
                }
            }
        }
    }
    (by, met)
}

/// Whether one of these nodes that has a value lies in an outline [cm].
fn any_in(n: &Nodes, outline: &[[i32; 2]]) -> bool {
    let cm = NODE as i64 * 100;
    let to = |d: usize| {
        let of = || outline.iter().map(|p| p[d] as i64);
        (of().min().unwrap_or(0).div_euclid(cm), of().max().unwrap_or(-1).div_euclid(cm) + 1)
    };
    let (i, k) = (to(0), to(1));
    (k.0..=k.1).any(|k| (i.0..=i.1).any(|i| n.get(i, k).is_some() && m7_cells::outline::holds(outline, [(i * cm) as i32, (k * cm) as i32])))
}

/// The far ground of a level-9 cell from the coarse model: means of two by two posts [dm].
fn far_cell(c: Cell, coarse: &Coarse) -> Nodes {
    let ll = c.corners_xyz().map(latlon_of_xyz);
    let (lo, hi) = ll.iter().fold(([f64::MAX; 2], [f64::MIN; 2]), |(a, b), p| ([a[0].min(p[0]), a[1].min(p[1])], [b[0].max(p[0]), b[1].max(p[1])]));
    // (a side of the cell, a great circle, bows past its corners' latitudes by less than 40 means)
    let side = 2.0 / POSTS;
    let [i0, k0, i1, k1] = window([lo[1], hi[1], -hi[0], -lo[0]], side);
    let at = |i: i64, k: i64| [(-2 * k) as f64 + 0.5, (2 * i) as f64 + 0.5].map(|s| s / POSTS);
    Nodes::of([i0, k0 - 40, i1, k1 + 40], |i, k| {
        let p = at(i, k);
        if Cell::of_latlon(p[0], p[1], c.level) != c {
            return None;
        }
        let mut sum = 0.0;
        for (a, b) in [(0, 0), (1, 0), (0, 1), (1, 1)] {
            sum += coarse.post(-2 * k + a, 2 * i + b)?;
        }
        Some((sum / 4.0 * 10.0).round() as i32)
    })
}

/// A region's outline, every tenth of a side, as latitudes and longitudes, its box
/// grown by `by` metres.
fn outline(w: &Region, by: f64) -> Vec<[f64; 2]> {
    let (a, b) = ([w.bbox[0] - by, w.bbox[1] - by], [w.bbox[2] + by, w.bbox[3] + by]);
    let at = |k: usize, n: usize| a[k] + (b[k] - a[k]) * n as f64 / 10.0;
    (0..=10).flat_map(|n| [[at(0, n), a[1]], [at(0, n), b[1]], [a[0], at(1, n)], [b[0], at(1, n)]]).map(|u| geo::utm_to_latlon(u[0], u[1], w.zone)).collect()
}

/// The box of some latitudes and longitudes [south, north, west, east].
fn degrees(ll: &[[f64; 2]]) -> [f64; 4] {
    ll.iter().fold([f64::MAX, f64::MIN, f64::MAX, f64::MIN], |o, p| [o[0].min(p[0]), o[1].max(p[0]), o[2].min(p[1]), o[3].max(p[1])])
}

/// The regions in groups of which no two share a brick, each and all in the regions' order: those
/// within a tenth of a degree of each other are in one (7 km at 50 degrees north; a brick's
/// diagonal is under 7).
fn groups(windows: &[Region]) -> Vec<Vec<usize>> {
    let boxes: Vec<[f64; 4]> = windows.iter().map(|w| degrees(&outline(w, 0.0))).collect();
    let near = |a: usize, b: usize| {
        let (a, b) = (boxes[a], boxes[b]);
        a[0] - b[1] < 0.1 && b[0] - a[1] < 0.1 && a[2] - b[3] < 0.1 && b[2] - a[3] < 0.1
    };
    let mut out: Vec<Vec<usize>> = Vec::new();
    for n in 0..windows.len() {
        let (mut mine, rest): (Vec<_>, Vec<_>) = out.into_iter().partition(|g| g.iter().any(|&m| near(m, n)));
        mine.push(vec![n]);
        out = rest;
        out.push(mine.concat());
        out.last_mut().unwrap().sort_unstable();
    }
    out.sort_unstable();
    out
}

/// The ground and the surface of some regions on the nodes of one frame, as measured, and beside them the
/// ground made where none was. What is found on the measured ground is found on it alone.
struct Models {
    /// The first node's numbers in the frame.
    i0: i64,
    k0: i64,
    dtm: Dem,
    dsm: Dem,
    /// The sources of each node's height, and of what stands there: a bit for each of the inputs'.
    whose: Vec<u32>,
    /// Of the surveyed maps, those that meet as one: no two of these have ground at one node.
    made: Vec<survey::Made>,
}

/// Empty nodes round the joined grids: more than the 4 that the search for steps leaves out along
/// its grid's edges, so what is found does not hang on where the grids end. A crown whose peak
/// lies past a window's edge gives a top on the window's last row.
const RIM: i64 = 5;

/// The bit of a source in [`Models::whose`], by its place among the inputs'
/// ([`Sources::held_to`] sees that there are bits enough).
fn bit(source: usize) -> u32 {
    1 << source
}

/// These regions over one frame as one: at each node the first with a height has the word,
/// for the surface too. Small holes in the ground are closed ([`holes::close`]); what stands in them
/// is the first surface there. The grids are the box round all of them and [`RIM`] nodes more, so two
/// regions far apart along a slanting coast hold much empty ground in memory.
///
/// Then the nodes without a height get the ground of the surveyed maps, wherever on the list they are
/// ([`survey::made`]).
fn joined(regions: &[&Region], c5: Cell, coarse: &Coarse, rules: &rules::Survey) -> Result<Models, String> {
    let node = |v: f64| (v / NODE).round() as i64;
    let frame = geo::Tangent::of_cell(c5);
    // (each region's box in nodes: the first, and past the last)
    let (mut all, mut boxes) = (Vec::new(), Vec::new());
    for r in regions {
        if r.survey.is_some() {
            let b = r.bounds(&frame).map(node);
            boxes.push([b[0] - 1, b[1] - 1, b[2] + 2, b[3] + 2]);
            continue;
        }
        let l = r.read(&frame)?;
        let (i, k) = (node(l.dtm.x0), node(l.dtm.z0));
        boxes.push([i, k, i + l.dtm.nx as i64, k + l.dtm.nz as i64]);
        all.push((*r, i, k, l));
    }
    let i0 = boxes.iter().map(|b| b[0]).min().unwrap_or(0) - RIM;
    let k0 = boxes.iter().map(|b| b[1]).min().unwrap_or(0) - RIM;
    let nx = boxes.iter().map(|b| (b[2] - i0 + RIM) as usize).max().unwrap_or(0);
    let nz = boxes.iter().map(|b| (b[3] - k0 + RIM) as usize).max().unwrap_or(0);
    if nx * nz > nodes::MOST {
        return Err(format!("{}: together a grid of {:.0} km by {:.0} km, more than is in memory at once", regions.iter().map(|r| r.name).collect::<Vec<_>>().join(", "), nx as f64 * NODE / 1000.0, nz as f64 * NODE / 1000.0));
    }
    let empty = || Dem { x0: i0 as f64 * NODE, z0: k0 as f64 * NODE, nx, nz, h: vec![f64::NAN; nx * nz] };
    let mut out = Models { i0, k0, dtm: empty(), dsm: empty(), whose: vec![0; nx * nz], made: Vec::new() };
    for (r, i, k, l) in all {
        let (di, dk) = ((i - i0) as usize, (k - k0) as usize);
        for (m, h) in l.dtm.h.iter().enumerate() {
            let to = (m / l.dtm.nx + dk) * nx + m % l.dtm.nx + di;
            let over = l.dsm.as_ref().map_or(f64::NAN, |s| s.h[m]);
            if out.dtm.h[to].is_nan() && (h.is_finite() || (out.dsm.h[to].is_nan() && over.is_finite())) {
                out.dtm.h[to] = *h;
                out.dsm.h[to] = over;
                out.whose[to] = bit(r.source);
            }
        }
    }
    holes::close(&mut out.dtm, &mut out.whose);
    // (a surface over no ground is nothing's height)
    for (n, _) in out.dtm.h.iter().enumerate().filter(|(_, h)| h.is_nan()) {
        out.dsm.h[n] = f64::NAN;
        out.whose[n] = 0;
    }
    // (maps whose ground can meet make it together; one farther off has no say in it)
    let mut together: Vec<Vec<usize>> = Vec::new();
    for n in (0..regions.len()).filter(|&n| regions[n].survey.is_some()) {
        let meet = |m: usize| (0..2).all(|d| boxes[m][d] < boxes[n][d + 2] && boxes[n][d] < boxes[m][d + 2]);
        let (mine, rest): (Vec<_>, Vec<_>) = together.into_iter().partition(|g| g.iter().any(|&m| meet(m)));
        together = rest;
        together.push(mine.into_iter().flatten().chain([n]).collect());
    }
    for g in together {
        let maps: Vec<survey::Map> = g.iter().filter_map(|&n| Some((regions[n].name, regions[n].survey.as_ref()?, bit(regions[n].source)))).collect();
        let made = survey::made(&maps, rules, &out.dtm, &out.whose, (i0, k0), &frame, coarse, coarse.source.map_or(0, bit))?;
        out.made.push(made);
    }
    Ok(out)
}

impl Models {
    /// The place in the grids of the frame's node (i, k).
    fn at(&self, i: i64, k: i64) -> Option<usize> {
        let (a, b) = (i - self.i0, k - self.k0);
        let inside = a >= 0 && b >= 0 && a < self.dtm.nx as i64 && b < self.dtm.nz as i64;
        inside.then(|| b as usize * self.dtm.nx + a as usize)
    }

    /// The ground at a place in the grids: as measured, else as made; NaN where there is neither.
    fn height(&self, a: usize) -> f64 {
        let h = self.dtm.h[a];
        if h.is_nan() { self.of_made(a).map_or(h, |m| m.0) } else { h }
    }

    /// What gave it.
    fn from(&self, a: usize) -> u32 {
        if self.dtm.h[a].is_nan() { self.of_made(a).map_or(0, |m| m.1) } else { self.whose[a] }
    }

    fn of_made(&self, a: usize) -> Option<(f64, u32)> {
        self.made.iter().find_map(|m| m.at(a, self.dtm.nx))
    }

    /// The sources of these heights, every `n`th node of the frame, as bits.
    fn of_nodes(&self, nodes: &Nodes, n: i64) -> u32 {
        let has = nodes.v.iter().enumerate().filter(|(_, h)| **h != NONE);
        has.filter_map(|(m, _)| self.at((nodes.i0 + (m % nodes.ni) as i64) * n, (nodes.k0 + (m / nodes.ni) as i64) * n)).fold(0, |of, a| of | self.from(a))
    }

    /// The sources of a step, as bits: of the nodes its foot and its top were read from, on the measured
    /// ground or on one of the made ones.
    fn of_step(&self, s: &Step, on: Option<usize>) -> u32 {
        let whose = |a: usize| match on {
            None => self.whose[a],
            Some(n) => self.made[n].at(a, self.dtm.nx).map_or(0, |m| m.1),
        };
        let mut of = 0;
        for w in s.pts.windows(2) {
            let [a, b] = [w[0], w[1]].map(|p| p.map(|v| v as f64 / 100.0 / NODE));
            let many = (b[0] - a[0]).abs().max((b[1] - a[1]).abs()).ceil().max(1.0);
            for m in 0..=many as i64 {
                let p = [0, 1].map(|d| (a[d] + (b[d] - a[d]) * m as f64 / many).round() as i64);
                for (i, k) in (-2..=2).flat_map(|b| (-2..=2).map(move |a| (p[0] + a, p[1] + b))) {
                    of |= self.at(i, k).map_or(0, whose);
                }
            }
        }
        of
    }
}

/// What [`compile`] makes.
pub struct Compiled {
    /// The ground's by brick, then the far cells'.
    pub objects: Vec<Object>,
    /// The degree squares (south, west) round the bricks that the coarse model has no tile
    /// of: sea, or a tile the input folder lacks.
    pub without: BTreeSet<[i64; 2]>,
    /// The bricks asked for that have no ground: no height was measured in them, and none made.
    pub empty: Vec<Cell>,
    /// A line for each rule that is about nothing in the bricks made.
    pub idle: Vec<String>,
    /// A line for each code of a surveyed map's description that no shape of its files has.
    pub unused: Vec<String>,
    /// How many houses the bricks made have, and how many outlines were left out: nothing stands in them.
    pub houses: [usize; 2],
}

/// The baker's input folder, every file of it checked: [`m7_inputs::Inputs`] of what it
/// [`TAKES`] and nothing else, which only this crate can make; the rules over it, and the line that
/// says which file they are.
pub struct Sources(Inputs, Rules, String);

impl Sources {
    /// The input folder `root`, held to the `reviewed` list and the sources as `described`, with the
    /// `rules` over it, three files; or every fault found.
    pub fn open(root: &Path, reviewed: &Path, described: &Path, rules: &Path) -> Result<Sources, String> {
        // (the rules first: the input folder takes a while to read)
        let (line, text) = m7_inputs::beside(rules, root)?;
        let told = Rules::of(&text).map_err(|e| format!("{}: {e}", rules.display()))?;
        Sources::of(Inputs::open(root, &TAKES, reviewed, described)?, told, line)
    }

    fn of(i: Inputs, rules: Rules, line: String) -> Result<Sources, String> {
        if i.sources().len() > u32::BITS as usize {
            return Err(format!("{} sources: a node keeps whose its height is as a bit for each, of {}", i.sources().len(), u32::BITS));
        }
        Ok(Sources(i, rules, line))
    }

    /// Which files it is held to, how many files of each source, and its licence.
    pub fn summary(&self) -> String {
        self.0.summary() + &self.2
    }

    fn regions(&self) -> Result<Vec<Region<'_>>, String> {
        let mut all = self.0.regions().into_iter().filter_map(|r| Region::of(&self.0, r).transpose()).collect::<Result<Vec<_>, _>>()?;
        // (a map's region goes as far as ground is made round its heights)
        let by = survey::reach(&self.1.surveyed) as f64 * NODE;
        for r in all.iter_mut().filter(|r| r.survey.is_some()) {
            r.bbox = [r.bbox[0] - by, r.bbox[1] - by, r.bbox[2] + by, r.bbox[3] + by];
        }
        Ok(all)
    }

    /// The coarse model for these regions and what lies round them.
    fn coarse(&self, regions: &[&Region]) -> Result<Coarse, String> {
        let files = Files { inputs: &self.0, entries: self.0.entries().iter().filter(|e| e.role == "coarse").collect() };
        let round: Vec<[f64; 4]> = regions.iter().map(|r| degrees(&outline(r, REACH + 30_000.0))).collect();
        Coarse::load(&files, &round)
    }

    /// The names of these sources (bits), sorted.
    fn names(&self, of: u32) -> Vec<String> {
        let mut out: Vec<String> = self.0.sources().iter().enumerate().filter(|(n, _)| of & bit(*n) != 0).map(|(_, s)| s.name.clone()).collect();
        out.sort();
        out
    }
}

/// The bricks of the ground of these sources: those of `bricks`, all when it names none.
pub fn compile(sources: &Sources, bricks: &[Cell]) -> Result<Compiled, String> {
    let regions = sources.regions()?;
    let asked = |c: &Cell| bricks.is_empty() || bricks.contains(c);
    let (platforms, stood) = platforms(&sources.1.platforms, asked);
    if regions.is_empty() && platforms.is_empty() {
        return Err("0 regions of lidar or a surveyed map and no platform: nothing to bake".into());
    }
    let (mut near, mut far): (BTreeMap<Cell, [Object; 2]>, BTreeMap<Cell, (u32, Nodes)>) = Default::default();
    let mut without = BTreeSet::new();
    let mut count = [0; 2];
    // (of each area of the rules, whether it has measured ground, and something that stands on it)
    let mut met = vec![[false; 2]; sources.1.areas.len()];
    for group in groups(&regions) {
        let mine: Vec<&Region> = group.iter().map(|&n| &regions[n]).collect();
        // (the group is read whole or not at all: what a brick holds cannot hang on which
        // others were asked for)
        let near_one = |r: &&Region| {
            let b = degrees(&outline(r, 5000.0));
            bricks.iter().any(|c| c.corners_xyz().map(latlon_of_xyz).iter().any(|p| p[0] > b[0] && p[0] < b[1] && p[1] > b[2] && p[1] < b[3]))
        };
        if !bricks.is_empty() && !mine.iter().any(near_one) {
            continue;
        }
        let coarse = sources.coarse(&mine)?;
        let coarses = coarse.source.map_or(0, bit);
        let drawn = houses::read(sources, &mine)?;
        // (a level-5 cell's side is 200 km and more: a corner of one that pokes into a window
        // reaches the outline of the window grown a little, or its middle lies in the window)
        let frames: BTreeSet<Cell> = mine.iter().flat_map(|r| [0.0, 2500.0, 5000.0].map(|by| outline(r, by))).flatten().map(|ll| Cell::of_latlon(ll[0], ll[1], FRAME_LEVEL)).collect();
        let mut round = BTreeSet::new();
        for c5 in frames {
            let m = joined(&mine, c5, &coarse, &sources.1.surveyed)?;
            let f = frame_of(c5);
            let mut tops: BTreeMap<Cell, Vec<Top>> = BTreeMap::new();
            for t in canopy::tops(&m.dtm, &m.dsm, (m.i0, m.k0)) {
                let (i, k) = (m.i0 + t.i as i64, m.k0 + t.k as i64);
                tops.entry(f.cell(i as f64 * NODE, k as f64 * NODE, LEVEL)).or_default().push(Top { k, i, dm: (t.h * 10.0).round() as u32, low: t.low });
            }
            let flat = canopy::flat(&m.dtm, &m.dsm);
            // (the measured ground's steps, then each made one's: none runs from one into the other)
            let mut steps = vec![(steps::steps(&m.dtm, (m.i0, m.k0)), None)];
            steps.extend(m.made.iter().enumerate().map(|(n, g)| (steps::steps(&g.dem, (m.i0 + g.i as i64, m.k0 + g.k as i64)), Some(n))));
            let d = &m.dtm;
            let whole = [d.x0, d.x0 + d.nx as f64 * NODE, d.z0, d.z0 + d.nz as f64 * NODE];
            for c in f.cells_meeting(whole, LEVEL, 1000.0).into_iter().filter(|c| c.parent(FRAME_LEVEL) == c5 && asked(c)) {
                let (cut, all) = (Cutter::new(&f, c), window(f.bbox(c), NODE));
                let has: Vec<Option<usize>> = (all[1]..=all[3]).flat_map(|k| (all[0]..=all[2]).map(move |i| (i, k))).map(|(i, k)| m.at(i, k).filter(|_| cut.holds([i as f64 * NODE, k as f64 * NODE]))).collect();
                let layer = |height: &dyn Fn(usize) -> Option<i32>| Nodes::of(all, |i, k| has[((k - all[1]) * (all[2] - all[0] + 1) + i - all[0]) as usize].and_then(height));
                let nodes = layer(&|a| cm(m.height(a)));
                if nodes.is_empty() {
                    continue;
                }
                let posts = posts_round(&f, c, &m, &coarse);
                let mut steps: Vec<(Step, u32)> = steps.iter().flat_map(|(all, on)| all.iter().flat_map(|s| cut_step(s, &cut)).map(|s| (m.of_step(&s, *on), s)).map(|(of, s)| (s, of))).collect();
                steps.sort();
                let (houses, whose, gone) = houses::of_brick(&drawn, &f, c, &m);
                count = [count[0] + houses.len(), count[1] + gone];
                // (the coarse model is one of a brick's sources where posts of it stand in the brick)
                let from = whose | steps.iter().fold(m.of_nodes(&nodes, 1), |of, s| of | s.1) | if posts.is_empty() { 0 } else { coarses };
                let mut tops = tops.remove(&c).unwrap_or_default();
                tops.sort();
                let every = (FAR_NODE / NODE) as i64;
                let wide = Nodes::of(window(f.bbox(c), FAR_NODE), |i, k| m.at(i * every, k * every).filter(|_| cut.holds([i as f64 * FAR_NODE, k as f64 * FAR_NODE])).and_then(|a| cm(m.height(a))));
                let wide = Far { from: sources.names(m.of_nodes(&wide, every)), nodes: wide };
                let stands = layer(&|a| canopy::stands(m.dtm.h[a], m.dsm.h[a]));
                let flat = layer(&|a| if flat[a] { cm(m.dsm.h[a]) } else { None });
                let mut areas = Vec::new();
                for (a, met) in sources.1.areas.iter().zip(&mut met) {
                    if let Some(part) = cut_area(a, &f, &cut) {
                        met[0] |= any_in(&nodes, &part.outline);
                        met[1] |= any_in(&stands, &part.outline);
                        areas.push(part);
                    }
                }
                near.insert(c, [Ground { from: sources.names(from), nodes, posts, stands, tops, flat, steps: steps.into_iter().map(|s| s.0).collect(), areas, houses }.object(c), wide.object(c)]);
                let b = f.bbox(c);
                round.extend(f.cells_meeting([b[0] - REACH, b[1] + REACH, b[2] - REACH, b[3] + REACH], FAR_LEVEL, 4000.0));
            }
        }
        for c in round {
            let nodes = far_cell(c, &coarse);
            let (of, old) = far.remove(&c).unwrap_or_default();
            far.insert(c, (of | coarses, old.or(&nodes)));
            let ll = degrees(&c.corners_xyz().map(latlon_of_xyz));
            for a in ll[0].floor() as i64..=ll[1].floor() as i64 {
                for b in ll[2].floor() as i64..=ll[3].floor() as i64 {
                    if !coarse.has_square(a, b) {
                        without.insert([a, b]);
                    }
                }
            }
        }
    }
    // (a brick with a platform is there where nothing was measured too, and the far cell it lies in)
    for c in platforms.keys().filter(|c| !near.contains_key(c)).copied().collect::<Vec<_>>() {
        near.insert(c, [Ground::default().object(c), Far::default().object(c)]);
        far.entry(c.parent(FAR_LEVEL)).or_default();
    }
    let held: BTreeSet<Cell> = platforms.keys().map(|c| c.parent(FAR_LEVEL)).collect();
    let empty = bricks.iter().copied().filter(|c| !near.contains_key(c)).collect();
    let mut objects: Vec<Object> = near.into_values().flatten().collect();
    objects.extend(platforms.iter().map(|(c, p)| platform::object(p, *c)));
    objects.extend(far.into_iter().filter(|(c, n)| !n.1.is_empty() || held.contains(c)).map(|(c, (of, nodes))| Far { from: sources.names(of), nodes }.object(c)));
    let nothing = |(a, met): (&rules::Area, &[bool; 2])| {
        let what = match met {
            [false, _] => "no measured ground",
            [true, false] => "nothing that stands on the ground",
            _ => return None,
        };
        Some(format!("{}: {what} in it, in the bricks baked here", a.label))
    };
    let mut idle: Vec<String> = sources.1.areas.iter().zip(&met).filter_map(nothing).collect();
    idle.extend(sources.1.platforms.iter().zip(&stood).filter(|(_, stood)| !**stood).map(|(p, _)| format!("{}: in none of the bricks baked here", p.label)));
    Ok(Compiled { objects, without, empty, idle, unused: unused(sources, &regions), houses: count })
}

/// [`Compiled::unused`]: a code is used where a shape of any region of its source has it.
fn unused(sources: &Sources, regions: &[Region]) -> Vec<String> {
    let maps: Vec<_> = regions.iter().filter_map(|r| Some((r.source, &r.survey.as_ref()?.unused))).collect();
    let mut out = Vec::new();
    for (n, (source, codes)) in maps.iter().enumerate().filter(|(n, m)| maps[..*n].iter().all(|o| o.0 != m.0)) {
        let in_none = |c: &&(String, &str)| maps[n..].iter().filter(|m| m.0 == *source).all(|m| m.1.contains(c));
        out.extend(codes.iter().filter(in_none).map(|(code, key)| format!("'{}': no shape has the code {code} ({key})", sources.0.sources()[*source].name)));
    }
    out
}

/// What [`write`] wrote.
pub struct Written {
    pub objects: usize,
    pub bytes: usize,
    /// [`Compiled::without`], [`Compiled::empty`], [`Compiled::idle`], [`Compiled::unused`] and [`Compiled::houses`].
    pub without: BTreeSet<[i64; 2]>,
    pub empty: Vec<Cell>,
    pub idle: Vec<String>,
    pub unused: Vec<String>,
    pub houses: [usize; 2],
}

/// Write the folder `open/` under `out`: the ground of these sources as bricks ([`compile`]),
/// with its lists, its index and its licence.
pub fn write(sources: &Sources, bricks: &[Cell], out: &Path) -> Result<Written, String> {
    // (said before the elevation files are read, which takes a while)
    if out.join(FOLDER).exists() {
        return Err(format!("{}: is there already; a set is written whole, into a new folder", out.join(FOLDER).display()));
    }
    let made = compile(sources, bricks)?;
    let (objects, bytes) = write_set(&mut made.objects.into_iter(), &sources.0.licence(LICENCE), out)?;
    Ok(Written { objects, bytes, without: made.without, empty: made.empty, idle: made.idle, unused: made.unused, houses: made.houses })
}

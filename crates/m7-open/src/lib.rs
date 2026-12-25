//! The measured ground's own folder of the scene bricks, `open/` (format v12,
//! docs/superpowers/specs/2026-12-25-sources-apart-design.md): elevation files in, bricks
//! out ([`m7_cells::ground`]). **Nothing else can come in**: this crate reads a data
//! folder's `window.json` and the elevation files it names, and depends on no crate that
//! reads the map (`outside.rs`).
//!
//! - **As measured.** No road is cut into the ground, no lake or sea has a bed, and a hole
//!   is a hole: all three take the map, so they are the game's.
//! - **Which bricks**: those with a measured height. A cell of the far ground is there when
//!   it lies within [`REACH`] of one of them.
//! - **What the tops are** (a tree, a roof, a bridge) takes the map too.

pub mod ascgrid;
pub mod canopy;
pub mod copernicus;
pub mod lidar;
pub mod mosaic;
#[cfg(test)]
mod outside;
pub mod tiff;
pub mod utmdem;

use copernicus::Copernicus;
use lidar::{Dem, TerrainFormat, Window};
use m7_cells::ground::{frame_of, Far, Ground, Nodes, Top, FAR_LEVEL, FAR_NODE, NODE, POSTS};
use m7_cells::object::{write_set, Object, LEVEL, OPEN};
use m7_cells::s2cell::{latlon_of_xyz, Cell};
use m7_cells::{geo, geo::FRAME_LEVEL};
use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;

/// The licence written beside the bricks: every source's credit and terms.
pub const LICENCE: &str = include_str!("../../../packaging/world/v12/LICENCE-open.txt");
/// How far round a brick the coarse model's far ground goes [m] (as far as the game's far
/// view reaches past a region).
pub const REACH: f64 = 32_000.0;
/// The coarse model's name in the bricks and in the licence.
const COARSE: &str = "Copernicus DEM GLO-30";

/// The name of a window's elevation model in the bricks and in the licence. Each kind of
/// file is one source's so far; a second source of a kind needs a name of its own here.
fn source(w: &Window) -> &'static str {
    match w.terrain_format {
        TerrainFormat::GeoTiffGeographic => "Piano Straordinario di Telerilevamento",
        TerrainFormat::AscUtm => "LiDAR PAT",
        TerrainFormat::GeoTiffUtm => "TINITALY 1.1",
    }
}

/// Whole centimetres of a height [m] (through `f32`, as the baked scenes keep heights).
fn cm(h: f64) -> Option<i32> {
    h.is_finite().then(|| (h as f32 as f64 * 100.0).round() as i32)
}

/// The nodes of a box [x0, x1, z0, z1] every `step` metres: [i0, k0, i1, k1], one more all round.
fn window([x0, x1, z0, z1]: [f64; 4], step: f64) -> [i64; 4] {
    [(x0 / step).floor() as i64 - 1, (z0 / step).floor() as i64 - 1, (x1 / step).ceil() as i64 + 1, (z1 / step).ceil() as i64 + 1]
}

/// The coarse model's posts round each node of brick `c` that has no height.
fn posts_round(c: Cell, nodes: &Nodes, coarse: &Copernicus) -> Nodes {
    let (f, t) = (frame_of(c), geo::Tangent::of_cell(c.parent(FRAME_LEVEL)));
    let [i0, k0, i1, k1] = window(f.bbox(c), NODE);
    let mut near = BTreeSet::new();
    let mut last = None;
    for k in k0..=k1 {
        for i in i0..=i1 {
            let (x, z) = (i as f64 * NODE, k as f64 * NODE);
            if nodes.get(i, k).is_some() || f.cell(x, z, LEVEL) != c {
                continue;
            }
            let ll = t.local_to_latlon(x, z);
            let at = ((ll[0] * POSTS).floor() as i64, (ll[1] * POSTS).floor() as i64);
            // (the four posts round the node and the ones past them, which the nodes beside
            // a hole need)
            if last.replace(at) != Some(at) {
                near.extend((-1..=2).flat_map(|a| (-1..=2).map(move |b| (at.1 + b, -(at.0 + a)))));
            }
        }
    }
    let box_of = near.iter().fold([i64::MAX, i64::MAX, i64::MIN, i64::MIN], |b, p| [b[0].min(p.0), b[1].min(p.1), b[2].max(p.0), b[3].max(p.1)]);
    if near.is_empty() {
        return Nodes::default();
    }
    Nodes::cut(box_of, |_, _| true, |i, k| near.contains(&(i, k)).then(|| coarse.post(-k, i)).flatten().and_then(|h| cm(h as f64)))
}

/// The far ground of a level-9 cell from the coarse model: means of two by two posts [dm].
fn far_cell(c: Cell, coarse: &Copernicus) -> Nodes {
    let ll = c.corners_xyz().map(latlon_of_xyz);
    let (lo, hi) = ll.iter().fold(([f64::MAX; 2], [f64::MIN; 2]), |(a, b), p| ([a[0].min(p[0]), a[1].min(p[1])], [b[0].max(p[0]), b[1].max(p[1])]));
    // (a side of the cell, a great circle, bows past its corners' latitudes by less than 40 means)
    let side = 2.0 / POSTS;
    let [i0, k0, i1, k1] = window([lo[1], hi[1], -hi[0], -lo[0]], side);
    let at = |i: i64, k: i64| [(-2 * k) as f64 + 0.5, (2 * i) as f64 + 0.5].map(|s| s / POSTS);
    Nodes::cut(
        [i0, k0 - 40, i1, k1 + 40],
        |i, k| {
            let p = at(i, k);
            Cell::of_latlon(p[0], p[1], c.level) == c
        },
        |i, k| {
            let mut sum = 0.0;
            for (a, b) in [(0, 0), (1, 0), (0, 1), (1, 1)] {
                sum += coarse.post(-2 * k + a, 2 * i + b)? as f64;
            }
            Some((sum / 4.0 * 10.0).round() as i32)
        },
    )
}

/// The frames' cells the window touches.
fn frames(w: &Window) -> BTreeSet<Cell> {
    let b = w.bbox;
    let share = |a: f64, b: f64, n: i32| a + (b - a) * n as f64 / 20.0;
    (0..21 * 21)
        .map(|n| {
            let ll = geo::utm_to_latlon(share(b[0], b[2], n % 21), share(b[1], b[3], n / 21), w.zone);
            Cell::of_latlon(ll[0], ll[1], FRAME_LEVEL)
        })
        .collect()
}

/// The bricks so far: what each holds.
#[derive(Default)]
struct Bricks {
    near: BTreeMap<Cell, (Ground, Far)>,
    far: BTreeMap<Cell, Far>,
}

/// Names of sources, each once.
fn named(mut a: Vec<String>, b: Vec<String>) -> Vec<String> {
    a.extend(b);
    a.sort();
    a.dedup();
    a
}

impl Bricks {
    /// One data folder's; where a brick has a height already, it stays.
    fn add(&mut self, dir: &Path) -> Result<(), String> {
        let w = Window::read(dir)?;
        if w.cell != NODE {
            return Err(format!("the ground is kept every {NODE} m, the window asks for {} m", w.cell));
        }
        let coarse = {
            let r = REACH + 30_000.0;
            let (a, b) = (geo::utm_to_latlon(w.bbox[0] - r, w.bbox[1] - r, w.zone), geo::utm_to_latlon(w.bbox[2] + r, w.bbox[3] + r, w.zone));
            let ll = [a[0].min(b[0]), a[0].max(b[0]), a[1].min(b[1]), a[1].max(b[1])];
            let at = dir.join(&w.pano_dir);
            Copernicus::load(&at, &geo::LocalFrame::utm([0.0; 2], w.zone), ll)?.filter(|c| c.on_seconds()).ok_or(format!("{}: no {COARSE} tiles of this window", at.display()))?
        };
        let mut mine = BTreeSet::new();
        for c5 in frames(&w) {
            let lidar = lidar::read_lidar(dir, &geo::LocalFrame::of_tangent(geo::Tangent::of_cell(c5), w.zone), &w)?;
            let d = &lidar.dtm;
            let first = |v: f64| (v / NODE).round() as i64;
            let (i0, k0) = (first(d.x0), first(d.z0));
            let f = frame_of(c5);
            let mut tops: BTreeMap<Cell, Vec<Top>> = BTreeMap::new();
            for t in lidar.dsm.iter().flat_map(|s| canopy::tops(d, s, (i0, k0))) {
                let (i, k) = (i0 + t.i as i64, k0 + t.k as i64);
                tops.entry(f.cell(i as f64 * NODE, k as f64 * NODE, LEVEL)).or_default().push(Top { k, i, dm: (t.h * 10.0).round() as u32, low: t.low });
            }
            let all = [d.x0, d.x0 + (d.nx - 1) as f64 * NODE, d.z0, d.z0 + (d.nz - 1) as f64 * NODE];
            for c in f.cells_in(all, LEVEL, 1000.0).into_iter().filter(|c| c.parent(FRAME_LEVEL) == c5) {
                let every = |step: f64| {
                    let n = (step / NODE) as i64;
                    Nodes::cut(window(f.bbox(c), step), |i, k| f.cell(i as f64 * step, k as f64 * step, LEVEL) == c, |i, k| height(d, i * n - i0, k * n - k0))
                };
                let nodes = every(NODE);
                if nodes.is_empty() {
                    continue;
                }
                let mut here = tops.remove(&c).unwrap_or_default();
                here.sort();
                let from = vec![source(&w).to_string()];
                let new = (Ground { from: from.clone(), nodes, posts: Nodes::default(), tops: here }, Far { from, nodes: every(FAR_NODE) });
                mine.insert(c);
                self.near.entry(c).and_modify(|old| *old = merged(std::mem::take(&mut old.0), std::mem::take(&mut old.1), &new)).or_insert(new);
            }
        }
        let mut round = BTreeSet::new();
        for &c in &mine {
            let g = &mut self.near.get_mut(&c).unwrap().0;
            g.posts = posts_round(c, &g.nodes, &coarse).or(&g.posts);
            if !g.posts.is_empty() {
                g.from = named(std::mem::take(&mut g.from), vec![COARSE.into()]);
            }
            let (f, b) = (frame_of(c), frame_of(c).bbox(c));
            round.extend(f.cells_in([b[0] - REACH, b[1] + REACH, b[2] - REACH, b[3] + REACH], FAR_LEVEL, 4000.0));
        }
        for c in round {
            let nodes = far_cell(c, &coarse);
            let far = self.far.entry(c).or_default();
            far.nodes = std::mem::take(&mut far.nodes).or(&nodes);
            far.from = vec![COARSE.into()];
        }
        Ok(())
    }
}

/// The model's height at its node (i, k) [cm].
fn height(d: &Dem, i: i64, k: i64) -> Option<i32> {
    let inside = i >= 0 && k >= 0 && i < d.nx as i64 && k < d.nz as i64;
    inside.then(|| d.at(i as usize, k as usize)).and_then(cm)
}

/// Two folders' ground in one brick: the first's, and the second's where the first has none.
fn merged(ground: Ground, far: Far, new: &(Ground, Far)) -> (Ground, Far) {
    let mut tops = ground.tops;
    tops.extend(new.0.tops.iter().filter(|t| ground.nodes.get(t.i, t.k).is_none()));
    tops.sort();
    let from = named(ground.from, new.0.from.clone());
    // (the posts are looked up again round the holes that are left)
    (Ground { from: from.clone(), nodes: ground.nodes.or(&new.0.nodes), posts: Nodes::default(), tops }, Far { from, nodes: far.nodes.or(&new.1.nodes) })
}

/// The bricks of the ground of these data folders, sorted by cell. Where two folders have a
/// height at one node, the folder named first has the word.
pub fn compile(folders: &[&Path]) -> Result<Vec<Object>, String> {
    let mut all = Bricks::default();
    for dir in folders {
        all.add(dir).map_err(|e| format!("{}: {e}", dir.display()))?;
    }
    let mut out: Vec<Object> = Vec::new();
    for (c, (g, f)) in all.near {
        out.extend([g.object(c), f.object(c)]);
    }
    out.extend(all.far.into_iter().filter(|(_, f)| !f.nodes.is_empty()).map(|(c, f)| f.object(c)));
    Ok(out)
}

/// Write the folder `open/` under `out`: the ground of these data folders as bricks, with
/// its lists, its index and its licence; how many objects and bytes.
pub fn write(folders: &[&Path], out: &Path) -> Result<(usize, usize), String> {
    // (said before the elevation files are read, which takes a while)
    if out.join(OPEN).exists() {
        return Err(format!("{}: is there already; a set is written whole, into a new folder", out.join(OPEN).display()));
    }
    write_set(OPEN, &mut compile(folders)?.into_iter(), LICENCE, out)
}

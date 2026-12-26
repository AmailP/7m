//! The measured ground's own folder of the scene bricks, `open/` (format v12,
//! docs/superpowers/specs/2026-12-25-sources-apart-design.md): elevation files in, bricks
//! out ([`m7_cells::ground`]). **Nothing else can come in**: this crate reads a data
//! folder's `window.json` and the elevation files it names, and depends on no crate that
//! reads the map (`outside.rs`).
//!
//! - **As measured.** No road is cut into the ground, no lake or sea has a bed, and a hole
//!   is a hole: all three take the map, so they are the game's.
//! - **Which bricks**: those with a measured height. A cell of the far ground is there when
//!   its box meets a brick's, grown by [`REACH`].
//! - **Data folders that meet are one ground**: at each node the folder named first has the
//!   word, for the ground and for what stands on it, and the rest is found on that.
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
use m7_cells::s2frame::S2Frame;
use m7_cells::ground::{frame_of, Far, Ground, Nodes, Top, NONE, FAR_LEVEL, FAR_NODE, NODE, POSTS};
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

/// The coarse model's post `a` arc seconds north and `b` east, from the first folder's tiles
/// that have it.
fn post(coarse: &[Copernicus], a: i64, b: i64) -> Option<f32> {
    coarse.iter().find_map(|c| c.post(a, b))
}

/// The coarse model's posts round each node of brick `c` that has no height.
fn posts_round(c: Cell, nodes: &Nodes, coarse: &[Copernicus]) -> Nodes {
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
    Nodes::cut(box_of, |_, _| true, |i, k| near.contains(&(i, k)).then(|| post(coarse, -k, i)).flatten().and_then(|h| cm(h as f64)))
}

/// The far ground of a level-9 cell from the coarse model: means of two by two posts [dm].
fn far_cell(c: Cell, coarse: &[Copernicus]) -> Nodes {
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
                sum += post(coarse, -2 * k + a, 2 * i + b)? as f64;
            }
            Some((sum / 4.0 * 10.0).round() as i32)
        },
    )
}

/// The cells of `level` whose box in the frame meets this one [x0, x1, z0, z1]. `step` is a
/// quarter of a cell's side or less: the box is walked grown by two of them, so a cell that
/// only pokes a corner into it is found by its body.
fn cells_meeting(f: &S2Frame, b: [f64; 4], level: u8, step: f64) -> Vec<Cell> {
    let mut out = f.cells_in([b[0] - 2.0 * step, b[1] + 2.0 * step, b[2] - 2.0 * step, b[3] + 2.0 * step], level, step);
    out.retain(|&c| {
        let o = f.bbox(c);
        o[0] <= b[1] && o[1] >= b[0] && o[2] <= b[3] && o[3] >= b[2]
    });
    out
}

/// The window's outline, every tenth of a side, as latitudes and longitudes, the window
/// grown by `by` metres.
fn outline(w: &Window, by: f64) -> Vec<[f64; 2]> {
    let (a, b) = ([w.bbox[0] - by, w.bbox[1] - by], [w.bbox[2] + by, w.bbox[3] + by]);
    let at = |k: usize, n: usize| a[k] + (b[k] - a[k]) * n as f64 / 10.0;
    (0..=10).flat_map(|n| [[at(0, n), a[1]], [at(0, n), b[1]], [a[0], at(1, n)], [b[0], at(1, n)]]).map(|u| geo::utm_to_latlon(u[0], u[1], w.zone)).collect()
}

/// The box of some latitudes and longitudes [south, north, west, east].
fn degrees(ll: &[[f64; 2]]) -> [f64; 4] {
    ll.iter().fold([f64::MAX, f64::MIN, f64::MAX, f64::MIN], |o, p| [o[0].min(p[0]), o[1].max(p[0]), o[2].min(p[1]), o[3].max(p[1])])
}

/// The windows in groups of which no two share a brick, each and all in the windows' order: those
/// within a tenth of a degree of each other are in one (7 km at 50 degrees north; a brick's
/// diagonal is under 7).
fn groups(windows: &[Window]) -> Vec<Vec<usize>> {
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

/// The coarse model for a window and what lies round it.
fn coarse_of(dir: &Path, w: &Window) -> Result<Copernicus, String> {
    let at = dir.join(&w.pano_dir);
    let ll = degrees(&outline(w, REACH + 30_000.0));
    Copernicus::load(&at, &geo::LocalFrame::utm([0.0; 2], w.zone), ll)?.filter(|c| c.on_seconds()).ok_or(format!("{}: no {COARSE} tiles of this window", at.display()))
}

/// The ground and the surface of some data folders on the nodes of one frame.
struct Models {
    /// The first node's numbers in the frame.
    i0: i64,
    k0: i64,
    dtm: Dem,
    dsm: Dem,
    /// Whose height each node has: a place in the list of folders.
    whose: Vec<u8>,
}

/// Empty nodes round the joined grids: more than the 4 the search for tops leaves out along its
/// grid's edges, so what it finds does not hang on where the grids end. A crown whose peak lies past a
/// window's edge can so give a top on the window's last row, which today's bakes leave out.
const RIM: i64 = 5;

/// These folders over one frame as one: at each node the first with a height has the word,
/// for the surface too. The grids are the box round all of them and [`RIM`] nodes more, so two
/// folders far apart along a slanting coast hold much empty ground in memory.
fn joined(folders: &[(&Path, &Window)], c5: Cell) -> Result<Models, String> {
    let node = |v: f64| (v / NODE).round() as i64;
    let mut all = Vec::new();
    for (dir, w) in folders {
        let l = lidar::read_lidar(dir, &geo::LocalFrame::of_tangent(geo::Tangent::of_cell(c5), w.zone), w).map_err(|e| format!("{}: {e}", dir.display()))?;
        all.push((node(l.dtm.x0), node(l.dtm.z0), l));
    }
    let i0 = all.iter().map(|a| a.0).min().unwrap_or(0) - RIM;
    let k0 = all.iter().map(|a| a.1).min().unwrap_or(0) - RIM;
    let nx = all.iter().map(|a| (a.0 - i0 + RIM) as usize + a.2.dtm.nx).max().unwrap_or(0);
    let nz = all.iter().map(|a| (a.1 - k0 + RIM) as usize + a.2.dtm.nz).max().unwrap_or(0);
    let empty = || Dem { x0: i0 as f64 * NODE, z0: k0 as f64 * NODE, cell: NODE, nx, nz, h: vec![f64::NAN; nx * nz] };
    let mut out = Models { i0, k0, dtm: empty(), dsm: empty(), whose: vec![u8::MAX; nx * nz] };
    for (n, (i, k, l)) in all.into_iter().enumerate() {
        let (di, dk) = ((i - i0) as usize, (k - k0) as usize);
        for (m, h) in l.dtm.h.iter().enumerate().filter(|(_, h)| h.is_finite()) {
            let to = (m / l.dtm.nx + dk) * nx + m % l.dtm.nx + di;
            if out.whose[to] == u8::MAX {
                out.whose[to] = n as u8;
                out.dtm.h[to] = *h;
                out.dsm.h[to] = l.dsm.as_ref().map_or(f64::NAN, |s| s.h[m]);
            }
        }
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

    /// The names of the sources of these heights, every `n`th node of the frame.
    fn sources(&self, nodes: &Nodes, n: i64, windows: &[&Window]) -> Vec<String> {
        let mut out = BTreeSet::new();
        for (m, _) in nodes.v.iter().enumerate().filter(|(_, h)| **h != NONE) {
            let (i, k) = (nodes.i0 + (m % nodes.ni) as i64, nodes.k0 + (m / nodes.ni) as i64);
            out.extend(self.at(i * n, k * n).map(|a| self.whose[a]));
        }
        let names: BTreeSet<&str> = out.into_iter().map(|w| source(windows[w as usize])).collect();
        names.into_iter().map(String::from).collect()
    }
}

/// A brick's sources with the coarse model among them where posts of it stand in the brick.
fn with_coarse(mut from: Vec<String>, posts: &Nodes) -> Vec<String> {
    if !posts.is_empty() {
        from.push(COARSE.into());
        from.sort();
    }
    from
}

/// What [`compile`] makes.
pub struct Compiled {
    /// The ground's by brick, then the far cells'.
    pub objects: Vec<Object>,
    /// The degree squares (south, west) round the bricks that the coarse model has no tile
    /// of: sea, or a tile the data folder lacks.
    pub without: BTreeSet<[i64; 2]>,
}

/// The bricks of the ground of these data folders. Where two have a height at one node, the
/// folder named first has the word.
pub fn compile(folders: &[&Path]) -> Result<Compiled, String> {
    let mut windows = Vec::new();
    for dir in folders {
        let w = Window::read(dir).map_err(|e| format!("{}: {e}", dir.display()))?;
        if w.cell != NODE {
            return Err(format!("{}: the ground is kept every {NODE} m, the window asks for {} m", dir.display(), w.cell));
        }
        windows.push(w);
    }
    if windows.len() > u8::MAX as usize {
        return Err(format!("{} data folders in one run, at most {}", windows.len(), u8::MAX));
    }
    let (mut near, mut far): (BTreeMap<Cell, [Object; 2]>, BTreeMap<Cell, Nodes>) = Default::default();
    let mut without = BTreeSet::new();
    for group in groups(&windows) {
        let mine: Vec<(&Path, &Window)> = group.iter().map(|&n| (folders[n], &windows[n])).collect();
        let coarse = mine.iter().map(|(dir, w)| coarse_of(dir, w)).collect::<Result<Vec<_>, _>>()?;
        // (a level-5 cell's side is 200 km and more: a corner of one that pokes into a window
        // reaches the outline of the window grown a little, or its middle lies in the window)
        let frames: BTreeSet<Cell> = mine.iter().flat_map(|(_, w)| [0.0, 2500.0, 5000.0].map(|by| outline(w, by))).flatten().map(|ll| Cell::of_latlon(ll[0], ll[1], FRAME_LEVEL)).collect();
        let mut round = BTreeSet::new();
        for c5 in frames {
            let m = joined(&mine, c5)?;
            let f = frame_of(c5);
            let mut tops: BTreeMap<Cell, Vec<Top>> = BTreeMap::new();
            for t in canopy::tops(&m.dtm, &m.dsm, (m.i0, m.k0)) {
                let (i, k) = (m.i0 + t.i as i64, m.k0 + t.k as i64);
                tops.entry(f.cell(i as f64 * NODE, k as f64 * NODE, LEVEL)).or_default().push(Top { k, i, dm: (t.h * 10.0).round() as u32, low: t.low });
            }
            let flat = canopy::flat(&m.dtm, &m.dsm);
            let d = &m.dtm;
            let all = [d.x0, d.x0 + d.nx as f64 * NODE, d.z0, d.z0 + d.nz as f64 * NODE];
            for c in cells_meeting(&f, all, LEVEL, 1000.0).into_iter().filter(|c| c.parent(FRAME_LEVEL) == c5) {
                let cut = |n: i64, height: &dyn Fn(usize) -> Option<i32>| {
                    let step = n as f64 * NODE;
                    Nodes::cut(window(f.bbox(c), step), |i, k| f.cell(i as f64 * step, k as f64 * step, LEVEL) == c, |i, k| m.at(i * n, k * n).and_then(height))
                };
                let nodes = cut(1, &|a| cm(m.dtm.h[a]));
                if nodes.is_empty() {
                    continue;
                }
                let names: Vec<&Window> = mine.iter().map(|w| w.1).collect();
                let posts = posts_round(c, &nodes, &coarse);
                let from = with_coarse(m.sources(&nodes, 1, &names), &posts);
                let mut tops = tops.remove(&c).unwrap_or_default();
                tops.sort();
                let every = (FAR_NODE / NODE) as i64;
                let wide = cut(every, &|a| cm(m.dtm.h[a]));
                let wide = Far { from: m.sources(&wide, every, &names), nodes: wide };
                let flat = cut(1, &|a| if flat[a] { cm(m.dsm.h[a]) } else { None });
                near.insert(c, [Ground { from, nodes, posts, tops, flat }.object(c), wide.object(c)]);
                let b = f.bbox(c);
                round.extend(cells_meeting(&f, [b[0] - REACH, b[1] + REACH, b[2] - REACH, b[3] + REACH], FAR_LEVEL, 4000.0));
            }
        }
        for c in round {
            let nodes = far_cell(c, &coarse);
            let old = far.remove(&c).unwrap_or_default();
            far.insert(c, old.or(&nodes));
            let ll = degrees(&c.corners_xyz().map(latlon_of_xyz));
            for a in ll[0].floor() as i64..=ll[1].floor() as i64 {
                for b in ll[2].floor() as i64..=ll[3].floor() as i64 {
                    if !coarse.iter().any(|c| c.has_square(a, b)) {
                        without.insert([a, b]);
                    }
                }
            }
        }
    }
    let mut objects: Vec<Object> = near.into_values().flatten().collect();
    objects.extend(far.into_iter().filter(|(_, n)| !n.is_empty()).map(|(c, nodes)| Far { from: vec![COARSE.into()], nodes }.object(c)));
    Ok(Compiled { objects, without })
}

/// Write the folder `open/` under `out`: the ground of these data folders as bricks, with
/// its lists, its index and its licence; how many objects and bytes, and the squares
/// [`Compiled::without`] the coarse model.
pub fn write(folders: &[&Path], out: &Path) -> Result<(usize, usize, BTreeSet<[i64; 2]>), String> {
    // (said before the elevation files are read, which takes a while)
    if out.join(OPEN).exists() {
        return Err(format!("{}: is there already; a set is written whole, into a new folder", out.join(OPEN).display()));
    }
    let made = compile(folders)?;
    let (n, bytes) = write_set(OPEN, &mut made.objects.into_iter(), LICENCE, out)?;
    Ok((n, bytes, made.without))
}

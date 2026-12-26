//! The ODbL Baker: the map's files in, the scene bricks' folder `osm/` out (format v12,
//! `m7_osm_format`; docs/superpowers/specs/2026-12-25-sources-apart-design.md).
//!
//! **Nothing but the map can come in.** The baker reads one input folder through one door
//! ([`m7_inputs::Inputs`]), which stops on a file that is not on the reviewed list or that
//! is no extract of the map; its crate depends on no reader or format of anything else
//! (`outside.rs`, `crates/m7-cells/tests/walls.rs`).
//!
//! - **What a brick holds** ([`m7_osm_format`]): what the map says and nothing else. The baker
//!   knows no width, no surface and no paint where the map names none: those are the game's
//!   rules. It settles two things by a way's type: which ways are public roads, and which of
//!   them go on as one ([`roads`]).
//! - **Which bricks**: all that anything of the map comes near, or of them the ones asked
//!   for. The shapes are worked out on the whole input and then cut, so a brick is the same
//!   bytes either way.

mod land;
mod line;
mod map;
#[cfg(test)]
mod outside;
mod roads;
mod says;

use land::{points, Placed, Rings};
use line::{box_of, grown, meet, P2};
use m7_cells::geo::FRAME_LEVEL;
use m7_cells::object::LEVEL;
use m7_cells::s2cell::Cell;
use m7_inputs::{Form, Inputs, Source};
use m7_osm_format::{frame_of, key, land as lands, line as lines, over, way, Brick, Kind, Land, Line, Object, Place, Road, Stretch, Tags, Thing, Water, FAR_LEVEL, FOLDER, MARGIN};
use map::Map;
use roads::Whole;
use says::Texts;
use std::collections::BTreeMap;
use std::path::Path;

/// The one source of this baker.
pub const SOURCES: [Source; 1] = [Source { name: "OpenStreetMap", licence: "ODbL 1.0", form: Form::MapExtract }];
/// The files of the input folder that were read and approved, one by one.
const REVIEWED: &str = include_str!("../../../packaging/inputs/osm.txt");
/// A region's files, `<region>/<name>`: roads, railway and coastline; everything else of the
/// map; the water areas of a wider region. All are Overpass JSON with `out tags geom` (or
/// `out geom`).
pub const FILES: [&str; 3] = ["osm.json", "osm_extra.json", "osm_water.json"];

/// The baker's input folder, every file of it checked: [`m7_inputs::Inputs`] of [`SOURCES`]
/// and no other, which only this crate can make.
pub struct Sources(Inputs);

impl Sources {
    /// The input folder `root`, or every fault found in it.
    pub fn open(root: &Path) -> Result<Sources, String> {
        Sources::held_to(root, REVIEWED)
    }

    fn held_to(root: &Path, reviewed: &str) -> Result<Sources, String> {
        Inputs::open(root, &SOURCES, reviewed).map(Sources)
    }

    /// How many files of each source, and its licence.
    pub fn summary(&self) -> String {
        self.0.summary()
    }

    /// The map of all regions together. Of an element in two of them the region named first on
    /// the list has the word, and within a region the first file ([`FILES`]). (The files do not
    /// say how old their data is: the time in their header is the request's.)
    fn map(&self) -> Result<Map, String> {
        let known = |p: &str| p.split_once('/').and_then(|(_, n)| FILES.iter().position(|f| *f == n));
        if let Some(e) = self.0.entries().iter().find(|e| known(&e.path).is_none()) {
            return Err(format!("{}: a region's files are {}", e.path, FILES.join(", ")));
        }
        let mut all = Vec::new();
        for region in self.0.regions() {
            for n in 0..FILES.len() {
                for e in self.0.entries().iter().filter(|e| e.region() == region && known(&e.path) == Some(n)) {
                    let v = serde_json::from_slice(&self.0.bytes(&e.path)?).map_err(|x| format!("{}: {x}", e.path))?;
                    all.extend(map::elements_of(&v).map_err(|x| format!("{}: {x}", e.path))?);
                }
            }
        }
        Ok(Map::of(all))
    }
}

/// A line with its points before it is cut [m].
type Drawn = (Line, Vec<P2>);

/// Everything of the map near one level-5 cell, as shapes in its frame.
struct Shapes {
    /// Every text the shapes' tags name.
    texts: Vec<String>,
    roads: Vec<Whole>,
    paths: Vec<Placed<Drawn>>,
    houses: Vec<Placed<Line>>,
    barriers: Vec<Placed<Drawn>>,
    /// The larger first.
    land: Vec<Placed<Rings<(u8, Tags)>>>,
    waters: Vec<Placed<Rings<Water>>>,
    lines: Vec<Placed<Drawn>>,
    things: Vec<Thing>,
    places: Vec<Place>,
}

fn metres(p: &[i32; 2]) -> P2 {
    p.map(|v| v as f64 / 100.0)
}

fn drawn(all: impl Iterator<Item = Drawn>) -> Vec<Placed<Drawn>> {
    all.map(|of| Placed { bbox: box_of(&of.1), of }).collect()
}

fn areas<T>(all: impl Iterator<Item = Rings<T>>) -> Vec<Placed<Rings<T>>> {
    let mut out: Vec<Placed<Rings<T>>> = all.map(|of| Placed { bbox: box_of(of.rings.iter().flatten()), of }).collect();
    // (a stable order: of two of one size the one the map numbers lower comes first)
    out.sort_by(|a, b| b.of.area.total_cmp(&a.of.area));
    out
}

impl Shapes {
    fn of(map: &Map, home: Cell) -> Shapes {
        let f = frame_of(home);
        let all = map.near(home, &f);
        let mut x = Texts::default();
        let (roads, paths) = roads::roads(&all, &mut x);
        let headings = roads::headings(&all);
        Shapes {
            roads,
            paths: drawn(paths.into_iter()),
            houses: all.iter().filter_map(land::house_of).map(|h| Placed { bbox: box_of(&h.pts.iter().map(metres).collect::<Vec<_>>()), of: h }).collect(),
            barriers: drawn(all.iter().filter_map(land::barrier_of)),
            land: areas(all.iter().filter_map(land::land_of)),
            waters: areas(all.iter().filter_map(|w| land::water_of(w, &mut x))),
            lines: drawn(all.iter().filter_map(land::line_of)),
            things: all.iter().filter_map(|n| land::thing_of(n, |n| headings.get(&n.exact()[0]).copied(), &mut x)).collect(),
            places: all.iter().filter_map(land::place_of).collect(),
            texts: x.all,
        }
    }

    /// The box round everything.
    fn bbox(&self) -> [f64; 4] {
        let all = self.roads.iter().map(|r| r.bbox).chain(self.houses.iter().map(|h| h.bbox)).chain(self.land.iter().map(|l| l.bbox)).chain(self.waters.iter().map(|w| w.bbox));
        let all = all.chain([&self.paths, &self.barriers, &self.lines].into_iter().flatten().map(|l| l.bbox));
        all.fold([f64::MAX, f64::MIN, f64::MAX, f64::MIN], |a, b| [a[0].min(b[0]), a[1].max(b[1]), a[2].min(b[2]), a[3].max(b[3])])
    }

    /// What of it is in box `b`.
    fn brick(&self, b: [f64; 4]) -> Brick {
        let within = |p: &[i32; 2]| {
            let q = metres(p);
            q[0] >= b[0] && q[0] <= b[1] && q[1] >= b[2] && q[1] <= b[3]
        };
        let cut = |v: &[Placed<Drawn>]| -> Vec<Line> { v.iter().filter(|l| meet(l.bbox, b)).flat_map(|l| cut_line(&l.of.1, b).into_iter().map(|p| Line { pts: points(&p), ..l.of.0.clone() })).collect() };
        // (a paved square is there whole: the game rounds its corners with the roads')
        let land = |l: &Placed<Rings<(u8, Tags)>>| {
            let whole = matches!(l.of.of.0, lands::PARKING | lands::SQUARE);
            let rings = if whole { l.of.rings.iter().map(|r| points(r)).collect() } else { cut_rings(&l.of.rings, b, 0.0)? };
            Some(Land { kind: l.of.of.0, tags: l.of.of.1.clone(), rings })
        };
        let brick = Brick {
            texts: Vec::new(),
            roads: self.roads.iter().filter(|r| meet(r.bbox, b)).flat_map(|r| pieces(r, b)).collect(),
            paths: cut(&self.paths),
            houses: self.houses.iter().filter(|h| meet(h.bbox, b)).map(|h| h.of.clone()).collect(),
            barriers: cut(&self.barriers),
            land: self.land.iter().filter(|l| meet(l.bbox, b)).filter_map(land).collect(),
            waters: self.waters.iter().filter(|w| meet(w.bbox, b)).filter_map(|w| Some(Water { rings: cut_rings(&w.of.rings, b, 0.0)?, ..w.of.of.clone() })).collect(),
            lines: cut(&self.lines),
            things: self.things.iter().filter(|t| within(&t.at)).cloned().collect(),
            places: self.places.iter().filter(|p| within(&p.at)).cloned().collect(),
        };
        brick.with_texts(&self.texts)
    }

    /// The same seen from far: the large pieces, with fewer points.
    fn far(&self, b: [f64; 4]) -> Brick {
        /// The smallest land and water drawn [m2], and how far a line may lie off its own [m]
        /// (chosen: the far view's cells of land are 32 m).
        const LEAST: [f64; 2] = [20_000.0, 5_000.0];
        const OFF: f64 = 8.0;
        let main = self.roads.iter().filter(|r| r.road.ways[0].kind <= way::PRIMARY && meet(r.bbox, b));
        let main = main.flat_map(|r| {
            let pts: Vec<P2> = r.road.pts.iter().map(metres).collect();
            cut_line(&line::simplified(&pts, 1.0), b).into_iter().map(|p| Line { id: r.road.key as u64, kind: lines::MAIN_ROAD, pts: points(&p), ..Default::default() })
        });
        let coast = self.lines.iter().filter(|l| l.of.0.kind == lines::COAST && meet(l.bbox, b));
        let coast = coast.flat_map(|l| cut_line(&line::simplified(&l.of.1, OFF), b).into_iter().map(|p| Line { pts: points(&p), ..l.of.0.clone() }));
        let brick = Brick {
            land: self.land.iter().filter(|l| l.of.area >= LEAST[0] && meet(l.bbox, b)).filter_map(|l| Some(Land { kind: l.of.of.0, tags: Tags::default(), rings: cut_rings(&l.of.rings, b, OFF)? })).collect(),
            waters: self.waters.iter().filter(|w| w.of.area >= LEAST[1] && meet(w.bbox, b)).filter_map(|w| Some(Water { rings: cut_rings(&w.of.rings, b, OFF)?, ..w.of.of.clone() })).collect(),
            lines: coast.chain(main).collect(),
            places: self.places.iter().filter(|p| line::inside(&[[b[0], b[2]], [b[0], b[3]], [b[1], b[3]], [b[1], b[2]]], metres(&p.at))).cloned().collect(),
            ..Default::default()
        };
        brick.with_texts(&self.texts)
    }
}

/// The parts of some rings in a box, their lines simplified by `off`; None: nothing.
fn cut_rings(rings: &[Vec<P2>], b: [f64; 4], off: f64) -> Option<Vec<Vec<[i32; 2]>>> {
    let one = |r: &Vec<P2>| {
        let c = line::cut_ring(&line::simplified_ring(r, off), b);
        points(&c)
    };
    let out: Vec<Vec<[i32; 2]>> = rings.iter().map(one).filter(|r| r.len() >= 3).collect();
    (!out.is_empty()).then_some(out)
}

/// The parts of a line in a box: every piece of it that comes in, whole.
fn cut_line(pts: &[P2], b: [f64; 4]) -> Vec<Vec<P2>> {
    let mut out: Vec<Vec<P2>> = Vec::new();
    let mut on = false;
    for w in pts.windows(2) {
        let now = meet(box_of(w), b);
        match (on, now) {
            (false, true) => out.push(w.to_vec()),
            (true, true) => out.last_mut().unwrap().push(w[1]),
            _ => {}
        }
        on = now;
    }
    out
}

/// The parts of a road in a box, with the bridges and tunnels that touch them from end to end
/// and what leads up to those.
fn pieces(r: &Whole, b: [f64; 4]) -> Vec<Road> {
    /// So much of the road before a bridge and after it is there too [mm]: what the game needs
    /// for the road's line and height where it meets the bridge (its means over 20 m of a line
    /// smoothed over 42 m, and room).
    const LEAD: u32 = 90_000;
    let (w, n) = (&r.road, r.road.pts.len());
    let mut keep = vec![false; n];
    for i in 1..n {
        if meet(box_of(&[metres(&w.pts[i - 1]), metres(&w.pts[i])]), b) {
            keep[i - 1..=i].fill(true);
        }
    }
    let off = |s: &Stretch| matches!(s.tags.get(key::OVER), Some(over::BRIDGE | over::TUNNEL));
    let spans: Vec<(usize, usize)> = (0..w.ways.len()).filter(|k| off(&w.ways[*k])).map(|k| (w.ways[k].from as usize, w.ways.get(k + 1).map_or(n - 1, |s| s.from as usize))).collect();
    loop {
        let was = keep.iter().filter(|k| **k).count();
        for &(a, z) in &spans {
            // (a piece that only ends where the bridge begins is not on it)
            if (a..z).any(|i| keep[i] && keep[i + 1]) {
                let from = r.at.partition_point(|s| *s <= r.at[a].saturating_sub(LEAD)).max(1) - 1;
                let to = r.at.partition_point(|s| *s < r.at[z].saturating_add(LEAD)).min(n - 1);
                keep[from..=to].fill(true);
            }
        }
        if keep.iter().filter(|k| **k).count() == was {
            break;
        }
    }
    let mut out = Vec::new();
    for run in (0..n).filter(|i| keep[*i]).collect::<Vec<_>>().chunk_by(|a, b| *b == a + 1).filter(|r| r.len() >= 2) {
        let (from, to) = (run[0], run[run.len() - 1]);
        let first = w.ways.partition_point(|s| s.from as usize <= from) - 1;
        let ways = w.ways[first..].iter().take_while(|s| (s.from as usize) < to).cloned().collect();
        out.push(Road { first: from as u32, start: r.at[from], pts: w.pts[from..=to].to_vec(), ways, ..*w });
    }
    out
}

/// The bricks of the map of these sources, sorted by cell, and the cells of its far view: those
/// of `bricks` (or the far cells over them), all when it names none.
pub fn compile(sources: &Sources, bricks: &[Cell]) -> Result<Vec<Object>, String> {
    let map = sources.map()?;
    let mut out: BTreeMap<(Kind, Cell), Brick> = BTreeMap::new();
    for home in map.frames() {
        if !bricks.is_empty() && !bricks.iter().any(|c| c.parent(FRAME_LEVEL) == home) {
            continue;
        }
        let f = frame_of(home);
        let shapes = Shapes::of(&map, home);
        let (all, own) = (shapes.bbox(), f.bbox(home));
        let all = [all[0].max(own[0]), all[1].min(own[1]), all[2].max(own[2]), all[3].min(own[3])];
        // (a level-11 cell is over 3 km wide, a level-9 one over 12)
        for (kind, level, step, margin) in [(Kind::Map, LEVEL, 1000.0, MARGIN), (Kind::Far, FAR_LEVEL, 4000.0, FAR_MARGIN)] {
            for c in f.cells_in(all, level, step) {
                let asked = bricks.is_empty() || bricks.iter().any(|b| b.parent(level) == c);
                if c.parent(FRAME_LEVEL) != home || !asked {
                    continue;
                }
                let b = grown(f.bbox(c), margin);
                let brick = if kind == Kind::Map { shapes.brick(b) } else { shapes.far(b) };
                if !brick.is_empty() {
                    out.insert((kind, c), brick);
                }
            }
        }
    }
    Ok(out.into_iter().map(|((kind, c), b)| b.object(kind, c)).collect())
}

/// How far past its cell a far cell's shapes go [m]: a few of the far view's own steps.
const FAR_MARGIN: f64 = 500.0;

/// What [`write`] wrote.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Written {
    pub bricks: usize,
    pub objects: usize,
    pub bytes: usize,
}

/// Write the folder `osm/` under `out`: the map of these sources as bricks ([`compile`]), with
/// its lists, its index and its licence.
pub fn write(sources: &Sources, bricks: &[Cell], out: &Path) -> Result<Written, String> {
    if out.join(FOLDER).exists() {
        return Err(format!("{}: is there already; a set is written whole, into a new folder", out.join(FOLDER).display()));
    }
    let made = compile(sources, bricks)?;
    let n = made.iter().filter(|o| o.kind == Kind::Map).count();
    let (objects, bytes) = m7_osm_format::write(made, out)?;
    Ok(Written { bricks: n, objects, bytes })
}

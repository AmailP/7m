//! The ODbL Baker: the map's files in, the scene bricks' folder `osm/` out (format v12,
//! `m7_osm_format`; docs/superpowers/specs/2026-12-25-sources-apart-design.md).
//!
//! **Nothing but the map can come in.** The baker reads one input folder through one door
//! ([`m7_inputs::Inputs`]), which stops on a file that is not on the reviewed list, that is
//! no extract of the map or whose source is under another licence ([`TAKES`]); its crate depends on no reader or format of anything else
//! (`outside.rs`, `crates/m7-cells/tests/walls.rs`).
//!
//! - **What a brick holds** ([`m7_osm_format`]): what the map says and nothing else. The baker
//!   knows no width, no surface and no paint where the map names none: those are the game's
//!   rules. It settles two things by a way's type: which ways are public roads, and which of
//!   them go on as one ([`roads`]).
//! - **What it is told beside the map** ([`edits`]): a file of rules, given at each run, with looks
//!   for houses and starts for places. They are in the bricks as what the map says is.
//! - **Which bricks**: all that anything of the map comes near, or of them the ones asked
//!   for. The shapes are worked out on the whole input and then cut at the cells' sides, so a
//!   brick is the same bytes either way, and everything is in one brick once.

pub mod edits;
mod land;
mod line;
mod map;
#[cfg(test)]
mod outside;
mod roads;
mod says;

use land::{points, Placed, Rings};
use line::{box_of, meet, P2};
use m7_cells::cut::Cutter;
use m7_cells::geo::FRAME_LEVEL;
use m7_cells::object::{write_set, LEVEL};
use m7_cells::s2cell::Cell;
use m7_inputs::{Form, Inputs, Takes};
use edits::Edits;
use m7_osm_format::{frame_of, land as lands, line as lines, middle, step, way, Brick, Kind, Land, Line, Object, Place, Road, Start, Tags, Thing, Water, FAR_LEVEL, FOLDER, LICENCE};
use map::Map;
use roads::Whole;
use says::Texts;
use std::collections::BTreeMap;
use std::path::Path;

/// What this baker takes: extracts of the map, under the map's licence. Which folders hold them,
/// and whose they are, is described in a file the run is given.
pub const TAKES: Takes = Takes { licences: &["ODbL 1.0"], roles: &[("map", Form::MapExtract)], keys: &[] };
/// The baker's input folder, every file of it checked: [`m7_inputs::Inputs`] of what it
/// [`TAKES`] and nothing else, which only this crate can make; the rules over it, and the line that
/// says which file they are.
pub struct Sources(Inputs, Edits, String);

impl Sources {
    /// The input folder `root`, held to the `reviewed` list and the sources as `described`, with the
    /// `rules` over it, three files; or every fault found.
    pub fn open(root: &Path, reviewed: &Path, described: &Path, rules: &Path) -> Result<Sources, String> {
        // (the rules first: the input folder takes a while to read)
        let (line, text) = m7_inputs::beside(rules, root)?;
        let edits = Edits::of(&text).map_err(|e| format!("{}: {e}", rules.display()))?;
        Ok(Sources(Inputs::open(root, &TAKES, reviewed, described)?, edits, line))
    }

    /// Which files it is held to, how many files of each source, and its licence.
    pub fn summary(&self) -> String {
        self.0.summary() + &self.2
    }

    /// The map of all files together (Overpass JSON with `out tags geom` or `out geom`). Of an
    /// element in two of them the file named first on the list has the word. (The files do not say
    /// how old their data is: the time in their header is the request's.) The rules are on it; the lines
    /// name those that are about nothing in it.
    fn map(&self) -> Result<(Map, Vec<String>), String> {
        let mut all = Vec::new();
        for e in self.0.entries() {
            let v = serde_json::from_slice(&self.0.bytes(&e.path)?).map_err(|x| format!("{}: {x}", e.path))?;
            all.extend(map::elements_of(&v).map_err(|x| format!("{}: {x}", e.path))?);
        }
        let mut map = Map::of(all);
        let idle = self.1.onto(&mut map);
        Ok((map, idle))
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
    /// Each with where a car is put for it and its bearing, where a rule says so.
    places: Vec<(Place, Option<([i32; 2], u16)>)>,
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
            places: all.iter().filter_map(|n| Some((land::place_of(n)?, map.start(n, &f).map(|(p, b)| (land::cm(&p), b))))).collect(),
            texts: x.all,
        }
    }

    /// The box round everything.
    fn bbox(&self) -> [f64; 4] {
        let all = self.roads.iter().map(|r| r.bbox).chain(self.houses.iter().map(|h| h.bbox)).chain(self.land.iter().map(|l| l.bbox)).chain(self.waters.iter().map(|w| w.bbox));
        let all = all.chain([&self.paths, &self.barriers, &self.lines].into_iter().flatten().map(|l| l.bbox));
        let points = self.things.iter().map(|t| &t.at).chain(self.places.iter().map(|p| &p.0.at)).map(metres);
        let all = all.chain(points.map(|p| [p[0], p[0], p[1], p[1]]));
        all.fold([f64::MAX, f64::MIN, f64::MAX, f64::MIN], |a, b| [a[0].min(b[0]), a[1].max(b[1]), a[2].min(b[2]), a[3].max(b[3])])
    }

    /// What of it is in a brick.
    fn brick(&self, c: &Side) -> Brick {
        let cut = |v: &[Placed<Drawn>]| -> Vec<Line> { v.iter().filter(|l| meet(l.bbox, c.bbox)).flat_map(|l| cut_line(&l.of.0, &l.of.1, c)).collect() };
        let land = |l: &Placed<Rings<(u8, Tags)>>| {
            let whole = matches!(l.of.of.0, lands::PARKING | lands::SQUARE);
            let rings = if whole {
                let rings: Vec<_> = l.of.rings.iter().map(|r| points(r)).collect();
                c.holds(&middle(&rings.concat())).then_some(rings)?
            } else {
                cut_rings(&l.of.rings, c, 0.0)?
            };
            Some(Land { kind: l.of.of.0, tags: l.of.of.1.clone(), rings })
        };
        let brick = Brick {
            texts: Vec::new(),
            roads: self.roads.iter().filter(|r| meet(r.bbox, c.bbox)).flat_map(|r| pieces(r, c)).collect(),
            paths: cut(&self.paths),
            houses: self.houses.iter().filter(|h| meet(h.bbox, c.bbox) && c.holds(&middle(&h.of.pts))).map(|h| h.of.clone()).collect(),
            barriers: cut(&self.barriers),
            land: self.land.iter().filter(|l| meet(l.bbox, c.bbox)).filter_map(land).collect(),
            waters: self.waters.iter().filter(|w| meet(w.bbox, c.bbox)).filter_map(|w| Some(Water { rings: cut_rings(&w.of.rings, c, 0.0)?, ..w.of.of.clone() })).collect(),
            lines: cut(&self.lines),
            things: self.things.iter().filter(|t| c.holds(&t.at)).cloned().collect(),
            places: self.places.iter().filter(|p| c.holds(&p.0.at)).map(|p| p.0.clone()).collect(),
            starts: Vec::new(),
        };
        brick.with_texts(&self.texts)
    }

    /// The same seen from far: the large pieces, with fewer points.
    fn far(&self, c: &Side) -> Brick {
        /// The smallest land and water drawn [m2], and how far a line may lie off its own [m]
        /// (chosen: the far view's cells of land are 32 m).
        const LEAST: [f64; 2] = [20_000.0, 5_000.0];
        const OFF: f64 = 8.0;
        let main = self.roads.iter().filter(|r| r.road.ways[0].kind <= way::PRIMARY && meet(r.bbox, c.bbox));
        let main = main.flat_map(|r| {
            let pts: Vec<P2> = r.road.pts.iter().map(metres).collect();
            cut_line(&Line { id: r.road.key as u64, kind: lines::MAIN_ROAD, ..Default::default() }, &line::simplified(&pts, 1.0), c)
        });
        let coast = self.lines.iter().filter(|l| l.of.0.kind == lines::COAST && meet(l.bbox, c.bbox));
        let coast = coast.flat_map(|l| cut_line(&l.of.0, &line::simplified(&l.of.1, OFF), c));
        // (a start is with its place, wherever it lies itself)
        let places: Vec<_> = self.places.iter().filter(|p| c.holds(&p.0.at)).collect();
        let brick = Brick {
            land: self.land.iter().filter(|l| l.of.area >= LEAST[0] && meet(l.bbox, c.bbox)).filter_map(|l| Some(Land { kind: l.of.of.0, tags: Tags::default(), rings: cut_rings(&l.of.rings, c, OFF)? })).collect(),
            waters: self.waters.iter().filter(|w| w.of.area >= LEAST[1] && meet(w.bbox, c.bbox)).filter_map(|w| Some(Water { rings: cut_rings(&w.of.rings, c, OFF)?, ..w.of.of.clone() })).collect(),
            lines: coast.chain(main).collect(),
            starts: (0..).zip(&places).filter_map(|(place, p)| p.1.map(|(at, bearing)| Start { place, at, bearing })).collect(),
            places: places.into_iter().map(|p| p.0.clone()).collect(),
            ..Default::default()
        };
        brick.with_texts(&self.texts)
    }
}

/// A cell, and the box round it in its frame.
struct Side<'a> {
    cut: Cutter<'a>,
    bbox: [f64; 4],
}

impl Side<'_> {
    fn holds(&self, p: &[i32; 2]) -> bool {
        self.cut.holds(metres(p))
    }
}

/// The parts of some rings in a cell, their lines simplified by `off`; None: nothing.
fn cut_rings(rings: &[Vec<P2>], c: &Side, off: f64) -> Option<Vec<Vec<[i32; 2]>>> {
    let one = |r: &Vec<P2>| {
        let mut p = points(&c.cut.ring(&line::simplified_ring(r, off)));
        p.dedup();
        p
    };
    let out: Vec<Vec<[i32; 2]>> = rings.iter().map(one).filter(|r| r.len() >= 3).collect();
    (!out.is_empty()).then_some(out)
}

/// The parts of a line in a cell.
fn cut_line(of: &Line, pts: &[P2], c: &Side) -> Vec<Line> {
    let one = |p: m7_cells::cut::Part| Line { pts: points(&p.pts), cut: p.cut, ..of.clone() };
    // (what is shorter than a centimetre here is left to the brick beside)
    c.cut.line(pts).into_iter().map(one).filter(|l| l.pts.windows(2).any(|w| w[0] != w[1])).collect()
}

/// The parts of a road in a cell.
fn pieces(r: &Whole, c: &Side) -> Vec<Road> {
    let w = &r.road;
    let pts: Vec<P2> = w.pts.iter().map(metres).collect();
    let one = |p: m7_cells::cut::Part| {
        let (first, own) = (p.first, p.pts.len() - p.cut.iter().filter(|c| **c).count());
        let on = first - usize::from(p.cut[0]);
        let pts = points(&p.pts);
        let start = if own > 0 { r.at[first] } else { r.at[on] + step(w.pts[on], pts[0]) };
        let a = w.ways.partition_point(|s| s.from as usize <= on) - 1;
        // (the last of its points on which a way can begin that goes on in the part)
        let last = first + own - usize::from(!p.cut[1]);
        let ways = w.ways[a..].iter().take_while(|s| (s.from as usize) <= on || (s.from as usize) < last).cloned().collect();
        Road { first: first as u32, start: start.min(w.length), cut: p.cut, pts, ways, ..*w }
    };
    c.cut.line(&pts).into_iter().map(one).collect()
}

/// The bricks of the map of these sources, sorted by cell, and the cells of its far view: those
/// of `bricks` (or the far cells over them), all when it names none; and a line for each rule that
/// is about nothing in the map.
pub fn compile(sources: &Sources, bricks: &[Cell]) -> Result<(Vec<Object>, Vec<String>), String> {
    let (map, idle) = sources.map()?;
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
        for (kind, level, step) in [(Kind::Map, LEVEL, 1000.0), (Kind::Far, FAR_LEVEL, 4000.0)] {
            for c in f.cells_meeting(all, level, step) {
                let asked = bricks.is_empty() || bricks.iter().any(|b| b.parent(level) == c);
                if c.parent(FRAME_LEVEL) != home || !asked {
                    continue;
                }
                let side = Side { cut: Cutter::new(&f, c), bbox: f.bbox(c) };
                let brick = if kind == Kind::Map { shapes.brick(&side) } else { shapes.far(&side) };
                if !brick.is_empty() {
                    out.insert((kind, c), brick);
                }
            }
        }
    }
    Ok((out.into_iter().map(|((kind, c), b)| b.object(kind, c)).collect(), idle))
}

/// What [`write`] wrote.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Written {
    pub bricks: usize,
    pub objects: usize,
    pub bytes: usize,
    /// A line for each rule that is about nothing in the map.
    pub idle: Vec<String>,
}

/// Write the folder `osm/` under `out`: the map of these sources as bricks ([`compile`]), with
/// its lists, its index and its licence.
pub fn write(sources: &Sources, bricks: &[Cell], out: &Path) -> Result<Written, String> {
    if out.join(FOLDER).exists() {
        return Err(format!("{}: is there already; a set is written whole, into a new folder", out.join(FOLDER).display()));
    }
    let (made, idle) = compile(sources, bricks)?;
    let n = made.iter().filter(|o| o.kind == Kind::Map).count();
    let (objects, bytes) = write_set(&mut made.into_iter(), &sources.0.licence(LICENCE), out)?;
    Ok(Written { bricks: n, objects, bytes, idle })
}

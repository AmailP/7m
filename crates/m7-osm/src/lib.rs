//! The ODbL Baker: the map's files in, the scene bricks' folder `osm/` out (format v12,
//! `m7_osm_format`; docs/superpowers/specs/2026-12-25-sources-apart-design.md).
//!
//! **Nothing but the map can come in.** The baker reads one input folder through one door
//! ([`m7_inputs::Inputs`]), which stops on a file that is not on the reviewed list or that
//! is no extract of the map; its crate depends on no reader or format of anything else
//! (`outside.rs`, `crates/m7-cells/tests/walls.rs`).
//!
//! - **What a brick holds** ([`m7_osm_format`]): the map's shapes seen from above, finished:
//!   roads smoothed and with their widths ([`roads`]), the paved edge of junctions with
//!   islands and paint ([`junctions`]), houses, walls, land and water ([`land`]). What takes a
//!   height is the game's.
//! - **Rules by type, never by place**: which roads are driven, how wide one is and what it is
//!   paved with follow from its class and tags.
//! - **Which bricks**: all that anything of the map comes near, or of them the ones asked
//!   for. The shapes are worked out on the whole input and then cut, so a brick is the same
//!   bytes either way.

mod junctions;
mod land;
mod line;
mod map;
#[cfg(test)]
mod outside;
mod roads;

use junctions::Paved;
use land::{points, Placed, Rings};
use line::{box_of, grown, meet, P2};
use m7_cells::geo::FRAME_LEVEL;
use m7_cells::object::LEVEL;
use m7_cells::s2cell::Cell;
use m7_inputs::{Form, Inputs, Source};
use m7_osm_format::{class, frame_of, house, line as lines, Brick, House, Island, Junction, Kind, Land, Line, Object, Paint, Place, Road, Square, Thing, Wall, Water, FAR_LEVEL, FOLDER, MARGIN};
use map::Map;
use roads::Whole;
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

/// A line of the map before it is cut [m].
struct Drawn {
    id: u64,
    kind: u8,
    over: u8,
    pts: Vec<P2>,
}

/// Everything of the map near one level-5 cell, as shapes in its frame.
struct Shapes {
    roads: Vec<Whole>,
    junctions: Vec<Placed<Junction>>,
    islands: Vec<Placed<Island>>,
    squares: Vec<Placed<Square>>,
    paint: Vec<Placed<Paint>>,
    houses: Vec<Placed<House>>,
    walls: Vec<Wall>,
    /// The larger first.
    land: Vec<Placed<Rings<u8>>>,
    waters: Vec<Placed<Rings<Water>>>,
    lines: Vec<Placed<Drawn>>,
    things: Vec<Thing>,
    places: Vec<Place>,
}

fn metres(p: &[i32; 2]) -> P2 {
    p.map(|v| v as f64 / 100.0)
}

fn placed<T>(of: T, pts: &[[i32; 2]]) -> Placed<T> {
    Placed { bbox: box_of(&pts.iter().map(metres).collect::<Vec<_>>()), of }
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
        let built: Vec<(Vec<P2>, House)> = all.iter().filter_map(land::house_of).collect();
        // (a street goes on under a roof on posts)
        let solid: Vec<Vec<P2>> = built.iter().filter(|h| h.1.kind != house::SHELTER).map(|h| h.0.clone()).collect();
        let (roads, meetings) = roads::roads(&all, &solid);
        let (paved, kinds): (Vec<Paved>, Vec<u8>) = all.iter().filter_map(land::square_of).map(|(ring, k)| (Paved { ring }, k)).unzip();
        let made = junctions::junctions(&roads, &meetings, &paved, &solid);
        let across = junctions::across(&all, &roads);
        Shapes {
            junctions: made.junctions.into_iter().map(|j| Placed { bbox: box_of(&[metres(&j.from), metres(&j.to)]), of: j }).collect(),
            islands: made.islands.into_iter().map(|i| placed(i.clone(), &i.pts)).collect(),
            squares: made.squares.iter().map(|n| Square { surface: kinds[*n], pts: points(&paved[*n].ring) }).map(|s| placed(s.clone(), &s.pts)).collect(),
            paint: made.paint.into_iter().chain(across).map(|p| placed(p.clone(), &p.pts)).collect(),
            houses: built.into_iter().map(|(ring, of)| Placed { bbox: box_of(&ring), of }).collect(),
            walls: all.iter().filter_map(land::wall_of).collect(),
            land: areas(all.iter().filter_map(land::land_of)),
            waters: areas(all.iter().filter_map(land::water_of)),
            lines: all.iter().filter_map(|w| Some((w.id(), land::line_of(w)?))).map(|(id, (kind, over, pts))| Placed { bbox: box_of(&pts), of: Drawn { id, kind, over, pts } }).collect(),
            things: all.iter().filter_map(land::thing_of).collect(),
            places: all.iter().filter_map(land::place_of).collect(),
            roads,
        }
    }

    /// The box round everything.
    fn bbox(&self) -> [f64; 4] {
        let all = self.roads.iter().map(|r| r.bbox).chain(self.houses.iter().map(|h| h.bbox)).chain(self.land.iter().map(|l| l.bbox)).chain(self.waters.iter().map(|w| w.bbox)).chain(self.lines.iter().map(|l| l.bbox));
        all.fold([f64::MAX, f64::MIN, f64::MAX, f64::MIN], |a, b| [a[0].min(b[0]), a[1].max(b[1]), a[2].min(b[2]), a[3].max(b[3])])
    }

    /// What of it is in box `b`.
    fn brick(&self, b: [f64; 4]) -> Brick {
        let within = |p: &[i32; 2]| {
            let q = metres(p);
            q[0] >= b[0] && q[0] <= b[1] && q[1] >= b[2] && q[1] <= b[3]
        };
        fn here<T: Clone>(v: &[Placed<T>], b: [f64; 4]) -> Vec<T> {
            v.iter().filter(|p| meet(p.bbox, b)).map(|p| p.of.clone()).collect()
        }
        Brick {
            roads: self.roads.iter().filter(|r| meet(r.bbox, b)).flat_map(|r| pieces(r, b)).collect(),
            junctions: here(&self.junctions, b),
            islands: here(&self.islands, b),
            squares: here(&self.squares, b),
            paint: here(&self.paint, b),
            houses: here(&self.houses, b),
            walls: self
                .walls
                .iter()
                .flat_map(|w| {
                    let pts: Vec<P2> = w.pts.iter().map(metres).collect();
                    cut_line(&pts, b).into_iter().map(|p| Wall { pts: points(&p), ..w.clone() })
                })
                .collect(),
            land: self.land.iter().filter(|l| meet(l.bbox, b)).filter_map(|l| Some(Land { kind: l.of.of, rings: cut_rings(&l.of.rings, b, 0.0)? })).collect(),
            waters: self.waters.iter().filter(|w| meet(w.bbox, b)).filter_map(|w| Some(Water { rings: cut_rings(&w.of.rings, b, 0.0)?, ..w.of.of.clone() })).collect(),
            lines: self.lines.iter().filter(|l| meet(l.bbox, b)).flat_map(|l| cut_line(&l.of.pts, b).into_iter().map(|p| Line { id: l.of.id, kind: l.of.kind, over: l.of.over, pts: points(&p) })).collect(),
            things: self.things.iter().filter(|t| within(&t.at)).cloned().collect(),
            places: self.places.iter().filter(|p| within(&p.at)).cloned().collect(),
        }
    }

    /// The same seen from far: the large pieces, with fewer points.
    fn far(&self, b: [f64; 4]) -> Brick {
        /// The smallest land and water drawn [m2], and how far a line may lie off its own [m]
        /// (chosen: the far view's cells of land are 32 m).
        const LEAST: [f64; 2] = [20_000.0, 5_000.0];
        const OFF: f64 = 8.0;
        let main = self.roads.iter().filter(|r| r.road.class <= class::MAIN && meet(r.bbox, b));
        let main = main.flat_map(|r| cut_line(&line::simplified(&r.pts, 1.0), b).into_iter().map(|p| Line { id: r.road.key as u64, kind: lines::MAIN_ROAD, over: 0, pts: points(&p) }));
        let coast = self.lines.iter().filter(|l| l.of.kind == lines::COAST && meet(l.bbox, b));
        let coast = coast.flat_map(|l| cut_line(&line::simplified(&l.of.pts, OFF), b).into_iter().map(|p| Line { id: l.of.id, kind: l.of.kind, over: 0, pts: points(&p) }));
        Brick {
            land: self.land.iter().filter(|l| l.of.area >= LEAST[0] && meet(l.bbox, b)).filter_map(|l| Some(Land { kind: l.of.of, rings: cut_rings(&l.of.rings, b, OFF)? })).collect(),
            waters: self.waters.iter().filter(|w| w.of.area >= LEAST[1] && meet(w.bbox, b)).filter_map(|w| Some(Water { rings: cut_rings(&w.of.rings, b, OFF)?, ..w.of.of.clone() })).collect(),
            lines: coast.chain(main).collect(),
            places: self.places.iter().filter(|p| line::inside(&[[b[0], b[2]], [b[0], b[3]], [b[1], b[3]], [b[1], b[2]]], metres(&p.at))).cloned().collect(),
            ..Default::default()
        }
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
    /// So many points of the road before a bridge and after it are there too: what the game
    /// needs for the road's height where it meets the bridge (its means over 20 m, and room).
    const LEAD: usize = 40;
    let n = r.pts.len();
    let mut keep = vec![false; n];
    for i in 0..n {
        let p = r.pts[i];
        if p[0] >= b[0] && p[0] <= b[1] && p[1] >= b[2] && p[1] <= b[3] {
            keep[i.saturating_sub(1)..(i + 2).min(n)].fill(true);
        }
    }
    loop {
        let was = keep.iter().filter(|k| **k).count();
        for s in &r.road.spans {
            let (a, z) = ((s.from as usize).saturating_sub(LEAD), (s.to as usize + LEAD + 1).min(n));
            if keep[s.from as usize..=s.to as usize].contains(&true) {
                keep[a..z].fill(true);
            }
        }
        if keep.iter().filter(|k| **k).count() == was {
            break;
        }
    }
    let mut out = Vec::new();
    let mut i = 0;
    while i < n {
        let Some(from) = (i..n).find(|k| keep[*k]) else { break };
        let to = (from..n).find(|k| !keep[*k]).unwrap_or(n);
        i = to;
        if to - from < 2 {
            continue;
        }
        let w = &r.road;
        out.push(Road {
            first: from as u32,
            pts: w.pts[from..to].to_vec(),
            left: w.left[from..to].to_vec(),
            right: w.right[from..to].to_vec(),
            walk_left: w.walk_left[from..to].to_vec(),
            walk_right: w.walk_right[from..to].to_vec(),
            surface: w.surface[from..to].to_vec(),
            ..w.clone()
        });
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

//! The format of the scene bricks' folder `osm/` (v12): what the map says, seen from above, and
//! how it is written and read. No source is read here: the ODbL Baker (`m7_osm`) takes it
//! from the map's files; the game reads it, and what a rule can work out (widths, the
//! edges of junctions, paint) and every height is worked out there.
//!
//! - **What a brick holds** ([`Brick`]): roads and paths as the map's own points, houses,
//!   barriers, land, water, lines and what stands at a point, each with its kind and with what
//!   the map says of it and nothing else ([`Tags`]). What it does not say is not stored, and
//!   neither is a value a rule gives: when such a rule changes no brick is baked again. Two
//!   things are settled by the baker, and changing them bakes the bricks again: which ways
//!   are public roads, and which of them go on as one road.
//! - **Positions** are whole centimetres in the frame of the brick's level-5 cell
//!   ([`frame_of`]), x to the east and z to the south. Roads meet where they have a point in
//!   common.
//! - **Everything is stored once.** A point, and a small shape as a whole (a house, a paved
//!   square), is in the one brick whose cell holds it: a shape by the middle of the box round it
//!   ([`middle`]). What is long or wide (roads, paths, barriers, lines, land, water) is cut at the
//!   sides of the cells ([`m7_cells::cut`]), and each part is in the brick it lies in. Two parts that
//!   meet have the point of the cut in common and say that it is one ([`Road::cut`],
//!   [`Line::cut`]). Who needs what lies past a brick's edge reads the bricks beside it. (Two bricks
//!   of different level-5 cells have a frame each: there the cuts lie on one line, and no
//!   number is the same.)

mod columns;
mod says;

use columns::Columns;
use m7_cells::geo::{Tangent, FRAME_LEVEL};
use m7_cells::object::write_set;
use m7_cells::s2cell::Cell;
use m7_cells::s2frame::S2Frame;
pub use says::*;
use std::path::Path;

/// The folder, and the licence written beside its bricks.
pub const FOLDER: &str = "osm";
pub const LICENCE: &str = include_str!("../../../packaging/world/v12/LICENCE-osm.txt");
/// The level of the cells of the far view.
pub const FAR_LEVEL: u8 = 9;

/// What an object of the folder is.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Kind {
    /// A brick's map (`osm/11`).
    Map,
    /// The map seen from far (`osm/9`).
    Far,
}

impl m7_cells::object::Kind for Kind {
    const ALL: &'static [Kind] = &[Kind::Map, Kind::Far];
    const HOME: &'static str = FOLDER;
    fn name(self) -> &'static str {
        match self {
            Kind::Map => "map",
            Kind::Far => "mapfar",
        }
    }
    fn code(self) -> u8 {
        match self {
            Kind::Map => 5,
            Kind::Far => 8,
        }
    }
}

pub type Object = m7_cells::object::Object<Kind>;
pub type List = m7_cells::object::List<Kind>;

/// The frame of a cell's positions: its level-5 cell's.
pub fn frame_of(c: Cell) -> S2Frame {
    S2Frame::of(&Tangent::of_cell(c.parent(FRAME_LEVEL)))
}

/// What the map calls a road or a path.
pub mod way {
    pub const MOTORWAY: u8 = 0;
    pub const TRUNK: u8 = 1;
    pub const PRIMARY: u8 = 2;
    pub const SECONDARY: u8 = 3;
    pub const TERTIARY: u8 = 4;
    /// The slip roads and links of each of these.
    pub const MOTORWAY_LINK: u8 = 5;
    pub const TRUNK_LINK: u8 = 6;
    pub const PRIMARY_LINK: u8 = 7;
    pub const SECONDARY_LINK: u8 = 8;
    pub const TERTIARY_LINK: u8 = 9;
    pub const UNCLASSIFIED: u8 = 10;
    pub const RESIDENTIAL: u8 = 11;
    pub const LIVING_STREET: u8 = 12;
    pub const SERVICE: u8 = 13;
    pub const PEDESTRIAN: u8 = 14;
    pub const TRACK: u8 = 15;
    /// (with bridleways)
    pub const PATH: u8 = 16;
    pub const FOOTWAY: u8 = 17;
    pub const STEPS: u8 = 18;
    pub const CYCLEWAY: u8 = 19;
}

/// A piece of a road that is driven: the map's own points.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Road {
    /// The whole road's own number, the same in every brick of a level-5 cell. (A road that goes on more than
    /// 20 km past the side of such a cell has another in the cell beside it. 32 bits: of 100,000
    /// roads about one pair shares a number, so it tells the roads of bricks side by side apart, not
    /// those of a whole set.)
    pub key: u32,
    /// The number in the whole road of the first of the map's points here (where there is none
    /// between its two cuts, of the next one after it), and how many of them the whole road has.
    pub first: u32,
    pub count: u32,
    /// How far along the whole road that point lies (where there is none, the first cut), and the
    /// whole road's length, both as [`step`] adds them up from one of the map's points to the next [mm].
    pub start: u32,
    pub length: u32,
    /// Whether its first and its last point are cuts at the cell's side, not the map's.
    pub cut: [bool; 2],
    /// [cm]
    pub pts: Vec<[i32; 2]>,
    /// The map's ways it is made of here, in order: the first from its first point or before.
    pub ways: Vec<Stretch>,
}

impl Road {
    /// How many of its points are the map's.
    pub fn own(&self) -> usize {
        self.pts.len() - self.cut.iter().filter(|c| **c).count()
    }
}

/// What a road is from one of its points on.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Stretch {
    /// The point's number in the whole road.
    pub from: u32,
    /// The way's number in the map.
    pub id: u64,
    /// `way::*`.
    pub kind: u8,
    pub tags: Tags,
}

/// The length from one point [cm] of a road to the next, in whole millimetres: added up it is the
/// same wherever a piece begins.
pub fn step(a: [i32; 2], b: [i32; 2]) -> u32 {
    let d = [0, 1].map(|k| 10.0 * (b[k] as f64 - a[k] as f64));
    (d[0] * d[0] + d[1] * d[1]).sqrt().round() as u32
}

/// A line of the map, or an outline (its last point is not its first): a path, a house, a
/// barrier, a railway.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Line {
    /// Its number in the map.
    pub id: u64,
    /// Of [`way`], [`house`], [`barrier`] or [`line`](mod@line), by the list it is in.
    pub kind: u8,
    pub tags: Tags,
    /// Whether its first and its last point are cuts at the cell's side: the line goes on from there
    /// in the brick beside it.
    pub cut: [bool; 2],
    /// [cm]
    pub pts: Vec<[i32; 2]>,
}

/// The middle of the box round a shape [cm]: the brick whose cell holds it has the shape.
pub fn middle(pts: &[[i32; 2]]) -> [i32; 2] {
    [0, 1].map(|d| {
        let (lo, hi) = pts.iter().fold((i32::MAX, i32::MIN), |b, p| (b.0.min(p[d]), b.1.max(p[d])));
        lo + (hi - lo) / 2
    })
}

/// What a house is, as far as its look goes. (Outlines run counter-clockwise seen from above.)
pub mod house {
    pub const HOUSE: u8 = 0;
    /// A roof on posts.
    pub const SHELTER: u8 = 1;
    pub const RUIN: u8 = 2;
    /// A castle, a fort, a tower.
    pub const STRONGHOLD: u8 = 3;
    pub const CHURCH: u8 = 4;
    pub const STATION: u8 = 5;
    /// A hall, a shop, a works.
    pub const HALL: u8 = 6;
    pub const GREENHOUSE: u8 = 7;
    pub const SHED: u8 = 8;
    pub const GARAGE: u8 = 9;
    pub const HOTEL: u8 = 10;
    pub const APARTMENTS: u8 = 11;
    /// A town's gate, a bell tower: a stronghold's walls without its battlements.
    pub const PLAIN_TOWER: u8 = 12;
}

/// What keeps people in or out, or holds the ground.
pub mod barrier {
    pub const WALL: u8 = 0;
    pub const RETAINING: u8 = 1;
    pub const TOWN_WALL: u8 = 2;
    pub const GUARD_RAIL: u8 = 3;
    pub const FENCE: u8 = 4;
    pub const HEDGE: u8 = 5;
    /// (with bars that lift)
    pub const GATE: u8 = 6;
    pub const CHAIN: u8 = 7;
}

/// What any other line is.
pub mod line {
    pub const RAILWAY: u8 = 0;
    /// The coast, land on its left.
    pub const COAST: u8 = 1;
    /// (with rivers, canals and ditches)
    pub const STREAM: u8 = 2;
    /// Of the far view: a main road.
    pub const MAIN_ROAD: u8 = 3;
    pub const WEIR: u8 = 4;
    pub const DAM: u8 = 5;
    pub const PLATFORM: u8 = 6;
    pub const PIER: u8 = 7;
    pub const BREAKWATER: u8 = 8;
    /// The drop on its right.
    pub const CLIFF: u8 = 9;
    pub const TREE_ROW: u8 = 10;
}

/// What grows or lies on a piece of land.
pub mod land {
    pub const SAND: u8 = 0;
    pub const GRASS: u8 = 1;
    pub const SCRUB: u8 = 2;
    pub const TREES: u8 = 3;
    pub const ROCK: u8 = 4;
    pub const ORCHARD: u8 = 5;
    pub const WETLAND: u8 = 6;
    pub const GRAVEL: u8 = 7;
    pub const TOWN: u8 = 8;
    /// Paved squares, small shapes stored whole: a car park, a square open on foot.
    pub const PARKING: u8 = 9;
    pub const SQUARE: u8 = 10;
    /// A field for a game, a swimming pool, a cemetery.
    pub const PITCH: u8 = 11;
    pub const POOL: u8 = 12;
    pub const CEMETERY: u8 = 13;
}

/// A piece of land, the larger first in a brick's list, so that a later one lies on it.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Land {
    /// `land::*`.
    pub kind: u8,
    pub tags: Tags,
    /// Inside is what an odd number of rings go round [cm]. A ring cut at the cell's sides follows
    /// them.
    pub rings: Vec<Vec<[i32; 2]>>,
}

/// Standing water.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Water {
    pub id: u64,
    pub tags: Tags,
    /// As [`Land::rings`].
    pub rings: Vec<Vec<[i32; 2]>>,
}

/// What stands or lies at a point.
pub mod thing {
    pub const LAMP: u8 = 0;
    pub const MILESTONE: u8 = 1;
    /// Of a road: where the traffic stops, gives way, or crosses people on foot.
    pub const STOP: u8 = 2;
    pub const GIVE_WAY: u8 = 3;
    pub const CROSSING: u8 = 4;
    pub const SIGNALS: u8 = 5;
    pub const TOWN_SIGN: u8 = 6;
    pub const SPEED_SIGN: u8 = 7;
    pub const BUS_STOP: u8 = 8;
    pub const MIRROR: u8 = 9;
    /// A raised table or a hump.
    pub const CALMING: u8 = 10;
    pub const GATE: u8 = 11;
    pub const BOLLARD: u8 = 12;
    pub const TREE: u8 = 13;
    /// (with chimneys)
    pub const TOWER: u8 = 14;
    pub const MAST: u8 = 15;
    /// (with silos)
    pub const TANK: u8 = 16;
    pub const CRANE: u8 = 17;
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Thing {
    /// `thing::*`.
    pub kind: u8,
    pub tags: Tags,
    /// Its middle [cm].
    pub at: [i32; 2],
}

/// A town, a village, a hamlet.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Place {
    pub name: String,
    /// What the map calls it (`town`, `village`, ...).
    pub kind: String,
    pub at: [i32; 2],
}

/// Where a car is put for a place, as a rule given to the baker says it; a place without one has
/// the road nearest it, which is the reader's to find.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Start {
    /// The place's number in [`Brick::places`].
    pub place: u32,
    pub at: [i32; 2],
    /// The compass bearing the car faces [0.1 degree], below 3600.
    pub bearing: u16,
}

/// The map of a brick, or of a cell of the far view (its land, waters, lines, places and their starts).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Brick {
    /// The texts its [`Tags`] name, each once.
    pub texts: Vec<String>,
    /// Public roads and streets.
    pub roads: Vec<Road>,
    /// Drawn and not driven: tracks, private ways, footpaths, steps.
    pub paths: Vec<Line>,
    pub houses: Vec<Line>,
    pub barriers: Vec<Line>,
    pub land: Vec<Land>,
    pub waters: Vec<Water>,
    pub lines: Vec<Line>,
    pub things: Vec<Thing>,
    pub places: Vec<Place>,
    /// Of the far view: in the order of the places, one for a place at most.
    pub starts: Vec<Start>,
}

fn point(o: &mut Columns, c: usize, p: &mut [i32; 2]) {
    o.n(c, &mut p[0]);
    o.n(c + 1, &mut p[1]);
}

fn rings(o: &mut Columns, c: usize, v: &mut Vec<Vec<[i32; 2]>>) {
    o.list(c, v, |o, r| o.points(c + 1, r));
}

/// How many tags in column `c`, their keys in the next, the values of key `k` in the `k`th after
/// that: these are the last columns of a record.
fn tags(o: &mut Columns, c: usize, t: &mut Tags) {
    o.list(c, &mut t.0, |o, t| {
        o.n(c + 1, &mut t.0);
        o.n(c + 2 + t.0 as usize, &mut t.1);
    });
}

fn road(o: &mut Columns, r: &mut Road) {
    o.n(1, &mut r.key);
    o.n(2, &mut r.first);
    o.n(3, &mut r.count);
    o.n(4, &mut r.start);
    o.n(5, &mut r.length);
    (0..2).for_each(|k| o.n(6 + k, &mut r.cut[k]));
    o.points(8, &mut r.pts);
    o.list(11, &mut r.ways, |o, s| {
        o.n(12, &mut s.from);
        o.n(13, &mut s.id);
        o.n(14, &mut s.kind);
        tags(o, 15, &mut s.tags);
    });
}

fn lines(o: &mut Columns, v: &mut Vec<Line>) {
    o.list(0, v, |o, l| {
        o.n(1, &mut l.id);
        o.n(2, &mut l.kind);
        (0..2).for_each(|k| o.n(3 + k, &mut l.cut[k]));
        o.points(5, &mut l.pts);
        tags(o, 8, &mut l.tags);
    });
}

impl Brick {
    /// Its lists, each a section of its own.
    fn sections(&mut self, mut one: impl FnMut(&'static [u8; 4], &mut dyn FnMut(&mut Columns))) {
        one(b"TEXT", &mut |o| o.list(0, &mut self.texts, |o, t| o.text(1, t)));
        one(b"ROAD", &mut |o| o.list(0, &mut self.roads, road));
        one(b"PATH", &mut |o| lines(o, &mut self.paths));
        one(b"HOUS", &mut |o| lines(o, &mut self.houses));
        one(b"BARR", &mut |o| lines(o, &mut self.barriers));
        one(b"LAND", &mut |o| {
            o.list(0, &mut self.land, |o, l| {
                o.n(1, &mut l.kind);
                rings(o, 2, &mut l.rings);
                tags(o, 6, &mut l.tags);
            })
        });
        one(b"WATR", &mut |o| {
            o.list(0, &mut self.waters, |o, w| {
                o.n(1, &mut w.id);
                rings(o, 2, &mut w.rings);
                tags(o, 6, &mut w.tags);
            })
        });
        one(b"LINE", &mut |o| lines(o, &mut self.lines));
        one(b"THIN", &mut |o| {
            o.list(0, &mut self.things, |o, t| {
                o.n(1, &mut t.kind);
                point(o, 2, &mut t.at);
                tags(o, 4, &mut t.tags);
            })
        });
        one(b"PLAC", &mut |o| {
            o.list(0, &mut self.places, |o, p| {
                o.text(1, &mut p.name);
                o.text(2, &mut p.kind);
                point(o, 3, &mut p.at);
            })
        });
        one(b"STRT", &mut |o| {
            o.list(0, &mut self.starts, |o, s| {
                o.n(1, &mut s.place);
                point(o, 2, &mut s.at);
                o.n(4, &mut s.bearing);
            })
        });
    }

    fn each_tags(&mut self, mut f: impl FnMut(&mut Tags)) {
        self.roads.iter_mut().flat_map(|r| &mut r.ways).for_each(|s| f(&mut s.tags));
        for l in [&mut self.paths, &mut self.houses, &mut self.barriers, &mut self.lines] {
            l.iter_mut().for_each(|l| f(&mut l.tags));
        }
        self.land.iter_mut().for_each(|l| f(&mut l.tags));
        self.waters.iter_mut().for_each(|w| f(&mut w.tags));
        self.things.iter_mut().for_each(|t| f(&mut t.tags));
    }

    /// The brick with the texts its tags name and no others, out of `all`, which they number now.
    pub fn with_texts(mut self, all: &[String]) -> Brick {
        let mut own: std::collections::BTreeMap<i32, i32> = Default::default();
        let mut texts = Vec::new();
        self.each_tags(|t| {
            for (_, v) in t.0.iter_mut().filter(|t| says::TEXTS.contains(&t.0)) {
                *v = *own.entry(*v).or_insert_with(|| {
                    texts.push(all[*v as usize].clone());
                    texts.len() as i32 - 1
                });
            }
        });
        self.texts = texts;
        self
    }

    /// The text of a tag of this brick; empty where the map says none.
    pub fn text(&self, t: &Tags, key: u8) -> &str {
        t.get(key).and_then(|n| self.texts.get(usize::try_from(n).ok()?)).map_or("", String::as_str)
    }

    pub fn is_empty(&self) -> bool {
        *self == Brick::default()
    }

    /// The brick as an object of `cell`: a list with nothing in it is left out.
    pub fn object(mut self, kind: Kind, cell: Cell) -> Object {
        let mut out = Object::new(kind, cell);
        let empty = {
            let mut o = Columns::writer();
            lines(&mut o, &mut Vec::new());
            o.bytes()
        };
        self.sections(|tag, each| {
            let mut o = Columns::writer();
            each(&mut o);
            let b = o.bytes();
            if b != empty {
                out.put(tag, b);
            }
        });
        out
    }

    pub fn read(o: &Object) -> Result<Brick, String> {
        let mut out = Brick::default();
        let mut wrong = Ok(());
        let mut known = 0;
        out.sections(|tag, each| {
            let Some(b) = o.get(tag).filter(|_| wrong.is_ok()) else { return };
            known += 1;
            wrong = Columns::reader(b).and_then(|mut c| {
                each(&mut c);
                c.done()
            });
        });
        wrong?;
        if known != o.sections.len() {
            return Err("brick: a section that is not known here".into());
        }
        let last = out.starts.last().is_none_or(|s| (s.place as usize) < out.places.len());
        if !last || out.starts.windows(2).any(|w| w[0].place >= w[1].place) || out.starts.iter().any(|s| s.bearing >= 3600) {
            return Err("brick: a start that is none of its places'".into());
        }
        for r in &out.roads {
            let ways = r.ways.first().is_some_and(|s| s.from as u64 + r.cut[0] as u64 <= r.first as u64) && r.ways.windows(2).all(|w| w[0].from < w[1].from);
            if r.pts.len() < 2 || !ways || r.first as u64 + r.own() as u64 > r.count as u64 || r.start > r.length {
                return Err("brick: a road whose piece is none of its whole".into());
            }
        }
        let mut all = true;
        out.each_tags(|t| all &= t.0.windows(2).all(|w| w[0].0 < w[1].0));
        if !all {
            return Err("brick: something said twice".into());
        }
        Ok(out)
    }
}

/// Write the folder `osm/` under `out`: these objects, the lists, the index and the licence;
/// how many objects and bytes ([`write_set`]).
pub fn write(objects: Vec<Object>, out: &Path) -> Result<(usize, usize), String> {
    write_set(&mut objects.into_iter(), LICENCE, out)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn cell() -> Cell {
        Cell::from_token("13173bc").unwrap()
    }

    fn full() -> Brick {
        let line = |n: i32| (0..n).map(|i| [i * 1000 - 5_000_000, i * i - 77]).collect::<Vec<_>>();
        let says = |v: &[(u8, i32)]| {
            let mut t = Tags::default();
            v.iter().for_each(|(k, v)| t.set(*k, *v));
            t
        };
        let first = Stretch { from: 5, id: u64::MAX, kind: way::PRIMARY, tags: says(&[(key::NAME, 0), (key::LANES, 2), (key::WIDTH, 720)]) };
        let road = Road { key: u32::MAX, first: 7, count: 90, start: 12_345, length: 89_500, cut: [true, false], pts: line(20), ways: vec![first, Stretch { from: 9, id: 3, kind: way::PRIMARY, tags: says(&[(key::OVER, over::TUNNEL)]) }] };
        let one = |id, kind, n, t: &[(u8, i32)]| Line { id, kind, tags: says(t), cut: [false, kind == way::STEPS], pts: line(n) };
        Brick {
            texts: vec!["Via Più".into(), "Lago".into()],
            roads: vec![road.clone(), Road { key: 5, ways: vec![Stretch::default()], ..road }],
            paths: vec![one(8, way::STEPS, 3, &[(key::INCLINE, -10_000)])],
            houses: vec![one(9, house::CHURCH, 4, &[(key::ROOF, roof::GABLE), (key::STOREYS, 3), (key::WALL_COLOUR, 0xffffff)])],
            barriers: vec![one(10, barrier::RETAINING, 3, &[(key::HEIGHT, 200)]), one(11, barrier::FENCE, 2, &[])],
            land: vec![Land { kind: land::TREES, tags: says(&[(key::LEAF, leaf::NEEDLE)]), rings: vec![line(7), Vec::new()] }],
            waters: vec![Water { id: 4, tags: says(&[(key::NAME, 1)]), rings: vec![line(8)] }],
            lines: vec![one(1, line::RAILWAY, 3, &[(key::OVER, over::BRIDGE)])],
            things: vec![Thing { kind: thing::MILESTONE, at: [i32::MIN, i32::MAX], tags: says(&[(key::KM, 187)]) }],
            places: vec![Place { name: "Cefalù".into(), kind: "town".into(), at: [3, 4] }, Place { name: "Lago".into(), kind: "hamlet".into(), at: [5, -4] }],
            starts: vec![Start { place: 1, at: [-90, 12_345], bearing: 3599 }],
        }
    }

    #[test]
    fn a_brick_reads_back_as_it_was_written() {
        let b = full();
        let o = b.clone().object(Kind::Map, cell());
        assert_eq!(Brick::read(&Object::from_bytes(&o.to_bytes()).unwrap()).unwrap(), b);
        assert_eq!(Brick::read(&Brick::default().object(Kind::Far, cell())).unwrap(), Brick::default());
        assert!(Brick::default().object(Kind::Map, cell()).payload().len() < 16);
    }

    #[test]
    fn what_the_map_does_not_say_takes_no_room() {
        let bytes = |t: Tags| {
            let mut v = vec![Line { pts: vec![[0, 0], [100, 0]], ..Default::default() }; 4000];
            v[7].tags = t;
            Brick { houses: v, ..Default::default() }.object(Kind::Map, cell()).payload().len()
        };
        let mut one = Tags::default();
        one.set(key::ROOF_MADE, made::TILES);
        assert!(bytes(one) - bytes(Tags::default()) < 90);
    }

    #[test]
    fn a_brick_keeps_the_texts_it_names() {
        let all = ["a", "Via Più", "b", "c"].map(String::from);
        let mut t = [Tags::default(), Tags::default()];
        t[0].set(key::NAME, 3);
        t[1].set(key::NAME, 1);
        t[1].set(key::LANES, 3);
        let b = Brick { barriers: [&t[0], &t[1], &t[0]].map(|t| Line { tags: t.clone(), ..Default::default() }).to_vec(), ..Default::default() }.with_texts(&all);
        assert_eq!(b.texts, ["c", "Via Più"]);
        assert_eq!([0, 1, 2].map(|n| b.text(&b.barriers[n].tags, key::NAME)), ["c", "Via Più", "c"]);
        assert_eq!(b.barriers[1].tags.get(key::LANES), Some(3));
    }

    #[test]
    fn a_line_that_runs_on_is_short() {
        let b = Brick { barriers: vec![Line { pts: (0..5000).map(|i| [i * 1003, 9 - i * 377]).collect(), ..Default::default() }], ..Default::default() };
        let n = m7_cells::object::deflated_len(&b.object(Kind::Map, cell()).payload());
        assert!(n < 200, "{n} bytes for a straight line of 5,000 points");
    }

    #[test]
    fn a_start_is_of_one_of_the_places() {
        let read = |starts: &[(u32, u16)]| {
            let starts = starts.iter().map(|s| Start { place: s.0, at: [0; 2], bearing: s.1 }).collect();
            Brick::read(&Brick { starts, ..full() }.object(Kind::Far, cell()))
        };
        assert!(read(&[(0, 0), (1, 3599)]).is_ok());
        for wrong in [&[(2, 0)][..], &[(1, 0), (0, 0)], &[(1, 0), (1, 0)], &[(0, 3600)]] {
            assert!(read(wrong).unwrap_err().contains("start"), "{wrong:?}");
        }
    }

    #[test]
    fn a_brick_without_a_rule_says_nothing_of_rules() {
        let o = Brick { starts: Vec::new(), ..full() }.object(Kind::Far, cell());
        assert!(o.get(b"PLAC").is_some() && o.get(b"STRT").is_none());
    }

    #[test]
    fn a_section_that_is_not_known_is_an_error() {
        let mut o = full().object(Kind::Map, cell());
        o.put(b"ELSE", vec![0]);
        assert!(Brick::read(&o).unwrap_err().contains("not known"));
    }

    #[test]
    fn a_damaged_brick_is_an_error_and_no_more() {
        let whole = full().object(Kind::Map, cell());
        for (tag, b) in &whole.sections {
            for k in 0..b.len() {
                for bit in 0..8 {
                    let mut o = Object::new(Kind::Map, cell());
                    let mut d = b.clone();
                    d[k] ^= 1 << bit;
                    o.put(tag, d);
                    // (another brick, or an error: never a panic nor room without end)
                    let _ = Brick::read(&o);
                }
                let mut o = Object::new(Kind::Map, cell());
                o.put(tag, b[..k].to_vec());
                if k > 0 {
                    assert!(Brick::read(&o).is_err(), "{:?} cut at {k}", String::from_utf8_lossy(tag));
                }
            }
        }
    }
}

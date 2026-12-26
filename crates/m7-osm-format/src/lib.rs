//! The format of the scene bricks' folder `osm/` (v12): the map's shapes seen from above, and
//! how they are written and read. No source is read here: the ODbL Baker (`m7_osm`) makes
//! the shapes from the map's files, the game reads them and gives them their heights.
//!
//! - **What a brick holds** ([`Brick`]): roads as centre lines with widths, the paved edge of
//!   junctions, paint, houses, walls, land, water, railways and places. No height: the map
//!   has none.
//! - **Positions** are whole millimetres (roads) or centimetres in the frame of the brick's
//!   level-5 cell ([`frame_of`]), x to the east and z to the south.
//! - **A brick is read alone**: it has everything within [`MARGIN`] of its cell. A road is a
//!   piece of a whole one and says which piece ([`Road::first`]); a bridge or tunnel that
//!   touches the brick is there from end to end. Two bricks give a shape the same bytes.

mod columns;

use columns::Columns;
use m7_cells::geo::{Tangent, FRAME_LEVEL};
use m7_cells::object::write_set;
use m7_cells::s2cell::Cell;
use m7_cells::s2frame::S2Frame;
use std::path::Path;

/// The folder, and the licence written beside its bricks.
pub const FOLDER: &str = "osm";
pub const LICENCE: &str = include_str!("../../../packaging/world/v12/LICENCE-osm.txt");
/// What lies this near to a brick's cell is in the brick [m].
pub const MARGIN: f64 = 64.0;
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

/// A kind of road or street, by what the map calls it.
pub mod class {
    /// Motorways, and the main roads between towns.
    pub const MOTORWAY: u8 = 0;
    pub const MAIN: u8 = 1;
    /// Other through roads.
    pub const ROAD: u8 = 2;
    /// Slip roads and the links of junctions.
    pub const LINK: u8 = 3;
    /// Streets, and lanes open to cars.
    pub const STREET: u8 = 4;
}

/// What a road is paved with.
pub mod surface {
    pub const ASPHALT: u8 = 0;
    pub const STONE: u8 = 1;
    pub const GRAVEL: u8 = 2;
}

/// How a stretch of road or railway lies.
pub mod over {
    pub const GROUND: u8 = 0;
    pub const BRIDGE: u8 = 1;
    pub const TUNNEL: u8 = 2;
}

/// A stretch of a road on a bridge or in a tunnel.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Span {
    /// `over::*`.
    pub kind: u8,
    /// Its first and last point, by their numbers in the whole road.
    pub from: u32,
    pub to: u32,
    pub name: String,
}

/// A piece of a road: its centre line, a point about every metre.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Road {
    /// The whole road's own number, the same in every brick.
    pub key: u32,
    /// `class::*`.
    pub class: u8,
    pub name: String,
    /// The map's ways it is made of.
    pub ways: Vec<u64>,
    pub lanes: u8,
    /// One way only, along its points.
    pub oneway: bool,
    /// The number of this piece's first point in the whole road, how many points the whole
    /// road has, and its length [mm].
    pub first: u32,
    pub count: u32,
    pub length: u32,
    /// The whole road's widest half width with verge or pavement [cm].
    pub widest: u16,
    /// Whether the whole road's start and end lie on another road.
    pub meets: [bool; 2],
    /// Whether its centre and edge lines are painted.
    pub marked: bool,
    /// Its verge, each side [cm].
    pub verge: u16,
    /// [mm]
    pub pts: Vec<[i32; 2]>,
    /// The paved half width to the left and right, a point each [cm].
    pub left: Vec<u16>,
    pub right: Vec<u16>,
    /// The raised pavement beyond it, left and right [cm]; 0: none.
    pub walk_left: Vec<u8>,
    pub walk_right: Vec<u8>,
    /// `surface::*`, a point each.
    pub surface: Vec<u8>,
    /// Every bridge and tunnel of the whole road.
    pub spans: Vec<Span>,
}

/// Where roads meet: one paved surface.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Junction {
    /// The rectangle it takes from the roads' own surfaces [x0, x1, z0, z1, cm].
    pub from: [i32; 2],
    pub to: [i32; 2],
    /// The paved surface's edges [cm]: inside is what an odd number of rings go round.
    pub rings: Vec<Vec<[i32; 2]>>,
}

/// A traffic island's edge [cm], and how high its kerb stands [cm]; 0: painted.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Island {
    pub pts: Vec<[i32; 2]>,
    pub kerb: u8,
}

/// Paint on the road.
pub mod paint {
    /// A line along its points.
    pub const LINE: u8 = 0;
    /// A bar across the lane. (As with [`GIVE_WAY`], the drivers come along the points'
    /// right-hand normal.)
    pub const STOP: u8 = 1;
    /// A row of triangles.
    pub const GIVE_WAY: u8 = 2;
    /// A zebra crossing, its points across the road.
    pub const ZEBRA: u8 = 4;
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Paint {
    /// `paint::*`.
    pub kind: u8,
    pub width: u16,
    /// A dash's length and the step from one to the next [cm]; 0, 0: solid.
    pub dash: [u16; 2],
    pub pts: Vec<[i32; 2]>,
}

/// A paved square or car park that a road runs into [cm].
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Square {
    pub surface: u8,
    pub pts: Vec<[i32; 2]>,
}

/// What a house is, as far as its look goes.
pub mod house {
    pub const HOUSE: u8 = 0;
    /// A roof on posts.
    pub const SHELTER: u8 = 1;
    pub const RUIN: u8 = 2;
    /// A castle, a tower, a fort: bare stone.
    pub const STRONGHOLD: u8 = 3;
    pub const CHURCH: u8 = 4;
    pub const STATION: u8 = 5;
    /// A hall, a shop, a works.
    pub const HALL: u8 = 6;
    pub const GREENHOUSE: u8 = 7;
}

/// A roof's shape.
pub mod roof {
    pub const UNSAID: u8 = 0;
    pub const FLAT: u8 = 1;
    pub const GABLE: u8 = 2;
    pub const HIP: u8 = 3;
}

/// A building's outline.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct House {
    /// Its number in the map.
    pub id: u64,
    /// `house::*`, `roof::*`.
    pub kind: u8,
    pub roof: u8,
    /// Its storeys and its height to the top [dm]; 0: not said.
    pub storeys: u8,
    pub height: u16,
    /// The colours of its walls and roof, each one more than red, green and blue as one
    /// number; 0: not said.
    pub wall_colour: u32,
    pub roof_colour: u32,
    /// Counter-clockwise seen from above, not closed [cm].
    pub pts: Vec<[i32; 2]>,
}

/// What a wall is.
pub mod wall {
    pub const FREE: u8 = 0;
    pub const RETAINING: u8 = 1;
    pub const TOWN: u8 = 2;
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Wall {
    pub id: u64,
    /// `wall::*`.
    pub kind: u8,
    /// [dm]; 0: not said.
    pub height: u16,
    /// [cm]
    pub pts: Vec<[i32; 2]>,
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
    pub const PAVED: u8 = 9;
}

/// A piece of land, the larger first in a brick's list, so that a later one lies on it.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Land {
    /// `land::*`.
    pub kind: u8,
    /// Inside is what an odd number of rings go round; cut off some way outside the brick [cm].
    pub rings: Vec<Vec<[i32; 2]>>,
}

/// Standing water.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Water {
    pub id: u64,
    pub name: String,
    /// As [`Land::rings`].
    pub rings: Vec<Vec<[i32; 2]>>,
}

/// What a line is.
pub mod line {
    /// A track or a private way: drawn, no road.
    pub const TRACK: u8 = 0;
    pub const RAILWAY: u8 = 1;
    /// The coast, land on its left.
    pub const COAST: u8 = 2;
    /// A stream.
    pub const STREAM: u8 = 3;
    /// Of the far view: a main road.
    pub const MAIN_ROAD: u8 = 4;
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Line {
    pub id: u64,
    /// `line::*`, `over::*`.
    pub kind: u8,
    pub over: u8,
    /// [cm]
    pub pts: Vec<[i32; 2]>,
}

/// What stands at a point.
pub mod thing {
    pub const LAMP: u8 = 0;
    pub const MILESTONE: u8 = 1;
    pub const STOP: u8 = 2;
    pub const GIVE_WAY: u8 = 3;
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Thing {
    /// `thing::*`.
    pub kind: u8,
    /// Its middle [cm], and which way it looks: a step from there [cm]; 0, 0: not known.
    pub at: [i32; 2],
    pub looks: [i32; 2],
    pub value: i32,
}

/// A town, a village, a square.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Place {
    pub name: String,
    /// What the map calls it (`town`, `village`, ...).
    pub kind: String,
    pub at: [i32; 2],
}

/// The map of a brick, or of a cell of the far view (its land, waters, lines and places).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Brick {
    pub roads: Vec<Road>,
    pub junctions: Vec<Junction>,
    pub islands: Vec<Island>,
    pub squares: Vec<Square>,
    pub paint: Vec<Paint>,
    pub houses: Vec<House>,
    pub walls: Vec<Wall>,
    pub land: Vec<Land>,
    pub waters: Vec<Water>,
    pub lines: Vec<Line>,
    pub things: Vec<Thing>,
    pub places: Vec<Place>,
}

fn point(o: &mut Columns, c: usize, p: &mut [i32; 2]) {
    o.n(c, &mut p[0]);
    o.n(c + 1, &mut p[1]);
}

fn rings(o: &mut Columns, c: usize, v: &mut Vec<Vec<[i32; 2]>>) {
    o.list(c, v, |o, r| o.points(c + 1, r));
}

fn road(o: &mut Columns, r: &mut Road) {
    o.n(1, &mut r.key);
    o.n(2, &mut r.class);
    o.text(3, &mut r.name);
    o.numbers(4, &mut r.ways);
    o.n(6, &mut r.lanes);
    o.n(7, &mut r.oneway);
    o.n(8, &mut r.first);
    o.n(9, &mut r.count);
    o.n(10, &mut r.length);
    o.n(11, &mut r.widest);
    o.n(12, &mut r.meets[0]);
    o.n(13, &mut r.meets[1]);
    o.n(14, &mut r.marked);
    o.n(15, &mut r.verge);
    o.points(16, &mut r.pts);
    o.numbers(19, &mut r.left);
    o.numbers(21, &mut r.right);
    o.numbers(23, &mut r.walk_left);
    o.numbers(25, &mut r.walk_right);
    o.numbers(27, &mut r.surface);
    o.list(29, &mut r.spans, |o, s| {
        o.n(30, &mut s.kind);
        o.n(31, &mut s.from);
        o.n(32, &mut s.to);
        o.text(33, &mut s.name);
    });
}

fn house(o: &mut Columns, h: &mut House) {
    o.n(1, &mut h.id);
    o.n(2, &mut h.kind);
    o.n(3, &mut h.roof);
    o.n(4, &mut h.storeys);
    o.n(5, &mut h.height);
    o.n(6, &mut h.wall_colour);
    o.n(7, &mut h.roof_colour);
    o.points(8, &mut h.pts);
}

impl Brick {
    /// Its lists, each a section of its own.
    fn sections(&mut self, mut one: impl FnMut(&'static [u8; 4], &mut dyn FnMut(&mut Columns))) {
        one(b"ROAD", &mut |o| o.list(0, &mut self.roads, road));
        one(b"JUNC", &mut |o| {
            o.list(0, &mut self.junctions, |o, j| {
                point(o, 1, &mut j.from);
                point(o, 3, &mut j.to);
                rings(o, 5, &mut j.rings);
            })
        });
        one(b"ISLE", &mut |o| {
            o.list(0, &mut self.islands, |o, i| {
                o.n(1, &mut i.kerb);
                o.points(2, &mut i.pts);
            })
        });
        one(b"SQUA", &mut |o| {
            o.list(0, &mut self.squares, |o, s| {
                o.n(1, &mut s.surface);
                o.points(2, &mut s.pts);
            })
        });
        one(b"PAIN", &mut |o| {
            o.list(0, &mut self.paint, |o, p| {
                o.n(1, &mut p.kind);
                o.n(2, &mut p.width);
                o.n(3, &mut p.dash[0]);
                o.n(4, &mut p.dash[1]);
                o.points(5, &mut p.pts);
            })
        });
        one(b"HOUS", &mut |o| o.list(0, &mut self.houses, house));
        one(b"WALL", &mut |o| {
            o.list(0, &mut self.walls, |o, w| {
                o.n(1, &mut w.id);
                o.n(2, &mut w.kind);
                o.n(3, &mut w.height);
                o.points(4, &mut w.pts);
            })
        });
        one(b"LAND", &mut |o| {
            o.list(0, &mut self.land, |o, l| {
                o.n(1, &mut l.kind);
                rings(o, 2, &mut l.rings);
            })
        });
        one(b"WATR", &mut |o| {
            o.list(0, &mut self.waters, |o, w| {
                o.n(1, &mut w.id);
                o.text(2, &mut w.name);
                rings(o, 3, &mut w.rings);
            })
        });
        one(b"LINE", &mut |o| {
            o.list(0, &mut self.lines, |o, l| {
                o.n(1, &mut l.id);
                o.n(2, &mut l.kind);
                o.n(3, &mut l.over);
                o.points(4, &mut l.pts);
            })
        });
        one(b"THIN", &mut |o| {
            o.list(0, &mut self.things, |o, t| {
                o.n(1, &mut t.kind);
                point(o, 2, &mut t.at);
                point(o, 4, &mut t.looks);
                o.n(6, &mut t.value);
            })
        });
        one(b"PLAC", &mut |o| {
            o.list(0, &mut self.places, |o, p| {
                o.text(1, &mut p.name);
                o.text(2, &mut p.kind);
                point(o, 3, &mut p.at);
            })
        });
    }

    pub fn is_empty(&self) -> bool {
        *self == Brick::default()
    }

    /// The brick as an object of `cell`: a list with nothing in it is left out.
    pub fn object(mut self, kind: Kind, cell: Cell) -> Object {
        let mut out = Object::new(kind, cell);
        let empty = {
            let mut o = Columns::writer();
            o.list(0, &mut Vec::<Island>::new(), |_, _| ());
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
        out.sections(|tag, each| {
            let Some(b) = o.get(tag).filter(|_| wrong.is_ok()) else { return };
            wrong = Columns::reader(b).and_then(|mut c| {
                each(&mut c);
                c.done()
            });
        });
        wrong?;
        for r in &out.roads {
            let n = r.pts.len();
            if [r.left.len(), r.right.len(), r.walk_left.len(), r.walk_right.len(), r.surface.len()] != [n; 5] || n < 2 {
                return Err("brick: a road whose widths are not one a point".into());
            }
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
        let road = Road {
            key: u32::MAX,
            class: class::STREET,
            name: "Via Più".into(),
            ways: vec![u64::MAX, 3, 12],
            lanes: 2,
            oneway: true,
            first: 7,
            count: 90,
            length: 89_500,
            widest: 420,
            meets: [true, false],
            marked: true,
            verge: 25,
            pts: line(20),
            left: vec![250; 20],
            right: (0..20).map(|i| 200 + i).collect(),
            walk_left: vec![0; 20],
            walk_right: vec![120; 20],
            surface: vec![surface::STONE; 20],
            spans: vec![Span { kind: over::TUNNEL, from: 9, to: 40, name: "Galleria".into() }],
        };
        Brick {
            roads: vec![road.clone(), Road { key: 5, name: String::new(), spans: Vec::new(), ..road }],
            junctions: vec![Junction { from: [-100, 50], to: [300, 400], rings: vec![line(9), line(4)] }],
            islands: vec![Island { pts: line(5), kerb: 15 }],
            squares: vec![Square { surface: 1, pts: line(6) }],
            paint: vec![Paint { kind: paint::STOP, width: 50, dash: [450, 1200], pts: line(2) }],
            houses: vec![House { id: 9, kind: house::CHURCH, roof: roof::GABLE, storeys: 3, height: 95, wall_colour: 1 << 24, roof_colour: 1, pts: line(4) }],
            walls: vec![Wall { id: 10, kind: wall::RETAINING, height: 20, pts: line(3) }],
            land: vec![Land { kind: land::TREES, rings: vec![line(7), Vec::new()] }],
            waters: vec![Water { id: 4, name: "Lago".into(), rings: vec![line(8)] }],
            lines: vec![Line { id: 1, kind: line::RAILWAY, over: over::BRIDGE, pts: line(3) }],
            things: vec![Thing { kind: thing::MILESTONE, at: [i32::MIN, i32::MAX], looks: [1, -1], value: -4 }],
            places: vec![Place { name: "Cefalù".into(), kind: "town".into(), at: [3, 4] }],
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
    fn a_line_that_runs_on_is_short() {
        let b = Brick { walls: vec![Wall { pts: (0..5000).map(|i| [i * 1003, 9 - i * 377]).collect(), ..Default::default() }], ..Default::default() };
        let n = m7_cells::object::deflated_len(&b.object(Kind::Map, cell()).payload());
        assert!(n < 200, "{n} bytes for a straight line of 5,000 points");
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

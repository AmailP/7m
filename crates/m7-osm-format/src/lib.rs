//! The format of the scene bricks' folder `osm/` (v12): what the map gives a brick, and how
//! it is written and read. No source is read here: the ODbL Baker (`m7_osm`) writes the
//! folder from the map's files, the game reads it.
//!
//! - **What a brick holds**: every element of the map that touches it, whole ([`bricks_of`]),
//!   with its tags and its number in the map.
//! - **Positions** are whole numbers of 1e-7 degree ([`Point`]), the same on every machine;
//!   they need no frame.
//! - **Whole, not cut**: an element that crosses bricks is in each of them, so a brick is
//!   read alone, and putting bricks together is keeping each element once ([`Features::of`]).
//!   A brick depends on what touches it and on nothing else that is baked with it.

use m7_cells::object::{read_step, read_varint, step, take, varint, write_set, LEVEL};
use m7_cells::s2cell::{face_uv, st_to_uv, xyz_of_latlon, Cell};
use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;

/// The folder, and the licence written beside its bricks.
pub const FOLDER: &str = "osm";
pub const LICENCE: &str = include_str!("../../../packaging/world/v12/LICENCE-osm.txt");

/// What an object of the folder is.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Kind {
    /// A brick's map (`osm/11`).
    Map,
}

impl m7_cells::object::Kind for Kind {
    const ALL: &'static [Kind] = &[Kind::Map];
    const HOME: &'static str = FOLDER;
    fn name(self) -> &'static str {
        "map"
    }
    fn code(self) -> u8 {
        5
    }
}

pub type Object = m7_cells::object::Object<Kind>;
pub type List = m7_cells::object::List<Kind>;

/// So many units of position to a degree.
pub const UNIT: f64 = 1e7;

/// A position: latitude and longitude in 1e-7 degree.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct Point {
    pub lat: i32,
    pub lon: i32,
}

impl Point {
    /// Latitude and longitude [deg]: a whole number and 1e7 are both exact, so their
    /// quotient is the double nearest to the decimal, as a parser's is.
    pub fn latlon(self) -> [f64; 2] {
        [self.lat as f64 / UNIT, self.lon as f64 / UNIT]
    }
}

/// What an element is.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Shape {
    Node,
    Way,
    /// An area of several ways (a lake with islands).
    Relation,
}

/// One line of an element: a way's points, a node's one, or a member of a relation with
/// its role there (`outer`, `inner`; empty otherwise).
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct Line {
    pub role: String,
    pub pts: Vec<Point>,
}

/// A line, an area or a point, with what its source says of it.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct Element {
    /// A water area of a wider region than the rest of its source's data.
    pub water: bool,
    pub shape: Shape,
    /// Its number in its source.
    pub id: u64,
    /// Its tags, by key.
    pub tags: Vec<(String, String)>,
    pub lines: Vec<Line>,
}

impl Element {
    pub fn tag(&self, k: &str) -> Option<&str> {
        self.tags.iter().find(|t| t.0 == k).map(|t| t.1.as_str())
    }
    pub fn key(&self) -> (bool, Shape, u64) {
        (self.water, self.shape, self.id)
    }
}

/// The elements of a source, each once, sorted.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Features {
    pub elements: Vec<Element>,
}

impl Features {
    /// Of these elements the first of each number kept, sorted.
    pub fn of(elements: Vec<Element>) -> Features {
        let mut m = BTreeMap::new();
        for e in elements {
            m.entry(e.key()).or_insert(e);
        }
        Features { elements: m.into_values().collect() }
    }
}

fn xyz(p: Point) -> [f64; 3] {
    let [lat, lon] = p.latlon();
    xyz_of_latlon(lat, lon)
}

/// Whether these lines join up into rings, one of them not an island's: at every end of one,
/// an even number of ends.
fn rings_close(lines: &[Line]) -> bool {
    let mut ends: BTreeMap<Point, usize> = BTreeMap::new();
    for p in lines.iter().flat_map(|l| [l.pts.first(), l.pts.last()]).flatten() {
        *ends.entry(*p).or_default() += 1;
    }
    ends.values().all(|n| n % 2 == 0) && lines.iter().any(|l| l.role != "inner")
}

/// The bricks an element touches: those its lines pass through, and those inside its area
/// (a closed way; a relation's rings, islands left out). A relation of another type than
/// an area's, such as a route, and one with a side missing, is its lines. An area reaches less
/// than 45 degrees past a face of the cube.
pub fn bricks_of(e: &Element) -> BTreeSet<Cell> {
    let mut out = BTreeSet::new();
    let brick = |p: [f64; 3]| Cell::of_xyz(p, LEVEL);
    for l in &e.lines {
        let pts: Vec<[f64; 3]> = l.pts.iter().map(|&p| xyz(p)).collect();
        out.insert(brick(pts[0]));
        for w in pts.windows(2) {
            // A cell is convex between great circles, so a piece with both ends in one cell is
            // in it whole: halved until that is so, or shorter than 1e-8 of the earth's radius (6 cm).
            let mut todo = vec![(w[0], w[1])];
            while let Some((a, b)) = todo.pop() {
                let (ca, cb) = (brick(a), brick(b));
                if ca != cb && (0..3).any(|k| (a[k] - b[k]).abs() > 1e-8) {
                    let m = std::array::from_fn(|k| 0.5 * (a[k] + b[k]));
                    todo.extend([(a, m), (m, b)]);
                } else {
                    out.extend([ca, cb]);
                }
            }
        }
    }
    let closed = match e.shape {
        Shape::Node => false,
        Shape::Way => e.lines.iter().all(|l| l.pts.len() >= 4 && l.pts.first() == l.pts.last()),
        Shape::Relation => matches!(e.tag("type"), None | Some("multipolygon" | "boundary")) && rings_close(&e.lines),
    };
    if closed {
        let edge = out.clone();
        for face in 0..6 {
            // (between two edge bricks of a row, or an edge brick and the face's border, all is
            // inside or all outside)
            let mut rows: BTreeMap<u32, Vec<u32>> = BTreeMap::new();
            for c in edge.iter().filter(|c| c.face == face) {
                rows.entry(c.j).or_default().push(c.i);
            }
            let ring = |uv: [f64; 2]| {
                let mut inside = false;
                for l in &e.lines {
                    for w in l.pts.windows(2) {
                        let (a, b) = (face_uv(face, xyz(w[0])), face_uv(face, xyz(w[1])));
                        if (a[1] > uv[1]) != (b[1] > uv[1]) && uv[0] < a[0] + (uv[1] - a[1]) / (b[1] - a[1]) * (b[0] - a[0]) {
                            inside = !inside;
                        }
                    }
                }
                inside
            };
            for (j, mut is) in rows {
                is.sort();
                let mut from = 0;
                for to in is.into_iter().chain([1 << LEVEL]) {
                    let run = from..to;
                    from = to + 1;
                    if run.is_empty() {
                        continue;
                    }
                    let b = Cell { face, level: LEVEL, i: run.start, j }.st_bounds();
                    if ring([st_to_uv(0.5 * (b[0] + b[1])), st_to_uv(0.5 * (b[2] + b[3]))]) {
                        out.extend(run.map(|i| Cell { face, level: LEVEL, i, j }));
                    }
                }
            }
        }
    }
    out
}

// ---- A brick's bytes -------------------------------------------------------------------

/// The words of a brick's tags and roles, sorted: a length and UTF-8 for each.
const WORDS: &[u8; 4] = b"WORD";
/// Its elements, in columns ([`COLUMNS`]), each its length and its numbers ([`varint`]).
const ELEMENTS: &[u8; 4] = b"ELEM";
/// The columns: how many elements and then each one's kind and number of lines; its number
/// in its source, as the step from the one before; how many tags and their words; each line's
/// role and number of points; latitudes and longitudes, as steps from the point before.
const COLUMNS: usize = 6;

fn brick(cell: Cell, elements: &[&Element]) -> Object {
    let words: BTreeSet<&str> = elements.iter().flat_map(|e| e.tags.iter().flat_map(|t| [t.0.as_str(), t.1.as_str()]).chain(e.lines.iter().map(|l| l.role.as_str()))).collect();
    let place: BTreeMap<&str, u64> = words.iter().enumerate().map(|(n, w)| (*w, n as u64)).collect();
    let mut w = Vec::new();
    varint(&mut w, words.len() as u64);
    for s in &words {
        varint(&mut w, s.len() as u64);
        w.extend_from_slice(s.as_bytes());
    }
    let mut c: [Vec<u8>; COLUMNS] = Default::default();
    varint(&mut c[0], elements.len() as u64);
    let (mut id, mut at) = (0i64, Point { lat: 0, lon: 0 });
    for e in elements {
        varint(&mut c[0], (e.lines.len() as u64) << 3 | (e.shape as u64) << 1 | e.water as u64);
        step(&mut c[1], (e.id as i64).wrapping_sub(id));
        id = e.id as i64;
        varint(&mut c[2], e.tags.len() as u64);
        for t in &e.tags {
            varint(&mut c[2], place[t.0.as_str()]);
            varint(&mut c[2], place[t.1.as_str()]);
        }
        for l in &e.lines {
            varint(&mut c[3], place[l.role.as_str()]);
            varint(&mut c[3], l.pts.len() as u64);
            for p in &l.pts {
                step(&mut c[4], p.lat as i64 - at.lat as i64);
                step(&mut c[5], p.lon as i64 - at.lon as i64);
                at = *p;
            }
        }
    }
    let mut b = Vec::new();
    for c in c {
        varint(&mut b, c.len() as u64);
        b.extend(c);
    }
    let mut o = Object::new(Kind::Map, cell);
    o.put(WORDS, w);
    o.put(ELEMENTS, b);
    o
}

/// The elements of a brick, as their source has them.
pub fn read_brick(o: &Object) -> Result<Vec<Element>, String> {
    let section = |tag| o.get(tag).ok_or("brick: a section is missing");
    let (w, b) = (section(WORDS)?, section(ELEMENTS)?);
    let mut at = 0;
    let mut words = Vec::new();
    for _ in 0..read_varint(w, &mut at)? {
        let n = read_varint(w, &mut at)?;
        words.push(std::str::from_utf8(take(w, &mut at, n)?).map_err(|e| format!("brick: {e}"))?);
    }
    if at != w.len() {
        return Err("brick: bytes left after its words".into());
    }
    let word = |n: u64| words.get(n as usize).map(|s| s.to_string()).ok_or("brick: a word it does not have");
    let mut at = 0;
    let mut c: [&[u8]; COLUMNS] = [&[]; COLUMNS];
    for c in &mut c {
        let n = read_varint(b, &mut at)?;
        *c = take(b, &mut at, n)?;
    }
    let mut n = [0; COLUMNS];
    let mut out = Vec::new();
    let (mut id, mut p) = (0i64, [0i64; 2]);
    for _ in 0..read_varint(c[0], &mut n[0])? {
        let head = read_varint(c[0], &mut n[0])?;
        let shape = [Shape::Node, Shape::Way, Shape::Relation].into_iter().find(|s| *s as u64 == head >> 1 & 3).ok_or("brick: an element of no kind")?;
        id = id.wrapping_add(read_step(c[1], &mut n[1])?);
        let mut e = Element { water: head & 1 == 1, shape, id: id as u64, tags: Vec::new(), lines: Vec::new() };
        for _ in 0..read_varint(c[2], &mut n[2])? {
            e.tags.push((word(read_varint(c[2], &mut n[2])?)?, word(read_varint(c[2], &mut n[2])?)?));
        }
        for _ in 0..head >> 3 {
            let mut l = Line { role: word(read_varint(c[3], &mut n[3])?)?, pts: Vec::new() };
            for _ in 0..read_varint(c[3], &mut n[3])? {
                for k in 0..2 {
                    p[k] = p[k].wrapping_add(read_step(c[4 + k], &mut n[4 + k])?);
                }
                let of = |v: i64| i32::try_from(v).map_err(|_| "brick: a position off the earth");
                l.pts.push(Point { lat: of(p[0])?, lon: of(p[1])? });
            }
            if l.pts.is_empty() {
                return Err("brick: a line of no points".into());
            }
            e.lines.push(l);
        }
        out.push(e);
    }
    if at != b.len() || (0..COLUMNS).any(|k| n[k] != c[k].len()) {
        return Err("brick: bytes left after its elements".into());
    }
    Ok(out)
}

/// The bricks of these elements, sorted by cell: those of `bricks`, all when it names none.
pub fn compile(all: &Features, bricks: &[Cell]) -> Vec<Object> {
    let mut m: BTreeMap<Cell, Vec<&Element>> = BTreeMap::new();
    for e in &all.elements {
        for c in bricks_of(e).into_iter().filter(|c| bricks.is_empty() || bricks.contains(c)) {
            m.entry(c).or_default().push(e);
        }
    }
    m.into_iter().map(|(c, e)| brick(c, &e)).collect()
}

/// What [`write`] wrote.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Written {
    pub bricks: usize,
    pub elements: usize,
    pub bytes: usize,
}

/// Write the folder `osm/` under `out`: the elements' bricks ([`compile`]), its lists, its
/// index and its licence ([`write_set`]).
pub fn write(all: &Features, bricks: &[Cell], out: &Path) -> Result<Written, String> {
    let (bricks, bytes) = write_set(&mut compile(all, bricks).into_iter(), LICENCE, out)?;
    Ok(Written { bricks, elements: all.elements.len(), bytes })
}

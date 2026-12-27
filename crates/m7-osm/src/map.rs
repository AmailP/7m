//! The map as its files have it: elements with their tags, and their lines in a frame.

use m7_cells::geo::FRAME_LEVEL;
use m7_cells::s2cell::{xyz_of_latlon, Cell};
use m7_cells::s2frame::S2Frame;
use std::collections::BTreeMap;

/// So many units of position to a degree in the map.
const UNIT: f64 = 1e7;

/// A position: latitude and longitude in 1e-7 degree.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Point {
    pub lat: i32,
    pub lon: i32,
}

impl Point {
    fn xyz(self) -> [f64; 3] {
        xyz_of_latlon(self.lat as f64 / UNIT, self.lon as f64 / UNIT)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Shape {
    Node,
    Way,
    /// An area of several ways (a lake with islands).
    Relation,
}

impl Shape {
    /// As the map writes it.
    pub fn word(self) -> &'static str {
        match self {
            Shape::Node => "node",
            Shape::Way => "way",
            Shape::Relation => "relation",
        }
    }
}

/// A point, a line or an area of the map, with what the map says of it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Element {
    pub shape: Shape,
    /// Its number in the map.
    pub id: u64,
    pub tags: BTreeMap<String, String>,
    /// A way's points, a node's one, or a relation's ways.
    pub lines: Vec<Vec<Point>>,
}

/// The point of a JSON object with `lat` and `lon`; None where it has none.
pub fn point(q: &serde_json::Value) -> Result<Option<Point>, String> {
    let (Some(lat), Some(lon)) = (q["lat"].as_f64(), q["lon"].as_f64()) else { return Ok(None) };
    let p = Point { lat: (lat * UNIT).round() as i32, lon: (lon * UNIT).round() as i32 };
    if [p.lat as f64 / UNIT, p.lon as f64 / UNIT] != [lat, lon] {
        return Err(format!("position {lat}, {lon} is not in the map's steps of 1e-7 degree"));
    }
    Ok(Some(p))
}

/// The elements of one of the map's files, in its order: those with a line of two points or
/// more, and the nodes.
pub fn elements_of(v: &serde_json::Value) -> Result<Vec<Element>, String> {
    let line = |g: &serde_json::Value| -> Result<Option<Vec<Point>>, String> {
        let mut pts = Vec::new();
        for q in g.as_array().map_or(&[][..], |g| g) {
            pts.extend(point(q)?);
        }
        Ok((pts.len() >= 2).then_some(pts))
    };
    let mut out = Vec::new();
    for e in v["elements"].as_array().ok_or("no elements")? {
        let tags = e["tags"].as_object().map(|o| o.iter().map(|(k, v)| (k.clone(), v.as_str().unwrap_or("").to_string())).collect()).unwrap_or_default();
        let (shape, lines) = match e["type"].as_str() {
            Some("node") => (Shape::Node, point(e)?.map(|p| vec![p]).into_iter().collect()),
            Some("way") => (Shape::Way, line(&e["geometry"])?.into_iter().collect()),
            Some("relation") => {
                let mut l = Vec::new();
                for m in e["members"].as_array().map_or(&[][..], |m| m).iter().filter(|m| m["type"] == "way") {
                    l.extend(line(&m["geometry"])?);
                }
                (Shape::Relation, l)
            }
            other => return Err(format!("an element that is no node, way or relation: {other:?}")),
        };
        let id = e["id"].as_u64().ok_or("an element without its number in the map")?;
        let lines: Vec<Vec<Point>> = lines;
        if !lines.is_empty() {
            out.push(Element { shape, id, tags, lines });
        }
    }
    Ok(out)
}

/// The map: each element once.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Map {
    elements: BTreeMap<(Shape, u64), Element>,
    /// Where a car is put for a place, and the compass bearing it faces [0.1 degree]: a rule's word.
    starts: BTreeMap<(Shape, u64), (Point, u16)>,
}

impl Map {
    /// Of these elements the first of each number.
    pub fn of(elements: Vec<Element>) -> Map {
        let mut out = Map::default();
        for e in elements {
            out.elements.entry((e.shape, e.id)).or_insert(e);
        }
        out
    }

    #[cfg(test)]
    pub fn len(&self) -> usize {
        self.elements.len()
    }

    /// The houses, and the middle of the box round each: latitude and longitude [1e-7 degree].
    pub fn houses(&self) -> Vec<((Shape, u64), [i32; 2])> {
        let house = |e: &&Element| e.shape != Shape::Node && e.tags.get("building").is_some_and(|b| b != "no");
        let all = self.elements.iter().filter(|e| house(&e.1));
        all.map(|(k, e)| {
            let pts = || e.lines.iter().flatten().map(|p| [p.lat, p.lon]);
            let mid = |d: usize| pts().map(|p| p[d] as i64).min().zip(pts().map(|p| p[d] as i64).max()).map_or(0, |(a, b)| (a + b).div_euclid(2) as i32);
            (*k, [mid(0), mid(1)])
        })
        .collect()
    }

    /// Puts a car at `at` for the place under this number; false: there is no such place with a name.
    pub fn put(&mut self, of: (Shape, u64), at: Point, bearing: u16) -> bool {
        let place = |e: &Element| e.tags.contains_key("name") && e.tags.get("place").is_some_and(|p| crate::land::PLACES.contains(&p.as_str()));
        let there = self.elements.get(&of).is_some_and(place);
        if there {
            self.starts.insert(of, (at, bearing));
        }
        there
    }

    /// Where a car is put for the place `n`, in the frame [m], and its bearing.
    pub fn start(&self, n: &Feature, f: &S2Frame) -> Option<([f64; 2], u16)> {
        self.starts.get(&(n.shape(), n.id())).map(|(p, b)| (f.local_of(p.xyz()), *b))
    }

    /// Gives an element a tag.
    pub fn say(&mut self, of: (Shape, u64), key: &str, value: &str) {
        if let Some(e) = self.elements.get_mut(&of) {
            e.tags.insert(key.into(), value.into());
        }
    }

    #[cfg(test)]
    pub fn tags(&self, of: (Shape, u64)) -> Option<&BTreeMap<String, String>> {
        self.elements.get(&of).map(|e| &e.tags)
    }

    #[cfg(test)]
    pub fn set_tags(&mut self, of: (Shape, u64), tags: BTreeMap<String, String>) {
        self.elements.get_mut(&of).unwrap().tags = tags;
    }

    /// The level-5 cells anything of the map lies in.
    pub fn frames(&self) -> std::collections::BTreeSet<Cell> {
        let mut out = std::collections::BTreeSet::new();
        let mut last = None;
        for p in self.elements.values().flat_map(|e| e.lines.iter().flatten()) {
            // (neighbouring points nearly always lie in one cell)
            let c = Cell::of_xyz(p.xyz(), FRAME_LEVEL);
            if last.replace(c) != Some(c) {
                out.insert(c);
            }
        }
        out
    }

    /// The elements that come near a level-5 cell, in its frame.
    pub fn near(&self, home: Cell, f: &S2Frame) -> Vec<Feature<'_>> {
        /// How far past the cell's box an element is still read [m]: farther than a road's
        /// whole line reaches past a brick (chosen).
        const NEAR: f64 = 20_000.0;
        let b = f.bbox(home);
        let mut out = Vec::new();
        for e in self.elements.values() {
            // (a frame is good for its own side of the earth alone)
            if !e.lines.iter().flatten().any(|p| (0..3).map(|k| p.xyz()[k] * f.p0[k]).sum::<f64>() > 0.9) {
                continue;
            }
            let lines: Vec<Vec<[f64; 2]>> = e.lines.iter().map(|l| l.iter().map(|p| f.local_of(p.xyz())).collect()).collect();
            if lines.iter().flatten().any(|p| p[0] > b[0] - NEAR && p[0] < b[1] + NEAR && p[1] > b[2] - NEAR && p[1] < b[3] + NEAR) {
                out.push(Feature { of: e, lines });
            }
        }
        out
    }
}

/// An element in a frame [m].
pub struct Feature<'a> {
    of: &'a Element,
    pub lines: Vec<Vec<[f64; 2]>>,
}

impl Feature<'_> {
    pub fn tag(&self, k: &str) -> Option<&str> {
        self.of.tags.get(k).map(String::as_str)
    }
    /// Whether tag `k` says one of `v`.
    pub fn is(&self, k: &str, v: &[&str]) -> bool {
        self.tag(k).is_some_and(|t| v.contains(&t))
    }
    /// Whether tag `k` is there and does not say no.
    pub fn has(&self, k: &str) -> bool {
        self.tag(k).is_some_and(|v| v != "no")
    }
    /// The first number in tag `k`: "3.5 m" is 3.5.
    pub fn number(&self, k: &str) -> Option<f64> {
        let v = self.tag(k)?.trim().replace(',', ".");
        let end = v.find(|c: char| !c.is_ascii_digit() && c != '.' && c != '-').unwrap_or(v.len());
        v[..end].parse().ok()
    }
    pub fn id(&self) -> u64 {
        self.of.id
    }
    pub fn shape(&self) -> Shape {
        self.of.shape
    }
    /// A way's points; none of a node or a relation.
    pub fn way(&self) -> Option<&[[f64; 2]]> {
        (self.of.shape == Shape::Way).then(|| self.lines[0].as_slice())
    }
    /// The points of its first line as the map numbers them.
    pub fn exact(&self) -> &[Point] {
        &self.of.lines[0]
    }
    /// The rings of an area: a closed way's, or a relation's ways joined end to end. None: a
    /// line, or an area with a side missing.
    pub fn rings(&self) -> Option<Vec<Vec<[f64; 2]>>> {
        let mut open: Vec<(Vec<Point>, Vec<[f64; 2]>)> = self.of.lines.iter().cloned().zip(self.lines.iter().cloned()).collect();
        if self.of.shape == Shape::Node || self.of.shape == Shape::Relation && !matches!(self.tag("type"), None | Some("multipolygon" | "boundary")) {
            return None;
        }
        let mut out = Vec::new();
        while let Some((mut a, mut p)) = open.pop() {
            while a.first() != a.last() {
                let end = *a.last()?;
                let n = open.iter().position(|o| o.0.first() == Some(&end) || o.0.last() == Some(&end))?;
                let (mut b, mut q) = open.swap_remove(n);
                if b.first() != Some(&end) {
                    b.reverse();
                    q.reverse();
                }
                a.extend(&b[1..]);
                p.extend(&q[1..]);
            }
            p.pop();
            if p.len() >= 3 {
                out.push(p);
            }
        }
        (!out.is_empty()).then_some(out)
    }
}

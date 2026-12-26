//! The ODbL Baker: the map's files in, the scene bricks' folder `osm/` out (format v12,
//! `m7_osm_format`; docs/superpowers/specs/2026-12-25-sources-apart-design.md).
//!
//! **Nothing but the map can come in.** The baker reads one input folder through one door
//! ([`m7_inputs::Inputs`]), which stops on a file that is not on the reviewed list or that
//! is no extract of the map; its crate depends on no reader or format of anything else
//! (`outside.rs`, `crates/m7-cells/tests/walls.rs`).
//!
//! - **What a brick holds** ([`m7_osm_format`]): every way, area and point of the map
//!   that touches it, whole, with all of its tags and its number in the map: every street, driven
//!   or not. Of a relation, its ways. What is worked out from the map and another source (a road's
//!   width where the map has none, heights, junctions' paving, which streets are driven) is the
//!   game's.
//! - **Which bricks**: all that anything in the map's files touches, or of them the ones asked
//!   for: a brick is the same bytes either way. No other source has a say in it.

#[cfg(test)]
mod outside;

use m7_cells::s2cell::Cell;
use m7_inputs::{Form, Inputs, Source};
use m7_osm_format::{Element, Features, Line, Object, Point, Shape, Written, UNIT};
use std::path::Path;

/// The one source of this baker.
pub const SOURCES: [Source; 1] = [Source { name: "OpenStreetMap", licence: "ODbL 1.0", form: Form::MapExtract }];
/// The files of the input folder that were read and approved, one by one.
const REVIEWED: &str = include_str!("../../../packaging/inputs/osm.txt");
/// A region's files, `<region>/<name>`: roads, railway and coastline; everything else of the
/// map; the water areas of a wider region. All are Overpass JSON with `out tags geom` (or
/// `out geom`).
pub const FILES: [&str; 3] = ["osm.json", "osm_extra.json", "osm_water.json"];

/// The point of a JSON object with `lat` and `lon`; None where it has none.
fn point(q: &serde_json::Value) -> Result<Option<Point>, String> {
    let (Some(lat), Some(lon)) = (q["lat"].as_f64(), q["lon"].as_f64()) else { return Ok(None) };
    let p = Point { lat: (lat * UNIT).round() as i32, lon: (lon * UNIT).round() as i32 };
    if p.latlon() != [lat, lon] {
        return Err(format!("position {lat}, {lon} is not in the map's steps of 1e-7 degree"));
    }
    Ok(Some(p))
}

/// The elements of one of the map's files, in its order: those with a line of two points or
/// more, and the nodes.
fn elements_of(v: &serde_json::Value, water: bool) -> Result<Vec<Element>, String> {
    let line = |g: &serde_json::Value, role: &str| -> Result<Option<Line>, String> {
        let mut pts = Vec::new();
        for q in g.as_array().map_or(&[][..], |g| g) {
            pts.extend(point(q)?);
        }
        Ok((pts.len() >= 2).then(|| Line { role: role.into(), pts }))
    };
    let mut out = Vec::new();
    for e in v["elements"].as_array().ok_or("no elements")? {
        let mut tags: Vec<(String, String)> = e["tags"].as_object().map(|o| o.iter().map(|(k, v)| (k.clone(), v.as_str().unwrap_or("").to_string())).collect()).unwrap_or_default();
        tags.sort();
        let (shape, lines) = match e["type"].as_str() {
            Some("node") => (Shape::Node, point(e)?.map(|p| Line { role: String::new(), pts: vec![p] }).into_iter().collect()),
            Some("way") => (Shape::Way, line(&e["geometry"], "")?.into_iter().collect()),
            Some("relation") => {
                let mut l = Vec::new();
                for m in e["members"].as_array().map_or(&[][..], |m| m).iter().filter(|m| m["type"] == "way") {
                    l.extend(line(&m["geometry"], m["role"].as_str().unwrap_or(""))?);
                }
                (Shape::Relation, l)
            }
            other => return Err(format!("an element that is no node, way or relation: {other:?}")),
        };
        let lines: Vec<Line> = lines;
        let id = e["id"].as_u64().ok_or("an element without its number in the map")?;
        if !lines.is_empty() {
            out.push(Element { water, shape, id, tags, lines });
        }
    }
    Ok(out)
}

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
    pub fn map(&self) -> Result<Features, String> {
        let known = |p: &str| p.split_once('/').and_then(|(_, n)| FILES.iter().position(|f| *f == n));
        if let Some(e) = self.0.entries().iter().find(|e| known(&e.path).is_none()) {
            return Err(format!("{}: a region's files are {}", e.path, FILES.join(", ")));
        }
        let mut all = Vec::new();
        for region in self.0.regions() {
            for n in 0..FILES.len() {
                for e in self.0.entries().iter().filter(|e| e.region() == region && known(&e.path) == Some(n)) {
                    let v = serde_json::from_slice(&self.0.bytes(&e.path)?).map_err(|x| format!("{}: {x}", e.path))?;
                    all.extend(elements_of(&v, n == 2).map_err(|x| format!("{}: {x}", e.path))?);
                }
            }
        }
        Ok(Features::of(all))
    }
}

/// The bricks of the map of these sources, sorted by cell: those of `bricks`, all when it
/// names none.
pub fn compile(sources: &Sources, bricks: &[Cell]) -> Result<Vec<Object>, String> {
    Ok(m7_osm_format::compile(&sources.map()?, bricks))
}

/// Write the folder `osm/` under `out`: the map of these sources as bricks ([`compile`]), with
/// its lists, its index and its licence.
pub fn write(sources: &Sources, bricks: &[Cell], out: &Path) -> Result<Written, String> {
    m7_osm_format::write(&sources.map()?, bricks, out)
}

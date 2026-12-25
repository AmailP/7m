//! The map's own folder of the scene bricks, `osm/` (format v12,
//! docs/superpowers/specs/2026-12-25-sources-apart-design.md): the map's files in, bricks
//! out. **Nothing else can come in**: this crate depends on no reader but the one here,
//! which opens the three files of [`FILES`] by name and no other (`tests/outside.rs`).
//!
//! - **What a brick holds** ([`m7_cells::features`]): every way, area and point of the map
//!   that touches it, whole, with all of its tags and its number in the map: every street, driven
//!   or not. Of a relation, its ways. What is worked out from the map and another source (a road's width where the
//!   map has none, heights, junctions' paving, which streets are driven) is the game's.
//! - **Not in our own entries**: [`copies`] finds the points that are the map's, given ours.
//! - **Which bricks**: all that anything in the map's files touches. No other source has a
//!   say in it.

mod copies;
pub use copies::copies;
pub use m7_cells::features::{bricks_of, read_brick, Element, Features, Line, Point, Shape, Written, UNIT};
use m7_cells::object::{Kind, Object};
use std::path::Path;

/// The files this crate reads from a scene's data folder: roads, railway and coastline;
/// everything else of the map; the water areas of a wider region. All are Overpass JSON
/// with `out tags geom` (or `out geom`). The first must be there.
pub const FILES: [&str; 3] = ["osm.json", "osm_extra.json", "osm_water.json"];
/// The licence written beside the bricks.
pub const LICENCE: &str = include_str!("../../../packaging/world/v12/LICENCE-osm.txt");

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
pub fn elements_of(v: &serde_json::Value, water: bool) -> Result<Vec<Element>, String> {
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
            _ => continue,
        };
        let lines: Vec<Line> = lines;
        if let (Some(id), false) = (e["id"].as_u64(), lines.is_empty()) {
            out.push(Element { water, shape, id, tags, lines });
        }
    }
    Ok(out)
}

/// The map of these data folders together. Of an element in two of them the folder named
/// first has the word, and within a folder the first file ([`FILES`]). (The files do not say
/// how old their data is: the time in their header is the request's.)
pub fn open(folders: &[&Path]) -> Result<Features, String> {
    let mut all = Vec::new();
    for dir in folders {
        for (n, name) in FILES.iter().enumerate() {
            let p = dir.join(name);
            if n > 0 && !p.exists() {
                continue;
            }
            let parsed = || -> Result<_, String> {
                let v = serde_json::from_slice(&std::fs::read(&p).map_err(|e| e.to_string())?).map_err(|e| e.to_string())?;
                elements_of(&v, n == 2)
            };
            all.extend(parsed().map_err(|e| format!("{}: {e}", p.display()))?);
        }
    }
    Ok(Features::of(all))
}

/// The bricks of the map of these data folders, sorted by cell.
pub fn compile(folders: &[&Path]) -> Result<Vec<Object>, String> {
    Ok(m7_cells::features::compile(Kind::Map, &open(folders)?))
}

/// Write the folder `osm/` under `out`: the map of these data folders as bricks, with its
/// lists, its index and its licence.
pub fn write(folders: &[&Path], out: &Path) -> Result<Written, String> {
    m7_cells::features::write(Kind::Map, &open(folders)?, LICENCE, out)
}

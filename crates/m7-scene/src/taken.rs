//! What of the map a file of ours takes away, as `overrides/osm/<place>.json` says it, in the map's own form
//! (docs/superpowers/specs/2026-12-28-overrides-design.md): a point takes the one building whose outline holds it, a line
//! the free-standing walls that run along it. Nothing of the map is named by its number, and no landmark either: what goes
//! for which is a matter of where they lie. Every fault is named, and of a file with one nothing is taken.

use m7_cells::outline;
use serde::Deserialize;
use std::collections::BTreeSet;

/// What goes: places are latitude and longitude [deg].
#[derive(Clone, Debug, PartialEq)]
pub enum What {
    /// The building whose outline holds this point.
    Building([f64; 2]),
    /// The free-standing walls that run along this line, no further than `within` from it [m].
    Wall { line: Vec<[f64; 2]>, within: f64 },
}

#[derive(Clone, Debug, PartialEq)]
pub struct Taken {
    /// Its own number: below zero, as an editor of the map numbers what is new.
    pub id: i64,
    /// For the reader of the file.
    pub note: String,
    pub what: What,
}

impl Taken {
    /// As a line in the log names it.
    pub fn name(&self) -> String {
        if self.note.is_empty() { self.id.to_string() } else { format!("{} ({})", self.id, self.note) }
    }
}

/// The furthest a wall may lie from its line [m]. (Our choice: on the drafts 1 m is enough, as they are drawn on the
/// map's own points; more than a lane's width would take the wall across it.)
const WITHIN: f64 = 10.0;

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Doc {
    /// The map's own two words for a file, for whoever opens it with the map's editors.
    #[serde(default, rename = "version")]
    _version: Option<f64>,
    #[serde(default, rename = "generator")]
    _generator: Option<String>,
    drawn_from: String,
    elements: Vec<Element>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Element {
    #[serde(rename = "type")]
    kind: String,
    id: i64,
    lat: Option<f64>,
    lon: Option<f64>,
    #[serde(default)]
    geometry: Vec<Point>,
    tags: Tags,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Point {
    lat: f64,
    lon: f64,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Tags {
    #[serde(default)]
    note: String,
    #[serde(rename = "7m:replaced")]
    replaced: String,
    #[serde(rename = "7m:within")]
    within: Option<String>,
}

fn point(lat: f64, lon: f64, faults: &mut Vec<String>) -> [f64; 2] {
    let steps = [lat, lon].map(|v| if v.is_finite() { (v * 1e7).round() as i32 } else { i32::MAX });
    if !outline::on_earth(steps) {
        faults.push(format!("no place on the earth: {lat}, {lon}"));
    }
    [lat, lon]
}

fn what(e: &Element, faults: &mut Vec<String>) -> Option<What> {
    let said = e.tags.replaced.as_str();
    match e.kind.as_str() {
        "node" => {
            if said != "building" {
                faults.push(format!("a point takes a building away, not {said:?}"));
            }
            if e.tags.within.is_some() || !e.geometry.is_empty() {
                faults.push(format!("a point has no {}", if e.tags.within.is_some() { "7m:within" } else { "geometry" }));
            }
            let Some((lat, lon)) = e.lat.zip(e.lon) else {
                faults.push("a point without its lat and lon".into());
                return None;
            };
            Some(What::Building(point(lat, lon, faults)))
        }
        "way" => {
            if said != "wall" {
                faults.push(format!("a line takes walls away, not {said:?}"));
            }
            if e.lat.or(e.lon).is_some() {
                faults.push("a line has its places in its geometry alone".into());
            }
            let within = e.tags.within.as_ref().map(|w| (w, w.parse::<f64>().ok().filter(|v| *v > 0.0 && *v <= WITHIN)));
            match within {
                None => faults.push("how near to the line? 7m:within".into()),
                Some((w, None)) => faults.push(format!("within {w} m: not above 0 and at most {WITHIN}")),
                _ => {}
            }
            let line: Vec<[f64; 2]> = e.geometry.iter().map(|p| point(p.lat, p.lon, faults)).collect();
            if line.len() < 2 {
                faults.push(format!("a line of {} points", line.len()));
            }
            Some(What::Wall { line, within: within?.1? })
        }
        _ => {
            faults.push("neither a node nor a way".into());
            None
        }
    }
}

/// What a file says goes, or every fault in it, each with its element. (What the parser refuses, a word it does not know
/// among it, is named alone, with its line: it reads no further.)
pub fn of(text: &str) -> Result<Vec<Taken>, String> {
    let d: Doc = serde_json::from_str(text).map_err(|e| e.to_string())?;
    let mut faults = Vec::new();
    if d.drawn_from.trim().is_empty() {
        faults.push("drawn_from: what was it drawn from?".to_string());
    }
    if d.elements.is_empty() {
        faults.push("a file that says nothing".to_string());
    }
    let (mut out, mut ids) = (Vec::new(), BTreeSet::new());
    for e in d.elements {
        let mut own = Vec::new();
        if e.id >= 0 {
            own.push("a number of the map: ours are below zero".to_string());
        }
        if !ids.insert(e.id) {
            own.push("its number stands twice".to_string());
        }
        let what = what(&e, &mut own);
        let one = Taken { id: e.id, note: e.tags.note, what: what.unwrap_or(What::Building([0.0; 2])) };
        faults.extend(own.into_iter().map(|f| format!("{}: {f}", one.name())));
        out.push(one);
    }
    if faults.is_empty() { Ok(out) } else { Err(format!("{} fault(s), nothing taken\n  {}", faults.len(), faults.join("\n  "))) }
}

#[cfg(test)]
mod tests {
    use super::*;

    const GOOD: &str = r#"{"version": 0.6, "generator": "7m rules", "drawn_from": "a test", "elements": [
        {"type": "node", "id": -1, "lat": 47.0, "lon": 9.0, "tags": {"note": "the mill", "7m:replaced": "building"}},
        {"type": "way", "id": -2, "geometry": [{"lat": 47.0, "lon": 9.0}, {"lat": 47.0, "lon": 9.1}], "tags": {"7m:replaced": "wall", "7m:within": "1.5"}}]}"#;

    #[test]
    fn a_building_and_a_wall_are_read() {
        let all = of(GOOD).unwrap();
        assert_eq!(all[0], Taken { id: -1, note: "the mill".into(), what: What::Building([47.0, 9.0]) });
        assert_eq!(all[1], Taken { id: -2, note: String::new(), what: What::Wall { line: vec![[47.0, 9.0], [47.0, 9.1]], within: 1.5 } });
        assert_eq!((all[0].name(), all[1].name()), ("-1 (the mill)".to_string(), "-2".to_string()));
    }

    #[test]
    fn every_fault_is_named() {
        for (was, is, what) in [
            // (the parser's, with the line)
            ("\"generator\"", "\"draft\": \"x\", \"generator\"", "draft"),
            ("\"note\"", "\"building\": \"yes\", \"note\"", "building"),
            ("\"note\"", "\"note\": \"a\", \"note\"", "note"),
            ("\"id\": -1, ", "", "id"),
            ("\"a test\"", "\" \"", "drawn_from"),
            ("\"id\": -1", "\"id\": 1", "1 (the mill): a number of the map"),
            ("\"id\": -2", "\"id\": -1", "-1: its number stands twice"),
            ("\"lat\": 47.0, \"lon\": 9.0, \"tags\"", "\"lat\": 97.0, \"lon\": 9.0, \"tags\"", "-1 (the mill): no place on the earth: 97, 9"),
            ("\"lat\": 47.0, \"lon\": 9.0, \"tags\"", "\"tags\"", "-1 (the mill): a point without its lat and lon"),
            ("\"building\"", "\"wall\"", "-1 (the mill): a point takes a building away, not \"wall\""),
            ("\"wall\"", "\"building\"", "-2: a line takes walls away, not \"building\""),
            (", \"7m:within\": \"1.5\"", "", "-2: how near to the line? 7m:within"),
            ("\"1.5\"", "\"0\"", "-2: within 0 m"),
            ("\"1.5\"", "\"11\"", "-2: within 11 m"),
            ("\"1.5\"", "\"near\"", "-2: within near m"),
            (", {\"lat\": 47.0, \"lon\": 9.1}", "", "-2: a line of 1 points"),
            ("\"way\"", "\"relation\"", "-2: neither a node nor a way"),
            ("\"7m:replaced\": \"building\"", "\"7m:replaced\": \"building\", \"7m:within\": \"1\"", "-1 (the mill): a point has no 7m:within"),
        ] {
            assert!(GOOD.contains(was), "{was}");
            let e = of(&GOOD.replacen(was, is, 1)).expect_err(what);
            assert!(e.contains(what), "{what}: {e}");
        }
        let e = of(&GOOD.replace("97", "").replace("\"1.5\"", "\"0\"").replace("\"id\": -1", "\"id\": 1")).unwrap_err();
        assert!(e.starts_with("2 fault(s)"), "{e}");
        assert!(of(r#"{"drawn_from": "a test", "elements": []}"#).unwrap_err().contains("says nothing"));
    }

    /// The made-up area's: the house where its tower stands.
    #[test]
    fn the_made_up_part_reads() {
        let path = concat!(env!("CARGO_MANIFEST_DIR"), "/../../tools/made-up-area/overrides/osm/tower.json");
        let all = of(&std::fs::read_to_string(path).unwrap()).unwrap();
        assert_eq!((all.len(), &all[0].what), (1, &What::Building([47.1998381, -27.3526099])));
        // And the castle's: four buildings and eight lines.
        let path = concat!(env!("CARGO_MANIFEST_DIR"), "/../../assets/overrides/osm/arco-castle.json");
        let all = of(&std::fs::read_to_string(path).unwrap()).unwrap();
        assert_eq!((all.len(), all.iter().filter(|t| matches!(t.what, What::Building(_))).count()), (12, 4));
    }
}

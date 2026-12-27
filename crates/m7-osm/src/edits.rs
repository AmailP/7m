//! The rules over the map: what a run is told of the map's things beside the map, in the map's own
//! form (docs/superpowers/specs/2026-12-27-rule-files-design.md). An area is a closed way whose tags
//! go onto the houses in it; a start is a node that says where a car is put for a place.
//!
//! Every fault in the text is named, and so is every rule that finds nothing to be about.

use crate::map::{point, Map, Point, Shape};
use m7_cells::outline;
use serde_json::{Map as Fields, Value};
use std::collections::{BTreeMap, BTreeSet};

/// A long wall of the house is a row of houses, each with a front of its own: `yes`.
pub const IN_ROWS: &str = "7m:houses_in_rows";
/// The house has balconies on the walls that face this compass bearing, in whole degrees.
pub const BALCONIES: &str = "7m:balconies_facing";
/// Of a start: the element of the map that is its place, as `node/123`.
const START_OF: &str = "7m:start_of";
/// Of a start: the compass bearing the car faces, to a tenth of a degree.
const DIRECTION: &str = "direction";
/// A label for the reader of the file.
const NOTE: &str = "note";

/// Houses that get tags.
#[derive(Clone, Debug, PartialEq)]
pub struct Area {
    /// Its own number: below zero, as an editor of the map numbers what is new.
    pub id: i64,
    pub note: String,
    /// Its corners, the first not again at the end.
    pub outline: Vec<outline::Corner>,
    /// [`IN_ROWS`], [`BALCONIES`]: what each house in it is given.
    pub tags: BTreeMap<String, String>,
}

/// Where a car is put for a place.
#[derive(Clone, Debug, PartialEq)]
pub struct Start {
    pub id: i64,
    pub note: String,
    /// The place in the map.
    pub of: (Shape, u64),
    pub at: Point,
    /// The compass bearing the car faces [0.1 degree].
    pub bearing: u16,
}

/// A rule file over the map.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Edits {
    /// What its lines and values were drawn from.
    pub drawn_from: String,
    pub areas: Vec<Area>,
    pub starts: Vec<Start>,
}

/// A compass bearing from 0 up to 360 [0.1 degree], written with so many decimals at most.
fn bearing(t: &str, decimals: usize) -> Option<u16> {
    let (whole, part) = t.split_once('.').unwrap_or((t, "0"));
    let digits = |t: &str, most: usize| (1..=most).contains(&t.len()) && t.bytes().all(|b| b.is_ascii_digit());
    if !digits(whole, 3) || !digits(part, 1) || t.contains('.') && decimals == 0 {
        return None;
    }
    let v = whole.parse::<u16>().ok()? * 10 + part.parse::<u16>().ok()?;
    (v < 3600).then_some(v)
}

/// The keys of an object that are none of these.
fn strange(o: &Fields<String, Value>, known: &[&str]) -> Vec<String> {
    o.keys().filter(|k| !known.contains(&k.as_str())).cloned().collect()
}

/// How many keys all objects of a value have, and how many the text of it writes: the parser keeps
/// the last of two that are the same, and says nothing.
fn keys(v: &Value) -> usize {
    match v {
        Value::Object(o) => o.len() + o.values().map(keys).sum::<usize>(),
        Value::Array(a) => a.iter().map(keys).sum(),
        _ => 0,
    }
}

fn written(text: &str) -> usize {
    let (mut n, mut quoted, mut escaped) = (0, false, false);
    for b in text.bytes() {
        match b {
            _ if escaped => escaped = false,
            b'\\' if quoted => escaped = true,
            b'"' => quoted = !quoted,
            b':' if !quoted => n += 1,
            _ => {}
        }
    }
    n
}

/// A point of the file with `lat` and `lon`, on the earth.
fn place(v: &Value) -> Result<Point, String> {
    let p = point(v)?.ok_or("a point without its lat and lon")?;
    if !outline::on_earth([p.lat, p.lon]) {
        return Err(format!("no place on the earth: {}", outline::words([p.lat, p.lon])));
    }
    Ok(p)
}

/// The number of an element of the map, as `node/123`.
fn element(t: &str) -> Option<(Shape, u64)> {
    let (kind, id) = t.split_once('/')?;
    let shape = [Shape::Node, Shape::Way, Shape::Relation].into_iter().find(|s| s.word() == kind)?;
    (!id.is_empty() && id.bytes().all(|b| b.is_ascii_digit())).then(|| id.parse().ok())?.map(|id| (shape, id))
}

/// The outline of a closed way.
fn ring(e: &Fields<String, Value>) -> Result<Vec<outline::Corner>, String> {
    let g = e.get("geometry").and_then(Value::as_array).ok_or("no geometry")?;
    let mut pts = Vec::new();
    for q in g {
        if let Some(k) = q.as_object().and_then(|o| strange(o, &["lat", "lon"]).pop()) {
            return Err(format!("{k}: not a word a point has"));
        }
        let p = place(q)?;
        pts.push([p.lat, p.lon]);
    }
    if pts.len() < 2 || pts.first() != pts.last() {
        return Err("an outline that is not closed: its last point is not its first".into());
    }
    pts.pop();
    outline::fault(&pts).map_or(Ok(pts), Err)
}

/// What an element's tags say, by those `known`; every other one is a fault.
fn tags(e: &Fields<String, Value>, known: &[&str], faults: &mut Vec<String>) -> BTreeMap<String, String> {
    let mut out = BTreeMap::new();
    let Some(all) = e.get("tags").and_then(Value::as_object) else {
        faults.push("no tags".into());
        return out;
    };
    for (k, v) in all {
        match v.as_str() {
            _ if !known.contains(&k.as_str()) => faults.push(format!("{k}: not a tag this baker knows here")),
            Some(v) => {
                out.insert(k.clone(), v.to_string());
            }
            None => faults.push(format!("{k}: {v}: not a text")),
        }
    }
    out
}

fn area(id: i64, e: &Fields<String, Value>, faults: &mut Vec<String>) -> Option<Area> {
    faults.extend(strange(e, &["type", "id", "geometry", "tags"]).into_iter().map(|k| format!("{k}: not a word a way has here")));
    let mut tags = tags(e, &[NOTE, IN_ROWS, BALCONIES], faults);
    let note = tags.remove(NOTE).unwrap_or_default();
    for (k, v) in &tags {
        match k.as_str() {
            BALCONIES if bearing(v, 0).is_none() => faults.push(format!("{k}: '{v}': not a compass bearing of 0 to 359 whole degrees")),
            IN_ROWS if v != "yes" => faults.push(format!("{k}: '{v}': not yes")),
            _ => {}
        }
    }
    if tags.is_empty() && faults.is_empty() {
        faults.push("an area that gives its houses nothing".into());
    }
    match ring(e) {
        Ok(outline) => Some(Area { id, note, outline, tags }),
        Err(f) => {
            faults.push(f);
            None
        }
    }
}

fn start(id: i64, e: &Fields<String, Value>, faults: &mut Vec<String>) -> Option<Start> {
    faults.extend(strange(e, &["type", "id", "lat", "lon", "tags"]).into_iter().map(|k| format!("{k}: not a word a node has here")));
    let mut tags = tags(e, &[NOTE, START_OF, DIRECTION], faults);
    let mut said = |k: &str| tags.remove(k).unwrap_or_default();
    let (note, of, way) = (said(NOTE), said(START_OF), said(DIRECTION));
    if element(&of).is_none() {
        faults.push(format!("{START_OF}: '{of}': not an element of the map, as node/123"));
    }
    if bearing(&way, 1).is_none() {
        faults.push(format!("{DIRECTION}: '{way}': not a compass bearing of 0 to 359.9 degrees, to a tenth"));
    }
    let at = place(&Value::Object(e.clone())).map_err(|f| faults.push(f)).ok()?;
    Some(Start { id, note, of: element(&of)?, at, bearing: bearing(&way, 1)? })
}

/// An element of the file as a fault or a line names it.
fn named(id: i64, note: &str) -> String {
    if note.is_empty() { format!("{id}") } else { format!("{id} ({note})") }
}

impl Edits {
    /// The rules a text holds, or every fault in it.
    pub fn of(text: &str) -> Result<Edits, String> {
        let v: Value = serde_json::from_str(text).map_err(|e| e.to_string())?;
        let top = v.as_object().ok_or("not the map's form: no object")?;
        let mut out = Edits::default();
        let mut faults: Vec<String> = strange(top, &["version", "generator", "drawn_from", "elements"]).into_iter().map(|k| format!("{k}: not a word this file has")).collect();
        if keys(&v) != written(text) {
            faults.push("a key that stands twice in one object".into());
        }
        match top.get("drawn_from").and_then(Value::as_str).filter(|t| !t.trim().is_empty()) {
            Some(t) => out.drawn_from = t.into(),
            None => faults.push("drawn_from: what were its lines and values drawn from?".into()),
        }
        let elements = top.get("elements").and_then(Value::as_array);
        if elements.is_none() {
            faults.push("no elements".into());
        }
        let mut ids = BTreeSet::new();
        for (n, e) in elements.into_iter().flatten().enumerate() {
            let none = Fields::new();
            let e = e.as_object().unwrap_or(&none);
            let id = e.get("id").and_then(Value::as_i64).filter(|id| *id < 0);
            let note = e.get("tags").and_then(|t| t[NOTE].as_str()).unwrap_or("");
            let name = id.map_or(format!("element {} of the file", n + 1), |id| named(id, note));
            let mut own = Vec::new();
            match id {
                None => own.push("no number of its own, a whole one below zero".into()),
                Some(id) if !ids.insert(id) => own.push("its number stands twice".into()),
                _ => {}
            }
            match e.get("type").and_then(Value::as_str) {
                Some("way") => out.areas.extend(area(id.unwrap_or(0), e, &mut own)),
                Some("node") => {
                    let s = start(id.unwrap_or(0), e, &mut own);
                    if let Some(o) = s.as_ref().and_then(|s| out.starts.iter().find(|o| o.of == s.of)) {
                        own.push(format!("a second start for one place, beside {}", named(o.id, &o.note)));
                    }
                    out.starts.extend(s);
                }
                _ => own.push("neither a way nor a node".into()),
            }
            faults.extend(own.into_iter().map(|f| format!("{name}: {f}")));
        }
        if faults.is_empty() {
            Ok(out)
        } else {
            Err(format!("{} fault(s), nothing baked\n  {}", faults.len(), faults.join("\n  ")))
        }
    }

    /// Puts the areas' tags on the map's houses: on each whose box has its middle in the area. The
    /// lines name each rule that is about nothing here; the error, each house that two areas tell
    /// two things.
    pub fn onto(&self, map: &mut Map) -> Result<Vec<String>, String> {
        let (mut lines, mut faults) = (Vec::new(), Vec::new());
        let houses = map.houses();
        let mut said: BTreeMap<((Shape, u64), &str), (&str, &Area)> = BTreeMap::new();
        for a in &self.areas {
            let mut any = false;
            for (house, _) in houses.iter().filter(|h| outline::holds(&a.outline, h.1)) {
                any = true;
                for (k, v) in &a.tags {
                    let (first, by) = *said.entry((*house, k.as_str())).or_insert((v.as_str(), a));
                    if first != v.as_str() {
                        faults.push(format!("{}/{}: {k} is {first} by {} and {v} by {}", house.0.word(), house.1, named(by.id, &by.note), named(a.id, &a.note)));
                    }
                }
            }
            if !any {
                lines.push(format!("{}: no house of the map in it", named(a.id, &a.note)));
            }
        }
        for s in self.starts.iter().filter(|s| !map.has_place(s.of)) {
            lines.push(format!("{}: {}/{} is no place of the map read here", named(s.id, &s.note), s.of.0.word(), s.of.1));
        }
        if !faults.is_empty() {
            return Err(format!("{} fault(s), nothing baked\n  {}", faults.len(), faults.join("\n  ")));
        }
        for ((house, k), (v, _)) in said {
            map.say(house, k, v);
        }
        Ok(lines)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::map::elements_of;

    /// The made-up area's files (tools/made-up-area).
    const RULES: &str = include_str!("../../../tools/made-up-area/lists/osm-edits.json");
    const MAP: &str = include_str!("../../../tools/made-up-area/osm/area/map.json");
    const EXPECTED: &str = include_str!("../../../tools/made-up-area/expected.json");

    fn map(text: &str) -> Map {
        Map::of(elements_of(&serde_json::from_str(text).unwrap()).unwrap())
    }

    /// A rule file of these elements.
    fn file(elements: &str) -> String {
        format!("{{\"drawn_from\": \"a test\", \"elements\": [{elements}]}}")
    }

    fn way(id: i64, pts: &[[i32; 2]], tags: &str) -> String {
        let g: Vec<String> = pts.iter().map(|p| format!("{{\"lat\": {}, \"lon\": {}}}", p[0], p[1])).collect();
        format!("{{\"type\": \"way\", \"id\": {id}, \"geometry\": [{}], \"tags\": {{{tags}}}}}", g.join(", "))
    }

    const SQUARE: [[i32; 2]; 5] = [[0, 0], [0, 2], [2, 2], [2, 0], [0, 0]];

    #[test]
    fn the_made_up_houses_get_the_tags_of_their_areas() {
        let rules = Edits::of(RULES).unwrap();
        let mut m = map(MAP);
        let before = m.clone();
        assert_eq!(rules.onto(&mut m).unwrap(), Vec::<String>::new());
        let expected: Value = serde_json::from_str(EXPECTED).unwrap();
        let houses = expected["houses"].as_object().unwrap();
        assert_eq!(m.houses().len(), houses.len());
        for (id, tags) in houses {
            let house = (Shape::Way, id.parse().unwrap());
            let mut want = before.tags(house).unwrap().clone();
            want.extend(tags.as_object().unwrap().iter().map(|(k, v)| (k.clone(), v.as_str().unwrap().to_string())));
            assert_eq!(m.tags(house).unwrap(), &want, "{id}");
        }
        // Nothing else of the map has changed.
        let mut bare = m.clone();
        for h in before.houses() {
            bare.set_tags(h.0, before.tags(h.0).unwrap().clone());
        }
        assert_eq!(bare, before);
        let s = &rules.starts[0];
        let at = &expected["start"]["at"];
        assert_eq!([s.at.lat as f64 / 1e7, s.at.lon as f64 / 1e7], [at[0].as_f64().unwrap(), at[1].as_f64().unwrap()]);
        assert_eq!((rules.starts.len(), s.bearing as f64 / 10.0), (1, expected["start"]["bearing"].as_f64().unwrap()));
    }

    #[test]
    fn a_file_without_a_rule_changes_nothing() {
        let mut m = map(MAP);
        assert_eq!(Edits::of(&file("")).unwrap().onto(&mut m).unwrap(), Vec::<String>::new());
        assert_eq!(m, map(MAP));
    }

    #[test]
    fn every_fault_is_named() {
        let rows = "\"7m:houses_in_rows\": \"yes\"";
        let node = |tags: &str| format!("{{\"type\": \"node\", \"id\": -7, \"lat\": 1, \"lon\": 1, \"tags\": {{{tags}}}}}");
        let square = |tags: &str| file(&way(-1, &SQUARE, tags));
        for (text, what) in [
            ("{".to_string(), "EOF"),
            ("[]".to_string(), "no object"),
            ("{\"elements\": []}".to_string(), "drawn_from"),
            ("{\"drawn_from\": \" \", \"elements\": []}".to_string(), "drawn_from"),
            ("{\"drawn_from\": \"a test\"}".to_string(), "no elements"),
            // An extract of the map is no rule file.
            (MAP.to_string(), "osm3s: not a word"),
            (square("\"7m:houses_in_row\": \"yes\""), "-1: 7m:houses_in_row: not a tag"),
            (square("\"building\": \"yes\""), "building: not a tag"),
            (square(&format!("{rows}, \"note\": \"by the shore\", \"height\": \"9\"")), "-1 (by the shore): height"),
            (square("\"7m:houses_in_rows\": \"no\""), "'no': not yes"),
            (square("\"7m:houses_in_rows\": true"), "not a text"),
            (square("\"note\": \"nothing\""), "gives its houses nothing"),
            (square(&format!("{rows}, {rows}")), "stands twice in one object"),
            (file(&way(1, &SQUARE, rows)), "element 1 of the file: no number of its own"),
            (file(&[way(-1, &SQUARE, rows), way(-1, &SQUARE, rows)].join(",")), "number stands twice"),
            (file(&way(-1, &SQUARE[..4], rows)), "not closed"),
            (file(&way(-1, &[], rows)), "not closed"),
            (file(&way(-1, &[[0, 0], [0, 2], [0, 0]], rows)), "of 2 corners"),
            (file(&way(-1, &[[0, 0], [2, 2], [0, 2], [2, 0], [0, 0]], rows)), "meets itself"),
            (file(&way(-1, &[[0, 0], [0, 2], [91, 2], [0, 0]], rows)), "no place on the earth"),
            (square(rows).replace("\"lat\": 2", "\"lat\": 2.00000001"), "steps of 1e-7"),
            (square(rows).replace("\"lat\": 2,", ""), "without its lat and lon"),
            (square(rows).replace("\"lat\": 2,", "\"lat\": 2, \"ele\": 3,"), "ele: not a word a point has"),
            (square(rows).replace("\"geometry\"", "\"nodes\""), "nodes: not a word a way has"),
            (square(rows).replace("\"way\"", "\"relation\""), "neither a way nor a node"),
            (file("3"), "neither a way nor a node"),
            (file(&node("\"7m:start_of\": \"node/5\"")), "-7: direction: ''"),
            (file(&node("\"direction\": \"5\"")), "7m:start_of: ''"),
            (file(&node("\"7m:start_of\": \"place/5\", \"direction\": \"5\"")), "'place/5'"),
            (file(&node("\"7m:start_of\": \"node/-5\", \"direction\": \"5\"")), "'node/-5'"),
            (file(&[node("\"7m:start_of\": \"node/5\", \"direction\": \"5\""), node("\"7m:start_of\": \"node/5\", \"direction\": \"6\"").replace("-7", "-8")].join(",")), "-8: a second start for one place, beside -7"),
        ] {
            let e = Edits::of(&text).unwrap_err();
            assert!(e.contains(what), "{what}: {e}\n{text}");
        }
        // Two faults are two lines.
        let e = Edits::of(&square("\"height\": \"9\", \"7m:balconies_facing\": \"360\"")).unwrap_err();
        assert!(e.starts_with("2 fault(s)") && e.contains("height") && e.contains("'360'"), "{e}");
    }

    #[test]
    fn a_bearing_is_plain_digits() {
        for (t, whole, tenths) in [("0", Some(0), Some(0)), ("359", Some(3590), Some(3590)), ("91.5", None, Some(915)), ("359.9", None, Some(3599)), ("7.0", None, Some(70))] {
            assert_eq!((bearing(t, 0), bearing(t, 1)), (whole, tenths), "{t}");
        }
        for t in ["", "360", "-1", "+5", " 5", "5 ", "1e2", ".5", "5.", "5.25", "0005", "N", "5,5"] {
            assert_eq!((bearing(t, 0), bearing(t, 1)), (None, None), "{t}");
        }
    }

    #[test]
    fn what_a_rule_is_not_about_is_said_and_two_that_differ_stop() {
        let mut m = map(MAP);
        let far = format!("{},{}", way(-1, &SQUARE, "\"7m:houses_in_rows\": \"yes\", \"note\": \"far off\""), "{\"type\": \"node\", \"id\": -2, \"lat\": 1, \"lon\": 1, \"tags\": {\"7m:start_of\": \"node/5\", \"direction\": \"5\"}}");
        let said = Edits::of(&file(&far)).unwrap().onto(&mut m).unwrap();
        assert_eq!(said, ["-1 (far off): no house of the map in it", "-2: node/5 is no place of the map read here"]);
        // (an element that is there and no place: a street)
        let street = file(&far).replace("node/5", "way/900001");
        assert_eq!(Edits::of(&street).unwrap().onto(&mut m).unwrap().len(), 2);
        assert_eq!(m, map(MAP));
        // Two areas over one house: the same is one thing, another a fault, and the map stays.
        let twice = |b: &str| {
            let one = |id: i64, b: &str| way(id, &[[47, -28], [47, -27], [48, -27], [48, -28], [47, -28]], &format!("\"7m:balconies_facing\": \"{b}\""));
            Edits::of(&file(&[one(-1, "180"), one(-2, b)].join(","))).unwrap()
        };
        assert_eq!(twice("180").onto(&mut m).unwrap().len(), 0);
        let mut m = map(MAP);
        let e = twice("90").onto(&mut m).unwrap_err();
        assert!(e.starts_with("9 fault(s)") && e.contains("way/900101: 7m:balconies_facing is 180 by -1 and 90 by -2"), "{e}");
        assert_eq!(m, map(MAP));
    }
}

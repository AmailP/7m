//! The folder `metadata/` of a set of scene bricks, beside `osm/` and `open/`: what we choose
//! ourselves for the game. It holds nothing of the map and nothing measured, no baker reads or
//! writes it, and it is under the licence of the game's own code ([`LICENCE`]).
//!
//! `metadata/starts/<token>.json`: where a car is put for the places of a level-5 cell, and which way
//! it faces.
//!
//! ```text
//! {"starts": [
//! {"name":"Borgo","near":[47.21,-2.55],"at":[47.2101,-2.5502],"heading_deg":91.5}
//! ]}
//! ```
//!
//! `name` and `near` say which place is meant: the one of that name nearest that point, within
//! [`REACH`]. A place without a start has the road nearest it. A file's name follows from its cell, so
//! no index names it, and a folder of another kind stands beside `starts/` without touching it.
//!
//! The sources are the files of `assets/metadata/starts/`, one per area, in the same form with a `note`
//! for their reader. [`put`] checks them and writes them into a set.

use crate::object::{self, LIST_LEVEL};
use crate::places::{metres, REACH};
use crate::s2cell::Cell;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::BTreeMap;
use std::path::Path;

pub const FOLDER: &str = "metadata";
const STARTS: &str = "starts";
/// The licence file's name in the folder, and its text.
pub const LICENCE_FILE: &str = "metadata/LICENCE.txt";
pub const LICENCE: &str = include_str!("../../../packaging/world/LICENCE-metadata.txt");

/// Where a car is put for a place: points as latitude and longitude [deg], the heading a compass
/// bearing [deg].
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Start {
    pub name: String,
    pub near: [f64; 2],
    pub at: [f64; 2],
    pub heading_deg: f64,
}

/// The file of the starts in level-5 cell `c`.
pub fn starts_path(c: Cell) -> String {
    format!("{FOLDER}/{STARTS}/{}.json", c.token())
}

/// The level-5 cell whose starts the file `rel` holds.
pub fn starts_cell(rel: &str) -> Option<Cell> {
    let token = rel.strip_prefix(FOLDER)?.strip_prefix('/')?.strip_prefix(STARTS)?.strip_prefix('/')?.strip_suffix(".json")?;
    Cell::from_token(token).filter(|c| c.level == LIST_LEVEL && c.token() == token)
}

/// What a text says of an element of the map: its kind with a number after it, as `node/123`.
fn element(t: &str) -> bool {
    let words: Vec<String> = t.split(|c: char| !c.is_alphanumeric()).filter(|w| !w.is_empty()).map(str::to_lowercase).collect();
    let kind = |w: &str| matches!(w.trim_end_matches('s'), "way" | "node" | "relation" | "osm");
    let number = |w: &str| !w.is_empty() && w.bytes().all(|b| b.is_ascii_digit());
    let one = |w: &str| ["ways", "way", "nodes", "node", "relations", "relation", "osm"].iter().any(|k| w.strip_prefix(k).is_some_and(number));
    words.windows(2).any(|w| kind(&w[0]) && number(&w[1])) || words.iter().any(|w| one(w))
}

/// Holds a file of the folder, of any kind, to our own work: no key and no text names an element of
/// the map by its number.
fn own_work(v: &Value) -> Result<(), String> {
    let fault = |t: &str| Err(format!("{t}: an element of the map, which is no work of ours"));
    match v {
        Value::Object(o) => o.iter().try_for_each(|(k, v)| {
            let of_map = k.split(|c: char| !c.is_alphanumeric()).any(|w| matches!(w.to_lowercase().trim_end_matches('s'), "way" | "node" | "relation" | "osm"));
            if of_map || element(k) { fault(k) } else { own_work(v) }
        }),
        Value::Array(a) => a.iter().try_for_each(own_work),
        Value::String(t) if element(t) => fault(t),
        _ => Ok(()),
    }
}

/// The starts a file's text holds, or what is wrong with it.
pub fn starts_of(text: &[u8]) -> Result<Vec<Start>, String> {
    #[derive(Deserialize)]
    #[serde(deny_unknown_fields)]
    struct File {
        #[serde(default, rename = "note")]
        _note: String,
        starts: Vec<Start>,
    }
    own_work(&serde_json::from_slice(text).map_err(|e| e.to_string())?)?;
    let starts = serde_json::from_slice::<File>(text).map_err(|e| e.to_string())?.starts;
    let earth = |p: [f64; 2]| p[0].abs() <= 90.0 && p[1].abs() <= 180.0;
    for (n, s) in starts.iter().enumerate() {
        let fault = |what: &str| Err(format!("{}: {what}", if s.name.is_empty() { format!("start {}", n + 1) } else { s.name.clone() }));
        if s.name.trim().is_empty() {
            return fault("without the name of its place");
        }
        if !earth(s.near) || !earth(s.at) {
            return fault("no point on the earth");
        }
        if !(0.0..360.0).contains(&s.heading_deg) {
            return fault("its heading is no compass bearing from 0 up to 360");
        }
        if metres(s.near, s.at) > REACH {
            return fault(&format!("it starts more than {REACH} m from its place"));
        }
        if starts[..n].iter().any(|o| o.name == s.name && metres(o.near, s.near) <= REACH) {
            return fault("a second start for one place");
        }
    }
    Ok(starts)
}

/// Of `starts` the one for the place called `name` at `point`.
pub fn start_for<'a>(starts: &'a [Start], name: &str, point: [f64; 2]) -> Option<&'a Start> {
    let far = |s: &&Start| metres(s.near, point);
    starts.iter().filter(|s| s.name == name && far(s) <= REACH).min_by(|a, b| far(a).total_cmp(&far(b)))
}

/// Puts the sources `from` (a folder with `starts/`) into the set of bricks `set`: a file for each
/// level-5 cell the set has bricks in, in the place of those there, and the licence. Every source is
/// read before anything is written. Returns a line for each file, and for each start whose cell the
/// set does not have.
pub fn put(from: &Path, set: &Path) -> Result<Vec<String>, String> {
    let index = |rel: String| std::fs::read(set.join(rel)).ok().and_then(|b| object::index_of(&b).ok());
    let cells = [object::INDEX.to_string(), format!("{}/{}", m7_open_format::FOLDER, object::INDEX)].into_iter().find_map(index);
    let cells = cells.ok_or(format!("{}: no set of scene bricks (no index)", set.display()))?;
    let dir = from.join(STARTS);
    let fail = |p: &Path, e: std::io::Error| format!("{}: {e}", p.display());
    let mut files: Vec<_> = std::fs::read_dir(&dir).map_err(|e| fail(&dir, e))?.map(|e| e.map(|e| e.path())).collect::<Result<_, _>>().map_err(|e| fail(&dir, e))?;
    files.retain(|p| !p.file_name().is_some_and(|n| n.to_string_lossy().starts_with('.')));
    files.sort();
    let mut all: BTreeMap<Cell, Vec<Start>> = BTreeMap::new();
    for p in &files {
        let starts = std::fs::read(p).map_err(|e| fail(p, e))?;
        for s in starts_of(&starts).map_err(|e| format!("{}: {e}", p.display()))? {
            all.entry(Cell::of_latlon(s.near[0], s.near[1], LIST_LEVEL)).or_default().push(s);
        }
    }
    let (mut texts, mut said) = (Vec::new(), Vec::new());
    for (c, starts) in &all {
        if !cells.contains(c) {
            said.extend(starts.iter().map(|s| format!("{}: left out, no bricks in cell {}", s.name, c.token())));
            continue;
        }
        let lines: Vec<String> = starts.iter().map(|s| serde_json::to_string(s).expect("plain values")).collect();
        let text = format!("{{\"starts\": [\n{}\n]}}\n", lines.join(",\n"));
        // (two files may each have a start for one place)
        starts_of(text.as_bytes()).map_err(|e| format!("{}: {e}", dir.display()))?;
        said.push(format!("{}: {} start(s)", starts_path(*c), starts.len()));
        texts.push((starts_path(*c), text));
    }
    let to = set.join(FOLDER).join(STARTS);
    std::fs::create_dir_all(&to).map_err(|e| fail(&to, e))?;
    for e in std::fs::read_dir(&to).map_err(|e| fail(&to, e))?.flatten() {
        let rel = format!("{FOLDER}/{STARTS}/{}", e.file_name().to_string_lossy());
        if starts_cell(&rel).is_some() && !texts.iter().any(|t| t.0 == rel) {
            std::fs::remove_file(e.path()).map_err(|x| fail(&e.path(), x))?;
        }
    }
    texts.push((LICENCE_FILE.into(), LICENCE.into()));
    for (rel, text) in texts {
        std::fs::write(set.join(&rel), text).map_err(|e| fail(&set.join(&rel), e))?;
    }
    Ok(said)
}

/// What is wrong with the folder in a set with bricks in `cells`: nothing where there is no such
/// folder.
pub fn faults(set: &Path, cells: &[Cell]) -> Vec<String> {
    let mut out = Vec::new();
    if !set.join(FOLDER).exists() {
        return out;
    }
    if std::fs::read(set.join(LICENCE_FILE)).ok().as_deref() != Some(LICENCE.as_bytes()) {
        out.push(format!("{LICENCE_FILE}: not this version's text (packaging/world/LICENCE-metadata.txt)"));
    }
    let dir = set.join(FOLDER).join(STARTS);
    let mut names: Vec<_> = std::fs::read_dir(dir).into_iter().flatten().flatten().map(|e| e.file_name().to_string_lossy().into_owned()).collect();
    names.sort();
    for rel in names.iter().map(|n| format!("{FOLDER}/{STARTS}/{n}")) {
        let Some(c) = starts_cell(&rel) else { continue };
        if !cells.contains(&c) {
            out.push(format!("{rel}: of a cell without bricks here"));
        }
        out.extend(std::fs::read(set.join(&rel)).map_err(|e| e.to_string()).and_then(|b| starts_of(&b)).err().map(|e| format!("{rel}: {e}")));
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::places::Place;
    use std::path::PathBuf;

    const HEAD: &str = "\"name\": \"Borgo\", \"near\": [47.2, -2.5]";

    /// A file with one start of these fields.
    fn file(fields: &str) -> String {
        format!("{{\"starts\": [{{{fields}}}]}}")
    }

    fn good() -> String {
        file(&format!("{HEAD}, \"at\": [47.201, -2.501], \"heading_deg\": 91.5"))
    }

    fn scratch(name: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("m7-metadata-{}-{name}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(d.join("from/starts")).unwrap();
        std::fs::create_dir_all(d.join("set/open")).unwrap();
        d
    }

    #[test]
    fn every_fault_of_a_file_is_an_error() {
        assert_eq!(starts_of(good().as_bytes()).unwrap().len(), 1);
        assert_eq!(starts_of(b"{\"starts\": []}").unwrap(), []);
        for (text, what) in [
            (String::new(), "EOF"),
            ("[]".into(), "invalid type"),
            ("{}".into(), "missing field `starts`"),
            (good().replace("\"starts\"", "\"start\""), "unknown field"),
            (good().replace("heading_deg", "yaw"), "unknown field"),
            (file(HEAD), "missing field"),
            (good().replace("91.5", "360"), "bearing"),
            (good().replace("91.5", "-1"), "bearing"),
            (good().replace("91.5", "91.5, \"heading_deg\": 3"), "duplicate field"),
            (good().replace("Borgo", " "), "without the name"),
            (good().replace("[47.2, -2.5]", "[97.2, -2.5]"), "no point on the earth"),
            (good().replace("[47.2, -2.5]", "[47.2]"), "invalid length"),
            (good().replace("47.201", "47.3"), "more than 1500 m"),
            (good().replace("}]", &format!("}}, {{{HEAD}, \"at\": [47.2, -2.5], \"heading_deg\": 0}}]")), "second start"),
        ] {
            let e = starts_of(text.as_bytes()).unwrap_err();
            assert!(e.contains(what), "{what}: {e}");
        }
    }

    /// The wall of the folder: nothing in it names an element of the map.
    #[test]
    fn a_file_with_a_number_of_the_map_is_refused() {
        for key in ["way", "ways", "node", "osm_id", "Relation", "way_ids", "way123"] {
            // (at any depth, and in a file of any kind)
            let v: Value = serde_json::from_str(&format!("{{\"legs\": [{{\"{key}\": 123}}]}}")).unwrap();
            assert!(own_work(&v).unwrap_err().contains(key), "{key}");
            assert!(starts_of(good().replace("\"at\"", &format!("\"{key}\": 123, \"at\"")).as_bytes()).unwrap_err().contains("of the map"), "{key}");
        }
        for text in ["node/123", "way 123", "Relation #7", "ways: 5, 6", "osm:9", "way123", "at node/67 of it"] {
            assert!(starts_of(good().replace("Borgo", text).as_bytes()).unwrap_err().contains("of the map"), "{text}");
        }
        for text in ["Galway", "Norway 3", "Via 25 Aprile", "a way through", "Osmate 2"] {
            assert!(starts_of(good().replace("Borgo", text).as_bytes()).is_ok(), "{text}");
        }
    }

    /// The files we have are right and hold nothing of the map, of whichever kind they are.
    #[test]
    fn our_own_files_are_right() {
        fn walk(d: &Path, out: &mut Vec<PathBuf>) {
            for e in std::fs::read_dir(d).unwrap().map(|e| e.unwrap().path()) {
                if e.is_dir() { walk(&e, out) } else { out.push(e) }
            }
        }
        let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../assets/metadata");
        let (mut files, mut starts) = (Vec::new(), 0);
        walk(&root, &mut files);
        for p in files.iter().filter(|p| !p.file_name().unwrap().to_string_lossy().starts_with('.')) {
            let b = std::fs::read(p).unwrap();
            own_work(&serde_json::from_slice(&b).unwrap()).unwrap_or_else(|e| panic!("{}: {e}", p.display()));
            if p.starts_with(root.join(STARTS)) {
                starts += starts_of(&b).unwrap_or_else(|e| panic!("{}: {e}", p.display())).len();
            }
        }
        assert!(starts > 0);
    }

    #[test]
    fn a_start_is_for_the_place_of_its_name_near_it() {
        let s = starts_of(good().as_bytes()).unwrap();
        assert_eq!(start_for(&s, "Borgo", [47.2, -2.5]), Some(&s[0]));
        assert_eq!(start_for(&s, "Borgo", [47.22, -2.5]), None);
        assert_eq!(start_for(&s, "Borgo Alto", [47.2, -2.5]), None);
        let p = Place::new("Borgo", "hamlet", [47.2, -2.5], None);
        let q = p.starting(&s[0]);
        assert_eq!((q.at, q.heading_deg, q.point, q.stop, &q.name, &q.kind), ([47.201, -2.501], Some(91.5), p.point, p.stop, &p.name, &p.kind));
    }

    #[test]
    fn only_the_files_of_level_5_cells_are_its_names() {
        let c = Cell::from_token("1314").unwrap();
        assert_eq!(starts_path(c), "metadata/starts/1314.json");
        assert_eq!(starts_cell(&starts_path(c)), Some(c));
        for no in ["metadata/starts/1317274.json", "metadata/1314.json", "metadata/starts/../1314.json", "metadata/starts/01314.json", "metadata/starts/1314.json.part", "starts/1314.json"] {
            assert_eq!(starts_cell(no), None, "{no}");
        }
    }

    #[test]
    fn the_sources_are_put_into_a_set() {
        let d = scratch("put");
        let (from, set) = (d.join("from"), d.join("set"));
        let c = Cell::of_latlon(47.2, -2.5, LIST_LEVEL);
        std::fs::write(from.join("starts/a.json"), good()).unwrap();
        std::fs::write(from.join("starts/b.json"), good().replace("Borgo", "Lago").replace("47.", "-7.")).unwrap();
        assert!(put(&from, &set).unwrap_err().contains("no set of scene bricks"));
        std::fs::write(set.join("open/index.m7i"), object::index_bytes(&[c])).unwrap();
        assert_eq!(faults(&set, &[c]), Vec::<String>::new());
        // (an earlier run's file for a cell that has no start any more goes, a folder of another kind stays)
        std::fs::create_dir_all(set.join("metadata/starts")).unwrap();
        std::fs::create_dir_all(set.join("metadata/other")).unwrap();
        std::fs::write(set.join("metadata/other/x.json"), "{}").unwrap();
        std::fs::write(set.join("metadata/starts/1314.json"), "old").unwrap();
        assert_eq!(faults(&set, &[c]).len(), 3);
        let said = put(&from, &set).unwrap();
        assert_eq!(said.len(), 2);
        assert!(said.iter().any(|l| l.contains("Lago: left out")) && said.iter().any(|l| l.contains(&starts_path(c))), "{said:?}");
        assert!(!set.join("metadata/starts/1314.json").exists() && set.join("metadata/other/x.json").exists());
        let there = std::fs::read(set.join(starts_path(c))).unwrap();
        assert_eq!(starts_of(&there).unwrap(), starts_of(good().as_bytes()).unwrap());
        assert_eq!(faults(&set, &[c]), Vec::<String>::new());
        // (a bad source, or two for one place: named, and the set stays as it was)
        for (bad, what) in [("{".to_string(), "c.json"), (good(), "second start")] {
            std::fs::write(from.join("starts/c.json"), bad).unwrap();
            let e = put(&from, &set).unwrap_err();
            assert!(e.contains(what), "{e}");
            assert_eq!(std::fs::read(set.join(starts_path(c))).unwrap(), there);
        }
        std::fs::write(set.join(starts_path(c)), "{").unwrap();
        assert!(faults(&set, &[c])[0].contains(&starts_path(c)));
        std::fs::remove_dir_all(d).unwrap();
    }
}

//! What stands in one place, as a file of ours says it: landmarks and where their parts stand, trees
//! given one by one, ground whose shape the far view keeps, faces of rock
//! (docs/superpowers/specs/2026-12-28-overrides-design.md). A place's file is RON ([`of`]); the
//! heights of the ground kept from far are a JSON file beside it ([`Far`]). Every fault is named, and
//! of a file with one nothing is taken.
//!
//! Nothing calls this yet: the join and the game's world will, when a set of bricks has such files.

use m7_cells::outline;
use serde::Deserialize;

/// What a part's zero stands on.
#[derive(Clone, Copy, Debug, Default, PartialEq, Deserialize)]
pub enum Seat {
    /// The game's ground at its place.
    #[default]
    Ground,
    /// This height above the sea [m], one the earth has ([`HEIGHTS`]).
    Height(f64),
}

/// From where a part is seen.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Deserialize)]
pub enum Shown {
    /// With the brick it stands in.
    #[default]
    Near,
    /// From far too.
    Always,
}

/// A part of a model at its place.
#[derive(Clone, Debug, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Part {
    /// The model's node.
    pub node: String,
    /// Latitude and longitude [deg].
    pub at: [f64; 2],
    /// The compass bearing of the model's own north, from true north [deg].
    pub heading_deg: f64,
    #[serde(default)]
    pub seat: Seat,
    #[serde(default)]
    pub shown: Shown,
}

/// A landmark: a model and its parts, each at its place.
#[derive(Clone, Debug, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Place {
    /// For the reader of the file, as every `label`.
    pub label: String,
    /// The model's key.
    pub model: String,
    #[serde(default)]
    pub parts: Vec<Part>,
    /// The ground it keeps clear of trees: corners in turn, latitude and longitude [deg]. None: empty.
    #[serde(default)]
    pub plan: Vec<[f64; 2]>,
}

/// Trees given one by one, in the place of those found inside an outline.
#[derive(Clone, Debug, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Trees {
    pub label: String,
    /// The file of the trees, beside this one.
    pub list: String,
    /// Corners in turn, latitude and longitude [deg].
    pub outline: Vec<[f64; 2]>,
}

/// Ground whose shape is kept from far. Its outline is its sheet's four corners ([`Far::outline`]).
#[derive(Clone, Debug, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Kept {
    pub label: String,
    /// The file of its heights, beside this one ([`Far`]).
    pub kept_from_far: String,
}

/// Faces of rock, for the stage that reshapes the ground.
#[derive(Clone, Debug, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Faces {
    pub label: String,
    /// The file of their stations, beside this one.
    pub list: String,
}

/// A place's file.
#[derive(Clone, Debug, Default, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct File {
    /// What its places, lines and values were drawn from.
    #[serde(default)]
    pub drawn_from: String,
    #[serde(default)]
    pub places: Vec<Place>,
    #[serde(default)]
    pub trees: Vec<Trees>,
    #[serde(default)]
    pub ground: Vec<Kept>,
    #[serde(default)]
    pub faces: Vec<Faces>,
}

/// The heights above the sea a part may be seated at [m]. (Our choice: the lowest dry land is a lake's shore some 440 m
/// under the sea, which sinks by about a metre a year, the highest top is 8,849 m over it; both rounded outward. A height
/// outside is a digit too many, or feet.)
const HEIGHTS: std::ops::RangeInclusive<f64> = -500.0..=9000.0;

const DRAWN_FROM: &str = "drawn_from: what was it drawn from?";

/// A place in steps of 1e-7 degree, as `m7_cells::outline` has them; none on the earth where it is none.
fn steps(p: [f64; 2]) -> outline::Corner {
    p.map(|v| if v.is_finite() { (v * 1e7).round() as i32 } else { i32::MAX })
}

fn outline_fault(ring: &[[f64; 2]]) -> Option<String> {
    outline::fault(&ring.iter().map(|p| steps(*p)).collect::<Vec<_>>())
}

/// Small letters, digits and `-`, beginning with a letter.
fn is_key(key: &str) -> bool {
    key.starts_with(|c: char| c.is_ascii_lowercase()) && key.bytes().all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-')
}

/// What is wrong with the name of a file beside this one: small letters, digits, `-`, `_` and `.`, beginning
/// with a letter or a digit, so that it leads into no other folder.
fn name_fault(name: &str, ending: &str) -> Option<String> {
    let own = |b: u8| b.is_ascii_lowercase() || b.is_ascii_digit();
    let is = name.ends_with(ending) && name.bytes().next().is_some_and(own) && name.bytes().all(|b| own(b) || b"-_.".contains(&b));
    (!is).then(|| format!("{name:?} is no file name ending in {ending}"))
}

fn all(faults: Vec<String>) -> Result<(), String> {
    if faults.is_empty() { Ok(()) } else { Err(format!("{} fault(s), nothing taken\n  {}", faults.len(), faults.join("\n  "))) }
}

/// What a place's file says, or every fault in it, each with the entry it is in. (What the parser refuses, a field
/// it does not know among it, is named alone, with its line: it reads no further.)
pub fn of(text: &str) -> Result<File, String> {
    let f: File = ron::from_str(text).map_err(|e| e.to_string())?;
    let mut faults = Vec::new();
    if f.drawn_from.trim().is_empty() {
        faults.push(DRAWN_FROM.to_string());
    }
    if f.places.is_empty() && f.trees.is_empty() && f.ground.is_empty() && f.faces.is_empty() {
        faults.push("a file that says nothing".to_string());
    }
    for (n, p) in f.places.iter().enumerate() {
        let name = format!("place {} ({})", n + 1, p.label);
        if !is_key(&p.model) {
            faults.push(format!("{name}: {:?} is no model's key", p.model));
        }
        if p.parts.is_empty() {
            faults.push(format!("{name}: no parts"));
        }
        if !p.plan.is_empty() {
            faults.extend(outline_fault(&p.plan).map(|f| format!("{name}: its plan: {f}")));
        }
        for (k, part) in p.parts.iter().enumerate() {
            let name = format!("{name}, part {} ({})", k + 1, part.node);
            if part.node.trim().is_empty() {
                faults.push(format!("{name}: no node's name"));
            }
            if p.parts[..k].iter().any(|q| q.node == part.node) {
                faults.push(format!("{name}: a node that is placed already"));
            }
            if !outline::on_earth(steps(part.at)) {
                faults.push(format!("{name}: no place on the earth: {}, {}", part.at[0], part.at[1]));
            }
            if !(0.0..360.0).contains(&part.heading_deg) {
                faults.push(format!("{name}: a heading of {} degrees", part.heading_deg));
            }
            if let Seat::Height(h) = part.seat {
                if !HEIGHTS.contains(&h) {
                    faults.push(format!("{name}: a height of {h} m, not between {} and {}", HEIGHTS.start(), HEIGHTS.end()));
                }
            }
        }
    }
    for (n, t) in f.trees.iter().enumerate() {
        let name = format!("trees {} ({})", n + 1, t.label);
        faults.extend([name_fault(&t.list, ".tsv"), outline_fault(&t.outline)].into_iter().flatten().map(|f| format!("{name}: {f}")));
    }
    for (n, g) in f.ground.iter().enumerate() {
        faults.extend(name_fault(&g.kept_from_far, ".json").map(|f| format!("ground {} ({}): {f}", n + 1, g.label)));
    }
    for (n, l) in f.faces.iter().enumerate() {
        faults.extend(name_fault(&l.list, ".tsv").map(|f| format!("faces {} ({}): {f}", n + 1, l.label)));
    }
    all(faults).map(|()| f)
}

/// The one way a sheet's cells are cut in two triangles.
const CUT: &str = "each cell from its south-west to its north-east corner";

/// A sheet of heights as it is written.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Sheet {
    /// For the reader of the file.
    #[serde(default, rename = "about")]
    _about: String,
    drawn_from: String,
    cell_m: f64,
    columns: usize,
    rows: usize,
    corners: Corners,
    cut: String,
    rows_from_the_south: Vec<Vec<f32>>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Corners {
    south_west: [f64; 2],
    south_east: [f64; 2],
    north_east: [f64; 2],
    north_west: [f64; 2],
}

/// Ground kept from far: a grid of heights [m above the sea] between four corners. Each of its cells is cut into two
/// triangles from its south-west to its north-east corner.
#[derive(Clone, Debug, PartialEq)]
pub struct Far {
    pub drawn_from: String,
    /// How far its nodes stand apart, about [m]: their places come from the corners.
    pub cell_m: f64,
    pub columns: usize,
    pub rows: usize,
    /// Latitude and longitude [deg]: south-west, south-east, north-east, north-west.
    pub corners: [[f64; 2]; 4],
    /// Row by row from the south, each from the west.
    pub heights: Vec<f32>,
}

impl Far {
    /// The sheet a text holds, or every fault in it.
    pub fn of(text: &[u8]) -> Result<Far, String> {
        let s: Sheet = serde_json::from_slice(text).map_err(|e| e.to_string())?;
        let mut faults = Vec::new();
        if s.drawn_from.trim().is_empty() {
            faults.push(DRAWN_FROM.to_string());
        }
        if !(s.cell_m > 0.0) {
            faults.push(format!("cells of {} m", s.cell_m));
        }
        if s.columns < 2 || s.rows < 2 {
            faults.push(format!("{} by {} nodes", s.columns, s.rows));
        }
        if s.cut != CUT {
            faults.push(format!("its cells are cut in a way that is not known: {:?}", s.cut));
        }
        let corners = [s.corners.south_west, s.corners.south_east, s.corners.north_east, s.corners.north_west];
        faults.extend(outline_fault(&corners).map(|f| format!("its corners: {f}")));
        if s.rows_from_the_south.len() != s.rows {
            faults.push(format!("{} rows of heights, not {}", s.rows_from_the_south.len(), s.rows));
        }
        for (n, row) in s.rows_from_the_south.iter().enumerate() {
            if row.len() != s.columns {
                faults.push(format!("row {} from the south has {} heights, not {}", n + 1, row.len(), s.columns));
            }
            if row.iter().any(|h| !h.is_finite()) {
                faults.push(format!("row {} from the south: a height that is none", n + 1));
            }
        }
        all(faults)?;
        Ok(Far { drawn_from: s.drawn_from, cell_m: s.cell_m, columns: s.columns, rows: s.rows, corners, heights: s.rows_from_the_south.concat() })
    }

    /// Latitude and longitude [deg] of a node: its share of the way between the corners.
    pub fn place(&self, column: usize, row: usize) -> [f64; 2] {
        let (u, v) = (column as f64 / (self.columns - 1) as f64, row as f64 / (self.rows - 1) as f64);
        let shares = [(1.0 - u) * (1.0 - v), u * (1.0 - v), u * v, (1.0 - u) * v];
        std::array::from_fn(|k| (0..4).map(|c| shares[c] * self.corners[c][k]).sum())
    }

    /// The height of a node [m above the sea].
    pub fn height(&self, column: usize, row: usize) -> f32 {
        self.heights[row * self.columns + column]
    }

    /// Its corners in turn: the outline of the ground it keeps.
    pub fn outline(&self) -> [[f64; 2]; 4] {
        self.corners
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A file of Arco's castle, which no program holds.
    fn arco(name: &str) -> Vec<u8> {
        let path = format!("{}/../../models/landmarks/arco-castle/place/{name}", env!("CARGO_MANIFEST_DIR"));
        std::fs::read(&path).unwrap_or_else(|e| panic!("{path}: {e}"))
    }

    fn text(name: &str) -> String {
        String::from_utf8(arco(name)).unwrap()
    }

    #[test]
    fn arcos_draft_reads() {
        let f = of(&text("arco-castle.ron")).unwrap();
        assert_eq!(f.places.len(), 1);
        let p = &f.places[0];
        assert_eq!((p.model.as_str(), p.plan.len()), ("arco-castle", 0));
        let nodes: Vec<&str> = p.parts.iter().map(|p| p.node.as_str()).collect();
        assert_eq!(nodes, ["keep", "summit_tower", "ring_wall", "long_wall", "palace"]);
        let keep = Part { node: "keep".into(), at: [45.921747, 10.887958], heading_deg: 1.36, seat: Seat::Ground, shown: Shown::Always };
        assert_eq!(p.parts[0], keep);
        assert_eq!((f.trees.len(), f.trees[0].list.as_str(), f.trees[0].outline.len()), (1, "arco-castle.trees.tsv", 8));
        assert_eq!(f.ground, [Kept { label: "the castle rock".into(), kept_from_far: "arco-castle.far.json".into() }]);
        assert_eq!((f.faces.len(), f.faces[0].list.as_str()), (1, "arco-castle.cliff.tsv"));
    }

    /// A file of one place with one part, right as it stands.
    const GOOD: &str = r#"(
        drawn_from: "a test",
        places: [(label: "a mill", model: "mill", parts: [(node: "wheel", at: (47.0, 9.0), heading_deg: 30.0)])],
        trees: [(label: "a grove", list: "grove.tsv", outline: [(0.0, 0.0), (0.0, 2.0), (2.0, 2.0)])],
        ground: [(label: "a crag", kept_from_far: "crag.json")],
        faces: [(label: "a cliff", list: "cliff.tsv")],
    )"#;

    #[test]
    fn what_is_left_out_has_its_default() {
        let f = of(GOOD).unwrap();
        let p = &f.places[0];
        assert_eq!((p.parts[0].seat, p.parts[0].shown, p.plan.len()), (Seat::Ground, Shown::Near, 0));
        let one = of(r#"(drawn_from: "a test", faces: [(label: "a cliff", list: "cliff.tsv")])"#).unwrap();
        assert_eq!(one, File { drawn_from: "a test".into(), faces: vec![Faces { label: "a cliff".into(), list: "cliff.tsv".into() }], ..Default::default() });
        // And what may be said is taken.
        let said = GOOD.replace("heading_deg: 30.0", "heading_deg: 0.0, seat: Height(431.5), shown: Always");
        let said = of(&said.replace("model: \"mill\"", "model: \"mill\", plan: [(47.0, 9.0), (47.0, 9.1), (47.1, 9.1)]")).unwrap();
        let p = &said.places[0];
        assert_eq!((p.parts[0].seat, p.parts[0].shown), (Seat::Height(431.5), Shown::Always));
        assert_eq!(p.plan, [[47.0, 9.0], [47.0, 9.1], [47.1, 9.1]]);
        for h in ["-500", "9000"] {
            of(&GOOD.replace("30.0", &format!("30.0, seat: Height({h})"))).unwrap();
        }
    }

    #[test]
    fn every_fault_is_named() {
        let part = r#"(node: "wheel", at: (47.0, 9.0), heading_deg: 30.0)"#;
        let twice = format!("{part}, {part}");
        for (was, is, what) in [
            // (the parser's, with the line)
            ("node:", "legs: 4, node:", "3:"),
            ("node:", "legs: 4, node:", "legs"),
            ("label: \"a crag\"", "label: \"a crag\", outline: []", "outline"),
            ("heading_deg: 30.0", "heading_deg: 30.0, seat: Air", "Air"),
            ("drawn_from: \"a test\",", "", "drawn_from"),
            ("\"a test\"", "\" \"", "drawn_from"),
            (part, "", "place 1 (a mill): no parts"),
            (part, &twice, "place 1 (a mill), part 2 (wheel): a node that is placed already"),
            ("\"mill\"", "\"Mill\"", "place 1 (a mill): \"Mill\" is no model's key"),
            ("\"mill\"", "\"4x\"", "\"4x\" is no model's key"),
            ("\"mill\"", "\"../mill\"", "is no model's key"),
            ("(47.0, 9.0)", "(97.0, 9.0)", "place 1 (a mill), part 1 (wheel): no place on the earth: 97, 9"),
            ("(47.0, 9.0)", "(NaN, 9.0)", "no place on the earth"),
            ("30.0", "360.0", "part 1 (wheel): a heading of 360 degrees"),
            ("30.0", "-1.0", "a heading of -1 degrees"),
            ("30.0", "NaN", "a heading of NaN degrees"),
            ("30.0", "30.0, seat: Height(inf)", "part 1 (wheel): a height of inf m"),
            ("30.0", "30.0, seat: Height(NaN)", "a height of NaN m"),
            ("30.0", "30.0, seat: Height(43150)", "part 1 (wheel): a height of 43150 m, not between -500 and 9000"),
            ("30.0", "30.0, seat: Height(-501)", "a height of -501 m"),
            ("\"wheel\"", "\"\"", "place 1 (a mill), part 1 (): no node's name"),
            ("\"wheel\"", "\" \"", "no node's name"),
            ("model:", "plan: [(47.0, 9.0), (47.0, 9.1)], model:", "place 1 (a mill): its plan: an outline of 2 corners"),
            ("(0.0, 2.0), ", "", "trees 1 (a grove): an outline of 2 corners"),
            ("[(0.0, 0.0), (0.0, 2.0), (2.0, 2.0)]", "[]", "trees 1 (a grove): an outline of 0 corners"),
            ("[(0.0, 0.0), (0.0, 2.0), (2.0, 2.0)]", "[(0.0, 0.0), (2.0, 2.0), (0.0, 2.0), (2.0, 0.0)]", "meets itself"),
            ("[(0.0, 0.0), (0.0, 2.0), (2.0, 2.0)]", "[(0.0, 0.0), (1.0, 1.0), (2.0, 2.0)]", "runs back over itself"),
            ("grove.tsv", "grove.json", "trees 1 (a grove): \"grove.json\" is no file name ending in .tsv"),
            ("grove.tsv", "../grove.tsv", "is no file name"),
            ("grove.tsv", ".tsv", "is no file name"),
            ("cliff.tsv", "a\\\\cliff.tsv", "faces 1 (a cliff)"),
            ("crag.json", "crag.tsv", "ground 1 (a crag): \"crag.tsv\" is no file name ending in .json"),
        ] {
            assert!(GOOD.contains(was), "{was}");
            let e = of(&GOOD.replacen(was, is, 1)).expect_err(what);
            assert!(e.contains(what), "{what}: {e}");
        }
        assert!(of(r#"(drawn_from: "a test")"#).unwrap_err().contains("says nothing"));
        // Two at once, in two entries: both.
        let e = of(&GOOD.replace("30.0", "400.0").replace("grove.tsv", "grove.txt")).unwrap_err();
        assert!(e.starts_with("2 fault(s)") && e.contains("a heading of 400") && e.contains("grove.txt"), "{e}");
    }

    /// The made-up area's landmark: its place, and the house of the map it takes the place of.
    #[test]
    fn the_made_up_tower_reads() {
        let file = |name: &str| {
            let path = format!("{}/../../tools/made-up-area/{name}", env!("CARGO_MANIFEST_DIR"));
            std::fs::read_to_string(&path).unwrap_or_else(|e| panic!("{path}: {e}"))
        };
        let f = of(&file("overrides/open/tower.ron")).unwrap();
        assert_eq!((f.places.len(), f.places[0].model.as_str(), f.places[0].parts.len()), (1, "tower", 1));
        let walls = &f.places[0].parts[0];
        assert_eq!((walls.node.as_str(), walls.heading_deg, walls.seat), ("walls", 30.0, Seat::Ground));
        // Its place and the point of the map's part lie in one house of the map, and in no other.
        let json = |name: &str| -> serde_json::Value { serde_json::from_str(&file(name)).unwrap() };
        let at = |v: &serde_json::Value| steps([v["lat"].as_f64().unwrap(), v["lon"].as_f64().unwrap()]);
        let taken = json("overrides/osm/tower.json");
        let taken = taken["elements"].as_array().unwrap();
        assert_eq!((taken.len(), taken[0]["type"].as_str(), taken[0]["tags"]["7m:replaced"].as_str()), (1, Some("node"), Some("building")));
        let map = json("osm/area/map.json");
        let holds = |p: outline::Corner| -> Vec<i64> {
            let houses = map["elements"].as_array().unwrap().iter().filter(|e| e["tags"]["building"].is_string());
            let ring = |e: &serde_json::Value| e["geometry"].as_array().unwrap().iter().skip(1).map(at).collect::<Vec<_>>();
            houses.filter(|e| outline::holds(&ring(e), p)).map(|e| e["id"].as_i64().unwrap()).collect()
        };
        assert_eq!((holds(steps(walls.at)), holds(at(&taken[0]))), (vec![900109], vec![900109]));
    }

    #[test]
    fn arcos_far_sheet_reads() {
        let f = Far::of(&arco("arco-castle.far.json")).unwrap();
        assert_eq!((f.columns, f.rows, f.cell_m), (32, 58, 5.0));
        let corners = [[45.9213008, 10.8871163], [45.9212678, 10.8891142], [45.9238315, 10.8892012], [45.9238645, 10.8872033]];
        assert_eq!(f.corners, corners);
        assert_eq!(f.outline(), corners);
        assert_eq!([f.place(0, 0), f.place(31, 0), f.place(31, 57), f.place(0, 57)], corners);
        // (row by row from the south, each from the west)
        assert_eq!([f.height(0, 0), f.height(3, 1)], [170.5, 189.2]);
        // The keep's own ground, 231.3 m: its node (east 646390, north 5087085) is some metres off and
        // the sheet lies under the ground.
        let ([lat, lon], h) = (f.place(12, 10), f.height(12, 10));
        assert!((lat - 45.921738).abs() < 1e-6 && (lon - 10.887905).abs() < 1e-6, "{lat}, {lon}");
        assert!((220.0..231.3).contains(&h), "{h}");
    }

    #[test]
    fn a_far_sheet_out_of_shape_is_refused() {
        let good = r#"{"about": "a test", "drawn_from": "a test", "cell_m": 5, "columns": 3, "rows": 2,
            "corners": {"south_west": [47.0, 9.0], "south_east": [47.0, 9.1], "north_east": [47.1, 9.1], "north_west": [47.1, 9.0]},
            "cut": "each cell from its south-west to its north-east corner", "rows_from_the_south": [[1, 2, 3], [4, 5, 6.5]]}"#;
        let f = Far::of(good.as_bytes()).unwrap();
        assert_eq!((f.height(2, 0), f.height(0, 1), f.height(2, 1)), (3.0, 4.0, 6.5));
        for (was, is, what) in [
            ("[1, 2, 3]", "[1, 2]", "row 1 from the south has 2 heights, not 3"),
            ("[1, 2, 3], ", "", "1 rows of heights, not 2"),
            ("\"columns\": 3", "\"columns\": 1", "1 by 2 nodes"),
            ("[4, 5, 6.5]", "[4, 5, 1e300]", "row 2 from the south"),
            ("[4, 5, 6.5]", "[4, 5, null]", "null"),
            ("\"cell_m\": 5", "\"cell_m\": 0", "cells of 0 m"),
            ("each cell from its south-west to its north-east corner", "the other way", "the other way"),
            ("[47.0, 9.1]", "[47.0, 190.0]", "no place on the earth"),
            ("\"south_east\": [47.0, 9.1], \"north_east\": [47.1, 9.1]", "\"south_east\": [47.1, 9.1], \"north_east\": [47.0, 9.1]", "meets itself"),
            ("\"drawn_from\": \"a test\"", "\"drawn_from\": \"\"", "drawn_from"),
            ("\"cut\"", "\"turned\": 3, \"cut\"", "turned"),
        ] {
            assert!(good.contains(was), "{was}");
            let e = Far::of(good.replacen(was, is, 1).as_bytes()).expect_err(what);
            assert!(e.contains(what), "{what}: {e}");
        }
        let two = good.replace("[1, 2, 3]", "[1]").replace("\"cell_m\": 5", "\"cell_m\": -5");
        assert!(Far::of(two.as_bytes()).unwrap_err().starts_with("2 fault(s)"));
        assert!(Far::of(b"\xff").is_err());
    }
}

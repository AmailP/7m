//! A scene's hand-placed features, read from its feature file `features/<scene>.ron` (in
//! this crate, versioned with the code): the digitised squares, jetties and walls
//! (`digitised`), the landmarks' points (`landmarks`) and the parking rows the game reads.
//! Plain text (RON); a bad entry is an error naming the file, the line and the field.
//!
//! Which file: `--features FILE` (`m7-bake`), else `features/<scene>.ron` in this crate's
//! source folder, else the copy built into the binary (so a baker or game moved away from
//! the sources still has it). A scene with neither has no hand-placed features.

use super::digitised::{Jetty, LotWall, Square};
use super::line::P2;
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};

/// Everything in a feature file.
#[derive(Debug, Clone, Default, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Features {
    #[serde(default)]
    pub squares: Vec<Square>,
    #[serde(default)]
    pub jetties: Vec<Jetty>,
    #[serde(default)]
    pub lot_walls: Vec<LotWall>,
    #[serde(default)]
    pub landmarks: Option<Landmarks>,
    #[serde(default)]
    pub parking_rows: Vec<Vec<P2>>,
    #[serde(default)]
    pub nose_in_rows: Vec<Vec<P2>>,
    #[serde(default)]
    pub wall_heights: Vec<WallHeight>,
}

/// The height of a mapped wall (`barrier=wall`, an OSM way) where the map gives none and
/// the baker's default does not fit (`wall_heights`): over its foot [m], over 0.2 and
/// under 10 m, one entry a way.
#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct WallHeight {
    pub way: u64,
    pub height: f64,
}

/// The landmarks' points (`landmarks`), in the scene's local frame.
#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Landmarks {
    pub torre_owner: P2,
    pub torre: P2,
    pub camping: P2,
    pub camping_mouth: P2,
    pub camping_lane: P2,
    pub camping_mouth_out: P2,
    pub seawall: Vec<P2>,
    pub sculpture: P2,
    pub cafe: P2,
    pub europa: Vec<P2>,
    pub pyramid: P2,
    pub torre_lane: Vec<P2>,
    pub torre_way: u64,
    pub lampare: Vec<P2>,
    pub village_x: [f64; 2],
    pub bank: Vec<P2>,
    pub bank_box: [f64; 4],
    pub gazebos: Vec<P2>,
    pub breakwater: [P2; 2],
    pub beached_rows: Vec<(P2, P2, P2)>,
    pub moored_boats: Vec<P2>,
}

/// The parking rows of a scene (the game's `parking`): written by the baker next to the
/// scene file (`sidecar`), so a re-bake carries an edited row into the game.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct ParkingRows {
    /// Marked rows: their centreline, vehicles along it nose to tail.
    pub parallel: Vec<Vec<P2>>,
    /// Nose-in rows: the line of the vehicles' centres, vehicles square to it.
    pub nose_in: Vec<Vec<P2>>,
}

/// The feature files built into the binary: (scene, text).
const BUILT_IN: [(&str, &str); 1] = [("tusa-cefalu", include_str!("../../features/tusa-cefalu.ron"))];

/// The scene whose feature file a scene uses: a region bake's (`Spec::region_scene`, a
/// preset's `RegionPreset::scene`) is its source scene's.
fn source_scene(scene: &str) -> &str {
    super::spec::ALL.iter().find(|s| s.region_scene == Some(scene) || s.regions.iter().any(|r| r.scene == scene)).map_or(scene, |s| s.name)
}

/// The feature file of a scene in this crate's source folder, if there is one.
pub fn source_path(scene: &str) -> Option<PathBuf> {
    let p = Path::new(env!("CARGO_MANIFEST_DIR")).join("features").join(format!("{}.ron", source_scene(scene)));
    p.is_file().then_some(p)
}

/// The built-in copy of a scene's feature file.
pub fn built_in(scene: &str) -> Option<&'static str> {
    let s = source_scene(scene);
    BUILT_IN.iter().find(|(n, _)| *n == s).map(|(_, t)| *t)
}

/// A scene's features for the baker: from `explicit`, else the source folder's file, else
/// the built-in copy, else none. Returns them and where they came from.
pub fn for_bake(scene: &str, explicit: Option<&Path>) -> Result<(Features, String), String> {
    if let Some(p) = explicit.map(Path::to_path_buf).or_else(|| source_path(scene)) {
        let text = std::fs::read_to_string(&p).map_err(|e| format!("{}: {e}", p.display()))?;
        return Ok((parse(&text, &p.display().to_string())?, p.display().to_string()));
    }
    match built_in(scene) {
        Some(t) => Ok((parse(t, &format!("features/{scene}.ron (built in)"))?, "built in".into())),
        None => Ok((Features::default(), "none".into())),
    }
}

/// A scene's parking rows as built into the binary (no sidecar file next to the scene).
pub fn built_in_parking(scene: &str) -> ParkingRows {
    built_in(scene).and_then(|t| parse(t, scene).ok()).map(|f| f.parking()).unwrap_or_default()
}

impl Features {
    pub fn parking(&self) -> ParkingRows {
        ParkingRows { parallel: self.parking_rows.clone(), nose_in: self.nose_in_rows.clone() }
    }
}

/// The parking sidecar of a scene file: `x.m7scene` -> `x.parking.json`.
pub fn sidecar(scene_file: &Path) -> PathBuf {
    scene_file.with_extension("parking.json")
}

/// Reads a scene file's parking sidecar (None when there is none or it does not parse).
pub fn read_sidecar(scene_file: &Path) -> Option<ParkingRows> {
    let text = std::fs::read_to_string(sidecar(scene_file)).ok()?;
    let mut rows: ParkingRows = serde_json::from_str(&text).ok()?;
    // (A hand-edited file: a row needs two distinct points or more, all finite.)
    let good = |r: &Vec<P2>| {
        r.len() >= 2
            && r.iter().all(|p| p[0].is_finite() && p[1].is_finite())
            && r.windows(2).all(|w| (w[1][0] - w[0][0]).hypot(w[1][1] - w[0][1]) > 1e-6)
    };
    rows.parallel.retain(good);
    rows.nose_in.retain(good);
    Some(rows)
}

/// Writes a scene file's parking sidecar.
pub fn write_sidecar(scene_file: &Path, rows: &ParkingRows) -> Result<PathBuf, String> {
    let p = sidecar(scene_file);
    let text = serde_json::to_string_pretty(rows).map_err(|e| e.to_string())?;
    // (whole or not at all: written beside it, then renamed into place)
    let part = p.with_extension("json.part");
    std::fs::write(&part, text + "\n").map_err(|e| format!("{}: {e}", part.display()))?;
    std::fs::rename(&part, &p).map_err(|e| format!("{}: {e}", p.display()))?;
    Ok(p)
}

/// Parses a feature file's text (`file` names it in errors), checking what the format
/// cannot: every outline long enough, indices in range, levels per point, rows of two
/// points or more.
pub fn parse(text: &str, file: &str) -> Result<Features, String> {
    let f: Features = ron::Options::default().from_str(text).map_err(|e| {
        let line = e.span.start.line;
        let col = e.span.start.col;
        let named = matches!(e.code, ron::Error::MissingStructField { .. } | ron::Error::NoSuchStructField { .. } | ron::Error::DuplicateStructField { .. });
        let field = field_at(text, line, col, named).map(|f| format!(", {f}")).unwrap_or_default();
        format!("{file}:{line}:{col}{field}: {}", e.code)
    })?;
    let bad = |what: &str, entry: &str, field: &str, msg: String| {
        // (the line of the field in the entry: after the entry's name, or else the field's
        // first appearance)
        let named = text.find(&format!("\"{entry}\""));
        let at = named.and_then(|k| text[k..].find(&format!("{field}:")).map(|j| j + k)).or(named).or_else(|| text.find(&format!("{field}:")));
        let line = at.map(|at| text[..at].lines().count().max(1)).unwrap_or(1);
        Err(format!("{file}:{line}: {what} \"{entry}\", field `{field}`: {msg}"))
    };
    for s in &f.squares {
        if s.utm.len() < 3 {
            return bad("square", &s.name, "utm", format!("an outline needs 3 points or more ({} given)", s.utm.len()));
        }
        if let Some(&i) = s.parapet.iter().find(|&&i| i >= s.utm.len()) {
            return bad("square", &s.name, "parapet", format!("point {i} is not in the outline (points 0 to {})", s.utm.len() - 1));
        }
        if s.asphalt && s.pavement {
            return bad("square", &s.name, "pavement", "a square is asphalt or pavement, not both".into());
        }
        if s.setts && (s.asphalt || s.pavement) {
            return bad("square", &s.name, "setts", "a square paved in setts is neither asphalt nor pavement".into());
        }
    }
    for j in &f.jetties {
        if j.utm.len() < 2 {
            return bad("jetty", &j.name, "utm", format!("a line needs 2 points or more ({} given)", j.utm.len()));
        }
        if j.top.len() != j.utm.len() {
            return bad("jetty", &j.name, "top", format!("{} levels for {} points (one per point)", j.top.len(), j.utm.len()));
        }
        if !(j.width > 0.0) {
            return bad("jetty", &j.name, "width", format!("must be over 0 ({})", j.width));
        }
    }
    for w in &f.lot_walls {
        if w.utm.len() < 2 {
            return bad("lot wall", &w.name, "utm", format!("a line needs 2 points or more ({} given)", w.utm.len()));
        }
    }
    for (k, r) in f.parking_rows.iter().enumerate() {
        if r.len() < 2 {
            return bad("parking row", &format!("#{}", k + 1), "parking_rows", format!("a row needs 2 points or more ({} given)", r.len()));
        }
    }
    for (k, r) in f.nose_in_rows.iter().enumerate() {
        if r.len() < 2 {
            return bad("nose-in row", &format!("#{}", k + 1), "nose_in_rows", format!("a row needs 2 points or more ({} given)", r.len()));
        }
    }
    for (k, w) in f.wall_heights.iter().enumerate() {
        // (an entry has no name: its line is the one of its way, the last one for a way
        // listed twice)
        let line = text.rfind(&format!("way: {}", w.way)).map(|at| text[..at].lines().count().max(1)).unwrap_or(1);
        if !(w.height > 0.2 && w.height < 10.0) {
            return Err(format!("{file}:{line}: wall height of way {}, field `height`: {} m is outside 0.2-10 m", w.way, w.height));
        }
        if f.wall_heights[..k].iter().any(|o| o.way == w.way) {
            return Err(format!("{file}:{line}: wall height of way {}, field `way`: the way is listed twice", w.way));
        }
    }
    if let Some(l) = &f.landmarks {
        for (name, pts, min) in [("seawall", &l.seawall, 2), ("europa", &l.europa, 2), ("torre_lane", &l.torre_lane, 2), ("lampare", &l.lampare, 3), ("bank", &l.bank, 3)] {
            if pts.len() < min {
                return bad("landmarks", "landmarks", name, format!("needs {min} points or more ({} given)", pts.len()));
            }
        }
    }
    Ok(f)
}

/// Where in the file an error at (line, col) (1-based) is: "field `f` of \"name\"" (the
/// nearest `f:` before it in the same record, and the record's name if it has one).
/// `named`: the error already names the field (only the record is added).
fn field_at(text: &str, line: usize, col: usize, named: bool) -> Option<String> {
    let at: usize = text.lines().take(line.saturating_sub(1)).map(|l| l.len() + 1).sum::<usize>() + col.saturating_sub(1);
    // (comments blanked out, same length: their words are neither fields nor records)
    let code: String = text.lines().map(|l| l.find("//").map_or(l.to_string(), |k| format!("{}{}", &l[..k], " ".repeat(l.len() - k)))).collect::<Vec<_>>().join("\n");
    let mut at = at.min(code.len());
    while !code.is_char_boundary(at) {
        at -= 1;
    }
    let before = &code[..at];
    let rec = ["Square(", "Jetty(", "LotWall(", "Landmarks("].iter().filter_map(|r| before.rfind(r)).max();
    let name = rec.and_then(|r| {
        let k = code[r..].find("name: \"")? + r + 7;
        let end = code[k..].find('"')? + k;
        // (the record's own name: before the next record starts)
        let next = ["Square(", "Jetty(", "LotWall("].iter().filter_map(|n| code[r + 1..].find(n).map(|x| x + r + 1)).min().unwrap_or(code.len());
        (k < next).then(|| code[k..end].to_string())
    });
    let field = if named {
        None
    } else {
        // The nearest `ident:` before the error (not `::`).
        let b = before.as_bytes();
        (0..b.len()).rev().find_map(|i| {
            if b[i] != b':' || b.get(i + 1) == Some(&b':') || (i > 0 && b[i - 1] == b':') {
                return None;
            }
            let j = (0..i).rev().take_while(|&j| b[j].is_ascii_alphanumeric() || b[j] == b'_').last()?;
            Some(before[j..i].to_string())
        })
    };
    match (field, name) {
        (Some(f), Some(n)) => Some(format!("field `{f}` of \"{n}\"")),
        (Some(f), None) => Some(format!("field `{f}`")),
        (None, Some(n)) => Some(format!("in \"{n}\"")),
        (None, None) => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_built_in_file_parses() {
        let (f, _) = for_bake("tusa-cefalu", None).unwrap();
        assert_eq!(f.squares.len(), 16);
        assert_eq!(f.jetties.len(), 1);
        assert_eq!(f.lot_walls.len(), 3);
        assert!(f.landmarks.is_some());
        assert_eq!(f.parking_rows.len(), 1);
        assert_eq!(f.nose_in_rows.len(), 1);
        assert_eq!(f.wall_heights.len(), 1);
        // The region bake's scene reads its source scene's file.
        assert_eq!(built_in_parking("tusa-village"), f.parking());
        // A scene without a feature file has none.
        assert!(for_bake("no-such-scene", None).unwrap().0.squares.is_empty());
    }

    #[test]
    fn errors_name_the_file_line_and_field() {
        let text = include_str!("../../features/tusa-cefalu.ron");
        // A type error: a word for a number.
        let bad = text.replacen("width: 4.5", "width: wide", 1);
        let e = parse(&bad, "f.ron").unwrap_err();
        let line = bad[..bad.find("width: wide").unwrap()].lines().count();
        assert!(e.starts_with(&format!("f.ron:{line}:")), "{e}");
        assert!(e.contains("width"), "{e}");
        // An unknown field.
        let bad = text.replacen("asphalt: true", "asphallt: true", 1);
        let e = parse(&bad, "f.ron").unwrap_err();
        assert!(e.contains("asphallt"), "{e}");
        // A point with one coordinate.
        let bad = text.replacen("(434282.8, 4207156.5)", "(434282.8)", 1);
        let e = parse(&bad, "f.ron").unwrap_err();
        assert!(e.contains("utm"), "{e}");
        // A check of the values: a parapet point past the outline's end.
        let bad = text.replacen("parapet: [1, 2, 3, 4, 5, 6, 7]", "parapet: [1, 2, 30]", 1);
        let e = parse(&bad, "f.ron").unwrap_err();
        assert!(e.contains("seafront car park, Via Cesare Battisti") && e.contains("parapet") && e.contains("point 30"), "{e}");
        // Setts on an asphalt square.
        let bad = text.replacen("asphalt: true,", "asphalt: true,\n            setts: true,", 1);
        let e = parse(&bad, "f.ron").unwrap_err();
        assert!(e.contains("setts"), "{e}");
        // A wall height out of range, a wall listed twice.
        let bad = text.replacen("height: 0.6)", "height: 40.0)", 1);
        let e = parse(&bad, "f.ron").unwrap_err();
        let line = bad[..bad.find("way: 1088937379").unwrap()].lines().count();
        assert!(e.starts_with(&format!("f.ron:{line}:")) && e.contains("way 1088937379") && e.contains("height"), "{e}");
        let bad = text.replacen("WallHeight(way: 1088937379, height: 0.6),", "WallHeight(way: 1088937379, height: 0.6), WallHeight(way: 1088937379, height: 0.8),", 1);
        let e = parse(&bad, "f.ron").unwrap_err();
        assert!(e.contains("listed twice"), "{e}");
    }

    #[test]
    fn the_station_yard_is_paved_in_setts() {
        let (f, _) = for_bake("tusa-cefalu", None).unwrap();
        let setts: Vec<&str> = f.squares.iter().filter(|s| s.setts).map(|s| s.name.as_str()).collect();
        assert!(setts.contains(&"station yard"), "{setts:?}");
        assert!(!setts.contains(&"car park by the railway viaduct"), "{setts:?}");
    }
}

//! The rules over the heights: what a run is told of a piece of ground beside its sources, by
//! coordinates (docs/superpowers/specs/2026-12-27-rule-files-design.md). Every fault in the text is
//! named.

use m7_cells::outline;
use serde::Deserialize;

/// A rule file as it is written. (A field left out, one that is not here and one given twice are
/// the parser's to refuse.)
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Written {
    drawn_from: String,
    areas: Vec<Place>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Place {
    label: String,
    houses_from_lidar: bool,
    /// Latitude and longitude [deg].
    outline: Vec<(f64, f64)>,
}

/// A piece of ground and what is switched on in it.
#[derive(Clone, Debug, PartialEq)]
pub struct Area {
    /// For the reader of the file.
    pub label: String,
    /// Its corners in turn.
    pub outline: Vec<outline::Corner>,
    /// What stands in the heights and not on the map becomes houses. (Which that is takes the map:
    /// the join's to find.)
    pub houses_from_lidar: bool,
}

/// A rule file over the heights.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Rules {
    /// What its lines and values were drawn from.
    pub drawn_from: String,
    pub areas: Vec<Area>,
}

/// Degrees as whole steps of 1e-7 degree, a hundredth of a metre; far too large where it is none.
fn steps(v: f64) -> i32 {
    if v.is_finite() { (v * 1e7).round() as i32 } else { i32::MAX }
}

impl Rules {
    /// The rules a text holds, or every fault in it.
    pub fn of(text: &str) -> Result<Rules, String> {
        let w: Written = ron::from_str(text).map_err(|e| e.to_string())?;
        let mut faults = Vec::new();
        if w.drawn_from.trim().is_empty() {
            faults.push("drawn_from: what were its lines and values drawn from?".to_string());
        }
        let mut areas = Vec::new();
        for (n, a) in w.areas.into_iter().enumerate() {
            let name = format!("area {} ({})", n + 1, a.label);
            let outline: Vec<outline::Corner> = a.outline.iter().map(|p| [steps(p.0), steps(p.1)]).collect();
            faults.extend(outline::fault(&outline).map(|f| format!("{name}: {f}")));
            if !a.houses_from_lidar {
                faults.push(format!("{name}: nothing is switched on in it"));
            }
            areas.push(Area { label: a.label, outline, houses_from_lidar: a.houses_from_lidar });
        }
        if faults.is_empty() {
            Ok(Rules { drawn_from: w.drawn_from, areas })
        } else {
            Err(format!("{} fault(s), nothing baked\n  {}", faults.len(), faults.join("\n  ")))
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The made-up area's file (tools/made-up-area).
    const RULES: &str = include_str!("../../../tools/made-up-area/lists/open-rules.ron");

    fn file(areas: &str) -> String {
        format!("(drawn_from: \"a test\", areas: [{areas}])")
    }

    fn area(outline: &str) -> String {
        file(&format!("(label: \"a field\", houses_from_lidar: true, outline: [{outline}])"))
    }

    #[test]
    fn the_made_up_area_holds_its_blocks_and_not_the_one_beside() {
        let r = Rules::of(RULES).unwrap();
        assert_eq!((r.areas.len(), r.areas[0].houses_from_lidar, r.areas[0].outline.len()), (1, true, 5));
        // (middles of the blocks of expected.json: two in the area, one outside)
        let text = include_str!("../../../tools/made-up-area/expected.json");
        let blocks = text.split_once("\"blocks\"").unwrap().1.split_once("\"start\"").unwrap().0;
        let mut seen = Vec::new();
        for b in blocks.split("\"middle\": [").skip(1) {
            let (at, rest) = b.split_once(']').unwrap();
            let at: Vec<i32> = at.split(',').map(|v| steps(v.trim().parse().unwrap())).collect();
            let is = rest.contains("\"houses\": true");
            assert_eq!(outline::holds(&r.areas[0].outline, [at[0], at[1]]), is, "{at:?}");
            seen.push(is);
        }
        assert_eq!(seen, [true, true, false]);
    }

    #[test]
    fn a_file_without_a_rule_is_right() {
        assert_eq!(Rules::of(&file("")).unwrap().areas, []);
    }

    #[test]
    fn every_fault_is_named() {
        let field = "(0.0, 0.0), (0.0, 2.0), (2.0, 2.0)";
        assert!(Rules::of(&area(field)).is_ok());
        for (text, what) in [
            ("(areas: [])".to_string(), "drawn_from"),
            ("(drawn_from: \"a test\")".to_string(), "areas"),
            (file("").replace("a test", ""), "drawn_from: what"),
            (area(field).replace("label", "way: 5, label"), "way"),
            (area(field).replace("houses_from_lidar", "houses_from_lidr"), "houses_from_lidr"),
            (area(field).replace("houses_from_lidar: true, ", ""), "houses_from_lidar"),
            (area(field).replace("label: \"a field\"", "label: \"a field\", label: \"another\""), "label"),
            (area(field).replace("true", "false"), "area 1 (a field): nothing is switched on"),
            (area(""), "area 1 (a field): an outline of 0 corners"),
            (area("(0.0, 0.0), (2.0, 2.0), (0.0, 2.0), (2.0, 0.0)"), "meets itself"),
            (area("(0.0, 0.0), (0.0, 2.0), (2.0, 2.0), (0.0, 0.0)"), "twice in turn"),
            (area("(0.0, 0.0), (0.0, 2.0), (200.0, 2.0)"), "no place on the earth"),
            (area("(0.0, 0.0), (0.0, 2.0), (inf, 2.0)"), "no place on the earth"),
            (area("(0.0, 0.0), (0.0, 2.0), (NaN, 2.0)"), "no place on the earth"),
        ] {
            let e = Rules::of(&text).unwrap_err();
            assert!(e.contains(what), "{what}: {e}\n{text}");
        }
        let two = file(&["(label: \"a\", houses_from_lidar: false, outline: [])"; 2].join(", "));
        assert!(Rules::of(&two).unwrap_err().starts_with("4 fault(s)"));
    }
}

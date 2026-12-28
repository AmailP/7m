//! The rules over the heights: what a run is told of a piece of ground beside its sources, by
//! coordinates (docs/superpowers/specs/2026-12-27-rule-files-design.md). Every fault in the text is
//! named.

use m7_cells::outline;
use m7_open_format::{paving, platform::Surface};
use serde::Deserialize;

/// A rule file as it is written. (A field left out, one that is not here and one given twice are
/// the parser's to refuse.)
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Written {
    drawn_from: String,
    areas: Vec<Place>,
    platforms: Vec<Deck>,
    paved: Vec<Paving>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Place {
    label: String,
    houses_from_lidar: bool,
    /// Latitude and longitude [deg].
    outline: Vec<(f64, f64)>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Deck {
    label: String,
    /// Its top over the sea, and how thick it is [m].
    top_m: f64,
    thick_m: f64,
    surface: String,
    /// Latitude and longitude [deg].
    outline: Vec<(f64, f64)>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Paving {
    label: String,
    surface: String,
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

/// A level platform that stands somewhere: no survey has it, it is said here alone.
#[derive(Clone, Debug, PartialEq)]
pub struct Platform {
    /// For the reader of the file.
    pub label: String,
    /// Its corners in turn.
    pub outline: Vec<outline::Corner>,
    /// Its top over the sea, and from there to its underside [cm].
    pub top: i32,
    pub thick: u32,
    pub surface: Surface,
}

/// A piece of ground that is paved, at the heights it was measured at. That it is paved is said here alone.
#[derive(Clone, Debug, PartialEq)]
pub struct Paved {
    /// For the reader of the file.
    pub label: String,
    /// Its corners in turn.
    pub outline: Vec<outline::Corner>,
    pub surface: paving::Surface,
}

/// The heights a top may have, from the lowest shore to the highest mountain, and how thick a platform
/// may be [m]: past them it is a slip of the pen.
const TOPS: std::ops::RangeInclusive<f64> = -450.0..=9000.0;
const THICK: std::ops::RangeInclusive<f64> = 0.1..=100.0;

/// A rule file over the heights.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Rules {
    /// What its lines and values were drawn from.
    pub drawn_from: String,
    pub areas: Vec<Area>,
    pub platforms: Vec<Platform>,
    pub paved: Vec<Paved>,
}

/// Degrees as whole steps of 1e-7 degree, a hundredth of a metre; far too large where it is none.
fn steps(v: f64) -> i32 {
    if v.is_finite() { (v * 1e7).round() as i32 } else { i32::MAX }
}

/// How far an outline reaches, north to south or east to west, the longer of them [m] (on a round earth: a
/// limit's measure, no survey's).
fn widest(ring: &[outline::Corner]) -> f64 {
    const DEGREE: f64 = 111_195.0;
    let of = |d: usize| ring.iter().fold([f64::MAX, f64::MIN], |b, p| [b[0].min(p[d] as f64 / 1e7), b[1].max(p[d] as f64 / 1e7)]);
    let ([s, n], [w, e]) = (of(0), of(1));
    ((n - s) * DEGREE).max((e - w) * DEGREE * (0.5 * (n + s)).to_radians().cos())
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
        let mut platforms = Vec::new();
        for (n, p) in w.platforms.into_iter().enumerate() {
            let name = format!("platform {} ({})", n + 1, p.label);
            let outline: Vec<outline::Corner> = p.outline.iter().map(|p| [steps(p.0), steps(p.1)]).collect();
            faults.extend(outline::fault(&outline).map(|f| format!("{name}: {f}")));
            if !TOPS.contains(&p.top_m) {
                faults.push(format!("{name}: its top at {} m over the sea", p.top_m));
            }
            if !THICK.contains(&p.thick_m) {
                faults.push(format!("{name}: {} m thick", p.thick_m));
            }
            let Some(surface) = Surface::ALL.into_iter().find(|s| s.name() == p.surface) else {
                faults.push(format!("{name}: a surface that is not known: {}", p.surface));
                continue;
            };
            let cm = |v: f64| (v * 100.0).round();
            platforms.push(Platform { label: p.label, outline, top: cm(p.top_m) as i32, thick: cm(p.thick_m) as u32, surface });
        }
        let mut paved = Vec::new();
        for (n, p) in w.paved.into_iter().enumerate() {
            let name = format!("paved ground {} ({})", n + 1, p.label);
            let outline: Vec<outline::Corner> = p.outline.iter().map(|p| [steps(p.0), steps(p.1)]).collect();
            faults.extend(outline::fault(&outline).map(|f| format!("{name}: {f}")));
            let wide = widest(&outline);
            if wide > paving::WIDEST {
                faults.push(format!("{name}: {wide:.0} m wide, {} at most", paving::WIDEST));
            }
            let Some(surface) = paving::Surface::ALL.into_iter().find(|s| s.name() == p.surface) else {
                faults.push(format!("{name}: a surface that is not known: {}", p.surface));
                continue;
            };
            paved.push(Paved { label: p.label, outline, surface });
        }
        if faults.is_empty() {
            Ok(Rules { drawn_from: w.drawn_from, areas, platforms, paved })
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
        format!("(drawn_from: \"a test\", areas: [{areas}], platforms: [], paved: [])")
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
    fn a_platform_is_read_and_its_faults_are_named() {
        let of = |fields: &str| Rules::of(&format!("(drawn_from: \"a test\", areas: [], platforms: [({fields})], paved: [])"));
        let good = "label: \"a deck\", top_m: 90.0, thick_m: 4.0, surface: \"concrete\", outline: [(0.0, 0.0), (0.0, 0.01), (0.01, 0.01)]";
        let deck = Platform { label: "a deck".into(), outline: vec![[0, 0], [0, 100_000], [100_000, 100_000]], top: 9000, thick: 400, surface: Surface::Concrete };
        assert_eq!(of(good).unwrap().platforms, [deck]);
        for (was, is, what) in [
            ("90.0", "90000.0", "its top at 90000 m"),
            ("90.0", "NaN", "its top at NaN m"),
            ("4.0", "0.0", "0 m thick"),
            ("concrete", "chocolate", "not known: chocolate"),
            ("(0.0, 0.01), ", "", "an outline of 2 corners"),
            ("thick_m: 4.0, ", "", "thick_m"),
            ("label", "legs: 4, label", "legs"),
        ] {
            let e = of(&good.replace(was, is)).unwrap_err();
            assert!(e.contains(what), "{what}: {e}");
        }
    }

    #[test]
    fn paved_ground_is_read_and_its_faults_are_named() {
        let of = |fields: &str| Rules::of(&format!("(drawn_from: \"a test\", areas: [], platforms: [], paved: [({fields})])"));
        let good = "label: \"a yard\", surface: \"setts\", outline: [(0.0, 0.0), (0.0, 0.001), (0.001, 0.001)]";
        let yard = Paved { label: "a yard".into(), outline: vec![[0, 0], [0, 10_000], [10_000, 10_000]], surface: paving::Surface::Setts };
        assert_eq!(of(good).unwrap().paved, [yard]);
        for (was, is, what) in [
            ("setts", "chocolate", "paved ground 1 (a yard): a surface that is not known: chocolate"),
            ("(0.0, 0.001), ", "", "an outline of 2 corners"),
            ("(0.001, 0.001)", "(0.01, 0.001)", "1112 m wide, 250 at most"),
            ("surface: \"setts\", ", "", "surface"),
            ("label", "top_m: 4.0, label", "top_m"),
        ] {
            let e = of(&good.replace(was, is)).unwrap_err();
            assert!(e.contains(what), "{what}: {e}");
        }
        assert!(Rules::of("(drawn_from: \"a test\", areas: [], platforms: [])").unwrap_err().contains("paved"));
    }

    #[test]
    fn every_fault_is_named() {
        let field = "(0.0, 0.0), (0.0, 2.0), (2.0, 2.0)";
        assert!(Rules::of(&area(field)).is_ok());
        for (text, what) in [
            ("(areas: [], platforms: [], paved: [])".to_string(), "drawn_from"),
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

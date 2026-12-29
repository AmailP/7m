//! The rules over the heights: what a run is told of a piece of ground beside its sources, by
//! coordinates (docs/superpowers/specs/2026-12-27-rule-files-design.md). Every fault in the text is
//! named.

use m7_cells::outline;
use m7_open_format::platform::Surface;
use serde::Deserialize;

/// A rule file as it is written. (A field left out, one that is not here and one given twice are
/// the parser's to refuse; [`Survey`]'s have defaults.)
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Written {
    drawn_from: String,
    areas: Vec<Place>,
    platforms: Vec<Deck>,
    #[serde(default)]
    surveyed: Survey,
}

/// How ground is made from a surveyed map and the coarse model (`survey.rs`), everywhere. What a rule
/// file leaves out is as here.
///
/// The defaults were chosen by measuring on 12 square km of hilly coast whose ground a lidar has too
/// (`docs/real-roads.md`, "Ground from a surveyed map", says where): a map 1:10,000 with contours every 10 m,
/// over a coarse model of posts 30 m apart. Each says what it was compared with; the errors are heights
/// less the lidar's.
#[derive(Clone, Copy, Debug, Deserialize, PartialEq)]
#[serde(default, deny_unknown_fields)]
pub struct Survey {
    /// A height of a line or a point farther than this from the ground the contours alone make is a slip
    /// of the map's, or on a bridge the map does not say, and is left out [m]. (One step of that map's
    /// contours. With every height kept the worst error was 42 m, so 19 m.)
    pub wrong_m: f64,
    /// Heights this near a bridge are the bridge's [m]. (Not compared: a road's half width and a node.)
    pub bridge_m: f64,
    /// The coarse model is moved onto the map's heights: in full as far as the first from the nearest one,
    /// less and less to the second, past which no ground is made [m]. (Not compared: 95 % of that ground
    /// lies within 30 m of a height.)
    pub full_m: f64,
    pub gone_m: f64,
    /// The share of that move on open ground; it is whole on what was built (roads, paths, walls,
    /// houses). (95 % within 3.6 m, where the whole move everywhere gave 4.2 m, none 4.2 m.)
    pub open_share: f64,
    /// As far as the first from what was built the move is whole, from the second on ground is open [m].
    /// (Not compared.)
    pub built_m: f64,
    pub open_m: f64,
    /// Beside measured ground the made one starts at the measured height, and is its own after this [m].
    /// (Compared on two tiles of the lidar cut away, half of the first 100 m within: 0.94 m; with 1 m 1.11, 30 m
    /// 1.00, 100 m 0.89, 200 m 0.85 m. Wider gains little and goes farther from the map's own heights.)
    pub blend_m: f64,
}

impl Default for Survey {
    fn default() -> Survey {
        Survey { wrong_m: 10.0, bridge_m: 6.0, full_m: 30.0, gone_m: 90.0, open_share: 0.5, built_m: 10.0, open_m: 60.0, blend_m: 60.0 }
    }
}

impl Survey {
    /// The farthest one of them may reach [m] (chosen: past it the ground is the coarse model's).
    const FAR: f64 = 1000.0;

    fn faults(&self) -> Vec<String> {
        let metres = [("wrong_m", self.wrong_m), ("bridge_m", self.bridge_m), ("full_m", self.full_m), ("gone_m", self.gone_m), ("built_m", self.built_m), ("open_m", self.open_m), ("blend_m", self.blend_m)];
        let mut out: Vec<String> = metres.iter().filter(|m| !(0.0..=Survey::FAR).contains(&m.1)).map(|m| format!("surveyed: {}: {} m", m.0, m.1)).collect();
        if !(0.0..=1.0).contains(&self.open_share) {
            out.push(format!("surveyed: open_share: {}: a share is from 0 to 1", self.open_share));
        }
        for (a, b, near, far) in [("full_m", "gone_m", self.full_m, self.gone_m), ("built_m", "open_m", self.built_m, self.open_m)] {
            if near >= far {
                out.push(format!("surveyed: {a} is {near} m, not less than {b}, {far} m"));
            }
        }
        out
    }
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
    pub surveyed: Survey,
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
        faults.extend(w.surveyed.faults());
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
        if faults.is_empty() {
            Ok(Rules { drawn_from: w.drawn_from, areas, platforms, surveyed: w.surveyed })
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
        format!("(drawn_from: \"a test\", areas: [{areas}], platforms: [])")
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
        let of = |fields: &str| Rules::of(&format!("(drawn_from: \"a test\", areas: [], platforms: [({fields})])"));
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
    fn what_a_file_leaves_out_of_the_made_ground_is_the_default() {
        let of = |t: &str| Rules::of(&format!("(drawn_from: \"a test\", areas: [], platforms: [], surveyed: ({t}))"));
        assert_eq!(Rules::of(&file("")).unwrap().surveyed, Survey::default());
        assert_eq!(of("blend_m: 80.0").unwrap().surveyed, Survey { blend_m: 80.0, ..Survey::default() });
        for (text, what) in [("blend: 80.0", "blend"), ("wrong_m: -1.0", "wrong_m: -1 m"), ("gone_m: NaN", "gone_m"), ("gone_m: 5000.0", "gone_m: 5000 m"), ("open_share: 1.5", "from 0 to 1"), ("full_m: 90.0", "not less than gone_m"), ("built_m: 70.0", "not less than open_m")] {
            let e = of(text).unwrap_err();
            assert!(e.contains(what), "{what}: {e}");
        }
    }

    #[test]
    fn every_fault_is_named() {
        let field = "(0.0, 0.0), (0.0, 2.0), (2.0, 2.0)";
        assert!(Rules::of(&area(field)).is_ok());
        for (text, what) in [
            ("(areas: [], platforms: [])".to_string(), "drawn_from"),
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

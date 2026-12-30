//! Which trees grow where, as files of ours say it (docs/superpowers/specs/2026-12-28-overrides-design.md, "Tree
//! rules"). `trees.ron` ([`of`]) gives areas shares of the kinds of tree: an area has a say in the tops alone that the
//! join would give a kind by chance, and what its shares leave keeps the default's odds, which are the code's
//! (`join`). A list ([`list`]) gives the trees of a place one by one, in the place of those the lidar shows in an
//! outline (`placed::Trees`). Every fault is named, and of a file with one nothing is taken.

use crate::format::tree_kind;
use crate::join::HIGHEST;
use crate::placed::{all, area_fault, steps, Pairs, DRAWN_FROM};
use serde::Deserialize;

/// Which tops an area has a say in, of those that are not low.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Deserialize)]
pub enum On {
    /// Those in woods.
    #[default]
    Woods,
    /// All of them, whatever the map calls the ground.
    Any,
}

/// The shares of the kinds of tree in an outline.
#[derive(Clone, Debug, PartialEq)]
pub struct Area {
    pub label: String,
    /// Kinds and their shares, of 1, by the kinds' numbers. (What they leave of 1 is the default's.)
    pub shares: Vec<(u8, f64)>,
    /// Kinds that do not grow higher there than this [m].
    pub to: Vec<(u8, f64)>,
    pub on: On,
    /// Corners in turn, latitude and longitude [deg].
    pub outline: Vec<[f64; 2]>,
}

/// What `trees.ron` says.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Rules {
    pub areas: Vec<Area>,
}

/// A tree of a list.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Listed {
    /// Latitude and longitude [deg].
    pub at: [f64; 2],
    /// [m]
    pub height: f64,
    pub kind: u8,
}

/// The most trees of a list. (Our choice: the rock of Arco's castle has 1,602.)
pub const LIST_MOST: usize = 20_000;

/// How high a listed tree may be [m]. (Our choice: the tallest tree there is is some 116 m; one over this is a digit too
/// many, or feet.)
const TALLEST: f64 = 120.0;
/// A share reaches the tops over this [m]; lower ones are scrub. (The same figure as in the baker's `m7_open::canopy`, which
/// tells the two apart.)
const TALL: f64 = 3.0;
/// So many of a list's faults are told, with how many there are.
const TOLD: usize = 20;

/// The rules as they are written.
#[derive(Deserialize)]
#[serde(deny_unknown_fields, rename = "Rules")]
struct Written {
    #[serde(default)]
    drawn_from: String,
    #[serde(default)]
    areas: Vec<WrittenArea>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields, rename = "Area")]
struct WrittenArea {
    label: String,
    /// In percent.
    #[serde(default)]
    kinds: Pairs<f64>,
    /// The greatest height of a kind that has a share [m].
    #[serde(default)]
    to_m: Pairs<f64>,
    #[serde(default)]
    on: On,
    outline: Vec<[f64; 2]>,
}

/// The kinds that take no share: low tops are scrub whatever an area says, the orchards' rows are the map's, and reeds
/// and broom are no trees, while a share reaches tops of 3 to 22 m. (Reeds and broom come from lists.)
const NO_SHARE: [&str; 4] = ["scrub", "orchard", "reeds", "broom"];

impl WrittenArea {
    fn checked(self, name: &str) -> (Area, Vec<String>) {
        let (mut shares, mut faults) = (Vec::new(), Vec::new());
        if self.kinds.0.is_empty() {
            faults.push("no kinds".to_string());
        }
        for (key, percent) in &self.kinds.0 {
            let kind = tree_kind(key);
            if kind.is_none() {
                faults.push(format!("{key:?} is no kind of tree"));
            }
            if NO_SHARE.contains(&key.as_str()) {
                faults.push(format!("{key:?} takes no share"));
            }
            if !(0.0..=100.0).contains(percent) {
                faults.push(format!("{key:?}: a share of {percent}, not between 0 and 100"));
            }
            if shares.iter().any(|(k, _)| Some(*k) == kind) {
                faults.push(format!("{key:?} twice"));
            }
            shares.extend(kind.map(|k| (k, percent / 100.0)));
        }
        let sum: f64 = self.kinds.0.iter().map(|k| k.1).sum();
        if sum > 100.0 + 1e-6 && self.kinds.0.iter().all(|k| k.1 <= 100.0) {
            faults.push(format!("{sum} percent together, at most 100"));
        }
        let mut to: Vec<(u8, f64)> = Vec::new();
        for (key, m) in &self.to_m.0 {
            let kind = tree_kind(key);
            if kind.is_none() {
                faults.push(format!("to_m: {key:?} is no kind of tree"));
            } else if !shares.iter().any(|(k, share)| Some(*k) == kind && *share > 0.0) {
                faults.push(format!("to_m: {key:?} has no share"));
            }
            if !(*m > TALL && *m <= HIGHEST) {
                faults.push(format!("to_m: {key:?} up to {m} m, not over {TALL} and at most {HIGHEST}"));
            }
            if to.iter().any(|(k, _)| Some(*k) == kind) {
                faults.push(format!("to_m: {key:?} twice"));
            }
            to.extend(kind.map(|k| (k, *m)));
        }
        faults.extend(area_fault(&self.outline).map(|f| format!("its outline: {f}")));
        shares.sort_by_key(|s| s.0);
        (Area { label: self.label, shares, to, on: self.on, outline: self.outline }, faults.into_iter().map(|f| format!("{name}: {f}")).collect())
    }
}

/// What `trees.ron` says, or every fault in it, each with its area. (What the parser refuses is named alone, with its line.)
pub fn of(text: &str) -> Result<Rules, String> {
    let w: Written = ron::from_str(text).map_err(|e| e.to_string())?;
    let mut faults = Vec::new();
    if w.drawn_from.trim().is_empty() {
        faults.push(DRAWN_FROM.to_string());
    }
    let mut areas = Vec::new();
    for (n, a) in w.areas.into_iter().enumerate() {
        let name = format!("area {} ({})", n + 1, a.label);
        let (area, wrong) = a.checked(&name);
        areas.push(area);
        faults.extend(wrong);
    }
    all(faults).map(|()| Rules { areas })
}

/// The trees of a list, or its faults, each with its line. It is tab-separated: a line that begins with `#` is a
/// comment, the first other one names the four columns.
pub fn list(text: &str) -> Result<Vec<Listed>, String> {
    const HEAD: [&str; 4] = ["lat", "lon", "height", "kind"];
    let mut lines = text.lines().enumerate().filter(|(_, l)| !l.starts_with('#') && !l.trim().is_empty());
    let head = lines.next().map(|(_, l)| l.split('\t').collect::<Vec<_>>());
    if head.as_deref() != Some(&HEAD) {
        return Err(format!("its first line is not the four names, with tabs between: {}", HEAD.join(" ")));
    }
    let (mut trees, mut faults, mut wrong) = (Vec::new(), Vec::new(), 0);
    for (n, line) in lines {
        match listed(line) {
            Ok(t) => trees.push(t),
            Err(e) => {
                wrong += 1;
                if faults.len() < TOLD {
                    faults.push(format!("line {}: {e}", n + 1));
                }
            }
        }
    }
    if trees.len() + wrong > LIST_MOST {
        return Err(format!("{} trees, at most {LIST_MOST}", trees.len() + wrong));
    }
    if wrong > 0 {
        return Err(format!("{wrong} fault(s), nothing taken\n  {}", faults.join("\n  ")));
    }
    Ok(trees)
}

fn listed(line: &str) -> Result<Listed, String> {
    let words: Vec<&str> = line.split('\t').collect();
    let [lat, lon, height, kind] = words[..] else {
        return Err(format!("{} columns, not 4", words.len()));
    };
    let number = |w: &str| w.parse::<f64>().unwrap_or(f64::NAN);
    let at = [number(lat), number(lon)];
    if !m7_cells::outline::on_earth(steps(at)) {
        return Err(format!("no place on the earth: {lat}, {lon}"));
    }
    let up = number(height);
    if !(up > 0.0 && up <= TALLEST) {
        return Err(format!("{height:?} is no height of a tree"));
    }
    let kind = tree_kind(kind).ok_or_else(|| format!("{kind:?} is no kind of tree"))?;
    Ok(Listed { at, height: up, kind })
}

#[cfg(test)]
mod tests {
    use super::*;

    const RING: &str = "[(38.10, 13.90), (38.10, 14.40), (37.90, 14.40), (37.90, 13.90)]";

    fn area(kinds: &str, more: &str) -> String {
        format!("(label: \"the hills\", kinds: {kinds}, {more} outline: {RING})")
    }

    fn rules(areas: &str) -> Result<Rules, String> {
        of(&format!("(drawn_from: \"Our own choice.\", areas: [{areas}])"))
    }

    /// The example of the design note, and the other word for the ground.
    #[test]
    fn the_rules_of_two_areas_read() {
        let r = of(r#"(
            drawn_from: "Our own choice of how a place should look. No figure is a survey's.",
            areas: [
                (label: "the hills of the coast", kinds: { "cypress": 1 }, outline: [(38.10, 13.90), (38.10, 14.40), (37.90, 14.40), (37.90, 13.90)]),
                (
                    label: "the castle rock and the slopes round it",
                    kinds: { "palm": 2.5, "cypress": 30, "round": 10 },
                    on: Any,
                    outline: [(45.9195, 10.8840), (45.9245, 10.8840), (45.9245, 10.8910), (45.9195, 10.8910)],
                ),
            ],
        )"#)
        .unwrap();
        assert_eq!((r.areas[0].label.as_str(), r.areas[0].on), ("the hills of the coast", On::Woods));
        assert_eq!(r.areas[0].shares, [(2, 0.01)]);
        assert_eq!(r.areas[1].on, On::Any);
        assert_eq!(r.areas[1].shares, [(0, 0.10), (2, 0.30), (8, 0.025)]);
        assert_eq!(r.areas[1].outline[2], [45.9245, 10.8910]);
        assert_eq!(of("(drawn_from: \"Nothing yet.\", areas: [])").unwrap(), Rules::default());
    }

    #[test]
    fn every_fault_of_the_rules_is_named() {
        for (kinds, more, what) in [
            ("{ \"oak\": 5 }", "", "\"oak\" is no kind of tree"),
            ("{ \"scrub\": 5 }", "", "\"scrub\" takes no share"),
            ("{ \"orchard\": 5 }", "", "\"orchard\" takes no share"),
            ("{ \"reeds\": 5 }", "", "\"reeds\" takes no share"),
            ("{ \"broom\": 5 }", "", "\"broom\" takes no share"),
            ("{ \"olive\": -1 }", "", "a share of -1"),
            ("{ \"olive\": 101 }", "", "a share of 101"),
            ("{ \"olive\": 60, \"cypress\": 50 }", "", "110 percent together"),
            ("{ \"olive\": 5, \"olive\": 6 }", "", "\"olive\" twice"),
            ("{}", "", "no kinds"),
        ] {
            let e = rules(&area(kinds, more)).unwrap_err();
            assert!(e.contains("area 1 (the hills): ") && e.contains(what), "{what}: {e}");
        }
        for (to, what) in [
            ("\"olive\": 3", "\"olive\" up to 3 m, not over 3 and at most 22"),
            ("\"olive\": 22.1", "\"olive\" up to 22.1 m"),
            ("\"olive\": NaN", "\"olive\" up to NaN m"),
            ("\"olive\": 6, \"olive\": 7", "\"olive\" twice"),
            ("\"cypress\": 6", "\"cypress\" has no share"),
            ("\"palm\": 6", "\"palm\" has no share"),
            ("\"oak\": 6", "\"oak\" is no kind of tree"),
        ] {
            let e = rules(&area("{ \"olive\": 5, \"palm\": 0 }", &format!("to_m: {{ {to} }},"))).unwrap_err();
            assert!(e.contains("area 1 (the hills): to_m: ") && e.contains(what), "{to}: {e}");
        }
        for (ring, what) in [
            ("[(38.1, 13.9), (38.1, 14.4)]", "corners"),
            ("[(38.1, 13.9), (37.9, 14.4), (38.1, 14.4), (37.9, 13.9)]", "meets itself"),
            ("[(10.0, 10.0), (10.0, 80.0), (20.0, 80.0)]", "70 degrees"),
        ] {
            let e = rules(&format!("(label: \"the hills\", kinds: {{ \"olive\": 5 }}, outline: {ring})")).unwrap_err();
            assert!(e.contains("area 1 (the hills): its outline: ") && e.contains(what), "{what}: {e}");
        }
        // Two faults in two areas are both told, and a field it does not know is one.
        let e = rules(&[area("{ \"oak\": 5 }", ""), area("{ \"olive\": 101 }", "")].join(",")).unwrap_err();
        assert!(e.contains("area 1 (the hills)") && e.contains("area 2 (the hills)"), "{e}");
        assert!(rules(&area("{ \"olive\": 5 }", "share: 3,")).unwrap_err().contains("share"));
        assert!(rules(&area("{ \"olive\": 5 }", "on: Rocks,")).unwrap_err().contains("Rocks"));
        assert!(of("(areas: [])").unwrap_err().contains("drawn_from"));
        assert!(of("(drawn_from: \" \", areas: [])").unwrap_err().contains("drawn_from"));
    }

    /// Up to which height a kind grows there; without a word as high as any tree.
    #[test]
    fn a_kind_may_have_a_greatest_height() {
        let to = |more: &str| rules(&area("{ \"olive\": 85, \"cypress\": 5 }", more)).unwrap().areas[0].to.clone();
        assert_eq!(to(""), []);
        assert_eq!(to("to_m: { \"olive\": 6.5 },"), [(6, 6.5)]);
        assert_eq!(to("to_m: { \"olive\": 6.5, \"cypress\": 22 },"), [(6, 6.5), (2, 22.0)]);
    }

    /// Shares that make 100 with the last bits a sum of tenths has.
    #[test]
    fn shares_may_make_a_hundred() {
        let r = rules(&area("{ \"olive\": 33.4, \"cypress\": 33.3, \"round\": 33.3 }", "")).unwrap();
        assert!((r.areas[0].shares.iter().map(|s| s.1).sum::<f64>() - 1.0).abs() < 1e-12);
    }

    #[test]
    fn the_list_of_arcos_rock_reads() {
        let path = concat!(env!("CARGO_MANIFEST_DIR"), "/../../assets/overrides/open/arco-castle.trees.tsv");
        let all = list(&std::fs::read_to_string(path).unwrap()).unwrap();
        let of = |kind: &str| all.iter().filter(|t| Some(t.kind) == tree_kind(kind)).count();
        assert_eq!((all.len(), of("olive"), of("cypress"), of("round")), (1602, 931, 92, 579));
        assert_eq!(all[0], Listed { at: [45.920601, 10.885484], height: 5.2, kind: 6 });
    }

    #[test]
    fn every_fault_of_a_list_is_named_with_its_line() {
        const HEAD: &str = "# a list\nlat\tlon\theight\tkind\n";
        let tree = "45.92\t10.88\t5.2\tolive";
        assert_eq!(list(&format!("{HEAD}{tree}\n# a word between\n\n{tree}\r\n")).unwrap().len(), 2);
        for (line, what) in [
            ("45.92\t10.88\t5.2", "columns, not 4"),
            ("45.92\t10.88\t5.2\tolive\tx", "columns, not 4"),
            ("45.92\t10.88\ttall\tolive", "\"tall\" is no height"),
            ("45.92\t10.88\tNaN\tolive", "\"NaN\" is no height"),
            ("45.92\t10.88\t0\tolive", "\"0\" is no height"),
            ("45.92\t10.88\t130\tolive", "\"130\" is no height"),
            ("145.92\t10.88\t5.2\tolive", "no place on the earth"),
            ("here\t10.88\t5.2\tolive", "no place on the earth"),
            ("45.92\t10.88\t5.2\toak", "\"oak\" is no kind of tree"),
        ] {
            let e = list(&format!("{HEAD}{tree}\n{line}\n")).unwrap_err();
            assert!(e.contains("line 4: ") && e.contains(what), "{what}: {e}");
        }
        for text in ["", "# nothing\n", "lon\tlat\theight\tkind\n", tree] {
            assert!(list(text).unwrap_err().contains("lat lon height kind"), "{text:?}");
        }
        let many = |n: usize| format!("{HEAD}{}", format!("{tree}\n").repeat(n));
        assert_eq!(list(&many(20_000)).unwrap().len(), LIST_MOST);
        assert!(list(&many(20_001)).unwrap_err().contains("20001 trees, at most 20000"));
        // Of many faults the first are told, and how many there are.
        let e = list(&format!("{HEAD}{}", "x\n".repeat(500))).unwrap_err();
        assert!(e.contains("500 fault(s)") && e.lines().count() < 30, "{e}");
    }
}

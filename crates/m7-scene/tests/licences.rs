//! The licence files of the scene bricks' two sets (`packaging/world/v12/`, written beside
//! the bricks by the two bakers) credit every source `SCENE-LICENCE.md` names whose content is in
//! that set. Which set holds content of a source is written by hand below, and a source that
//! `SCENE-LICENCE.md` itself does not name is not seen here.

/// (how the source's entry in `SCENE-LICENCE.md` begins, what its credit must say, whether
/// the map set holds content of it, whether the heights set does). No source is in both.
const SOURCES: &[(&str, &[&str], bool, bool)] = &[
    (
        "The map:",
        &[
            "OpenStreetMap contributors",
            "ODbL",
            "https://www.openstreetmap.org/copyright",
        ],
        true,
        false,
    ),
    (
        "The ground of the coast road (lidar):",
        &[
            "Ministero dell'Ambiente e della Sicurezza Energetica",
            "Geoportale Nazionale",
            "Piano Straordinario di Telerilevamento",
            "lidar",
            "CC BY 4.0",
            "https://gn.mase.gov.it",
            "Modified:",
        ],
        false,
        true,
    ),
    (
        "The ground of the Busa (lidar):",
        &[
            "Provincia Autonoma di Trento",
            "LiDAR PAT 2014 / 2018",
            "Servizio Geologico",
            "CC BY 4.0",
            "https://siat.provincia.tn.it/geonetwork/",
            "Modified:",
        ],
        false,
        true,
    ),
    (
        "The outlines of houses in `open/`, on the coast:",
        &[
            "Regione Siciliana - SITR",
            "Carta Tecnica Regionale 1:10.000, 2012-2013",
            "CC BY 4.0",
            "https://www.sitr.regione.sicilia.it",
            "Modified:",
        ],
        false,
        true,
    ),
    (
        "The ground far round and in the holes of the lidar:",
        &[
            "produced using Copernicus WorldDEM-30",
            "DLR e.V. 2010-2014",
            "Airbus Defence and Space GmbH 2014-2018 provided under COPERNICUS by the European Union and ESA; all rights reserved.",
            "do not incur any liability for any use of the Copernicus WorldDEM-30.",
            "Modified:",
        ],
        false,
        true,
    ),
    (
        "The ground of the hill of Tusa, where there is no lidar:",
        &[
            "Carta Tecnica Regionale 1:10.000",
            "Regione Siciliana - SITR",
            "CC BY 4.0",
            "https://www.sitr.regione.sicilia.it",
            "Modified:",
        ],
        false,
        true,
    ),
];

/// `text` on one line, without Markdown's bold and link marks.
fn plain(text: &str) -> String {
    text.replace("**", "")
        .replace(['<', '>'], "")
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
}

/// The entries of a list of sources: each from its mark (`-`, `*` or `+`, indented or not) to
/// the next, or to a blank line. A text without a list, of one source, is one entry.
fn entries(text: &str) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    let mut open = false;
    for line in text.lines() {
        let mark = |m| line.trim_start().strip_prefix(m);
        if let Some(first) = mark("- ").or_else(|| mark("* ")).or_else(|| mark("+ ")) {
            out.push(first.to_string());
            open = true;
        } else if line.trim().is_empty() {
            open = false;
        } else if open {
            let last = out.last_mut().unwrap();
            last.push(' ');
            last.push_str(line);
        }
    }
    if out.is_empty() {
        out.push(text.into());
    }
    out.iter().map(|e| plain(e)).collect()
}

/// What of `credit` no single entry of `entries` says in full: the entry nearest to it.
fn missing<'a>(entries: &[String], credit: &[&'a str]) -> Vec<&'a str> {
    entries
        .iter()
        .map(|e| {
            credit
                .iter()
                .copied()
                .filter(|c| !e.contains(c))
                .collect::<Vec<_>>()
        })
        .min_by_key(|m| m.len())
        .unwrap_or_else(|| credit.to_vec())
}

#[test]
fn each_set_credits_every_source_in_it() {
    let root = concat!(env!("CARGO_MANIFEST_DIR"), "/../../");
    let read = |p: &str| {
        std::fs::read_to_string(format!("{root}{p}")).unwrap_or_else(|e| panic!("{p}: {e}"))
    };
    let named = read("SCENE-LICENCE.md");
    let named = named
        .split("## Sources and credits")
        .nth(1)
        .expect("the list of sources")
        .split("\n## ")
        .next()
        .unwrap();
    let named = entries(named);
    let sets = [("LICENCE-osm.txt", 0), ("LICENCE-open.txt", 1)]
        .map(|(f, k)| (f, k, entries(&read(&format!("packaging/world/v12/{f}")))));

    let mut faults = Vec::new();
    for e in &named {
        if !SOURCES.iter().any(|s| e.starts_with(&plain(s.0))) {
            faults.push(format!("SCENE-LICENCE.md names a source this test does not know (say which sets hold it): {e}"));
        }
    }
    for &(begins, credit, osm, open) in SOURCES {
        let of: Vec<&String> = named.iter().filter(|e| e.starts_with(&plain(begins))).collect();
        if of.len() > 1 {
            faults.push(format!("SCENE-LICENCE.md has {} entries of: {begins}", of.len()));
        }
        let Some(&e) = of.first() else {
            faults.push(format!("SCENE-LICENCE.md no longer names: {begins}"));
            continue;
        };
        let lacks = missing(std::slice::from_ref(e), credit);
        if !lacks.is_empty() {
            faults.push(format!("SCENE-LICENCE.md, {begins} lacks {lacks:?}"));
        }
        for (file, k, entries) in &sets {
            let lacks = missing(entries, credit);
            if [osm, open][*k] && !lacks.is_empty() {
                faults.push(format!("{file} does not credit {begins} lacks {lacks:?}"));
            }
        }
    }
    assert!(faults.is_empty(), "{}", faults.join("\n"));
}

/// The files of `assets/overrides/open/` were read in these two surveys and in the maps below: whoever has the folder has
/// their credits, after the text every set's begins with. (Which survey a file was read in is said in
/// `models/LICENCE.md`; a new survey or map is added here by hand.)
#[test]
fn the_overrides_credit_the_surveys_they_were_read_in() {
    let path = concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../assets/overrides/LICENCE.txt"
    );
    let text = std::fs::read_to_string(path).unwrap_or_else(|e| panic!("{path}: {e}"));
    let credits = text
        .strip_prefix(m7_scene::overrides::LICENCE)
        .expect("it begins with packaging/world/v12/LICENCE-overrides.txt");
    let entries = entries(credits);
    for survey in ["The ground of the coast road", "The ground of the Busa"] {
        let (_, credit, ..) = SOURCES.iter().find(|s| s.0.starts_with(survey)).unwrap();
        let lacks = missing(&entries, credit);
        assert!(lacks.is_empty(), "{survey}: lacks {lacks:?}");
    }
    for map in ["Carta Tecnica Regionale 1:10.000, 2012-2013", "Carta Tecnica 1:2000"] {
        let credit = ["Regione Siciliana - SITR", map, "CC BY 4.0", "https://www.sitr.regione.sicilia.it", "Modified:"];
        let lacks = missing(&entries, &credit);
        assert!(lacks.is_empty(), "{map}: lacks {lacks:?}");
    }
}

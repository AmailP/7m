//! The licence files of the scene bricks' two sets (`packaging/world/v11/`, written beside
//! the bricks by the bake) credit every source `SCENE-LICENCE.md` names whose content is in
//! that set. Which set holds content of a source is written by hand below, and a source that
//! `SCENE-LICENCE.md` itself does not name is not seen here.

/// (how the source's entry in `SCENE-LICENCE.md` begins, what its credit must say, whether
/// the map set holds content of it, whether the heights set does)
///
/// The map set holds the heights of the roads, of buildings and trees, and the carving: all
/// are made from the elevation data, so those sources are in it too.
const SOURCES: &[(&str, &[&str], bool, bool)] = &[
    (
        "Roads, railway, coastline, lakes, buildings, land cover:",
        &[
            "OpenStreetMap contributors",
            "ODbL",
            "https://www.openstreetmap.org/copyright",
        ],
        true,
        false,
    ),
    (
        "Terrain, `tusa-cefalu`:",
        &[
            "Ministero dell'Ambiente e della Sicurezza Energetica",
            "Geoportale Nazionale",
            "Piano Straordinario di Telerilevamento",
            "lidar",
            "CC BY 4.0",
            "https://gn.mase.gov.it",
            "Modified:",
        ],
        true,
        true,
    ),
    (
        "Terrain, `busa`:",
        &[
            "Provincia Autonoma di Trento, LiDAR PAT 2014 / 2018",
            "Servizio Geologico",
            "CC BY 4.0",
            "https://siat.provincia.tn.it/geonetwork/",
            "Modified:",
        ],
        true,
        true,
    ),
    (
        "Terrain, Etna (the world area `etna`):",
        &[
            "TINITALY 1.1",
            "INGV",
            "CC BY 4.0",
            "Tarquini S., Isola I., Favalli M., Battistini A., Dotta G. (2023)",
            "https://doi.org/10.13127/tinitaly/1.1",
            "Modified:",
        ],
        true,
        true,
    ),
    // (Credited for the scene as a whole; the map set's file names the map.)
    (
        "Road widths and ground types, `tusa-cefalu`:",
        &[
            "AGEA orthophotos of 2019",
            "Regione Siciliana",
            "https://map.sitr.regione.sicilia.it",
            "No part of the pictures is in",
        ],
        false,
        false,
    ),
    (
        "Panorama and lidar hole filling:",
        &[
            "produced using Copernicus WorldDEM-30",
            "DLR e.V. 2010-2014",
            "Airbus Defence and Space GmbH 2014-2018 provided under COPERNICUS by the European Union and ESA; all rights reserved.",
            "do not incur any liability for any use of the Copernicus WorldDEM-30.",
            "Modified:",
        ],
        true,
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
/// the next, or to a blank line.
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
        .map(|(f, k)| (f, k, entries(&read(&format!("packaging/world/v11/{f}")))));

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

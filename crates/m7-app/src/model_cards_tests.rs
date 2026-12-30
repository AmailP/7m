//! Every model has a card, the list under its README's title, and its finished file says inside
//! itself what the card says, its key and the fingerprint of its sources ("Card" and "Identity" in
//! `models/README.md`). `models/shared/identity.py` writes them; this reads them on its own.

use crate::model_files::tests::sha256;
use std::path::PathBuf;

const PROVINCE: &str =
    "Provincia Autonoma di Trento, LiDAR PAT 2014 / 2018 (Servizio Geologico), under CC BY 4.0";
const MINISTRY: &str = "Ministero dell'Ambiente e della Sicurezza Energetica — Geoportale \
    Nazionale, Piano Straordinario di Telerilevamento (lidar), CC BY 4.0, https://gn.mase.gov.it";
const PHOTO: &str = "Ortofoto AGEA 2019; AGEA; Regione Siciliana - S.I.T.R. (Sistema Informativo \
    Territoriale Regionale), https://map.sitr.regione.sicilia.it";
const MAP_10: &str =
    "Regione Siciliana - SITR, Carta Tecnica Regionale 1:10.000, 2012-2013, CC BY 4.0, https://www.sitr.regione.sicilia.it";
const MAP_2: &str =
    "Regione Siciliana - SITR, Carta Tecnica 1:2000, CC BY 4.0, https://www.sitr.regione.sicilia.it";

/// The models that owe a credit, and to whom. Every other one owes none.
const OWED: [(&str, &[&str]); 9] = [
    ("arco-castle", &[PROVINCE]),
    ("tusa-castle", &[MINISTRY, PHOTO]),
    ("selichente-tower", &[MINISTRY]),
    ("lampare-restaurant", &[MINISTRY, PHOTO]),
    ("open-canopy", &[PHOTO]),
    ("steel-pyramid", &[MINISTRY, PHOTO]),
    ("club-block", &[MAP_2, MINISTRY]),
    ("selichente-yard", &[MINISTRY, MAP_10, PHOTO]),
    ("riverbed-sculpture", &[MINISTRY]),
];

const FAMILIES: [&str; 4] = ["cars", "people", "trees", "landmarks"];

/// Built from their sources but not kept: the game does not have these cars yet.
const NOT_KEPT: [&str; 2] = ["zeppa", "scatoletta"];

fn root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..")
}

fn text(path: &str) -> String {
    std::fs::read_to_string(root().join(path)).unwrap_or_else(|e| panic!("{path}: {e}"))
}

struct Card {
    /// From the repository's root: `models/<family>/<key>`.
    folder: String,
    family: &'static str,
    key: String,
    /// Its lines as they stand.
    lines: String,
    licence: String,
    group: String,
    credits: Vec<String>,
}

impl Card {
    fn read(family: &'static str, key: &str) -> Card {
        let folder = format!("models/{family}/{key}");
        let readme = text(&format!("{folder}/README.md"));
        let mut under = readme.lines().skip(1);
        assert_eq!(
            under.next(),
            Some(""),
            "{folder}: a blank line under the title"
        );
        let lines: Vec<&str> = under.take_while(|l| !l.is_empty()).collect();
        let said: Vec<(&str, &str)> = (lines.iter())
            .map(|l| {
                let said = l.strip_prefix("- ").and_then(|l| l.split_once(": "));
                said.unwrap_or_else(|| panic!("{folder}: not a line of a card: {l:?}"))
            })
            .collect();
        let all = |word: &str| -> Vec<String> {
            let of = said.iter().filter(|(w, _)| *w == word);
            of.map(|(_, t)| t.to_string()).collect()
        };
        let one = |word: &str| -> String {
            let [text] = &all(word)[..] else {
                panic!("{folder}: the card says {word:?} once")
            };
            text.clone()
        };
        one("Measured from");
        let credits = all("Credit");
        let words: Vec<&str> = said.iter().map(|s| s.0).collect();
        let mut order = vec!["Licence", "Group"];
        order.extend(credits.iter().map(|_| "Credit"));
        order.push("Measured from");
        assert_eq!(words, order, "{folder}: the card's words and their order");
        Card {
            lines: lines.iter().map(|l| format!("{l}\n")).collect(),
            licence: one("Licence"),
            group: one("Group"),
            credits,
            family,
            key: key.to_string(),
            folder,
        }
    }

    /// Where its finished file is kept.
    fn file(&self) -> String {
        let (key, group) = (&self.key, &self.group);
        match self.family {
            "cars" => format!("assets/cars/{key}/{key}.glb"),
            "people" => format!("assets/models/people/{key}.glb"),
            _ => format!("assets/overrides/{group}/models/{key}.glb"),
        }
    }
}

fn cards() -> Vec<Card> {
    let mut all = Vec::new();
    for family in FAMILIES {
        let entries = std::fs::read_dir(root().join("models").join(family)).unwrap();
        for entry in entries.map(|e| e.unwrap()) {
            if entry.path().is_dir() && entry.file_name() != "__pycache__" {
                all.push(Card::read(family, &entry.file_name().to_string_lossy()));
            }
        }
    }
    all.sort_by(|a, b| a.folder.cmp(&b.folder));
    all
}

/// Every finished file of the repository.
fn finished() -> Vec<String> {
    let mut found = Vec::new();
    let mut look = vec!["assets/cars", "assets/models", "assets/overrides"]
        .into_iter()
        .map(String::from)
        .collect::<Vec<_>>();
    while let Some(folder) = look.pop() {
        for entry in std::fs::read_dir(root().join(&folder)).unwrap() {
            let entry = entry.unwrap();
            let path = format!("{folder}/{}", entry.file_name().to_string_lossy());
            if entry.path().is_dir() {
                look.push(path);
            } else if path.ends_with(".glb") {
                found.push(path);
            }
        }
    }
    found.sort();
    found
}

/// No key twice, a group that is one of the two, a credit where one is owed, each in the wording of
/// `models/LICENCE.md`; and no finished file without a card.
#[test]
fn every_model_has_its_card() {
    let cards = cards();
    // (As it reads: no bold, no line ends, a link by its words, an address without its brackets.)
    let mut licence = text("models/LICENCE.md").replace("**", "");
    while let Some(at) = licence.find("](") {
        let end = at + licence[at..].find(')').unwrap();
        licence.replace_range(at..=end, "");
    }
    let licence = licence.replace(['[', '<', '>'], "");
    let licence = licence.split_whitespace().collect::<Vec<_>>().join(" ");
    for credit in [PROVINCE, MINISTRY, PHOTO, MAP_10, MAP_2] {
        assert!(licence.contains(credit), "not as in LICENCE.md: {credit}");
    }
    let mut keys: Vec<&str> = cards.iter().map(|c| c.key.as_str()).collect();
    keys.sort_unstable();
    for two in keys.windows(2) {
        assert_ne!(two[0], two[1], "one key, two models");
    }
    for c in &cards {
        let small = |c: char| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-';
        assert!(c.key.chars().all(small), "{}", c.folder);
        assert_eq!(c.licence, "MIT OR Apache-2.0", "{}", c.folder);
        assert!(["ours", "open"].contains(&c.group.as_str()), "{}", c.folder);
        assert!(
            c.group != "open" || !c.credits.is_empty(),
            "{}: a credit",
            c.folder
        );
        let owed = OWED.iter().find(|o| o.0 == c.key).map_or(&[][..], |o| o.1);
        assert_eq!(c.credits, owed, "{}: the credits it owes", c.folder);
    }
    let mut files: Vec<String> = (cards.iter())
        .filter(|c| !NOT_KEPT.contains(&c.key.as_str()))
        .map(Card::file)
        .collect();
    files.sort();
    assert_eq!(files, finished());
}

/// The fingerprint of `models/shared/identity.py`: the model's own sources and its card, by path; not
/// `build.sh` nor `models/shared/`, whose change alone leaves every finished file as it is.
fn fingerprint(built: &str) -> String {
    let mut own: Vec<String> = Vec::new();
    for line in built.lines() {
        if let [what, sum, path] = line.split_whitespace().collect::<Vec<_>>()[..] {
            let tool = path == "models/build.sh" || path.starts_with("models/shared/");
            if (what == "in" || what == "card") && !tool {
                own.push(format!("{path} {sum}\n"));
            }
        }
    }
    own.sort();
    sha256(own.concat().as_bytes())
}

#[test]
fn every_finished_file_says_what_it_is() {
    let mut wrong = Vec::new();
    for c in cards()
        .iter()
        .filter(|c| !NOT_KEPT.contains(&c.key.as_str()))
    {
        let bytes = std::fs::read(root().join(c.file())).unwrap();
        let length = u32::from_le_bytes(bytes[12..16].try_into().unwrap()) as usize;
        let json: serde_json::Value = serde_json::from_slice(&bytes[20..20 + length]).unwrap();
        let list = format!("{}/built.txt", c.folder);
        let sources = if root().join(&list).exists() {
            let built = text(&list);
            let line = format!(
                "card {}  {}/README.md",
                sha256(c.lines.as_bytes()),
                c.folder
            );
            if !built.lines().any(|l| l == line) {
                wrong.push(format!("{list}: its card is not the README's"));
            }
            fingerprint(&built)
        } else {
            "none".to_string()
        };
        let mut says = format!("Licence: {}.", c.licence);
        for credit in &c.credits {
            let adapted = if credit.contains("CC BY 4.0") {
                " (https://creativecommons.org/licenses/by/4.0/; figures adapted from it)"
            } else {
                ""
            };
            says += &format!(" Credit: {credit}{adapted}.");
        }
        let asset = &json["asset"];
        let is = serde_json::json!({ "m7_model": c.key, "m7_sources": sources });
        if asset["copyright"] != says.as_str() || asset["extras"] != is {
            wrong.push(format!("{}: {asset}", c.file()));
        }
    }
    assert!(
        wrong.is_empty(),
        "build the models again (models/build.sh):\n{}",
        wrong.join("\n")
    );
}

/// What the card says inside a file is in nobody's way: the game reads each tree and each landmark as it is
/// kept, card and all. (The cars and the driver's figure: `model_files::built_in_files_are_every_model`.)
#[test]
fn the_game_reads_every_tree_and_landmark_with_its_card() {
    let cards = cards();
    let of = |family: &str| cards.iter().filter(move |c| c.family == family).collect::<Vec<_>>();
    let landmarks = of("landmarks");
    assert!(landmarks.len() >= 6);
    let wrong: Vec<String> = (landmarks.iter())
        .filter_map(|c| {
            let bytes = std::fs::read(root().join(c.file())).unwrap();
            crate::landmark_models::landmark(&c.key, &bytes).err()
        })
        .collect();
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
    let set = crate::overrides::of(&root().join("assets"));
    assert_eq!(set.trees.len(), of("trees").len(), "a tree's file is left out");
}

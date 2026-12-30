//! What a set of scene bricks says of itself in its small files, read when the game runs: where
//! the parking lot stands on the earth (`metadata/grounds/`, `m7_scene::metadata`), for the scenes
//! and views that are not in the set's own world: the lot built in, the globe over it; and whom
//! its data is from, for the help card (`osm/LICENCE.txt`, `open/LICENCE.txt`, and
//! `overrides/LICENCE.txt` where the set has one: each folder's own
//! text, read apart and shown apart). A set with another area has that area's sources in those
//! texts, so its credits need no other game.
//!
//! This machine's set is read when first asked about. One behind an address is known when
//! its regions are opened (`world_bricks::regions`), never for this alone: a frame waits for no
//! host. A run with no set has none of this, and what asks says so.

use crate::lot_brick::LOT;
use m7_scene::metadata;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, MutexGuard, OnceLock};
use std::time::Duration;

use bevy::platform::time::Instant;

/// What one set says of itself.
#[derive(Debug, Default, PartialEq)]
pub struct About {
    /// Where the lot's middle lies: latitude, longitude [deg].
    pub lot: Option<[f64; 2]>,
    /// The credits of its map, those of its ground and those of what is put over them ([`LICENCES`]),
    /// one a source.
    pub credits: [Vec<String>; 3],
}

/// The licence texts of a set's two folders, and that of its overrides, which most need not have.
pub const LICENCES: [&str; 3] = ["osm/LICENCE.txt", "open/LICENCE.txt", m7_scene::overrides::LICENCE_FILE];
/// What stands before each folder's credits: what it is and its licence, by the format, and the
/// file that has them in full, with what was changed.
const HEADS: [&str; 3] = [
    "The map, a database under the ODbL 1.0 (osm/LICENCE.txt):",
    "The ground and more houses, under the licences named (open/LICENCE.txt):",
    "What is put over them, under the licences named (overrides/LICENCE.txt):",
];
/// The last line: what is the game's own and in no set of bricks.
const OWN: &str = "The game's own colours, and what else was checked or measured: SCENE-LICENCE.md";
/// The texts every set of this format begins with (a baker only adds to them).
const FORMAT: [&str; 3] = [m7_osm_format::LICENCE, m7_open_format::LICENCE, ""];

/// The credits a folder's licence text gives: its entries (`- ...`), or its one line `(c) ...`,
/// each up to what it says was changed, which stays as a word. As the bakers write them
/// (`m7_inputs::licence`, `packaging/world/v12/`).
pub fn credits_of(text: &str) -> Vec<String> {
    let blocks = text.replace('\r', "").replace("\n- ", "\n\n- ");
    let blocks: Vec<String> = blocks.split("\n\n").map(|b| b.split_whitespace().collect::<Vec<_>>().join(" ")).collect();
    let all_changed = blocks.iter().any(|b| b.starts_with("Modified:"));
    let one = |b: &String| {
        let entry = b.strip_prefix("- ").or(b.starts_with("(c) ").then_some(b))?;
        let (credit, changed) = entry.split_once(" Modified:").map_or((entry, all_changed), |c| (c.0, true));
        Some(format!("{}{}", credit.replace("(c) ", "© "), if changed { " (Modified.)" } else { "" }))
    };
    blocks.iter().filter_map(one).collect()
}

/// A set asked about in this run.
#[derive(Clone)]
struct Known {
    root: PathBuf,
    about: Arc<About>,
    /// A licence text of it is not read yet: when to ask again, at the earliest.
    again: Option<Instant>,
}

static READ: Mutex<Vec<Known>> = Mutex::new(Vec::new());

/// How long after a licence text could not be read it is asked for again (a choice).
const AGAIN: Duration = Duration::from_secs(30);

fn known() -> MutexGuard<'static, Vec<Known>> {
    READ.lock().unwrap_or_else(|e| e.into_inner())
}

/// What the set at `root` says of itself: its files are read the first time this is asked in a
/// run, and not again (the lot's sun asks every frame).
pub fn of(root: &Path) -> Arc<About> {
    let there = |all: &[Known]| all.iter().find(|k| k.root == root).map(|k| k.about.clone());
    if let Some(a) = there(&known()) {
        return a;
    }
    // (read with nothing locked)
    let (about, whole) = read(root);
    let mut all = known();
    there(&all).unwrap_or_else(|| {
        let about = Arc::new(about);
        all.push(Known {
            root: root.to_path_buf(),
            about: about.clone(),
            again: (!whole).then(|| Instant::now() + AGAIN),
        });
        about
    })
}

/// The set at `root` has been opened, and has the lot at `lot`. One behind an address shows the
/// credits the format begins with until its own texts are here: they are asked for beside the
/// game, and the set waits for neither. A folder that had no set when first asked about is read.
pub fn opened(root: &Path, lot: Option<[f64; 2]>) {
    if !crate::world_fetch::is_fetched(root) {
        known().retain(|k| k.root != root || *k.about != About::default());
        of(root);
        return;
    }
    let about = Arc::new(About {
        lot,
        credits: FORMAT.map(credits_of),
    });
    {
        let mut all = known();
        if all.iter().any(|k| k.root == root) {
            return;
        }
        all.push(Known {
            root: root.to_path_buf(),
            about,
            again: Some(Instant::now() + AGAIN),
        });
    }
    ask(root.to_path_buf());
}

/// Reads the licence texts of the known set at `root` beside the game.
fn ask(root: PathBuf) {
    crate::aside::spawn(move || {
        let (credits, whole) = texts(&root);
        if let Some(k) = known().iter_mut().find(|k| k.root == root) {
            k.about = Arc::new(About { lot: k.about.lot, credits });
            k.again = (!whole).then(|| Instant::now() + AGAIN);
        }
    });
}

/// What the files say, and whether each licence text could be read.
fn read(root: &Path) -> (About, bool) {
    let Ok(cells) = crate::world_folders::cells(root) else {
        return (About::default(), true);
    };
    let grounds = |c| crate::world_bricks::chosen(root, &metadata::grounds_path(c), metadata::grounds_of);
    let lot = cells.into_iter().flat_map(grounds).find(|g| g.name == LOT).map(|g| g.at);
    let (credits, whole) = texts(root);
    (About { lot, credits }, whole)
}

/// The credits of the two folders. Where a text cannot be read, those the format begins with (the
/// set's bricks are shown all the same, never without them), and false.
fn texts(root: &Path) -> ([Vec<String>; 3], bool) {
    let mut whole = true;
    let credits = [0, 1, 2].map(|k| {
        let text = crate::world_store::read_object(root, LICENCES[k]).map(|b| String::from_utf8_lossy(&b).into_owned());
        if k == 2 {
            // (its own text says what its parts are, in the form of credits; those of the surveys follow it)
            return match text {
                Ok(t) => credits_of(t.strip_prefix(m7_scene::overrides::LICENCE).unwrap_or_default()),
                Err(e) => {
                    whole &= crate::world_bricks::is_absent(&e);
                    Vec::new()
                }
            };
        }
        let credits = text.and_then(|t| Some(credits_of(&t)).filter(|c| !c.is_empty()).ok_or("it credits nobody".into()));
        credits.unwrap_or_else(|e| {
            bevy::log::warn!("{}: {}: {e}; the credits shown are those of the format's own text", root.display(), LICENCES[k]);
            whole = false;
            credits_of(FORMAT[k])
        })
    });
    (credits, whole)
}

/// The sets of this run: its own, when that is on this machine, then the others opened.
fn sets() -> Vec<Arc<About>> {
    let own = crate::world_fetch::home().filter(|r| !crate::world_fetch::is_fetched(r)).map(|r| of(&r));
    let mut all: Vec<_> = own.into_iter().collect();
    for k in known().iter() {
        if !all.iter().any(|a| Arc::ptr_eq(a, &k.about)) {
            all.push(k.about.clone());
        }
    }
    all
}

/// Where the lot stands on the earth, by the first of this run's sets that says it: latitude,
/// longitude [deg]. None: there is no set, or none has the lot.
pub fn lot() -> Option<[f64; 2]> {
    sets().iter().find_map(|a| a.lot)
}

/// Where the lot stands by the file the sets get it from, which lies beside the game: for a run whose
/// sets do not say it. Read the first time this is asked in a run; without it the log says so then.
/// (The web version has no such file.)
pub fn own_lot() -> Option<[f64; 2]> {
    static OWN: OnceLock<Option<[f64; 2]>> = OnceLock::new();
    *OWN.get_or_init(|| {
        // (The tests take the checkout's, whatever folder they are started in.)
        let folders = match cfg!(test) {
            true => vec![PathBuf::from(concat!(env!("CARGO_MANIFEST_DIR"), "/../../assets/metadata"))],
            false => crate::world_fetch::beside_the_game(metadata::FOLDER),
        };
        let lot = lot_in(&folders);
        if let Err(e) = &lot {
            bevy::log::warn!("where the parking lot stands is not known, so its pictures have no latitude and longitude: {e}");
        }
        lot.ok()
    })
}

/// The lot's place in the first of `folders` that has its file.
fn lot_in(folders: &[PathBuf]) -> Result<[f64; 2], String> {
    let file = |f: &PathBuf| f.join("grounds").join("lot.json");
    let read = |f: PathBuf| std::fs::read(&f).ok().map(|text| (f, text));
    let (file, text) = folders.iter().map(file).find_map(read).ok_or("no metadata/grounds/lot.json beside the game")?;
    let said = |e: &str| format!("{}: {e}", file.display());
    let all = metadata::grounds_of(&text).map_err(|e| said(&e))?;
    all.iter().find(|g| g.name == LOT).map(|g| g.at).ok_or_else(|| said("no ground of that name"))
}

/// The credits of the data this run can show, for the help card: the maps' on one line, the
/// grounds' on the next, each source once; last, set or no set, where the game's own are ([`OWN`]).
/// (While they are on screen a text that could not be read is asked for again, now and then.)
pub fn credits() -> String {
    let now = Instant::now();
    let due: Vec<PathBuf> = known()
        .iter_mut()
        .filter(|k| k.again.is_some_and(|t| t <= now))
        .map(|k| {
            k.again = Some(now + AGAIN);
            k.root.clone()
        })
        .collect();
    due.into_iter().for_each(ask);
    text_of(&sets())
}

fn text_of(sets: &[Arc<About>]) -> String {
    let line = |k: usize| {
        let mut all: Vec<&str> = Vec::new();
        for c in sets.iter().flat_map(|a| &a.credits[k]) {
            if !all.contains(&c.as_str()) {
                all.push(c);
            }
        }
        (!all.is_empty()).then(|| format!("{} {}", HEADS[k], all.join(" ")))
    };
    [0, 1, 2].into_iter().filter_map(line).chain([OWN.to_string()]).collect::<Vec<_>>().join("\n")
}

/// What a set as today's bakers write it says on the help card.
#[cfg(test)]
pub fn todays_credits() -> String {
    text_of(&[Arc::new(About {
        lot: None,
        credits: FORMAT.map(credits_of),
    })])
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Without a set the lot's place is that of the file beside the game, in the first folder that has
    /// it; without the file, and with one that does not name the lot, what is wrong is said.
    #[test]
    fn the_lot_s_own_place_is_read_beside_the_game() {
        let root = std::env::temp_dir().join(format!("7m-about-lot-{}", std::process::id()));
        let (none, other, there) = (root.join("none"), root.join("other"), root.join("there"));
        for (dir, name) in [(&other, "yard"), (&there, LOT)] {
            std::fs::create_dir_all(dir.join("grounds")).unwrap();
            let text = format!("{{\"grounds\": [{{\"name\": \"{name}\", \"at\": [47.5, -2.5]}}]}}");
            std::fs::write(dir.join("grounds/lot.json"), text).unwrap();
        }
        assert_eq!(lot_in(&[none.clone(), there]), Ok([47.5, -2.5]));
        assert!(lot_in(&[none]).unwrap_err().contains("metadata/grounds/lot.json"));
        assert!(lot_in(&[other]).unwrap_err().contains("no ground of that name"));
        std::fs::remove_dir_all(root).unwrap();
        // The game's own file.
        assert!(own_lot().is_some());
    }

    /// The lot's place is the one its set's file gives, wherever that is; a folder without
    /// bricks says nothing.
    #[test]
    fn the_lot_s_place_is_its_set_s() {
        for root in [crate::lot_brick::here(), crate::lot_brick::elsewhere()] {
            let at = of(root).lot.expect("the set has the lot");
            let w = crate::lot_brick::open(root);
            let mid = crate::lot_brick::placement(root).to_frame(crate::lot_brick::DECK_CENTRE);
            let q = w.frame.local_of(m7_scene::s2cell::xyz_of_latlon(at[0], at[1]));
            assert!((mid[0] - q[0]).hypot(mid[1] - q[1]) < 1.0, "{mid:?} for {q:?}");
            assert!(lot().is_some());
        }
        assert_ne!(of(crate::lot_brick::here()).lot, of(crate::lot_brick::elsewhere()).lot);
        assert_eq!(*of(Path::new("/no/bricks/here")), About::default());
    }

    /// Each folder's credits come from that folder's text alone, whole, and a source a baker adds
    /// for a new area comes with them.
    #[test]
    fn the_credits_are_the_set_s_own() {
        let a = of(crate::lot_brick::here());
        let [map, ground, over] = &a.credits;
        assert!(over.is_empty(), "a set without overrides");
        assert_eq!(*map, ["© OpenStreetMap contributors. https://www.openstreetmap.org/copyright (Modified.)"]);
        // (as many as the text has, each with its licence or its notice, none cut)
        let open = m7_open_format::LICENCE;
        assert_eq!(ground.len(), open.lines().filter(|l| l.starts_with("- ")).count());
        for c in ground {
            assert!(c.ends_with("(Modified.)") && !c.contains("resampled") && !c.contains("OpenStreetMap"), "{c}");
            assert!(c.contains("CC BY 4.0") || c.contains("do not incur any liability"), "{c}");
        }
        // A set of an area whose survey today's text does not know.
        let root = std::env::temp_dir().join(format!("7m-about-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        // (no set there yet: nothing, looked at once, and again when one is opened)
        assert_eq!(*of(&root), About::default());
        let (osm, bricks) = crate::world_folders::area([-33.4, 19.9], "Valfinta", "village", "Via Lunga");
        m7_osm_format::write(osm, &root).unwrap();
        m7_open_format::write(bricks, &root).unwrap();
        let more = "\nThey also hold data from:\n\n- Survey of Valfinta (c) Some People\n  Licence: CC BY 4.0.\n  Modified: brought into these objects.\n";
        std::fs::write(root.join(LICENCES[1]), format!("{open}{more}")).unwrap();
        assert_eq!(*of(&root), About::default());
        opened(&root, None);
        let b = of(&root);
        let new = "Survey of Valfinta © Some People Licence: CC BY 4.0. (Modified.)";
        assert_eq!(b.credits, [map.clone(), [&ground[..], &[new.to_string()]].concat(), Vec::new()]);
        // On the card: the two folders apart, each source once, then the game's own; with no set that alone.
        let text = text_of(&[a.clone(), b.clone()]);
        let [m, g, own] = text.lines().collect::<Vec<_>>()[..] else {
            panic!("{text}")
        };
        assert_eq!(m, format!("{} {}", HEADS[0], map[0]));
        assert_eq!(g, format!("{} {} {new}", HEADS[1], ground.join(" ")));
        assert_eq!((own, text_of(&[])), (OWN, OWN.to_string()));
        // (what was read is not read again)
        assert!(Arc::ptr_eq(&of(&root), &b));
        // A text that is missing or credits nobody: the format's own, until it is read.
        let text = std::fs::read(root.join(LICENCES[1])).unwrap();
        std::fs::remove_file(root.join(LICENCES[0])).unwrap();
        std::fs::write(root.join(LICENCES[1]), "nothing").unwrap();
        assert_eq!(texts(&root), (a.credits.clone(), false));
        let soon = |credits: &[Vec<String>; 3], again: bool| {
            ask(root.clone());
            let is = || {
                known()
                    .iter()
                    .any(|k| k.root == root && k.about.credits == *credits && k.again.is_some() == again)
            };
            (0..500).any(|_| {
                is() || {
                    std::thread::sleep(Duration::from_millis(10));
                    false
                }
            })
        };
        assert!(soon(&a.credits, true));
        std::fs::write(root.join(LICENCES[0]), m7_osm_format::LICENCE).unwrap();
        std::fs::write(root.join(LICENCES[1]), text).unwrap();
        assert!(soon(&b.credits, false));
        known().retain(|k| k.root != root);
        std::fs::remove_dir_all(&root).unwrap();
    }

    /// The credits of what is put over the bricks: those that follow the folder's own text, a line of their own on the
    /// card. (`m7-scene`'s licence tests hold the repository's text to `models/LICENCE.md`.)
    #[test]
    fn the_credits_of_the_overrides_are_shown() {
        let ours = std::fs::read_to_string(concat!(env!("CARGO_MANIFEST_DIR"), "/../../assets/overrides/LICENCE.txt")).unwrap();
        let root = std::env::temp_dir().join(format!("7m-about-over-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        std::fs::create_dir_all(root.join("overrides")).unwrap();
        std::fs::write(root.join(LICENCES[2]), &ours).unwrap();
        let [_, _, over] = texts(&root).0;
        for who in ["Geoportale Nazionale", "Provincia Autonoma di Trento"] {
            let one: Vec<&String> = over.iter().filter(|c| c.contains(who)).collect();
            assert!(one.len() == 1 && one[0].contains("CC BY 4.0") && one[0].ends_with("(Modified.)"), "{who}: {over:?}");
        }
        assert_eq!(over.len(), ours.strip_prefix(m7_scene::overrides::LICENCE).expect("the text as it is").lines().filter(|l| l.starts_with("- ")).count());
        let text = text_of(&[Arc::new(About { lot: None, credits: [Vec::new(), Vec::new(), over.clone()] })]);
        assert_eq!(text.lines().next().unwrap(), format!("{} {}", HEADS[2], over.join(" ")));
        std::fs::remove_dir_all(root).unwrap();
    }
}

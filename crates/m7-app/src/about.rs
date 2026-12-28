//! What a set of scene bricks says of itself in its small files, read when the game runs: where
//! the parking lot stands on the earth (`metadata/grounds/`, `m7_scene::metadata`), for the scenes
//! and views that are not in the set's own world: the lot built in, the globe over it; and whom
//! its data is from, for the help card (`osm/LICENCE.txt`, `open/LICENCE.txt`: each folder's own
//! text, read apart and shown apart). A set with another area has that area's sources in those
//! texts, so its credits need no other game.
//!
//! This machine's set is read when first asked about. One behind an address is asked about when
//! its regions are opened (`world_bricks::regions`), never for this alone: a frame waits for no
//! host. A run with no set has none of this, and what asks says so.

use crate::lot_brick::LOT;
use m7_scene::metadata;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

/// What one set says of itself.
#[derive(Debug, Default, PartialEq)]
pub struct About {
    /// Where the lot's middle lies: latitude, longitude [deg].
    pub lot: Option<[f64; 2]>,
    /// The credits of its map and those of its ground ([`LICENCES`]), one a source.
    pub credits: [Vec<String>; 2],
}

/// The licence texts of a set's two folders.
pub const LICENCES: [&str; 2] = ["osm/LICENCE.txt", "open/LICENCE.txt"];
/// What stands before each folder's credits: what it is and its licence, by the format, and the
/// file that has them in full, with what was changed.
const HEADS: [&str; 2] = ["The map, a database under the ODbL 1.0 (osm/LICENCE.txt):", "The ground, under the licences named (open/LICENCE.txt):"];
/// The texts every set of this format begins with (a baker only adds to them).
const FORMAT: [&str; 2] = [m7_osm_format::LICENCE, m7_open_format::LICENCE];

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

/// The sets asked about in this run, each by its root.
static READ: Mutex<Vec<(PathBuf, Arc<About>)>> = Mutex::new(Vec::new());

fn known() -> Vec<(PathBuf, Arc<About>)> {
    READ.lock().unwrap_or_else(|e| e.into_inner()).clone()
}

/// What the set at `root` says of itself: its files are read the first time this is asked in a
/// run, and never again (the lot's sun asks every frame).
fn once(root: &Path) -> Arc<About> {
    known().into_iter().find(|k| k.0 == root).map_or_else(|| of(root), |k| k.1)
}

/// The same for a set just opened: a folder that had no set in it when first asked is read again.
pub fn of(root: &Path) -> Arc<About> {
    let there = |all: &[(PathBuf, Arc<About>)]| all.iter().find(|k| k.0 == root && *k.1 != About::default()).map(|k| k.1.clone());
    if let Some(a) = there(&known()) {
        return a;
    }
    // (read with nothing locked: a download takes its time)
    let a = Arc::new(read(root).unwrap_or_default());
    let mut all = READ.lock().unwrap_or_else(|e| e.into_inner());
    if let Some(first) = there(&all) {
        return first;
    }
    all.retain(|k| k.0 != root);
    all.push((root.to_path_buf(), a.clone()));
    a
}

/// None: no set is there.
fn read(root: &Path) -> Option<About> {
    let cells = crate::world_folders::cells(root).ok()?;
    let grounds = |c| crate::world_bricks::chosen(root, &metadata::grounds_path(c), metadata::grounds_of);
    let lot = cells.into_iter().flat_map(grounds).find(|g| g.name == LOT).map(|g| g.at);
    let credits = [0, 1].map(|k| {
        let text = crate::world_store::read_object(root, LICENCES[k]).map(|b| String::from_utf8_lossy(&b).into_owned());
        let credits = text.and_then(|t| Some(credits_of(&t)).filter(|c| !c.is_empty()).ok_or("it credits nobody".into()));
        // (its bricks are shown all the same: never without the credits the format begins with)
        credits.unwrap_or_else(|e| {
            bevy::log::warn!("{}: {}: {e}; the credits shown are those of the format's own text", root.display(), LICENCES[k]);
            credits_of(FORMAT[k])
        })
    });
    Some(About { lot, credits })
}

/// The sets of this run: its own, when that is on this machine, then the others opened.
fn sets() -> Vec<Arc<About>> {
    let own = crate::world_fetch::home().filter(|r| !crate::world_fetch::is_fetched(r)).map(|r| once(&r));
    let others = known().into_iter().map(|k| k.1).filter(|a| own.as_ref().is_none_or(|o| !Arc::ptr_eq(o, a)));
    own.iter().cloned().chain(others).collect()
}

/// Where the lot stands on the earth, by the first of this run's sets that says it: latitude,
/// longitude [deg]. None: there is no set, or none has the lot.
pub fn lot() -> Option<[f64; 2]> {
    sets().iter().find_map(|a| a.lot)
}

/// The credits of the data this run can show, for the help card: the maps' on one line, the
/// grounds' on the next, each source once. Empty with no set.
pub fn credits() -> String {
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
    [0, 1].into_iter().filter_map(line).collect::<Vec<_>>().join("\n")
}

/// What a set as today's bakers write it says on the help card.
#[cfg(test)]
pub fn todays_credits() -> String {
    text_of(&[Arc::new(About { lot: None, credits: FORMAT.map(credits_of) })])
}

#[cfg(test)]
mod tests {
    use super::*;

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
        let [map, ground] = &a.credits;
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
        assert_eq!(*once(&root), About::default());
        let (osm, bricks) = crate::world_folders::area([-33.4, 19.9], "Valfinta", "village", "Via Lunga");
        m7_osm_format::write(osm, &root).unwrap();
        m7_open_format::write(bricks, &root).unwrap();
        let more = "\nThey also hold data from:\n\n- Survey of Valfinta (c) Some People\n  Licence: CC BY 4.0.\n  Modified: brought into these objects.\n";
        std::fs::write(root.join(LICENCES[1]), format!("{open}{more}")).unwrap();
        assert_eq!(*once(&root), About::default());
        let b = of(&root);
        let new = "Survey of Valfinta © Some People Licence: CC BY 4.0. (Modified.)";
        assert_eq!(b.credits, [map.clone(), [&ground[..], &[new.to_string()]].concat()]);
        // On the card: the two folders apart, each source once; nothing with no set.
        let text = text_of(&[a.clone(), b.clone()]);
        let [m, g] = text.lines().collect::<Vec<_>>()[..] else { panic!("{text}") };
        assert_eq!(m, format!("{} {}", HEADS[0], map[0]));
        assert_eq!(g, format!("{} {} {new}", HEADS[1], ground.join(" ")));
        assert_eq!(text_of(&[]), "");
        // (a text that is missing or says nobody: the format's own)
        std::fs::remove_file(root.join(LICENCES[0])).unwrap();
        std::fs::write(root.join(LICENCES[1]), "nothing").unwrap();
        assert_eq!(read(&root).unwrap().credits, a.credits);
        // (and what was read is not read again)
        assert!(Arc::ptr_eq(&once(&root), &b) && Arc::ptr_eq(&of(&root), &b));
        std::fs::remove_dir_all(&root).unwrap();
    }
}

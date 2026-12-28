//! What a set of scene bricks says of itself in its small files, read when the game runs: where
//! the parking lot stands on the earth (`metadata/grounds/`, `m7_scene::metadata`), for the scenes
//! and views that are not in the set's own world: the lot built in, the globe over it.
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
}

/// The sets asked about in this run, each by its root.
static READ: Mutex<Vec<(PathBuf, Arc<About>)>> = Mutex::new(Vec::new());

fn known() -> Vec<(PathBuf, Arc<About>)> {
    READ.lock().unwrap_or_else(|e| e.into_inner()).clone()
}

/// What the set at `root` says of itself, read once a run.
pub fn of(root: &Path) -> Arc<About> {
    if let Some((_, a)) = known().into_iter().find(|k| k.0 == root) {
        return a;
    }
    // (read with nothing locked: a download takes its time)
    let a = Arc::new(read(root));
    let mut all = READ.lock().unwrap_or_else(|e| e.into_inner());
    if let Some((_, first)) = all.iter().find(|k| k.0 == root) {
        return first.clone();
    }
    all.push((root.to_path_buf(), a.clone()));
    a
}

fn read(root: &Path) -> About {
    // (no index: no set there)
    let Ok(cells) = crate::world_folders::cells(root) else {
        return About::default();
    };
    let grounds = |c| crate::world_bricks::chosen(root, &metadata::grounds_path(c), metadata::grounds_of);
    // (of two the first, as in the world: `Bricks::read_regions`)
    let lot = cells.into_iter().flat_map(grounds).find(|g| g.name == LOT).map(|g| g.at);
    About { lot }
}

/// The sets of this run: its own, when that is on this machine, then the others opened.
fn sets() -> Vec<Arc<About>> {
    let own = crate::world_fetch::home().filter(|r| !crate::world_fetch::is_fetched(r)).map(|r| of(&r));
    let others = known().into_iter().map(|k| k.1).filter(|a| own.as_ref().is_none_or(|o| !Arc::ptr_eq(o, a)));
    own.iter().cloned().chain(others).collect()
}

/// Where the lot stands on the earth, by the first of this run's sets that says it: latitude,
/// longitude [deg]. None: there is no set, or none has the lot.
pub fn lot() -> Option<[f64; 2]> {
    sets().iter().find_map(|a| a.lot)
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
}

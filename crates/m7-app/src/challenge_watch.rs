//! `--watch-challenges`: read the list of challenges, the races' files and the lot's two
//! challenges' files again when the player's copies in their `challenges` folder change
//! (`challenge_file::user_file`), and a new race's file when it comes there. Native builds only.
//!
//! Once a second the files' modification times are compared with those last seen (a
//! file made or removed is a change too: then the game's own is read, if it has one). A change
//! waits while a timed run is under way, on any ground (its start pressed, armed or running):
//! what is read builds the courses again, and the run is not changed. Then the list is read again
//! (`challenge_list::reload`) and a race's file checked against the ground the car is on
//! (`road_course::check`); what read is taken in (`races::take_in`, `challenge_list::file_moved`),
//! and the flags, the painted start boxes, the courses' marks and the runs' courses are made again
//! from the new figures. A file that does not read
//! keeps what is there, is reported once (its name, the line and the field) and is tried
//! again when it changes again. A lot challenge's file is read again
//! (`challenge_file::reload_lot`): its course is taken in, the runs' courses built again, and its
//! start drawn again on the lot and on its deck; its `--at` points, like its cones, are the lot's
//! list's, made once a launch, and one whose cones moved waits for the next launch.

use crate::course_run::Runs;
use crate::courses::Phase;
use crate::SimRes;
use bevy::prelude::*;
use std::collections::{BTreeMap, BTreeSet};
use std::time::SystemTime;

pub fn install(app: &mut App) {
    app.insert_resource(Watch::default())
        .add_systems(Update, watch);
}

/// The player's files by their ids (`challenge_file::user_file`), each with its modification time.
type Times = BTreeMap<String, Option<SystemTime>>;

fn times() -> Times {
    crate::races::players_ids().into_iter().map(|id| (id.clone(), modified(&id))).collect()
}

#[derive(Resource, Default)]
struct Watch {
    next_look: f64,
    /// The files when last looked at; none before the first look, whose files are those the game
    /// has read.
    seen: Option<Times>,
    /// The files changed since they were last taken in.
    waiting: BTreeSet<String>,
    /// The wait for a run under way has been said.
    told: bool,
}

fn modified(id: &str) -> Option<SystemTime> {
    std::fs::metadata(crate::challenge_file::user_file(id))
        .and_then(|m| m.modified())
        .ok()
}

/// Whether a timed run is under way: its start pressed (the course coming out), armed or
/// running. A finished one, or one not started, is not.
fn under_way(runs: &Runs) -> bool {
    runs.run.as_ref().is_some_and(|(_, r)| {
        r.arming.is_some() || matches!(r.phase, Phase::Armed | Phase::Running)
    })
}

fn watch(
    mut w: ResMut<Watch>,
    sim: Res<SimRes>,
    runs: Option<Res<Runs>>,
    time: Res<Time<Real>>,
) {
    let w = &mut *w;
    let now = time.elapsed_secs_f64();
    if now < w.next_look {
        return;
    }
    w.next_look = now + 1.0;
    let new = times();
    let Some(old) = w.seen.replace(new.clone()) else {
        return;
    };
    w.waiting.extend(new.keys().chain(old.keys()).filter(|k| new.get(*k) != old.get(*k)).cloned());
    if w.waiting.is_empty() {
        return;
    }
    if runs.as_deref().is_some_and(under_way) {
        if !std::mem::replace(&mut w.told, true) {
            info!("--watch-challenges: a file changed; taken in once the run is over");
        }
        return;
    }
    w.told = false;
    let mut changed = std::mem::take(&mut w.waiting);
    // The lot's challenges: their courses and starts read again; the runs' courses are
    // built again from them and their starts drawn again, wherever the lot is drawn
    // (`world::redraw_lot_starts`, `world::sync_lot_on_bricks`, by the list's generation).
    let lot = crate::challenges::Place::LOT.into_iter().filter(|p| changed.remove(p.key()));
    let lot: Vec<_> = lot.collect();
    for place in lot {
        match crate::challenge_file::reload_lot(place) {
            Ok(()) => {
                crate::challenge_list::file_moved();
                info!("--watch-challenges: {}.json read again", place.key());
            }
            Err(e) => warn!("--watch-challenges: {e}; {} stays as it was", place.key()),
        }
    }
    if changed.remove("list") {
        match crate::challenge_list::reload() {
            Ok(n) => info!("--watch-challenges: the list read again, {n} challenges"),
            Err(e) => warn!("--watch-challenges: {e}; the list stays as it was"),
        }
    }
    // The races, each checked on the ground open now, if that is its own; its lines there as their
    // ground is drawn (`course_view::course_marks`).
    for id in changed {
        let read = crate::races::read_again(&id).and_then(|new| {
            if let (Some(l), Some(world)) = (&new, &sim.0.world) {
                crate::road_course::check(world, l)?;
            }
            Ok(new)
        });
        match read {
            Ok(new) => {
                let what = if new.is_some() { "read again" } else { "no race of that name any more" };
                crate::races::take_in(&id, new);
                crate::challenge_list::file_moved();
                info!("--watch-challenges: {id}.json: {what}");
            }
            Err(e) => warn!("--watch-challenges: {e}; {id} stays as it was"),
        }
    }
}

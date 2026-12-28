//! `--watch-challenges`: read the list of challenges, the coast run's file and the lot's
//! two challenges' files again when the user's copies change (`challenge_file::user_file`:
//! `list.json`, `coast.json`, `circuit.json` and `yard.json` in the user's `challenges`
//! folder). Native builds only.
//!
//! Once a second the four files' modification times are compared with those last seen (a
//! copy made or removed is a change too: then the game's own is read). A change waits
//! while a timed run is under way, on any ground (its start pressed, armed or running): what is
//! read builds the courses again, and the run is not changed. Then the list is read again (`challenge_list::reload`) and the coast run's file
//! checked against the ground the car is on (`road_course::from_file_in`); what read is taken
//! in (`challenge_list::file_moved`), and the flags, the painted start boxes, the course's
//! marks and the run's course are made again from the new figures. A file that does not read
//! keeps what is there, is reported once (its name, the line and the field) and is tried
//! again when it changes again. A lot challenge's file is read again
//! (`challenge_file::reload_lot`): its course is taken in, the runs' courses built again, and its
//! start drawn again on the lot and on its deck; its `--at` points, like its cones, are the lot's
//! list's, made once a launch, and one whose cones moved waits for the next launch.

use crate::course_run::Runs;
use crate::courses::Phase;
use crate::SimRes;
use bevy::prelude::*;
use std::time::SystemTime;

pub fn install(app: &mut App) {
    app.insert_resource(Watch::default())
        .add_systems(Update, watch);
}

/// The files watched, by their ids (`challenge_file::user_file`): the list, the coast
/// run's file and the lot's two challenges'.
const FILES: [&str; 4] = [
    "list",
    crate::road_course::PLACE.key,
    crate::circuit::PLACE.key,
    crate::test_yard::PLACE.key,
];

#[derive(Resource, Default)]
struct Watch {
    next_look: f64,
    /// The files' modification times when last looked at (none: no user's copy); none
    /// before the first look, whose files are those the game has read.
    seen: Option<[Option<SystemTime>; 4]>,
    /// The files changed since they were last taken in.
    waiting: [bool; 4],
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
    let times = FILES.map(modified);
    let Some(seen) = w.seen.replace(times) else {
        return;
    };
    for (waiting, (new, old)) in w.waiting.iter_mut().zip(times.iter().zip(&seen)) {
        if new != old {
            *waiting = true;
        }
    }
    if !w.waiting.iter().any(|&x| x) {
        return;
    }
    if runs.as_deref().is_some_and(under_way) {
        if !std::mem::replace(&mut w.told, true) {
            info!("--watch-challenges: a file changed; taken in once the run is over");
        }
        return;
    }
    w.told = false;
    let [list, coast, circuit, yard] = std::mem::take(&mut w.waiting);
    // The lot's challenges: their courses and starts read again; the runs' courses are
    // built again from them and their starts drawn again, wherever the lot is drawn
    // (`world::redraw_lot_starts`, `world::sync_lot_on_bricks`, by the list's generation).
    let lot = [
        (circuit, crate::circuit::PLACE.place),
        (yard, crate::test_yard::PLACE.place),
    ];
    for place in lot
        .into_iter()
        .filter(|(changed, _)| *changed)
        .map(|(_, p)| p)
    {
        match crate::challenge_file::reload_lot(place) {
            Ok(()) => {
                crate::challenge_list::file_moved();
                info!("--watch-challenges: {}.json read again", place.key());
            }
            Err(e) => warn!("--watch-challenges: {e}; {} stays as it was", place.key()),
        }
    }
    if list {
        match crate::challenge_list::reload() {
            Ok(n) => info!("--watch-challenges: the list read again, {n} challenges"),
            Err(e) => warn!("--watch-challenges: {e}; the list stays as it was"),
        }
    }
    if coast {
        // (Checked on the ground it is placed on, a world of bricks' metres; its lines there as
        // their ground is drawn, `course_view::course_marks`.)
        let check = sim.0.world.as_ref().map(|w| crate::road_course::from_file_in(w));
        match check {
            Some(Err(e)) => {
                warn!("--watch-challenges: {e}; the coast run stays as it was")
            }
            _ => {
                crate::challenge_list::file_moved();
                info!("--watch-challenges: the coast run's file read again");
            }
        }
    }
}

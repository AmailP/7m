//! The web build's stand-in for the streaming worker threads (a browser page has one
//! thread here): the jobs `Streamer` queues are built on the main thread between frames,
//! nearest first as queued, within a time budget per frame (at least one job a frame so
//! the scene always fills in). A child module of `stream`, so it sees the job types.

use super::{far_mesh, merge_groups, road_view, Done, Job};
use bevy::platform::time::Instant;
use bevy::prelude::*;
use std::cell::RefCell;
use std::sync::mpsc::{Receiver, Sender};
use std::sync::{Arc, Mutex};

/// (The threads' count is not used here.)
const _: usize = super::WORKERS;

/// Main-thread time spent on queued builds per frame [ms] (after the first job).
const BUDGET_MS: f64 = 6.0;

thread_local! {
    static QUEUE: RefCell<Option<(Arc<Mutex<Receiver<Job>>>, Sender<Done>)>> =
        const { RefCell::new(None) };
}

/// Called by `Streamer::new` in place of starting the worker threads.
pub(super) fn install(jobs: Arc<Mutex<Receiver<Job>>>, done: Sender<Done>) {
    QUEUE.with(|q| *q.borrow_mut() = Some((jobs, done)));
}

fn run(job: Job) -> Done {
    let t0 = Instant::now();
    match job {
        Job::Chunk { gen, key, road, sh } => {
            let meshes = merge_groups(road_view::build_chunk(&road, &sh, key));
            Done::Chunk {
                gen,
                key,
                meshes,
                ms: t0.elapsed().as_secs_f64() * 1e3,
            }
        }
        Job::Far {
            gen,
            id,
            centre,
            holes,
            road,
            sh,
        } => {
            let (mesh, tris) = far_mesh(&road, &sh, centre, &holes);
            Done::Far {
                gen,
                id,
                mesh,
                tris,
                ms: t0.elapsed().as_secs_f64() * 1e3,
            }
        }
    }
}

/// Build queued jobs (runs just before the streaming system, which collects the results).
fn pump() {
    QUEUE.with(|q| {
        let q = q.borrow();
        let Some((jobs, done)) = q.as_ref() else { return };
        let t0 = Instant::now();
        loop {
            let job = { jobs.lock().ok().and_then(|rx| rx.try_recv().ok()) };
            let Some(job) = job else { break };
            if done.send(run(job)).is_err() {
                break;
            }
            if t0.elapsed().as_secs_f64() * 1e3 > BUDGET_MS {
                break;
            }
        }
    });
}

/// WebGL2 cannot draw Bevy's cross-faded (dithered) visibility ranges (the pipeline
/// fails validation and the app stops), so the chunks' fade bands become a hard cut at
/// the band's middle.
fn abrupt_ranges(
    mut q: Query<&mut bevy::camera::visibility::VisibilityRange, Changed<bevy::camera::visibility::VisibilityRange>>,
) {
    for mut v in &mut q {
        let mid = |r: &std::ops::Range<f32>| 0.5 * (r.start + r.end);
        if v.start_margin.start != v.start_margin.end {
            let m = mid(&v.start_margin);
            v.start_margin = m..m;
        }
        if v.end_margin.start != v.end_margin.end {
            let m = mid(&v.end_margin);
            v.end_margin = m..m;
        }
    }
}

pub struct PumpPlugin;

impl Plugin for PumpPlugin {
    fn build(&self, app: &mut App) {
        app.add_systems(Update, pump.in_set(crate::Stage::View).before(super::stream))
            .add_systems(PostUpdate, abrupt_ranges);
    }
}

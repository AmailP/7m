//! `--watch-scene`: read the road scene again when its file changes (`m7-bake --watch`
//! replaces it whole, by a rename, after each edit of the map files). Native builds only.
//!
//! Once a second the file's modification time is compared with the time it had when the
//! scene being driven was read (`RoadScene::modified`). A newer file starts a worker that
//! reads it and builds its physics surface off the frame; then it becomes the scene
//! (`scene::replace`) and, while the driver is still in it, the sim takes it
//! (`Sim::reload_scene`): the world is rebuilt round the car, which stays where it is. A
//! file that cannot be read keeps the scene there is (and is tried again only when it
//! changes again). A scene left and come back to is compared the same way, so an edit
//! baked meanwhile shows on the return.

use crate::scene::{self, RoadScene, SceneId};
use crate::SimRes;
use bevy::prelude::*;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::thread::JoinHandle;
use std::time::{Instant, SystemTime};

pub fn install(app: &mut App) {
    app.insert_resource(Watch::default()).add_systems(Update, watch);
}

#[derive(Resource, Default)]
struct Watch {
    next_look: f64,
    /// A read under way: its scene, its file as it was when the read started, when it
    /// started, and the worker.
    reading: Option<(SceneId, (PathBuf, SystemTime), Instant, JoinHandle<Result<Arc<RoadScene>, String>>)>,
    /// A file that failed to read, as it was then (not tried again until it changes).
    failed: Option<(PathBuf, SystemTime)>,
}

fn modified(p: &Path) -> Option<SystemTime> {
    std::fs::metadata(p).and_then(|m| m.modified()).ok()
}

fn watch(mut w: ResMut<Watch>, mut sim: ResMut<SimRes>, time: Res<Time>) {
    let w = &mut *w;
    if w.reading.as_ref().is_some_and(|r| r.3.is_finished()) {
        let (id, file, t0, job) = w.reading.take().unwrap();
        match job.join().unwrap_or_else(|_| Err(format!("reading {} failed", id.key()))) {
            Ok(road) => {
                scene::replace(id, road.clone());
                if sim.0.scene == id {
                    sim.0.reload_scene(road);
                    info!("--watch-scene: {} read again in {:.2} s", id.key(), t0.elapsed().as_secs_f64());
                } else {
                    info!("--watch-scene: {} read again, shown when it is driven", id.key());
                }
            }
            Err(e) => {
                w.failed = Some(file);
                warn!("--watch-scene: {e}; the scene stays as it was");
            }
        }
        return;
    }
    if w.reading.is_some() {
        return;
    }
    let now = time.elapsed_secs_f64();
    if now < w.next_look {
        return;
    }
    w.next_look = now + 1.0;
    let Some(road) = sim.0.road.clone() else { return };
    let Some(m) = modified(&road.path) else { return };
    if road.modified == Some(m) || w.failed.as_ref().is_some_and(|f| f.0 == road.path && f.1 == m) {
        return;
    }
    let id = sim.0.scene;
    w.reading = Some((id, (road.path.clone(), m), Instant::now(), std::thread::spawn(move || scene::read(id))));
    info!("--watch-scene: {} changed, reading it", id.key());
}

//! The floating render origin. Physics runs in f64 world coordinates (a road scene spans
//! up to ~15 km either side of its origin); everything drawn is placed relative to a
//! render origin (x, z) kept near the car, so the GPU (f32) only ever sees coordinates
//! within a couple of kilometres. When the car gets `REBASE_AT` from the origin it moves
//! to the car's position snapped to `SNAP` m, and every drawn thing in render space is
//! shifted by the difference in the same frame (no visible jump).
//!
//! Static scene geometry is built in f32 world coordinates and made chunk-relative
//! (exact), so its vertices are quantised to f32 world steps (at most 2 mm at 16 km).

use bevy::prelude::*;
use std::sync::atomic::{AtomicU64, Ordering};

static OX: AtomicU64 = AtomicU64::new(0);
static OZ: AtomicU64 = AtomicU64::new(0);

pub const REBASE_AT: f64 = 1024.0;
pub const SNAP: f64 = 256.0;

/// The render origin (world x, z).
pub fn get() -> [f64; 2] {
    [
        f64::from_bits(OX.load(Ordering::Relaxed)),
        f64::from_bits(OZ.load(Ordering::Relaxed)),
    ]
}

pub fn set(o: [f64; 2]) {
    OX.store(o[0].to_bits(), Ordering::Relaxed);
    OZ.store(o[1].to_bits(), Ordering::Relaxed);
}

/// World point (f64) to render space.
pub fn to_render(x: f64, y: f64, z: f64) -> Vec3 {
    let o = get();
    Vec3::new((x - o[0]) as f32, y as f32, (z - o[1]) as f32)
}

/// Render-space point to world (f64).
pub fn to_world(v: Vec3) -> [f64; 3] {
    let o = get();
    [v.x as f64 + o[0], v.y as f64, v.z as f64 + o[1]]
}

/// The origin as a render-space offset of world f32 data (exact: a multiple of `SNAP`).
pub fn offset_f32() -> Vec3 {
    let o = get();
    Vec3::new(o[0] as f32, 0.0, o[1] as f32)
}

/// A root entity whose Transform is in render space: shifted when the origin moves.
#[derive(Component)]
pub struct Rebased;

/// Set when the origin moved this frame: the shift (new render = old render + delta).
#[derive(Resource, Default)]
pub struct Rebase {
    pub delta: Option<Vec3>,
    pub count: u32,
    scene: Option<u32>,
}

/// Where the origin goes for a car at (x, z).
pub fn snapped(x: f64, z: f64) -> [f64; 2] {
    [(x / SNAP).round() * SNAP, (z / SNAP).round() * SNAP]
}

/// Move the origin when the car is far from it (or the scene changed) and shift the
/// render-space state: tagged entities and the camera (the replay buffer and the skid
/// marks keep world coordinates and are placed again for the new origin).
pub fn rebase(
    sim: Res<crate::SimRes>,
    mut rb: ResMut<Rebase>,
    mut q: Query<&mut Transform, With<Rebased>>,
    mut cam: ResMut<crate::camera::CamState>,
    mut rewind: ResMut<crate::telemetry::Rewind>,
) {
    rb.delta = None;
    let p = sim.0.car.chassis_pose().translation.vector;
    let o = get();
    let new_scene = rb.scene != Some(sim.0.scene_gen);
    if !new_scene && (p.x - o[0]).abs().max((p.z - o[1]).abs()) < REBASE_AT {
        return;
    }
    rb.scene = Some(sim.0.scene_gen);
    let n = snapped(p.x, p.z);
    if n == o {
        return;
    }
    set(n);
    let d = Vec3::new((o[0] - n[0]) as f32, 0.0, (o[1] - n[1]) as f32);
    rb.delta = Some(d);
    rb.count += 1;
    for mut t in &mut q {
        t.translation += d;
    }
    cam.shift(d);
    rewind.rebased();
}

//! The floating render origin. Physics runs in f64 world coordinates (a road scene spans
//! up to ~15 km either side of its origin, a scene brick lies up to ~200 km from its
//! level-5 cell's centre); everything drawn is placed relative to a
//! render origin (x, z) kept near the car shown (live or replayed), so the GPU (f32) only
//! ever sees coordinates within a couple of kilometres. When the car gets `REBASE_AT` from the origin it moves
//! to the car's position snapped to `SNAP` m, and every drawn thing in render space is
//! shifted by the difference in the same frame (no visible jump). In the parking lot the
//! origin stays at (0, 0) instead (`target`): the lot's own world is drawn unshifted.
//!
//! Static scene geometry is built in f32 numbers measured from the thread's origin
//! (`meshes::origin`) and made chunk-relative (exact): a road scene's from the world's
//! origin, so its vertices are quantised to f32 world steps (at most 2 mm at 16 km); a
//! scene brick's from the brick's corner (`meshes::with_origin`), within about 5 km of it
//! (under 0.5 mm) wherever the brick lies.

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

/// Where the origin goes now for a car at (x, z), or `None` to leave it at `o`. On a road
/// scene: the car's snapped position, when the car is `REBASE_AT` from the origin or the
/// scene changed. In the parking lot it stays at (0, 0): the lot's own world (`world`) is
/// drawn in world coordinates, not shifted, and the lot and the places outside its walls
/// lie within about 600 m of the centre, where f32 keeps 0.1 mm. A car driven several km
/// out of the lot loses some render precision (f32 steps of about 0.24 mm at 2 km, 1 mm
/// at 8 km): harmless, nothing is drawn out there. (A start far out, such as
/// `--at circuit-sand-berm` at x 440, used to move the origin under the lot's world.)
pub fn target(road: bool, x: f64, z: f64, o: [f64; 2], new_scene: bool) -> Option<[f64; 2]> {
    let n = if !road {
        [0.0, 0.0]
    } else if new_scene || (x - o[0]).abs().max((z - o[1]).abs()) >= REBASE_AT {
        snapped(x, z)
    } else {
        return None;
    };
    (n != o).then_some(n)
}

/// Move the origin when the place drawn round (`view_place`: the car shown, the replayed one
/// while replaying, or a held place) is far from it (or the scene changed) and shift the
/// render-space state (on a road scene; in the lot it stays at (0, 0), `target`): tagged
/// entities and the views' cameras (the replay buffer and the skid marks keep world
/// coordinates and are placed again for the new origin).
pub fn rebase(
    sim: Res<crate::SimRes>,
    mut rb: ResMut<Rebase>,
    mut q: Query<&mut Transform, With<Rebased>>,
    mut cams: Query<&mut crate::camera::CamState>,
    mut rewind: ResMut<crate::telemetry::Rewind>,
    place: Option<Res<crate::view_place::ViewPlace>>,
) {
    rb.delta = None;
    // (One origin for every view, kept near the first car: a later step of the split screen keeps
    // it between the cars.)
    let ([x, _, z], _) = crate::view_place::at(place.as_deref(), &rewind, &sim.0);
    let o = get();
    let new_scene = rb.scene != Some(sim.0.scene_gen);
    rb.scene = Some(sim.0.scene_gen);
    let Some(n) = target(!sim.0.in_lot(), x, z, o, new_scene) else {
        return;
    };
    set(n);
    let d = Vec3::new((o[0] - n[0]) as f32, 0.0, (o[1] - n[1]) as f32);
    rb.delta = Some(d);
    rb.count += 1;
    for mut t in &mut q {
        t.translation += d;
    }
    for mut cam in &mut cams {
        cam.shift(d);
    }
    rewind.rebased();
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The lot keeps its origin at (0, 0) wherever the car starts or goes; a road scene
    /// moves it to the car, snapped, past `REBASE_AT` or on a scene change.
    #[test]
    fn the_lot_keeps_its_origin() {
        // A start at the Scrub Loop's sand berm, at the Test Yard's far end, in the
        // training area; back from a road scene.
        for (x, z) in [
            (440.0, 120.0),
            (60.0, 240.0),
            (-206.0, -48.0),
            (2000.0, 0.0),
        ] {
            assert_eq!(target(false, x, z, [0.0, 0.0], true), None);
            assert_eq!(target(false, x, z, [0.0, 0.0], false), None);
            assert_eq!(target(false, x, z, [15_104.0, 0.0], true), Some([0.0, 0.0]));
        }
        assert_eq!(
            target(true, 440.0, 120.0, [0.0, 0.0], true),
            Some([512.0, 0.0])
        );
        assert_eq!(target(true, 440.0, 120.0, [0.0, 0.0], false), None);
        assert_eq!(
            target(true, 1100.0, 0.0, [0.0, 0.0], false),
            Some([1024.0, 0.0])
        );
        assert_eq!(target(true, 1100.0, 0.0, [1024.0, 0.0], true), None);
        // Far out on a road scene, the scene unchanged: the snap is a new origin.
        assert_eq!(
            target(true, 15_200.0, -2_300.0, [14_080.0, -2_048.0], false),
            Some([15_104.0, -2_304.0])
        );
    }
}

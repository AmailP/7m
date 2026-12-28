//! A car against a landmark's walls: the real car and the real contact, on ground made for it.
//! Run with `cargo test --release -p m7-app --bin 7m landmark_drive -- --nocapture` for the figures.

use crate::controls::shaping::RawInput;
use crate::layout::{Layout, Obstacle, ObstacleGrid};
use crate::placed::{
    obstacles,
    tests::{block, of_shapes, HERE},
};
use crate::sim::{Sim, DT};
use m7_physics::nalgebra::Vector3;
use m7_physics::{Car, CarParams, Composite, Terrain};
use std::sync::Arc;

/// La Scheggia in neutral among `obstacles`, no pedal and no wheel touched, set down at `at` (x, z) with
/// its nose `yaw` to the left of +x, going `speed` m/s that way.
fn set_off(
    obstacles: Vec<Obstacle>,
    ground: Arc<dyn Terrain>,
    at: [f64; 2],
    yaw: f64,
    speed: f64,
) -> Sim {
    let mut sim = Sim::new();
    let mut p = CarParams::scheggia();
    p.start_gear = 0;
    sim.cars[0].car = Car::new(p);
    sim.layout = Layout {
        grid: Some(ObstacleGrid::build(&obstacles)),
        obstacles,
        ..Default::default()
    };
    sim.terrain = ground;
    sim.cars[0].car.set_terrain(sim.terrain.clone());
    sim.cones.clear();
    sim.teleport(0, at, yaw);
    let v = Vector3::new(speed, 0.0, 0.0);
    sim.cars[0].car.set_motion(v, Vector3::zeros());
    sim
}

/// Runs for `secs`; the car's middle (x, z) after each step.
fn go(sim: &mut Sim, secs: f64) -> Vec<[f64; 2]> {
    let raw = RawInput {
        direct_pedals: true,
        direct_steer: true,
        ..Default::default()
    };
    let steps = (secs / DT) as usize;
    let track = (0..steps).map(|_| {
        sim.tick(&raw);
        let p = sim.cars[0].car.chassis_pose().translation;
        [p.x, p.z]
    });
    let track = track.collect();
    assert!(sim.cars[0].car_is_finite() && sim.cars[0].faults == 0);
    track
}

/// A thin wall that is a kerb a car straddles for 8 m and then stands 3 m high: a car that comes over the
/// low stretch is stopped at the tall one's end.
#[test]
fn a_car_over_the_low_stretch_meets_the_tall_ones_end() {
    let low = block([-8.0, 0.0], [-0.05, 0.05]);
    let tall = block([0.0, 8.0], [-0.05, 0.05]);
    let wall = of_shapes(&[(&low, -1.0, 0.03), (&tall, -1.0, 3.0)]);
    let flat = Arc::new(Composite::new(0.0, &[]));
    let mut sim = set_off(obstacles(&wall, &HERE), flat, [-6.0, 0.0], 0.0, 10.0);
    let far = go(&mut sim, 2.0)
        .iter()
        .map(|p| p[0])
        .fold(f64::NAN, f64::max);
    println!("the car's middle came to {far:.2} m from the tall stretch's end");
    // (its nose is some 1.75 m before its middle, and crushes)
    assert!(far < -1.0, "{far} m");
}

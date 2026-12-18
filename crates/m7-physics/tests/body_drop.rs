//! The body's contact with the ground in hard landings and against steep faces, for every
//! car: dropped on its roof and on its side onto flat ground from 1, 3, 6 and 10 m
//! (how high the body bounces back), and driven into a tall block whose face stands at
//! several angles to the world axes (the push out of the face must not drag the car along
//! it, whatever way the face lies on the map).

use m7_physics::nalgebra::{Isometry3, UnitQuaternion, Vector3};
use m7_physics::{Car, CarParams, Composite, Controls, Edge, Feature};
use std::sync::Arc;

mod par;
use par::par_map;

const DT: f64 = 0.001;

fn cars() -> [(&'static str, CarParams); 6] {
    [
        ("roadster", CarParams::roadster()),
        ("hatchback 4x4", CarParams::hatchback_4x4()),
        ("city car", CarParams::city_car()),
        ("cup hatchback", CarParams::cup_hatchback()),
        ("saloon", CarParams::saloon()),
        ("bus", CarParams::bus()),
    ]
}

fn neutral(mut p: CarParams) -> Car {
    p.start_gear = 0;
    Car::new(p)
}

/// What a drop did: the centre of mass at rest in that attitude, the highest it went back
/// up after the first impact (above its rest height), and any fault.
struct Drop {
    rebound: f64,
    /// The vertical speed the centre of mass leaves the first impact with, over the
    /// speed it came down with (a restitution) [-].
    restitution: f64,
    /// How upright the body is at its highest after the impact (its up axis's height).
    up_at_top: f64,
    fault: Option<String>,
}

/// The car at rest in the attitude `rot` on flat ground: let go from a little height and
/// settled 4 s. Returns the centre of mass's height and the chassis pose.
fn at_rest(car: &mut Car, rot: UnitQuaternion<f64>) -> (f64, Isometry3<f64>) {
    car.set_pose(Vector3::new(0.0, 2.0, 0.0), rot);
    car.set_motion(Vector3::zeros(), Vector3::zeros());
    for _ in 0..4000 {
        car.step(DT, &Controls::default());
    }
    (car.cg_position().y, car.chassis_pose())
}

/// `car` dropped in the attitude it rests in at `rest` (`at_rest`), its centre of mass
/// released `h` [m] above its height there, no motion. The car is first put back as built
/// (`Car::reset`), so every drop starts from the same state.
fn drop(car: &mut Car, (rest_y, rest): (f64, Isometry3<f64>), h: f64) -> Drop {
    car.reset(Vector3::zeros(), 0.0);
    let lift = h + rest_y - car_cg_for(car, &rest);
    car.set_pose(rest.translation.vector + Vector3::new(0.0, lift, 0.0), rest.rotation);
    car.set_motion(Vector3::zeros(), Vector3::zeros());
    let mut hit = false;
    let mut top = f64::NEG_INFINITY;
    let mut up_at_top = 0.0;
    let (mut v_in, mut v_out) = (0.0f64, 0.0f64);
    let mut out_done = false;
    let mut fault = None;
    for _ in 0..6000 {
        car.step(DT, &Controls::default());
        if let Some(f) = car.fault() {
            fault = Some(format!("{f:?}"));
            break;
        }
        let vy = car.velocity().y;
        if !hit {
            v_in = v_in.max(-vy);
            if vy >= 0.0 && car.cg_position().y < rest_y + 0.5 * h {
                hit = true;
            }
        } else if !out_done {
            v_out = v_out.max(vy);
            out_done = vy < 0.0;
        }
        if hit && car.cg_position().y > top {
            top = car.cg_position().y;
            up_at_top = (car.chassis_pose().rotation * Vector3::y()).y;
        }
    }
    Drop { rebound: top - rest_y, restitution: v_out / v_in.max(1e-9), up_at_top, fault }
}

/// The centre of mass of `car` placed at `pose` (to lift the car to a given height).
fn car_cg_for(car: &mut Car, pose: &Isometry3<f64>) -> f64 {
    car.set_pose(pose.translation.vector, pose.rotation);
    car.cg_position().y
}

/// Roof and side drops from 1, 3, 6 and 10 m. Regression bands: the centre of mass leaves
/// the first impact with under 0.6 of the vertical speed it came down with (found
/// 0.19-0.58: the most from the side drops at 1 m, on the tyres' sidewalls); dropped on
/// its roof it comes back up less than 0.15 h + 0.2 m over its rest height (found at most
/// 0.96 m, the roadster from 10 m; with the body's dent capped at 127 mm, 2.3-3.8 m from
/// 10 m); and no physics fault. (Dropped on its side, the roadster and the city car go
/// over onto their wheels: the height they reach is not a bounce, and is not banded.)
#[test]
fn dropped_on_roof_and_side_the_body_does_not_bounce() {
    let mut bad = Vec::new();
    let all = cars();
    let hows = [("roof", std::f64::consts::PI), ("side", std::f64::consts::FRAC_PI_2)];
    let heights = [1.0, 3.0, 6.0, 10.0];
    // (Each car and attitude in its own thread: one car, built once, found at rest in that
    // attitude, then dropped from each height.)
    let jobs: Vec<(usize, f64)> = (0..all.len()).flat_map(|c| hows.map(|(_, roll)| (c, roll))).collect();
    let drops = par_map(&jobs, |&(c, roll)| {
        let mut car = neutral(all[c].1.clone());
        let rest = at_rest(&mut car, UnitQuaternion::from_axis_angle(&Vector3::x_axis(), roll));
        heights.map(|h| drop(&mut car, rest, h))
    });
    let mut drops = drops.into_iter().flatten();
    for (name, _) in &all {
        for (how, _) in hows {
            for h in heights {
                let d = drops.next().unwrap();
                println!(
                    "{name} on its {how} from {h} m: rebound {:.2} m, restitution {:.2}, body up.y at the top {:+.2}{}",
                    d.rebound,
                    d.restitution,
                    d.up_at_top,
                    d.fault.as_deref().map_or(String::new(), |f| format!(", fault {f}"))
                );
                if d.fault.is_some() || d.restitution >= 0.6 || (how == "roof" && d.rebound > 0.15 * h + 0.2) {
                    bad.push(format!("{name} {how} {h} m: rebound {:.2} m, restitution {:.2}, fault {:?}", d.rebound, d.restitution, d.fault));
                }
            }
        }
    }
    assert!(bad.is_empty(), "{bad:#?}");
}

/// Driven at 5 m/s, in neutral, square into the face of a 1 m tall block (a square edge)
/// whose face normal lies `angle` off the world's x axis: how far the centre of mass moves
/// along the face, and how far the car turns, by the time it has stopped (3 s). The car
/// is reset (`Car::reset`) to its start, so one car serves every run.
fn into_face(car: &mut Car, angle: f64) -> (f64, f64, Option<String>) {
    let a = angle.to_radians();
    // The block's local x axis is (cos yaw, -sin yaw) in world (x, z): its face towards
    // the car at local x = -half_x, normal -ex.
    let ex = [a.cos(), -a.sin()];
    let ez = [a.sin(), a.cos()];
    let (hx, hz) = (2.0, 6.0);
    let face = [0.0, 0.0];
    let block = Feature::Block { x: face[0] + hx * ex[0], z: face[1] + hx * ex[1], half_x: hx, half_z: hz, yaw: a, height: 1.0, edge: Edge::Square { width: 0.012 } };
    car.set_terrain(Arc::new(Composite::new(0.0, &[block])));
    // The car's centre 5 m short of the face, heading +ex.
    let start = [face[0] - 5.0 * ex[0], face[1] - 5.0 * ex[1]];
    let yaw = (-ex[1]).atan2(ex[0]);
    car.reset(Vector3::new(start[0], 0.0, start[1]), yaw);
    for _ in 0..1000 {
        car.step(DT, &Controls::default());
    }
    let c0 = car.cg_position();
    let fwd0 = car.chassis_pose().rotation * Vector3::x();
    car.set_motion(Vector3::new(5.0 * fwd0.dot(&Vector3::new(ex[0], 0.0, ex[1])).signum(), 0.0, 0.0), Vector3::zeros());
    let mut fault = None;
    for _ in 0..3000 {
        car.step(DT, &Controls { brake: 0.0, ..Default::default() });
        if let Some(f) = car.fault() {
            fault = Some(format!("{f:?}"));
            break;
        }
    }
    let c1 = car.cg_position();
    let along = (c1.x - c0.x) * ez[0] + (c1.z - c0.z) * ez[1];
    let fwd1 = car.chassis_pose().rotation * Vector3::x();
    let turn = (fwd0.x * fwd1.z - fwd0.z * fwd1.x).atan2(fwd0.x * fwd1.x + fwd0.z * fwd1.z).to_degrees();
    (along, turn, fault)
}

/// Square into a tall face at 0, 10, 20, 30 and 45 degrees to the world axes: the push out
/// of the face is along its normal whatever way the face lies, so every car ends as it
/// does against the face at 0 degrees (which has some drift of its own along the face, up
/// to 8 cm with the roadster: the car's own asymmetry). Regression band: within 3 cm along
/// the face and 0.5 degrees of turn of the 0 degree run (found within 0.3 cm and 0.05
/// degrees; with the push along the nearest of 8 probe directions, up to 17 cm and 2.7
/// degrees at 10-30 degrees), and no physics fault.
#[test]
fn pushed_out_of_a_face_square_whatever_its_angle_on_the_map() {
    let mut bad = Vec::new();
    let all = cars();
    let angles = [0.0, 10.0, 20.0, 30.0, 45.0];
    // (Each car in its own thread, built once for all its runs. The square run, angle 0,
    // is the reference: a run is deterministic, so it is run once.)
    let runs = par_map(&all, |(_, p)| {
        let mut car = neutral(p.clone());
        angles.map(|a| into_face(&mut car, a))
    });
    for ((name, _), runs) in all.iter().zip(&runs) {
        let (along0, turn0, _) = runs[0];
        for (&angle, (along, turn, fault)) in angles.iter().zip(runs) {
            let (along, turn) = (*along, *turn);
            println!("{name} into a face at {angle} deg: {along:+.3} m along it, turned {turn:+.2} deg{}", fault.as_deref().map_or(String::new(), |f| format!(", fault {f}")));
            if fault.is_some() || (along - along0).abs() > 0.03 || (turn - turn0).abs() > 0.5 {
                bad.push(format!("{name} {angle} deg: along {along:+.3} m, turn {turn:+.2} deg, fault {fault:?}"));
            }
        }
    }
    assert!(bad.is_empty(), "{bad:#?}");
}

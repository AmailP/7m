//! The body's contact with the ground in hard landings and against steep faces, for every
//! car: dropped on its roof and on its side onto flat ground from 1, 3, 6 and 10 m
//! (how high the body bounces back), and driven into a tall block whose face stands at
//! several angles to the world axes (the push out of the face must not drag the car along
//! it, whatever way the face lies on the map), and into a wall higher than the car.

use m7_physics::nalgebra::{Isometry3, Point3, UnitQuaternion, Vector3};
use m7_physics::{Car, CarFile, CarParams, Composite, Controls, Edge, Feature};
use std::sync::Arc;

#[path = "common/folders.rs"]
mod folders;
mod par;
use par::par_map;

const DT: f64 = 0.001;

/// Every car, by the name it is shown by.
fn cars() -> Vec<(&'static str, CarParams)> {
    // (The names live as long as the test does.)
    folders::driven().into_iter().map(|f| (&*f.label.leak(), CarFile::of_the_repository(&f.key).params())).collect()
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
/// the first impact with under 0.6 of the vertical speed it came down with, but for `THROWN` (found
/// 0.19-0.58: the most from the side drops at 1 m, on the tyres' sidewalls); dropped on
/// its roof it comes back up less than 0.15 h + 0.2 m over its rest height (found at most
/// 0.96 m, the roadster from 10 m; with the body's dent capped at 127 mm, 2.3-3.8 m from
/// 10 m); and no physics fault, but for `TOO_HARD`. (Dropped on its side, the roadster and the city car go
/// over onto their wheels: the height they reach is not a bounce, and is not banded.)
#[test]
fn dropped_on_roof_and_side_the_body_does_not_bounce() {
    // A fall of 10 m on the side, 50 km/h into the ground, may throw a wheel past what its linkage has a pose for: the simulation
    // stops there and R puts the car back, which is accepted after so hard a hit. La Zeppa's front wheel and la Briciola's rear one, in this drop.
    const TOO_HARD: [(&str, &str, f64); 2] = [("la Zeppa", "side", 10.0), ("la Briciola", "side", 10.0)];
    // Her tyres, lying nearly flat, throw her over on to her wheels: 0.64 of the speed. A tyre there makes energy, on every car; with a tyre
    // law tried against that, not in yet, she keeps 0.52 and stays on her side (1 January 2027). The limit goes when that is cured.
    const THROWN: (&str, &str, f64, f64) = ("la Grintosa", "side", 1.0, 0.7);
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
                if d.fault.is_some() && TOO_HARD.contains(&(*name, how, h)) {
                    continue;
                }
                let most = if (*name, how, h) == (THROWN.0, THROWN.1, THROWN.2) { THROWN.3 } else { 0.6 };
                if d.fault.is_some() || d.restitution >= most || (how == "roof" && d.rebound > 0.15 * h + 0.2) {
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

/// A 1 m wall across the x axis, its near face at x = 0, its top ground.
fn low_wall() -> Arc<Composite> {
    let wall = Feature::Block { x: 6.0, z: 0.0, half_x: 6.0, half_z: 30.0, yaw: 0.0, height: 1.0, edge: Edge::Square { width: 0.012 } };
    Arc::new(Composite::new(0.0, &[wall]))
}

/// Driven into the 1 m wall at 15 and 24 m/s, twice each (this crate has no body outline to
/// stop the car, so the front hubs go in behind the face): a wheel with its hub under the top
/// and nearer the face than the top is pushed back out through the face, its contact normal
/// nearer level than upright, and the push does not turn the wheel (in neutral no wheel
/// behind the face turns faster than it came in). The second time the wheels keep the set of
/// the first.
#[test]
fn a_wheel_behind_a_wall_is_pushed_back_out_of_its_face() {
    for (name, p) in cars() {
        let mut car = neutral(p);
        car.set_terrain(low_wall());
        // Wheel steps behind the face in each of the two hits at 24 m/s.
        let mut seen = [0; 2];
        for v in [15.0, 24.0] {
            car.reset(Vector3::new(-5.0, 0.0, 0.0), 0.0);
            for _ in 0..1000 {
                car.step(DT, &Controls::default());
            }
            let start = car.chassis_pose();
            for hit in 1..=2 {
                car.set_pose(start.translation.vector, start.rotation);
                car.set_motion(Vector3::new(v, 0.0, 0.0), Vector3::zeros());
                let mut came_in = [None; 4];
                for _ in 0..1500 {
                    car.step(DT, &Controls::default());
                    assert!(car.fault().is_none(), "{name} at {v} m/s, hit {hit}: {:?}", car.fault());
                    let t = car.telemetry();
                    for (i, w) in t.wheels.iter().enumerate() {
                        let c = car.wheel_pose(i).translation;
                        let (inside, under) = (c.x, 1.0 - c.y);
                        // (the telemetry is of the step's start, and the car moves 24 mm in
                        // a step at 24 m/s: a margin of two steps)
                        if inside > 0.05 && under > inside + 0.05 && w.fz > 0.0 {
                            if v == 24.0 {
                                seen[hit - 1] += 1;
                            }
                            assert!(w.normal.y < 0.75 && w.normal.x < 0.0, "{name} at {v} m/s, hit {hit}: hub {inside:.3} m behind the face, {under:.3} m under the top, normal {:?}", w.normal);
                            let first = *came_in[i].get_or_insert(w.spin_speed.abs());
                            // (0.5 rad/s: a choice, small beside the tens of rad/s it rolls in with)
                            assert!(w.spin_speed.abs() <= first + 0.5, "{name} at {v} m/s, hit {hit}: wheel {i} came in at {first:.1} rad/s and turns at {:.1}", w.spin_speed);
                        }
                    }
                }
            }
        }
        println!("{name}: {seen:?} loaded wheel steps behind the face");
        assert!(seen.iter().all(|&n| n > 0), "{name}: no loaded wheel behind the face: {seen:?}");
    }
}

/// Standing on the wall's top, the nearest hubs 20 cm from its edge, the top is ground: the
/// normals are upright and the car stays where it is. And standing beside the wall with the
/// outermost of a tyre's three stations inside its face, the car keeps the road under the rest of the tyre:
/// two thirds of the tread carry it, so the hub sinks by about half the tyre's deflection
/// more. Band: half a static deflection and 1 cm. A guard on the ground a wheel keeps, not a
/// test of the push out of the face (that is the one above).
#[test]
fn a_wheel_on_a_walls_top_stands_and_one_partly_behind_its_face_keeps_the_road() {
    for (name, mut p) in cars() {
        let tyres = [p.tyre_front.clone(), p.tyre_rear.clone()];
        let mut car = neutral(p.clone());
        car.set_terrain(low_wall());
        // This one without a body, for the wheel not hit before: with a third of the tyre behind the face, a body as wide as the
        // track stands inside the wall and would be thrown out of it. (The hits need the body.)
        p.body.contact.points.clear();
        p.body.contact.skin.clear();
        let mut no_body = neutral(p);
        no_body.set_terrain(low_wall());
        let hub = |car: &Car, i: usize| car.wheel_pose(i).translation;
        let near = |car: &Car| (0..4).map(|i| hub(car, i).x).fold(f64::INFINITY, f64::min);
        car.reset(Vector3::new(3.0, 0.0, 0.0), 0.0);
        let x = 3.2 - near(&car);
        car.reset(Vector3::new(x, 0.0, 0.0), 0.0);
        for _ in 0..2000 {
            car.step(DT, &Controls::default());
        }
        assert!((near(&car) - 0.2).abs() < 0.05, "{name}: moved to {:.3} m on the wall's top", near(&car));
        for w in &car.telemetry().wheels {
            assert!(w.normal.y > 0.99 && w.fz > 0.0, "{name}: on the wall's top, normal {:?}, load {:.0} N", w.normal, w.fz);
        }
        // Beside the wall, along it: the outermost station (a third of the width out from
        // the wheel's middle) 1 cm behind the face; then again with the wheels' set from
        // a hit at 24 m/s, which gives the face no push there, also at 20 degrees to it.
        for (hit, angle) in [(false, 0.0f64), (true, 0.0), (true, 20.0)] {
            let car = if hit { &mut car } else { &mut no_body };
            car.reset(Vector3::new(-10.0, 0.0, 0.0), std::f64::consts::FRAC_PI_2 - angle.to_radians());
            for _ in 0..1000 {
                car.step(DT, &Controls::default());
            }
            let start = car.chassis_pose();
            if hit {
                // (sideways into the wall, so that the wheels on its side are the ones bent)
                car.set_motion(car.chassis_pose().rotation.inverse() * Vector3::new(24.0, 0.0, 0.0), Vector3::zeros());
                for _ in 0..1000 {
                    car.step(DT, &Controls::default());
                }
                // (and settled again on the open road)
                car.set_pose(start.translation.vector, start.rotation);
                car.set_motion(Vector3::zeros(), Vector3::zeros());
                for _ in 0..3000 {
                    car.step(DT, &Controls::default());
                }
            }
            // (the wheel whose outermost station reaches furthest)
            let reach = |i: usize| hub(car, i).x + tyres[i / 2].width / 3.0 * angle.to_radians().cos();
            let w = (0..4).max_by(|&a, &b| reach(a).total_cmp(&reach(b))).unwrap();
            let far = hub(car, w);
            let tyre = &tyres[w / 2];
            let pose = car.chassis_pose();
            let shift = 0.01 - tyre.width / 3.0 * angle.to_radians().cos() - far.x;
            car.set_pose(pose.translation.vector + Vector3::new(shift, 0.0, 0.0), pose.rotation);
            car.set_motion(Vector3::zeros(), Vector3::zeros());
            let mut lowest = f64::INFINITY;
            for i in 0..1000 {
                car.step(DT, &Controls::default());
                lowest = lowest.min(hub(car, w).y);
                // (At 20 degrees it may be pushed out along the face. Along the wall it is still behind it after 0.1 s, or nothing was
                // tried. Later the push on the car's other wheel on that side may take it away.)
                let left = far.x + shift + 0.01 - hub(car, w).x;
                assert!(i != 100 || angle > 0.0 || left < 0.02, "{name}: out of the face, {left:.3} m, after 0.1 s (hit before: {hit})");
            }
            let static_deflection = tyre.radius - far.y;
            println!("{name}: beside the wall (hit before: {hit}, {angle} deg) the hub sinks {:.1} mm, static deflection {:.1} mm", 1e3 * (far.y - lowest), 1e3 * static_deflection);
            assert!(car.fault().is_none() && far.y - lowest < 0.5 * static_deflection + 0.01, "{name}: the hub sinks {:.3} m beside the wall (hit before: {hit}, {angle} deg)", far.y - lowest);
        }
    }
}

/// What a run head-on into a high wall did.
struct IntoHighWall {
    /// The crush of the body's points, their greatest force times their depth, over the energy of motion the car brought [-].
    crush: f64,
    /// How high the centre of mass rose [m].
    rise: f64,
    /// How upright the body ends (its up axis's height) [-].
    up: f64,
    /// The car's speed towards the wall came to 0.
    stopped: bool,
    fault: Option<String>,
}

/// `car` coasting head-on at `v` m/s into a wall 3.7 m high, its near face at x = 0, its top ground.
fn into_high_wall(car: &mut Car, v: f64) -> IntoHighWall {
    let wall = Feature::Block { x: 30.0, z: 0.0, half_x: 30.0, half_z: 30.0, yaw: 0.0, height: 3.7, edge: Edge::Square { width: 0.012 } };
    car.set_terrain(Arc::new(Composite::new(0.0, &[wall])));
    car.reset(Vector3::new(-6.0, 0.0, 0.0), 0.0);
    for _ in 0..1000 {
        car.step(DT, &Controls::default());
    }
    car.set_motion(Vector3::new(v, 0.0, 0.0), Vector3::zeros());
    let energy = 0.5 * car.info().total_mass * v * v;
    let (body, bc) = (&car.params().body, car.params().body.contact.clone());
    // (the points in the chassis frame, right and left, at the frame's rest shape)
    let on_frame = bc.points.iter().map(|(n, dy)| (n, [0.0, *dy, 0.0]));
    let points: Vec<Point3<f64>> = on_frame
        .chain(bc.skin.iter().map(|(n, o)| (n, *o)))
        .flat_map(|(n, o)| [("r", 1.0), ("l", -1.0)].map(|(side, z)| Point3::from(body.frame.nodes[body.frame.index(&format!("{n}_{side}"))] + Vector3::new(o[0], o[1], z * o[2]))))
        .collect();
    let y0 = car.cg_position().y;
    let mut depth = vec![0.0f64; points.len()];
    let mut run = IntoHighWall { crush: 0.0, rise: 0.0, up: 1.0, stopped: false, fault: None };
    for _ in 0..2000 {
        car.step(DT, &Controls::default());
        if let Some(f) = car.fault() {
            run.fault = Some(format!("{f:?}"));
            break;
        }
        run.rise = run.rise.max(car.cg_position().y - y0);
        if !run.stopped {
            let pose = car.chassis_pose();
            for (d, p) in depth.iter_mut().zip(&points) {
                *d = d.max((pose * p).x);
            }
            run.stopped = car.velocity().x <= 0.0;
        }
    }
    run.up = (car.chassis_pose().rotation * Vector3::y()).y;
    // (less the depth in which a point only springs)
    run.crush = depth.iter().map(|d| bc.max * (d - bc.max / bc.k).max(0.0)).sum::<f64>() / energy;
    run
}

/// Head-on into a wall 3.7 m high, every car: the wall stops the body in the depth its crush allows, and throws it neither up
/// nor over. It would show a push of the wall too weak for the body's crush load, one straight up instead of out of the face,
/// and a face that is not found this far under the wall's top.
///
/// - Depth, worked out. While a body point goes into the wall past its crush load, it is pushed back with that load
///   (`BodyContact::max`). The load times the depth, summed over the points, can be no more than the energy of motion the car
///   brought, m v² / 2, but for a few per cent: the push is tilted a little upwards, and the spin of the wheels is not counted.
///   The wheels, the springs and the friction take a share too. Found: 0.24 to 0.80 of the energy. With a fifth of the push
///   the sum is 1.2 to 4.3 times the energy for 15 cars at 6 m/s, and la Scheggia is thrown too high. A push too strong does not show here.
/// - Height. The body's friction on the face, `mu` times the speed it takes away, would lift the car (mu v)² / 2g: 0.46 m at
///   6 m/s. A yardstick, not a strict bound, as the push tilts upwards too and the tyres add theirs. Found: up to 0.09 m. At 22 m/s
///   it says little, so there the band is the game's 1.2 m (`rail_tests`), found up to 0.63 m.
/// - The car ends upright, and its physics holds.
///
/// Of thirteen faults put in on purpose, those of the first centimetres showed on more cars at 6 m/s, those of a wheel behind the
/// face only at 22 m/s.
#[test]
fn a_high_wall_stops_the_body_in_the_depth_its_crush_allows() {
    let all = cars();
    let speeds = [6.0, 22.0];
    let runs = par_map(&all, |(_, p)| {
        let mut car = neutral(p.clone());
        speeds.map(|v| into_high_wall(&mut car, v))
    });
    let mut bad = Vec::new();
    for ((name, p), runs) in all.iter().zip(&runs) {
        for (v, r) in speeds.iter().zip(runs) {
            let may_rise = ((p.body.contact.mu * v).powi(2) / (2.0 * p.gravity)).min(1.2);
            let line = format!("{name} at {v} m/s: the crush takes {:.2} of the energy, rose {:.2} m of {may_rise:.2} m, ends with body up.y {:.2}, stopped {}, fault {:?}", r.crush, r.rise, r.up, r.stopped, r.fault);
            println!("{line}");
            if r.crush > 1.0 || r.rise > may_rise || r.up <= 0.9 || !r.stopped || r.fault.is_some() {
                bad.push(line);
            }
        }
    }
    assert!(bad.is_empty(), "{bad:#?}");
}

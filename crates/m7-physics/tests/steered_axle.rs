//! The steered live axle (`Suspension::SteeredLeafAxle`, `knuckle`) and the transfer's low
//! range, on a made-up car whose file is `data/steered-axle.ron`. The geometry is held against
//! figures worked out here from the pin's place and angles, apart from the car's own code.

use m7_physics::car_file::{notation, CarFile};
use m7_physics::nalgebra::{Isometry3, Rotation3, Unit, UnitQuaternion, Vector3};
use m7_physics::params::{CarParams, SteeredLeafAxle, Suspension};
use m7_physics::{Car, Controls, TransferPlace};

const DT: f64 = 0.001;
const TEXT: &str = include_str!("data/steered-axle.ron");

fn file() -> CarFile {
    CarFile::read("steered-axle.ron", TEXT).unwrap_or_else(|e| panic!("{e}"))
}

fn car() -> Car {
    Car::new(file().params())
}

fn steered(p: &CarParams) -> &SteeredLeafAxle {
    let Suspension::SteeredLeafAxle(s) = &p.front.suspension else { panic!("no steered axle") };
    s
}

/// A wheel's steer angle (positive to the left) and its lean to the right [deg].
fn angles(w: &Isometry3<f64>) -> (f64, f64) {
    // (from the wheel's axis: a knuckle's turn also rolls the wheel a little about it)
    let a = w.rotation * Vector3::z();
    let f = Vector3::y().cross(&a);
    ((-f.z).atan2(f.x).to_degrees(), (-a.y).asin().to_degrees())
}

/// The right-hand pin from the manual's angles: caster 6, inclination 10 degrees, through the
/// point 107 mm inboard of the wheel's centre at its height.
fn pin(right: bool) -> (Vector3<f64>, Unit<Vector3<f64>>) {
    let z = if right { 1.0 } else { -1.0 };
    let lean = |deg: f64| deg.to_radians().tan();
    let axis = Vector3::new(-lean(6.0), 1.0, -z * lean(10.0));
    (Vector3::new(1.186, 0.35, z * (0.7085 - 0.107)), Unit::new_normalize(axis))
}

/// A wheel turned `turn` [rad] about its pin: its centre, steer and lean.
fn turned(right: bool, turn: f64) -> (Vector3<f64>, f64, f64) {
    let (k, a) = pin(right);
    let r = Rotation3::from_axis_angle(&a, turn);
    let wheel = Vector3::new(1.186, 0.35, if right { 0.7085 } else { -0.7085 });
    let pose = Isometry3::from_parts((k + r * (wheel - k)).into(), UnitQuaternion::from_rotation_matrix(&r));
    let (steer, lean) = angles(&pose);
    (pose.translation.vector, steer, lean)
}

/// The turn about the pin that steers the wheel by `steer` [deg].
fn turn_for(right: bool, steer: f64) -> f64 {
    let (mut lo, mut hi) = (-1.0, 1.0);
    for _ in 0..60 {
        let m = 0.5 * (lo + hi);
        if turned(right, m).1 < steer {
            lo = m;
        } else {
            hi = m;
        }
    }
    0.5 * (lo + hi)
}

/// The lock both ways, and with it each wheel's centre and lean, which follow from the pin
/// alone: worked out here by turning the wheel about it.
#[test]
fn lock_caster_and_camber_follow_from_the_pins() {
    let car = car();
    let travel = car.params().steering.rack_travel;
    println!("full lock {:.2} deg, toe at -30/0/+30 mm {:.3?}", car.info().full_lock_deg, car.info().front_toe_deg);
    for way in [1.0, -1.0] {
        let w = car.wheel_poses_at([0.0; 4], way * travel).expect("pose");
        let (left, right) = (angles(&w[0]), angles(&w[1]));
        println!("way {way:+}: left steer {:+.2} lean {:+.2}, right steer {:+.2} lean {:+.2}", left.0, left.1, right.0, right.1);
        // A positive way is to the right: the right wheel is then the inner one.
        let (inner, outer) = if way > 0.0 { (right.0, left.0) } else { (left.0, right.0) };
        assert!((inner + 30.5 * way).abs() < 0.05 && (outer + 26.0 * way).abs() < 0.05, "{inner} {outer}");
        for (right, w) in [(false, &w[0]), (true, &w[1])] {
            let (steer, lean) = angles(w);
            let (centre, _, by_hand) = turned(right, turn_for(right, steer));
            assert!((w.translation.vector - centre).norm() < 1e-6, "{:?} {centre:?}", w.translation.vector);
            assert!((lean - by_hand).abs() < 1e-4, "{lean} {by_hand}");
        }
        // To first order: the caster leans both wheels into the turn by caster x sin(steer),
        // the inclination leans each wheel's top outwards by inclination x (1 - cos(steer)).
        let first = |steer: f64, z: f64| -6.0 * steer.to_radians().sin() + z * 10.0 * (1.0 - steer.to_radians().cos());
        assert!((left.1 - first(left.0, -1.0)).abs() < 0.1 && (right.1 - first(right.0, 1.0)).abs() < 0.1, "{left:?} {right:?}");
    }
    // Straight ahead nothing is turned.
    let w = car.wheel_poses_at([0.0; 4], 0.0).expect("pose");
    assert!(angles(&w[0]).0.abs() < 1e-6 && angles(&w[1]).0.abs() < 1e-6);
}

/// One front wheel raised 100 mm with the steering held: the axle tilts, the drag link's ball
/// on the knuckle moves against the drop arm's, and the wheels steer by what keeps the link's
/// length. Worked out here from the axle's pose (read off the rear wheels' like: the unsteered
/// ends of a car with the same axle and no knuckles) and the link's length alone.
#[test]
fn one_wheel_up_steers_by_the_drag_links_length() {
    let p = file().params();
    let s = steered(&p).clone();
    let steering = Car::new(p.clone());
    let mut plain = p;
    plain.front.suspension = Suspension::LeafAxle(s.axle.clone());
    let plain = Car::new(plain);
    let k = &s.knuckles;
    let link = (k.drag_link_ball - k.drop_arm_ball).norm();
    for travel in [[0.1, 0.0, 0.0, 0.0], [0.0, 0.1, 0.0, 0.0], [0.05, 0.05, 0.0, 0.0]] {
        // The axle's own motion, without knuckles: from design to here.
        let axle = plain.wheel_poses_at(travel, 0.0).expect("pose")[1];
        let to = |q: Vector3<f64>| axle.translation.vector + axle.rotation * (q - s.axle.wheel_centre);
        let (centre, axis) = pin(true);
        let gap = |turn: f64| {
            let r = Rotation3::from_axis_angle(&axis, turn);
            (to(centre + r * (k.drag_link_ball - centre)) - k.drop_arm_ball).norm() - link
        };
        // The link pushes the ball to the right when it is too long: more turn to the left
        // brings the ball nearer.
        let (mut lo, mut hi) = (-0.2, 0.2);
        assert!(gap(lo) > 0.0 && gap(hi) < 0.0);
        for _ in 0..60 {
            let m = 0.5 * (lo + hi);
            if gap(m) > 0.0 {
                lo = m;
            } else {
                hi = m;
            }
        }
        let r = Rotation3::from_axis_angle(&axis, 0.5 * (lo + hi));
        let by_hand = angles(&Isometry3::from_parts(Vector3::zeros().into(), axle.rotation * UnitQuaternion::from_rotation_matrix(&r)));
        let w = steering.wheel_poses_at(travel, 0.0).expect("pose");
        let (left, right) = (angles(&w[0]), angles(&w[1]));
        println!(
            "travel {:?} mm: axle steer {:+.3}, right wheel {:+.3} (by hand {:+.3}), left {:+.3} deg",
            [1e3 * travel[0], 1e3 * travel[1]],
            angles(&axle).0,
            right.0,
            by_hand.0,
            left.0
        );
        assert!((right.0 - by_hand.0).abs() < 1e-4 && (right.1 - by_hand.1).abs() < 1e-4, "{right:?} {by_hand:?}");
        // Near straight ahead the track rod turns the left wheel nearly as much.
        assert!((left.0 - right.0).abs() < 0.3, "{left:?} {right:?}");
        assert!(right.0.abs() < 5.0);
    }
}

/// The front axle's leaves are the rear one's turned round: with both ends' figures the same
/// and mirrored fore and aft, the two axles' rates, ride and poses are mirror images.
#[test]
fn the_front_leaf_is_the_rear_one_turned_round() {
    let mut p = file().params();
    // The same axle at both ends (their masses and tracks differ in the file), no knuckles.
    let mut front = steered(&p).axle.clone();
    let Suspension::LeafAxle(rear) = &p.rear.suspension else { panic!() };
    front.wheel_centre.z = rear.wheel_centre.z;
    p.front.suspension = Suspension::LeafAxle(front);
    let car = Car::new(p);
    let i = car.info();
    println!("motion ratios {:.6?}, wheel rates {:.1?}", i.motion_ratio, i.wheel_rate);
    assert!((i.motion_ratio[0] - i.motion_ratio[2]).abs() < 1e-9 && (i.wheel_rate[0] - i.wheel_rate[1]).abs() < 1e-3);
    for s in [[0.06, 0.06], [-0.06, -0.06], [0.05, -0.03]] {
        let w = car.wheel_poses_at([s[0], s[1], s[0], s[1]], 0.0).expect("pose");
        for side in [0, 1] {
            let (f, r) = (w[side], w[side + 2]);
            let (a, b) = (f.translation.vector, r.translation.vector);
            assert!((a - Vector3::new(-b.x, b.y, b.z)).norm() < 1e-9, "{a:?} {b:?}");
            let (a, b) = (f.rotation * Vector3::z(), r.rotation * Vector3::z());
            assert!((a - Vector3::new(-b.x, b.y, b.z)).norm() < 1e-9, "{a:?} {b:?}");
        }
    }
    // Leaves that rise towards the axle's fixed eye would steer it in roll: here the axle at the
    // front turns the other way from the one at the rear, as mirror images do.
    let w = car.wheel_poses_at([0.05, -0.05, 0.05, -0.05], 0.0).expect("pose");
    let (f, r) = (angles(&w[0]).0, angles(&w[2]).0);
    assert!((f + r).abs() < 1e-6 && f.abs() > 1e-3, "{f} {r}");
}

/// The test car with stops on its knuckles.
fn with_stop(stop: Option<f64>) -> CarFile {
    let mut f = file();
    let Suspension::SteeredLeafAxle(s) = &mut f.physics.front.suspension else { panic!() };
    s.knuckles.stop_deg = stop;
    f
}

/// The car's parameters without anything that takes energy out, as far as the model allows.
fn conservative(rack: f64, stop: Option<f64>) -> Car {
    let mut p = with_stop(stop).params();
    p.n_flex = 0;
    p.settle_time = 0.5;
    for c in [&mut p.front_coilover, &mut p.rear_coilover] {
        c.bump_damping = 0.0;
        c.rebound_damping = 0.0;
    }
    for s in [&mut p.front.suspension, &mut p.rear.suspension] {
        let (Suspension::LeafAxle(la) | Suspension::SteeredLeafAxle(SteeredLeafAxle { axle: la, .. })) = s else { panic!() };
        la.interleaf_friction = 0.0;
    }
    p.driveline.spin_loss = 0.0;
    p.aero.cda = 0.0;
    p.steering.rack_travel = rack;
    // (the telemetry's torque is then all of the road's)
    p.steering.assist = None;
    let mut car = Car::new(p);
    car.shift_neutral();
    car.set_pose(Vector3::new(0.0, 30.0, 0.0), UnitQuaternion::identity());
    car
}

/// In the air, nothing damped, the steering held: the springs' and the car's energy stays what
/// it was while the axles work, the wheels standing and turning (their gyroscopic moments go
/// through the pins into the drag link), straight ahead and at half lock.
#[test]
fn energy_is_conserved_with_the_steering_held() {
    for steer in [0.0, 0.5] {
        for spin in [0.0, 40.0] {
            let mut car = conservative(0.0742845, None);
            let c = Controls { steer, ..Default::default() };
            // The steering reaches its place (its lag is 30 ms), then the wheels are spun up.
            for _ in 0..600 {
                car.step(DT, &c);
            }
            car.set_pose(Vector3::new(0.0, 60.0, 0.0), UnitQuaternion::identity());
            car.set_motion(Vector3::new(spin * 0.367, 0.0, 0.0), Vector3::new(0.8, 0.3, 0.5));
            let e = |c: &Car| c.energy() + c.stored_energy();
            let e0 = e(&car);
            let (mut lo, mut hi) = (e0, e0);
            let mut swing: f64 = 0.0;
            for _ in 0..1500 {
                car.step(DT, &c);
                let v = e(&car);
                (lo, hi) = (lo.min(v), hi.max(v));
                swing = swing.max(car.stored_energy());
            }
            assert_eq!(car.fault(), None);
            println!("steer {steer}, wheels at {spin} rad/s: {e0:.2} J, range {:.4} J, stored up to {swing:.1} J", hi - lo);
            assert!(hi - lo < 7e-4 * swing, "{lo} {hi} of {swing}");
        }
    }
}

/// What the road does to the wheels reaches the driver through the drag link: driving through a
/// bend the steering pulls back to straight ahead both ways, and the assistance takes its part of it.
#[test]
fn the_steering_pulls_straight_and_the_assistance_helps() {
    let run = |assist: bool, steer: f64| {
        let mut p = file().params();
        if !assist {
            p.steering.assist = None;
        }
        let mut car = Car::new(p);
        car.set_motion(Vector3::new(10.0, 0.0, 0.0), Vector3::zeros());
        let mut torque = 0.0;
        for i in 0..2000 {
            car.step(DT, &Controls { steer, throttle: 0.15, ..Default::default() });
            if i >= 1500 {
                torque += car.telemetry().rack_torque / 500.0;
            }
        }
        assert_eq!(car.fault(), None);
        (torque, car.telemetry().yaw_rate, car.telemetry().road_wheel_angle.to_degrees())
    };
    let (right, left) = (run(false, 0.3), run(false, -0.3));
    let helped = run(true, 0.3);
    println!("at 10 m/s: right {right:.2?}, left {left:.2?}, assisted {helped:.2?} (Nm, rad/s, deg)");
    assert!(right.1 < -0.05 && left.1 > 0.05, "a turn to the right turns the car to the right");
    // `rack_torque` is what the drag link asks of the hands: against the turn.
    assert!(right.0 < -1.0 && left.0 > 1.0, "{right:?} {left:?}");
    assert!((right.0 + left.0).abs() < 0.25 * right.0.abs(), "{right:?} {left:?}");
    // The hands' torque t with the help k t^2 (k = 25 / 36) makes up the load.
    let load = helped.0.abs() + 25.0 / 36.0 * helped.0 * helped.0;
    assert!((load - right.0.abs()).abs() < 0.05 * right.0.abs(), "{load} {right:?}");
}

/// First gear's push on the road per Nm at the clutch, in low against high: the low range's
/// ratio times as much, less its loss. (`low_range_reaches_every_part_of_the_driveline` in
/// `car.rs` holds the half shafts' torques to it exactly; here it is what arrives at the tyres, to
/// 3 %: 1.5 of the mesh loss's correction step, as there, and the car's not quite steady speed.)
#[test]
fn low_range_multiplies_the_push_on_the_road() {
    let pull = |place: TransferPlace| {
        let mut p = file().params();
        // Little engine inertia: what the clutch passes on is then the engine's torque.
        p.engine.inertia = 0.02;
        let mut car = Car::new(p);
        car.set_transfer_place(place);
        assert_eq!(car.transfer_place(), place);
        // Both from an engine speed of 200 rad/s.
        let low = if place == TransferPlace::Low4 { 2.6 } else { 1.0 };
        car.set_motion(Vector3::new(200.0 / (4.03 * 3.31 * low) * 0.36, 0.0, 0.0), Vector3::zeros());
        let (mut clutch, mut push) = (0.0, 0.0);
        for i in 0..300 {
            let before = car.telemetry().speed;
            car.step(DT, &Controls { throttle: 0.25, ..Default::default() });
            if i < 200 {
                continue;
            }
            let t = car.telemetry();
            clutch += t.clutch_torque;
            // The tyres' forces, and what the wheels take before them: their rolling drag (0.016
            // of the load) and their own spinning up (four of 2.3 kg m2 and the shaft's 0.1).
            let load: f64 = t.wheels.iter().map(|w| w.fz).sum();
            push += t.wheels.iter().map(|w| w.fx).sum::<f64>() + 0.016 * load + (4.0 * 2.3 + 0.1) * (t.speed - before) / DT / 0.36f64.powi(2);
        }
        assert_eq!(car.fault(), None);
        push / clutch
    };
    let (high, low) = (pull(TransferPlace::High4), pull(TransferPlace::Low4));
    println!("push per Nm at the clutch: high {high:.2}, low {low:.2} N/Nm, ratio {:.3} (2.6 x 0.97 = {:.3})", low / high, 2.6 * 0.97);
    assert!((low / high / (2.6 * 0.97) - 1.0).abs() < 0.03, "{high} {low}");
}

/// At idle in first the car walks with the clutch closed: in low 2.7 km/h for each 700 rpm (over
/// 34.7, the tyre's 0.36 m), in high 2.6 times that. (The idle controller holds a little more than
/// 700 under this load, so the speeds are compared at that engine speed.)
#[test]
fn low_range_walks_at_idle() {
    let mut speeds = Vec::new();
    for place in [TransferPlace::High4, TransferPlace::Low4] {
        let mut car = car();
        car.set_transfer_place(place);
        car.set_motion(Vector3::new(if place == TransferPlace::Low4 { 0.8 } else { 2.0 }, 0.0, 0.0), Vector3::zeros());
        for _ in 0..8000 {
            car.step(DT, &Controls::default());
        }
        let t = car.telemetry();
        println!("{place:?}: {:.2} km/h at {:.0} rpm, clutch slip {:.0} rpm", 3.6 * t.speed, t.rpm, t.clutch_slip);
        speeds.push(3.6 * t.speed * 700.0 / t.rpm);
        assert!(t.clutch_slip.abs() < 5.0);
    }
    assert!((speeds[1] - 2.75).abs() < 0.15, "{speeds:?}");
    assert!((speeds[0] / speeds[1] - 2.6).abs() < 0.1, "{speeds:?}");
}

/// A car without a low range has the two places it had.
#[test]
fn a_car_without_a_low_range_keeps_two_places() {
    let mut car = Car::new(CarFile::of_the_repository("camoscio").params());
    assert!(!car.has_low_range());
    car.set_transfer_place(TransferPlace::Low4);
    assert_eq!(car.transfer_place(), TransferPlace::High4);
    car.set_transfer(false);
    assert_eq!(car.transfer_place(), TransferPlace::High2);
    let mut none = Car::new(CarFile::of_the_repository("piera").params());
    none.set_transfer_place(TransferPlace::Low4);
    assert!(!none.transfer_engaged() && none.transfer_place() == TransferPlace::High2);
}

/// The file says all of it: written out and read again it is the same car, and what is wrong in
/// the new parts is told with its place.
#[test]
fn the_file_says_the_axle_and_the_low_range() {
    let f = file();
    f.try_building("steered-axle.ron").unwrap_or_else(|e| panic!("{e}"));
    let again = notation().to_string_pretty(&f, Default::default()).unwrap();
    let again = CarFile::read("again", &again).unwrap_or_else(|e| panic!("{e}"));
    assert_eq!(format!("{:?}", f.params()), format!("{:?}", again.params()));
    let said = |from: &str, to: &str| {
        assert!(TEXT.contains(from), "{from}");
        CarFile::read("x", &TEXT.replacen(from, to, 1)).map(|_| ()).unwrap_err().to_string()
    };
    for (from, to, why) in [
        ("box_node: \"SB_l\"", "box_node: \"SB\"", "box_node"),
        ("drop_arm_axis: (0.0, 1.0, 0.0)", "drop_arm_axis: (0.0, 0.0, 0.0)", "drop_arm_axis"),
        ("upper_joint: (1.1744388451101, 0.46,", "upper_joint: (1.1744388451101, 0.14,", "the upper one above"),
        ("drop_arm_axis: (0.0, 1.0, 0.0),", "drop_arm_axis: (0.0, 1.0, 0.0), stop_deg: 0.0,", "stop_deg"),
        ("interleaf_friction: 0.08,", "interleaf_friction: 0.08, leaf_twist: -5.0,", "leaf_twist"),
        ("efficiency: 0.97", "efficiency: 1.97", "low_range"),
        ("full_at: 6.0", "full_at: 0.0", "assist"),
        ("knuckles: (", "knuckels: (", "knuckels"),
    ] {
        let e = said(from, to);
        assert!(e.contains(why), "{to}: {e}");
    }
}

/// Hard use of everything at once: full lock both ways over a kerb-sized step, both ranges, brakes and
/// handbrake. No fault, nothing but finite figures.
#[test]
fn rough_driving_stays_finite() {
    let mut car = car();
    for i in 0..20_000 {
        let s = i as f64 * DT;
        if i % 4000 == 0 {
            car.set_transfer_place([TransferPlace::High2, TransferPlace::High4, TransferPlace::Low4][i / 4000 % 3]);
        }
        let c = Controls {
            steer: (1.7 * s).sin().signum(),
            throttle: if s % 5.0 < 3.5 { 1.0 } else { 0.0 },
            brake: if s % 5.0 > 4.0 { 1.0 } else { 0.0 },
            handbrake: if s % 7.0 > 6.5 { 1.0 } else { 0.0 },
            ..Default::default()
        };
        car.step(DT, &c);
        assert_eq!(car.fault(), None, "at {s} s");
    }
}

/// A gearbox without synchromesh works through the low range too: changing up in low, its input
/// shaft meets the speed that the wheels ask for through the low range's gears.
#[test]
fn a_box_without_synchromesh_changes_gear_in_low() {
    let mut p = file().params();
    p.driveline.crash_box = CarFile::of_the_repository("piera").params().driveline.crash_box;
    assert!(p.driveline.crash_box.is_some());
    let mut car = Car::new(p);
    car.set_transfer_place(TransferPlace::Low4);
    car.set_motion(Vector3::new(200.0 / (4.03 * 3.31 * 2.6) * 0.36, 0.0, 0.0), Vector3::zeros());
    for i in 0..5000 {
        car.step(DT, &Controls { throttle: 0.3, shift_up: i == 500, ..Default::default() });
    }
    let t = car.telemetry();
    let wheels = 0.5 * (t.wheels[2].spin_speed + t.wheels[3].spin_speed) * 60.0 / std::f64::consts::TAU;
    println!("gear {}, input {:.0} rpm, wheels {:.1} rpm, engine {:.0} rpm", t.gear, t.gearbox_input_rpm, wheels, t.rpm);
    assert_eq!((car.fault(), t.gear), (None, 2));
    assert!((t.gearbox_input_rpm / (2.37 * 3.31 * 2.6 * wheels) - 1.0).abs() < 1e-3);
    assert!((t.rpm - t.gearbox_input_rpm).abs() < 20.0);
}

/// A change of the car while it is driven leaves the lever where it is, by rebuilding or not; to a car
/// that has no low range, in 4WD.
#[test]
fn a_change_keeps_the_levers_place() {
    let mut car = car();
    car.set_transfer_place(TransferPlace::Low4);
    let mut p = file().params();
    p.steering.assist = None;
    assert!(!car.needs_rebuild(&p));
    car.apply_params(p.clone()).unwrap();
    assert_eq!(car.transfer_place(), TransferPlace::Low4);
    p.front.caster_adjust_deg = 2.0;
    assert!(car.needs_rebuild(&p));
    car.apply_params(p.clone()).unwrap();
    assert_eq!(car.transfer_place(), TransferPlace::Low4);
    // The pins then lean back 8 degrees, and the wheel leans with its steer as they say.
    let w = car.wheel_poses_at([0.0; 4], p.steering.rack_travel).expect("pose");
    let (steer, lean) = angles(&w[1]);
    let by_hand = -8.0 * steer.to_radians().sin() + 10.0 * (1.0 - steer.to_radians().cos());
    assert!((lean - by_hand).abs() < 0.1, "steer {steer}, lean {lean}, by hand {by_hand}");
    p.drive.transfer.as_mut().unwrap().low_range = None;
    car.apply_params(p).unwrap();
    assert_eq!(car.transfer_place(), TransferPlace::High4);
}

/// The turning circle at walking pace on full lock, two-wheel drive: twice the radius of the
/// outer front tyre's middle about the turn's centre, driven. A miss: 11.56 m beside the
/// manual's 10.9 (whether that is to the tyre's middle or its outside is not known here). The
/// outer wheel's 26 degrees alone would give 2 x 2.372 / sin 26 = 10.82, but the inner one's
/// 30.5, the manual's lock, is less than the 34.5 that would go with it, so the two front
/// tyres work against each other and the car runs wider. The band is a regression band.
#[test]
fn turning_circle() {
    for way in [1.0, -1.0] {
        let mut car = car();
        car.set_motion(Vector3::new(1.5, 0.0, 0.0), Vector3::zeros());
        // The outer front wheel's track over the ground.
        let outer = if way > 0.0 { 0 } else { 1 };
        let mut at = Vec::new();
        for i in 0..40_000 {
            let v = car.telemetry().speed;
            car.step(DT, &Controls { steer: way, throttle: (0.3 * (1.5 - v)).clamp(0.0, 0.3), ..Default::default() });
            if i >= 10_000 && i % 20 == 0 {
                at.push(car.wheel_pose(outer).translation.vector);
            }
        }
        assert_eq!(car.fault(), None);
        let span = |f: fn(&Vector3<f64>) -> f64| at.iter().map(f).fold(f64::MIN, f64::max) - at.iter().map(f).fold(f64::MAX, f64::min);
        let (x, z) = (span(|p| p.x), span(|p| p.z));
        println!("way {way:+}: {x:.2} by {z:.2} m to the outer front tyre's middle, {:.2} m to its outside, at {:.2} m/s", x + 0.18, car.telemetry().speed);
        assert!((x - z).abs() < 0.05, "not a whole circle: {x} {z}");
        assert!((11.4..11.7).contains(&x), "{x}");
    }
}

/// The steering torque of a cornering car against its tyres' forces, by virtual work: the steering is
/// moved a hair with the axle held, and the work of each tyre's force on the way of the point it acts at
/// (and of the wheels' gyroscopic moment) is the hands' work. The way comes from the wheels' poses alone, so nothing of the moments
/// about the pins in the car's own code is used. Coasting, a wheel is free to roll about its axis;
/// driven, its half shaft holds it through the constant-velocity joint (the wheel's turn
/// has no part along the middle of the two shafts' directions); braked, the drum holds it to the knuckle.
#[test]
fn the_steering_torque_is_the_tyres_work() {
    #[derive(Clone, Copy, Debug, PartialEq)]
    enum Case {
        Coasting,
        Driven,
        Braked,
    }
    for case in [Case::Coasting, Case::Driven, Case::Braked] {
        for steer in [0.4, -0.4, 0.9] {
            let mut p = file().params();
            p.steering.assist = None;
            p.n_flex = 0;
            // The tyre's own moments, which the telemetry does not give, are taken out.
            for t in [&mut p.tyre_front, &mut p.tyre_rear] {
                t.trail0 = 0.0;
                t.rolling_resistance = 0.0;
            }
            let mut car = Car::new(p.clone());
            if case == Case::Driven {
                car.set_transfer_place(TransferPlace::High4);
            } else {
                car.shift_neutral();
            }
            car.set_motion(Vector3::new(8.0, 0.0, 0.0), Vector3::zeros());
            // (the telemetry is of the start of a step: so is the pose that goes with it)
            let mut body = car.chassis_pose();
            for i in 0..2000 {
                let brake = if case == Case::Braked && i > 1500 { 0.25 } else { 0.0 };
                let throttle = if case == Case::Driven { 0.5 } else { 0.0 };
                body = car.chassis_pose();
                car.step(DT, &Controls { steer, throttle, brake, ..Default::default() });
            }
            let t = car.telemetry().clone();
            assert_eq!(car.fault(), None);
            let travel = std::array::from_fn(|w| t.wheels[w].travel);
            let h = 1e-5;
            let at = |rack: f64| car.wheel_poses_at(travel, rack).expect("pose");
            let (before, now, after) = (at(t.rack - h), at(t.rack), at(t.rack + h));
            let mut work = 0.0;
            for w in 0..2 {
                let tw = &t.wheels[w];
                let a = now[w].rotation * Vector3::z();
                let turn = (after[w].rotation * before[w].rotation.inverse()).scaled_axis() / (2.0 * h);
                let shift = (after[w].translation.vector - before[w].translation.vector) / (2.0 * h);
                // The force, in the chassis frame.
                let up = body.rotation.inverse() * tw.normal;
                let ahead = up.cross(&a).normalize();
                let force = up * tw.fz + ahead * tw.fx + ahead.cross(&up) * tw.fy;
                // The wheel's own roll about its axis as the knuckle turns.
                let along = match case {
                    Case::Braked => a * 0.0,
                    // (free: its tyre has no moment about its axis, so its roll does no work)
                    Case::Coasting => a * -turn.dot(&a),
                    Case::Driven => {
                        // The inner shaft lies along the axle: from wheel centre to wheel centre, which
                        // the steer moves by next to nothing.
                        let axle = (now[1].translation.vector - now[0].translation.vector).normalize();
                        let middle = (a + axle).normalize();
                        a * -(turn.dot(&middle) / a.dot(&middle))
                    }
                };
                let arm = (body.inverse() * tw.contact).coords - now[w].translation.vector;
                work += force.dot(&(shift + (turn + along).cross(&arm)));
                // The car's turning swings the spinning wheel round: its gyroscopic moment works too.
                // (the wheel's own inertia and half the front propeller shaft's)
                let spin = -a * ((p.driveline.wheel_inertia_front + 0.05) * tw.spin_speed);
                work -= (up * t.yaw_rate).cross(&spin).dot(&turn);
            }
            let by_hand = work * p.steering.rack_per_rad;
            let fx = [t.wheels[0].fx, t.wheels[1].fx];
            println!("{case:?} steer {steer:+}: at the hands {:.2} Nm, by the tyres' work {by_hand:.2} Nm; fx {fx:.0?} N, {:.2} m/s", t.rack_torque, t.speed);
            assert!((t.rack_torque - by_hand).abs() < 0.02 * by_hand.abs() + 0.05, "{} {by_hand}", t.rack_torque);
            match case {
                Case::Coasting => {}
                Case::Driven => assert!(fx[0] > 100.0 && fx[1] > 100.0, "not driven: {fx:?}"),
                Case::Braked => assert!(fx[0] < -300.0 && fx[1] < -300.0, "not braked: {fx:?}"),
            }
        }
    }
}

/// Without stops on the knuckles (`stop_deg`): the lock with the axle hanging 100 mm, where the drag
/// link's length adds to it to the left and takes from it to the right. A figure to know, not one to
/// match.
#[test]
fn the_lock_with_the_axle_hanging() {
    let car = car();
    let travel = car.params().steering.rack_travel;
    let hanging = [-0.1, -0.1, 0.0, 0.0];
    let left = angles(&car.wheel_poses_at(hanging, -travel).expect("pose")[0]).0;
    let right = angles(&car.wheel_poses_at(hanging, travel).expect("pose")[1]).0;
    println!("inner wheel at full lock, axle 100 mm down: left {left:.1}, right {right:.1} deg (30.5 at design height)");
    assert!((36.0..40.0).contains(&left) && (-30.0..-22.0).contains(&right), "{left} {right}");
}

/// Rods that do not reach on one lock are told when the car is built or changed, not by a car that stops
/// there; and so is an assistance that has no figure.
#[test]
fn a_lock_out_of_reach_is_refused() {
    let mut f = file();
    let mut car = Car::new(f.params());
    let mut p = f.params();
    // (the ball's way to the left that these rods reach is about 130 mm, to the right 220)
    p.steering.rack_travel = 0.17;
    let before = format!("{:?}", car.params().steering);
    assert!(!car.needs_rebuild(&p));
    assert!(car.apply_params(p).unwrap_err().contains("do not reach"));
    assert_eq!(format!("{:?}", car.params().steering), before);
    let mut p = f.params();
    p.steering.assist.as_mut().unwrap().full_at = 0.0;
    assert!(car.apply_params(p).unwrap_err().contains("full_at"));
    f.physics.steering.rack_travel = 0.17;
    let e = f.try_building("x").unwrap_err().to_string();
    assert!(e.contains("do not reach"), "{e}");
}

/// The drag link may hold the left-hand knuckle, with the box on the right: the mirrored car steers as
/// the mirror image.
#[test]
fn a_mirrored_steering_steers_mirrored() {
    let p = file().params();
    let mut q = p.clone();
    if let Suspension::SteeredLeafAxle(s) = &mut q.front.suspension {
        let k = &mut s.knuckles;
        k.box_node = "SB_r".into();
        for v in [&mut k.drag_link_ball, &mut k.drop_arm_ball, &mut k.drop_arm_shaft] {
            v.z = -v.z;
        }
    }
    // The axis is still up, so a positive way is still to the right.
    let (a, b) = (Car::new(p), Car::new(q));
    for (rack, s) in [(0.05, [0.03, -0.04, 0.0, 0.0]), (-0.07, [0.0; 4])] {
        let one = a.wheel_poses_at(s, rack).expect("pose");
        let other = b.wheel_poses_at([s[1], s[0], s[3], s[2]], -rack).expect("pose");
        for (w, v) in [(0, 1), (1, 0)] {
            let (x, y) = (angles(&one[w]), angles(&other[v]));
            assert!((x.0 + y.0).abs() < 1e-6 && (x.1 + y.1).abs() < 1e-6, "{x:?} {y:?}");
        }
    }
}

/// With stops on the knuckles and a drop arm that goes further, the lock is the stop's wherever the axle
/// is: the wheel that meets it is at that angle from the axle, the other within it.
#[test]
fn a_stop_is_the_lock_wherever_the_axle_is() {
    // (The drop arm's shaft pointing up, then down: the same steering, its positive way the other way. And
    // the pins leant by the caster's adjustment.)
    for (up, caster) in [(1.0, 0.0), (-1.0, 0.0), (1.0, 3.0)] {
        a_stop_is_the_lock(up, caster);
    }
}

fn a_stop_is_the_lock(up: f64, caster: f64) {
    let build = |stop: Option<f64>| {
        let mut p = with_stop(stop).params();
        p.steering.rack_travel = 0.11;
        p.front.caster_adjust_deg = caster;
        if let Suspension::SteeredLeafAxle(s) = &mut p.front.suspension {
            s.knuckles.drop_arm_axis *= up;
        }
        Car::new(p)
    };
    let (car, free) = (build(Some(30.0)), build(None));
    // (It is the right-hand wheel's at the positive way: the outer one, short of its stop, with the shaft down.)
    assert!((up < 0.0 || (car.info().full_lock_deg.abs() - 30.0).abs() < 1e-6) && free.info().full_lock_deg.abs() > 35.0);
    // Each axle's place: level, hanging, up, and tilted both ways.
    for s in [[0.0, 0.0], [-0.1, -0.1], [0.08, 0.08], [0.08, -0.1], [-0.1, 0.08]] {
        let s = [s[0], s[1], 0.0, 0.0];
        for way in [0.11, -0.11] {
            // The axle's own turn, from the same axle without knuckles.
            let mut plain = file().params();
            plain.front.suspension = Suspension::LeafAxle(steered(&plain).axle.clone());
            plain.front.caster_adjust_deg = caster;
            let axle = Car::new(plain).wheel_poses_at(s, 0.0).expect("pose")[1].rotation;
            let lock = |c: &Car| {
                let w = c.wheel_poses_at(s, way).expect("pose");
                [0, 1].map(|i| angles(&Isometry3::from_parts(Vector3::zeros().into(), axle.inverse() * w[i].rotation)).0)
            };
            let (with, without) = (lock(&car), lock(&free));
            println!("travel {:?} mm, way {way:+}: {with:.2?} deg with stops, {without:.2?} without", [1e3 * s[0], 1e3 * s[1]]);
            assert!((with[0].abs().max(with[1].abs()) - 30.0).abs() < 1e-6, "{with:?}");
            assert!(with[0] * -way * up > 0.0 && with[1] * -way * up > 0.0);
        }
        // Between the stops nothing is different.
        let (a, b) = (car.wheel_poses_at(s, 0.03).unwrap(), free.wheel_poses_at(s, 0.03).unwrap());
        assert_eq!(a, b);
    }
}

/// A stop past the angle where the drag link and the knuckle's arm come into line: the car is refused, not
/// put there.
#[test]
fn a_stop_beyond_the_rods_dead_centre_is_refused() {
    let mut f = with_stop(Some(58.0));
    f.physics.steering.rack_travel = 0.11;
    let Suspension::SteeredLeafAxle(s) = &mut f.physics.front.suspension else { panic!() };
    s.knuckles.drag_link_ball = Vector3::new(1.30, 0.37, 0.72);
    let e = f.try_building("x").unwrap_err().to_string();
    assert!(e.contains("do not reach"), "{e}");
}

/// Energy with the knuckles held on their stops: what the car gains or loses is the work of the hands,
/// which hold the drop arm against the road as the axle's motion moves it.
#[test]
fn energy_on_the_stop_is_the_hands_work() {
    for steer in [1.0, -1.0] {
        for spin in [0.0, 40.0] {
            let mut car = conservative(0.11, Some(28.0));
            let c = Controls { steer, ..Default::default() };
            for _ in 0..600 {
                car.step(DT, &c);
            }
            car.set_pose(Vector3::new(0.0, 60.0, 0.0), UnitQuaternion::identity());
            car.set_motion(Vector3::new(spin * 0.367, 0.0, 0.0), Vector3::new(0.8, 0.3, 0.5));
            // (the telemetry is of the start of each step)
            let per_rad = car.params().steering.rack_per_rad;
            let e = |c: &Car| c.energy() + c.stored_energy();
            let e0 = e(&car);
            car.step(DT, &c);
            let mut last = (car.telemetry().rack, car.telemetry().rack_torque / per_rad);
            let (mut work, mut worst, mut swing, mut ways) = (0.0, 0.0f64, 0.0f64, (f64::MAX, f64::MIN));
            let mut light = 0;
            for _ in 0..1500 {
                let before = e(&car);
                car.step(DT, &c);
                let t = car.telemetry();
                assert!(t.rack_past_stop * steer > 0.0, "not on the stop");
                let now = (t.rack, t.rack_torque / per_rad);
                // The hands' force is what balances the road's.
                work -= 0.5 * (now.1 + last.1) * (now.0 - last.0);
                last = now;
                light += usize::from(now.1 == 0.0);
                ways = (ways.0.min(t.rack), ways.1.max(t.rack));
                worst = worst.max((before - e0 - work).abs());
                swing = swing.max(car.stored_energy());
            }
            assert_eq!(car.fault(), None);
            println!(
                "steer {steer:+}, wheels at {spin} rad/s: ball between {:.1} and {:.1} mm, hands' work {work:.3} J, light for {light} of 1500 ms, off by {worst:.4} J of {swing:.0}",
                1e3 * ways.0,
                1e3 * ways.1
            );
            assert!(ways.1 - ways.0 > 1e-3, "the axle did not move the ball");
            assert!(worst < 7e-4 * swing, "{worst} of {swing}");
        }
    }
}

/// Driven past its stop the car turns as at the stop and stays free of faults; the hands hold
/// what the road asks and no more, light when a slide pushes the wheels onto the stop; and turned back,
/// the wheels leave it.
#[test]
fn on_the_stop_the_hands_hold_what_the_road_asks() {
    let mut f = with_stop(Some(28.0));
    f.physics.steering.assist = None;
    let run = |travel: f64, v: f64| {
        let mut p = f.params();
        p.steering.rack_travel = travel;
        let mut car = Car::new(p);
        car.shift_neutral();
        car.set_motion(Vector3::new(v, 0.0, 0.0), Vector3::zeros());
        for _ in 0..1500 {
            car.step(DT, &Controls { steer: 1.0, ..Default::default() });
        }
        assert_eq!(car.fault(), None);
        car
    };
    // The ball's way at the stop, level: a drop arm that goes just there, and one that goes further.
    let stop = {
        let mut p = f.params();
        p.steering.rack_travel = 0.11;
        let mut car = Car::new(p);
        for _ in 0..500 {
            car.step(DT, &Controls { steer: 1.0, brake: 1.0, ..Default::default() });
        }
        car.telemetry().rack
    };
    let (just, past) = (run(stop, 6.0), run(0.11, 6.0));
    let (a, b) = (just.telemetry(), past.telemetry());
    println!("ahead: torque {:.2} Nm at the stop ({:.2} mm), {:.2} asked past it ({:.2} mm and {:.2} past)", a.rack_torque, 1e3 * a.rack, b.rack_torque, 1e3 * b.rack, 1e3 * b.rack_past_stop);
    assert!(b.rack_past_stop > 0.02 && b.rack_torque < -1.0);
    assert!((a.rack_torque - b.rack_torque).abs() < 0.05 * a.rack_torque.abs() && (a.yaw_rate - b.yaw_rate).abs() < 0.02 * a.yaw_rate.abs());
    // Sliding sideways faster than the wheels are turned, the road pushes them further over: onto the
    // stop, which the axle carries. Without a stop the hands would hold them back.
    let slide = |stop: Option<f64>, travel: f64| {
        let mut g = with_stop(stop);
        g.physics.steering.assist = None;
        g.physics.steering.rack_travel = travel;
        let mut car = Car::new(g.params());
        car.shift_neutral();
        for _ in 0..300 {
            car.step(DT, &Controls { steer: 1.0, brake: 1.0, ..Default::default() });
        }
        car.set_motion(Vector3::new(4.0, 0.0, 7.0), Vector3::zeros());
        for _ in 0..150 {
            car.step(DT, &Controls { steer: 1.0, ..Default::default() });
        }
        car.telemetry().rack_torque
    };
    let (onto, held) = (slide(Some(28.0), 0.11), slide(None, stop));
    println!("sliding sideways: {onto:.2} Nm on the stop, {held:.2} without one");
    assert!(onto == 0.0 && held > 1.0, "{onto} {held}");
    // Turned back to half, they leave the stop.
    let mut past = past;
    for _ in 0..300 {
        past.step(DT, &Controls { steer: 0.3, ..Default::default() });
    }
    let t = past.telemetry();
    assert!(t.rack_past_stop == 0.0 && (t.rack - 0.033).abs() < 1e-3, "{} {}", t.rack, t.rack_past_stop);
}

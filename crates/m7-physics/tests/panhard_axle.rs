//! The live axle on two trailing arms, torque rods and a Panhard rod (`Suspension::PanhardAxle`): its motion against the
//! geometry of its rods, its springs and dampers on levers, its energy. The car is la Paciosa with such an axle in place of
//! her own: the kind is tried by itself here, and no figure below is a real car's. La Cassapanca, who has the axle, has her own
//! tests (`tests/cassapanca.rs`).

use m7_physics::nalgebra::{Isometry3, Point3, Vector3};
use m7_physics::params::{CarParams, PanhardAxle, Suspension};
use m7_physics::{Car, CarFile, Controls, TubeKind};

const DT: f64 = 0.001;
/// The body's ends of the arm, the torque rod, and the axle's ends of both (right side).
const ARM: (Vector3<f64>, Vector3<f64>) = (Vector3::new(-0.775, 0.22, 0.545), Vector3::new(-1.2895, 0.175, 0.545));
const ROD: (Vector3<f64>, Vector3<f64>) = (Vector3::new(-0.985, 0.42, 0.42), Vector3::new(-1.2895, 0.43, 0.42));
/// The Panhard rod: the body's end on the left, the axle's on the right.
const PANHARD: (Vector3<f64>, Vector3<f64>) = (Vector3::new(-1.42, 0.38, -0.50), Vector3::new(-1.42, 0.33, 0.42));
/// Spring behind the axle, damper ahead of it: X of their tops, straight over their seats on the arm.
const SPRING_X: f64 = -1.39;
const DAMPER_X: f64 = -1.1695;
const SPRING: f64 = 17_000.0;

/// `side` 1: as above; -1: the Panhard rod the other way round.
fn params(side: f64) -> CarParams {
    let mut p = CarFile::of_the_repository("paciosa").params();
    let other = |v: Vector3<f64>| Vector3::new(v.x, v.y, side * v.z);
    let f = &mut p.body.frame;
    for (base, at) in [("RA", ARM.0), ("UA", ROD.0), ("DT", Vector3::new(SPRING_X, 0.6, 0.545)), ("SP", Vector3::new(DAMPER_X, 0.47, 0.545))] {
        for (end, z) in [("r", 1.0), ("l", -1.0)] {
            let n = f.index(&format!("{base}_{end}"));
            f.nodes[n] = Vector3::new(at.x, at.y, z * at.z);
        }
    }
    let near = if side > 0.0 { "l" } else { "r" };
    let n = f.nodes.len();
    f.names.push("PN".into());
    f.nodes.push(other(PANHARD.0));
    for base in ["SP", "DT", "RN"] {
        let to = f.index(&format!("{base}_{near}"));
        f.tubes.push((n, to, TubeKind::Main));
    }
    let Suspension::FourLink(own) = &p.rear.suspension else { panic!("la Paciosa's own axle") };
    p.rear.suspension = Suspension::PanhardAxle(PanhardAxle {
        wheel_centre: own.wheel_centre,
        arm_axle: ARM.1,
        arm_node: "RA".into(),
        rod_axle: ROD.1,
        rod_node: "UA".into(),
        panhard_axle: other(PANHARD.1),
        panhard_node: "PN".into(),
        spring_node: "DT".into(),
        damper_node: "SP".into(),
        mass: own.mass,
        cg: own.cg,
        inertia: own.inertia,
    });
    p.rear_coilover.rate = SPRING * lever(SPRING_X).powi(2);
    p
}

/// A seat's distance from the arm's pivot over the axle end's.
fn lever(x: f64) -> f64 {
    (x - ARM.0.x) / (ARM.1.x - ARM.0.x)
}

/// The axle's motion from its design place with its wheels this far up (left, right).
fn moved(car: &Car, left: f64, right: f64) -> Isometry3<f64> {
    let at = |l, r| car.wheel_poses_at([0.0, 0.0, l, r], 0.0).expect("a pose")[3];
    at(left, right) * at(0.0, 0.0).inverse()
}

/// Straight up and down, the axle's end of the Panhard rod runs on the rod's circle: sideways by what the rod's length leaves, the
/// other way with the rod the other way round, and with no turn about the vertical.
#[test]
fn the_panhard_rod_swings_the_axle_sideways() {
    for side in [1.0, -1.0] {
        let car = Car::new(params(side));
        let (b, e) = PANHARD;
        let length = (e - b).norm();
        for s in [-0.06, -0.03, 0.03, 0.06] {
            let m = moved(&car, s, s);
            let got = m.translation.vector.z + (m.rotation * PANHARD.1).z - PANHARD.1.z;
            // (By hand the end rises by s, without what the axle's pitch adds to it.)
            let by_hand = side * ((length.powi(2) - (e.y + s - b.y).powi(2)).sqrt() - (e.z - b.z));
            println!("side {side:+}, {:+.0} mm up: {:+.3} mm to the right, by hand {:+.3}", 1e3 * s, 1e3 * got, 1e3 * by_hand);
            assert!((got - by_hand).abs() < 0.4e-3, "{got} {by_hand}");
            assert!((m.rotation * Vector3::x()).z.abs() < 1e-3, "yaw in heave");
        }
    }
}

/// In roll the axle turns about a line parallel to the arms in side view, through the point where the Panhard rod crosses the car's
/// middle: the height of that line over the wheels' centres is the roll centre.
#[test]
fn it_rolls_about_the_panhard_rod() {
    let car = Car::new(params(1.0));
    let s = 1e-3;
    let (up, down) = (moved(&car, -s, s), moved(&car, s, -s));
    let sideways = |y: f64| {
        let q = Point3::new(-1.2895, y, 0.0);
        (up * q).z - (down * q).z
    };
    let (z0, z1) = (sideways(0.0), sideways(1.0));
    let height = -z0 / (z1 - z0);
    let (b, e) = PANHARD;
    let rod = b.y + (e.y - b.y) * (0.0 - b.z) / (e.z - b.z);
    let slope = (ARM.0.y - ARM.1.y) / (ARM.0.x - ARM.1.x);
    let by_hand = rod + slope * (-1.2895 - b.x);
    let yaw = |m: &Isometry3<f64>| (m.rotation * Vector3::x()).z;
    let steer = (yaw(&up) - yaw(&down)) / (2.0 * (2.0 * s / (2.0 * 0.711)));
    println!("roll centre {:.1} mm, by hand {:.1}; axle steer {steer:+.4} a radian of roll, by hand {slope:+.4}", 1e3 * height, 1e3 * by_hand);
    assert!((height - by_hand).abs() < 2e-3, "{height} {by_hand}");
    assert!((steer.abs() / slope - 1.0).abs() < 0.03, "{steer} {slope}");
}

/// The spring on the arm behind the axle works at the wheel with its rate times its lever squared, a lever above 1; the car stands on
/// its design loads, the unmirrored rod taking none of them.
#[test]
fn the_springs_lever_and_the_rest() {
    let car = Car::new(params(1.0));
    assert_eq!(car.fault(), None);
    let f = lever(SPRING_X);
    assert!(f > 1.0 && lever(DAMPER_X) < 1.0);
    let i = car.info();
    println!("lever {f:.4}; wheel rate {:.0} N/m, by hand {:.0}", i.wheel_rate[1], SPRING * f * f);
    assert!((i.wheel_rate[1] / (SPRING * f * f) - 1.0).abs() < 0.02, "{}", i.wheel_rate[1]);
    let fz = car.telemetry().wheels.map(|w| w.fz);
    println!("loads {fz:.0?} N, design {:.0?}", i.design_loads);
    for (a, b) in fz.iter().zip(i.design_loads) {
        assert!((a / b - 1.0).abs() < 0.02, "{a} {b}");
    }
}

/// In the air, nothing damped, the springs' and the car's energy stays what it was while the axle heaves and rolls on its rods. Quarter
/// steps: what is gained at a whole one is the integration's error.
#[test]
fn energy_is_conserved() {
    let mut p = params(1.0);
    p.n_flex = 0;
    p.modal_damping = 0.0;
    for c in [&mut p.front_coilover, &mut p.rear_coilover] {
        c.bump_damping = 0.0;
        c.rebound_damping = 0.0;
    }
    p.driveline.spin_loss = 0.0;
    p.aero.cda = 0.0;
    p.aero.cla_front = 0.0;
    p.aero.cla_rear = 0.0;
    p.start_gear = 0;
    let mut car = Car::new(p);
    let pose = car.chassis_pose();
    car.set_pose(pose.translation.vector + Vector3::new(0.0, 30.0, 0.0), pose.rotation);
    car.set_motion(Vector3::zeros(), Vector3::new(1.2, 0.0, 0.5));
    let e = |c: &Car| c.energy() + c.stored_energy();
    let e0 = e(&car);
    let (mut lo, mut hi, mut swing, mut apart) = (e0, e0, 0.0f64, 0.0f64);
    for _ in 0..8000 {
        car.step(0.25 * DT, &Controls::default());
        (lo, hi, swing) = (lo.min(e(&car)), hi.max(e(&car)), swing.max(car.stored_energy()));
        let w = &car.telemetry().wheels;
        apart = apart.max((w[3].travel - w[2].travel).abs());
    }
    assert_eq!(car.fault(), None);
    println!("{e0:.1} J, range {:.4} J, stored up to {swing:.1} J; rear wheels up to {:.1} mm apart", hi - lo, 1e3 * apart);
    assert!(apart > 0.005, "the axle never rolled: {apart}");
    assert!(hi - lo < 1e-4 * swing, "energy gained or lost: {}", hi - lo);
}

/// Hard use: full throttle and full brake in turn, steering, the hand brake.
#[test]
fn rough_driving_stays_finite() {
    let mut car = Car::new(params(1.0));
    for i in 0..20_000 {
        let t = i as f64 * DT;
        let c = Controls {
            steer: 0.6 * (t * 1.3).sin(),
            throttle: if (t * 0.7).sin() > 0.0 { 1.0 } else { 0.0 },
            brake: if (t * 0.7).sin() < -0.6 { 1.0 } else { 0.0 },
            handbrake: if i % 7000 < 400 { 1.0 } else { 0.0 },
            shift_up: i % 4000 == 1000 && car.gear() < 4,
            ..Default::default()
        };
        car.step(DT, &c);
    }
    assert_eq!(car.fault(), None);
    assert!(car.state().iter().all(|v| v.is_finite()));
}

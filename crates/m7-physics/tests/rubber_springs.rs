//! A spring that stiffens with its load (`params::Rubber`), and a double wishbone whose spring and damper stand elsewhere than on
//! the lower ball joint (`DoubleWishbone::spring_at`, `DoubleWishbone::damper`): shown on la Scheggia, who has neither.

use m7_physics::nalgebra::Vector3;
use m7_physics::params::{CarParams, CoilOver, DoubleWishbone, Joint, Rubber, SeparateDamper};
use m7_physics::{Car, CarFile, Controls};

fn params() -> CarParams {
    CarFile::of_the_repository("scheggia").params()
}

fn wishbone(p: &mut CarParams) -> &mut DoubleWishbone {
    p.front.double_wishbone_mut().expect("double wishbones in front")
}

/// La Scheggia's front with a spring on rubber, at its rate under `load`.
fn on_rubber(load: f64) -> CoilOver {
    CoilOver { rubber: Some(Rubber { load }), ..params().front_coilover }
}

/// Her front springs on the upper arms, below the same towers, the dampers where the coil-overs were.
fn sprung_above() -> CarParams {
    let mut p = params();
    let w = wishbone(&mut p);
    w.spring_at = Joint::Upper;
    w.damper = Some(SeparateDamper { body: w.lower_ball_joint, node: w.coilover_node.clone() });
    p
}

#[test]
fn rubber_has_its_rate_under_its_load_and_stiffens_in_proportion() {
    let spring = on_rubber(2000.0);
    let (at, h) = (0.300, 1e-6);
    let force = |len: f64| spring.spring_force(at, len);
    let slope = |len: f64| (force(len - h) - force(len + h)) / (2.0 * h);
    assert!((force(at) - 2000.0).abs() < 1e-9, "{}", force(at));
    assert!((slope(at) / spring.rate - 1.0).abs() < 1e-6, "{}", slope(at));
    for len in [0.15, 0.25, 0.35, 0.45] {
        let f = force(len);
        assert!((slope(len) / (spring.rate * f / 2000.0) - 1.0).abs() < 1e-6, "{len}: {f} N, {} N/m", slope(len));
        assert!((spring.rate_under(f) / slope(len) - 1.0).abs() < 1e-6);
        assert!((spring.length_under(f, len) - at).abs() < 1e-12, "the length under its load is found from any other");
    }
}

#[test]
fn rubbers_energy_is_the_work_done_on_it() {
    let spring = on_rubber(2000.0);
    let (at, from, to, n) = (0.300, 0.36, 0.20, 100_000);
    let dx = (from - to) / n as f64;
    let work: f64 = (0..n).map(|i| spring.spring_force(at, from - (i as f64 + 0.5) * dx) * dx).sum();
    let stored = spring.spring_energy(at, to) - spring.spring_energy(at, from);
    assert!((stored / work - 1.0).abs() < 1e-6, "{stored} J stored, {work} J done");
}

/// The coil's own law beside it, as it was.
#[test]
fn a_coil_keeps_its_law() {
    let coil = params().front_coilover;
    assert!(coil.rubber.is_none());
    assert_eq!(coil.spring_force(0.31, 0.30), coil.rate * (0.31 - 0.30));
    assert_eq!(coil.spring_force(0.30, 0.31), 0.0);
    assert_eq!(coil.spring_energy(0.31, 0.30), 0.5 * coil.rate * (0.31f64 - 0.30).powi(2));
    assert_eq!(coil.rate_under(1234.0), coil.rate);
}

/// Settled with `more` newtons pressing down over the front axle: the front wheels' mean travel [m].
fn sunk(p: &CarParams, more: f64) -> f64 {
    let mut car = Car::new(p.clone());
    for _ in 0..4000 {
        let at = car.chassis_pose() * m7_physics::nalgebra::Point3::new(p.wheelbase / 2.0, 0.4, 0.0);
        car.add_external_force(Vector3::new(0.0, -more, 0.0), at);
        car.step(0.001, &Controls::default());
    }
    assert_eq!(car.fault(), None);
    let w = &car.telemetry().wheels;
    0.5 * (w[0].travel + w[1].travel)
}

/// On rubber she stands at the design height like on coils, whatever load the rate is given for, and a second load sinks her less
/// than the first.
#[test]
fn a_car_on_rubber_stands_level_and_sinks_less_and_less() {
    let coils = Car::new(params());
    // (the driver sits on one side: the axle's rate is the mean of its two springs)
    let load = 0.5 * (coils.info().spring_preload[0] + coils.info().spring_preload[1]);
    for given in [0.5 * load, load, 2.0 * load] {
        let mut p = params();
        p.front_coilover.rubber = Some(Rubber { load: given });
        let car = Car::new(p.clone());
        assert!((car.chassis_pose().translation.y - coils.chassis_pose().translation.y).abs() < 1e-3);
        assert!((car.info().wheel_rate[0] / (coils.info().wheel_rate[0] * load / given) - 1.0).abs() < 1e-3, "{:?}", car.info().wheel_rate);
        assert_eq!(car.info().wheel_rate[1], coils.info().wheel_rate[1]);
    }
    // The stops out of reach, so that the springs alone carry.
    let mut coil = params();
    coil.front_coilover.bump_gap = 1.0;
    let mut p = coil.clone();
    p.front_coilover.rubber = Some(Rubber { load });
    let second_to_first = |p: &CarParams| {
        let (none, one, two) = (sunk(p, 0.0), sunk(p, 1000.0), sunk(p, 2000.0));
        println!("{:.1} and {:.1} mm for each 1000 N", 1e3 * (one - none), 1e3 * (two - one));
        assert!(one > none);
        (two - one) / (one - none)
    };
    let (rubber, coil) = (second_to_first(&p), second_to_first(&coil));
    assert!(rubber < 0.92 * coil, "{rubber} {coil}");
}

/// The spring on the upper ball joint and the damper on its own: she stands at the same height, the spring is drawn from the
/// tower to the upper joint, and each wheel still has one spring.
#[test]
fn a_spring_on_the_upper_arm_carries_the_car() {
    let p = sprung_above();
    let car = Car::new(p.clone());
    let same = Car::new(params());
    assert_eq!(car.fault(), None);
    assert!((car.chassis_pose().translation.y - same.chassis_pose().translation.y).abs() < 1e-3);
    let mut links = Vec::new();
    car.links(&mut links);
    let joint = p.front.double_wishbone().unwrap().upper_ball_joint;
    let (_, foot) = links[car.spring_link(1)];
    let foot = car.chassis_pose().inverse() * foot;
    assert!((foot.coords - joint).norm() < 0.01, "{foot:?} {joint:?}");
    // One unit more on each side: the damper.
    let mut before = Vec::new();
    same.links(&mut before);
    assert_eq!(links.len(), before.len() + 2);
}

/// The castor setting moves the upper ball joint, and the spring on it goes along.
#[test]
fn the_spring_goes_with_the_joint_when_castor_is_set() {
    let foot = |castor: f64| {
        let mut p = sprung_above();
        p.front.caster_adjust_deg = castor;
        let car = Car::new(p);
        let mut links = Vec::new();
        car.links(&mut links);
        (car.chassis_pose().inverse() * links[car.spring_link(1)].1).x
    };
    let p = params();
    let w = p.front.double_wishbone().unwrap();
    let back = (w.upper_ball_joint.y - w.lower_ball_joint.y) * 3f64.to_radians().tan();
    let moved = foot(0.0) - foot(3.0);
    assert!((moved - back).abs() < 1e-3, "{moved} {back}");
}

/// A separate damper brakes the wheel by its own place: with none of its damping, the car goes on heaving.
#[test]
fn the_separate_damper_damps() {
    let swing = |scale: f64| {
        let mut p = sprung_above();
        p.front_coilover.bump_damping *= scale;
        p.front_coilover.rebound_damping *= scale;
        let mut car = Car::new(p);
        let pose = car.chassis_pose();
        car.set_pose(pose.translation.vector + Vector3::new(0.0, 0.03, 0.0), pose.rotation);
        let (mut lo, mut hi) = (f64::MAX, f64::MIN);
        for i in 0..3000 {
            car.step(0.001, &Controls::default());
            if i >= 1500 {
                let t = car.telemetry().wheels[0].travel;
                (lo, hi) = (lo.min(t), hi.max(t));
            }
        }
        assert_eq!(car.fault(), None);
        hi - lo
    };
    let (damped, free) = (swing(1.0), swing(0.0));
    println!("still moving after 1.5 s: {:.2} mm damped, {:.2} mm not", 1e3 * damped, 1e3 * free);
    assert!(free > 5.0 * damped, "{damped} {free}");
}

/// With nothing damped, in the air, no energy comes or goes: the spring's force and the arm's reaction are one line's.
#[test]
fn energy_is_conserved_on_rubber_over_the_upper_arm() {
    let mut p = sprung_above();
    p.front_coilover.rubber = Some(Rubber { load: 3000.0 });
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
    let (mut off, mut swing) = (0.0f64, 0.0f64);
    for _ in 0..8000 {
        car.step(0.00025, &Controls::default());
        off = off.max((e(&car) - e0).abs());
        swing = swing.max(car.stored_energy());
    }
    assert_eq!(car.fault(), None);
    println!("{off:.5} J off, {swing:.1} J stored at most");
    assert!(off < 1e-3 * swing, "{off} J of {swing}");
}

/// What a file says wrongly of either is told.
#[test]
fn a_wrong_rubber_or_damper_is_told() {
    let path = format!("{}/../../assets/cars/scheggia/car.ron", env!("CARGO_MANIFEST_DIR"));
    let good = std::fs::read_to_string(path).unwrap();
    let said = |from: &str, to: &str| {
        assert!(good.contains(from), "{from}");
        CarFile::read("scheggia/car.ron", &good.replacen(from, to, 1)).map(|_| ()).map_err(|e| e.to_string())
    };
    let front = "coilover_second: None,";
    assert_eq!(said("rate: 21000.0,", "rate: 21000.0, rubber: (load: 2000.0),"), Ok(()));
    let e = said("rate: 21000.0,", "rate: 21000.0, rubber: (load: 0.0),").unwrap_err();
    assert!(e.contains("front suspension: springs: rubber: load is above 0"), "{e}");
    assert_eq!(said(front, "coilover_second: None, spring_at: Upper, damper: (body: (1.1, 0.14, 0.59), node: \"CT\"),"), Ok(()));
    let e = said(front, "coilover_second: None, damper: (body: (1.1, 0.14, 0.59), node: \"XX\"),").unwrap_err();
    assert!(e.contains("\"XX\" is no node"), "{e}");
    // A leaf's rate is the leaf's: rubber there would do nothing.
    let path = format!("{}/../../assets/cars/camoscio/car.ron", env!("CARGO_MANIFEST_DIR"));
    let leaves = std::fs::read_to_string(path).unwrap();
    assert!(leaves.contains("springs: ("));
    let e = CarFile::read("camoscio/car.ron", &leaves.replace("springs: (", "springs: (rubber: (load: 2000.0), ")).unwrap_err().to_string();
    assert!(e.contains("rear suspension: springs: rubber: this kind has no spring of the axle's"), "{e}");
}

//! Who sits in front (`m7_physics::occupants`): the default occupants give every car's
//! existing parameters to the bit; a passenger adds 75 kg on the seat beside the driver,
//! which the springs are not set for, so the car sags and leans; a driver on the other seat
//! is the mirror image; the race trim refuses a passenger. Every test prints its numbers
//! (`-- --nocapture`).

use m7_physics::car_file::CarFile;
use m7_physics::frame::{FrameDef, FrameModel};
use m7_physics::nalgebra::{Isometry3, Vector3};
use m7_physics::occupants::{NoPassengerSeat, OCCUPANT_KG};
use m7_physics::params::Suspension;
use m7_physics::{Car, CarParams, Controls, Occupants, Seat};

#[path = "common/folders.rs"]
mod folders;

struct Case {
    name: &'static str,
    file: CarFile,
}

impl Case {
    fn of(name: &'static str, key: &str) -> Case {
        Case { name, file: CarFile::of_the_repository(key) }
    }

    /// Who sits in front when nothing is said.
    fn default(&self) -> Occupants {
        self.file.default_occupants()
    }

    fn with(&self, occupants: Occupants) -> CarParams {
        self.file.params_for(occupants).unwrap()
    }
}

/// The cup hatchback in its road trim, which only the tests drive.
fn road_trim() -> CarFile {
    CarFile::read("peperina-road.ron", include_str!("data/peperina-road.ron")).unwrap()
}

/// Every car that takes a passenger, and the cup hatchback in its road trim: in its race trim it takes none.
fn cases() -> Vec<Case> {
    let mut all: Vec<Case> = folders::driven().into_iter().map(|f| Case::of(f.label.leak(), &f.key)).collect();
    all.retain(|c| c.name != "la Peperina");
    for c in &all {
        assert!(c.file.params_for(c.default().with_passenger()).is_ok(), "{} takes no passenger: named here if she is not to", c.name);
    }
    all.push(Case { name: "la Peperina (road)", file: road_trim() });
    all
}

/// Equal to the bit: `{:?}` prints an f64 with the digits that give it back exactly (and
/// the sign of a zero).
fn assert_same(a: &impl std::fmt::Debug, b: &impl std::fmt::Debug, what: &str) {
    assert!(format!("{a:?}") == format!("{b:?}"), "{what}: not the same");
}

/// Whether a mass's label is a driver's (not the seat's).
fn is_driver(label: &str) -> bool {
    label.contains("driver") && !label.contains("seat")
}

/// Mass [kg] and mass centre [m] of a list of lumped masses.
fn centre<'a>(f: &FrameDef, list: impl Iterator<Item = &'a (usize, f64, String)>) -> (f64, Vector3<f64>) {
    let (mut m, mut s) = (0.0, Vector3::zeros());
    for (n, kg, _) in list {
        m += kg;
        s += f.nodes[*n] * *kg;
    }
    (m, s / m)
}

/// The driver's mass and mass centre, from the frame's shares.
fn driver(f: &FrameDef) -> (f64, Vector3<f64>) {
    centre(f, f.masses.iter().filter(|m| is_driver(&m.2)))
}

/// +1 for the right seat, -1 for the left (Z is right).
fn side(s: Seat) -> f64 {
    match s {
        Seat::Left => -1.0,
        Seat::Right => 1.0,
    }
}

/// The node's name on the other side.
fn mirrored(name: &str) -> String {
    if let Some(b) = name.strip_suffix("_l") {
        format!("{b}_r")
    } else if let Some(b) = name.strip_suffix("_r") {
        format!("{b}_l")
    } else {
        name.to_string()
    }
}

/// Roll of the body, positive right side down [rad] (as the cars' own rest tests).
fn roll(car: &Car) -> f64 {
    (-(car.chassis_pose().rotation * Vector3::z()).y).asin()
}

/// Roll stiffness of the car on its tyres [Nm/rad], by hand from its parameters: each axle's
/// springs and bar in series with its two tyres, the two axles side by side. t the track:
/// - a wheel sprung on its own: its wheel rate at the wheel, k t² / 2;
/// - an anti-roll bar (force per metre of the wheels' travel difference): k t²;
/// - the transverse leaf: its eyes' coupling is such a bar at the eyes, which move by the
///   motion ratio times the wheel;
/// - the twist beam: it twists by t / arm per radian of roll (arm: bush to wheel centre);
///   its springs go by the axis a half turns about, in roll the line from its bush to the beam's
///   shear centre, in heave the bushes' line;
/// - a rigid axle on vertical springs ±z from the centreline: 2 k z²;
/// - the de Dion axle, whose coil-overs lean: 2 k r², r the distance of the coil-over's line
///   from the axle's roll centre (the A-frame's apex) in the front view, with its bar if it has one;
/// - a rigid axle's leaves, by their own twist: `leaf_twist`;
/// - the tyres: radial rate at the wheel, k t² / 2;
/// - a spring's leverage changing under its load (`Geometry::lever`), at the wheel like its rate;
/// - the sprung mass leaning out over the roll axis, which takes m g h away, h its centre's height over the axis.
fn roll_stiffness(car: &Car) -> f64 {
    let (p, i) = (car.params(), car.info());
    let f = &p.body.frame;
    let node = |base: &str| f.nodes[f.index(&format!("{base}_r"))];
    let geometry = [geometry(car, 0, 0.0), geometry(car, 1, 0.0)];
    let axis = geometry[0].roll_centre + (geometry[1].roll_centre - geometry[0].roll_centre) * (0.5 - i.sprung_cg.x / p.wheelbase);
    let mut total = -i.sprung_mass * 9.81 * (i.sprung_cg.y - axis);
    for (axle, t) in [(0usize, p.track_front), (1, p.track_rear)] {
        let k = i.wheel_rate[axle] + geometry[axle].lever;
        let own = k * t * t / 2.0;
        let suspension = match &p.axle(axle).suspension {
            Suspension::DoubleWishbone(_) | Suspension::MacPherson(_) | Suspension::TwinTrailingArm(_) | Suspension::SemiTrailing(_) => own + p.arb(axle) * t * t,
            Suspension::SwingAxle(_) => own,
            Suspension::TransverseLeaf(tl) => own + tl.leaf_coupling * (i.motion_ratio[2 * axle] * t).powi(2),
            Suspension::TwistBeam(tb) => {
                let d = node(&tb.bush_node) - tb.wheel_centre;
                // (how far a point of the arm stands off the axis, in plan: over the wheel's, its travel over the wheel's)
                let bush = node(&tb.bush_node);
                let off = |axis: Vector3<f64>| {
                    let far = |q: Vector3<f64>| (q.x - bush.x) * axis.z - (q.z - bush.z) * axis.x;
                    far(tb.spring_body) / far(tb.wheel_centre)
                };
                let (roll, heave) = (off(tb.shear_centre - bush), off(Vector3::z()));
                own * (roll / heave).powi(2) + tb.torsion_rate * (t / d.x.hypot(d.y)).powi(2)
            }
            Suspension::LeafAxle(la) => 2.0 * k * la.seat.z.powi(2) + la.leaf_twist,
            Suspension::SteeredLeafAxle(s) => 2.0 * k * s.axle.seat.z.powi(2) + s.axle.leaf_twist,
            Suspension::FourLink(fl) => 2.0 * k * fl.lower_axle.z.powi(2),
            Suspension::PanhardAxle(pa) => 2.0 * k * pa.arm_axle.z.powi(2),
            Suspension::DeDion(dd) => {
                let line = (dd.coilover_body - node(&dd.coilover_node)).normalize();
                let r = (dd.coilover_body - dd.a_frame_apex).cross(&line).x;
                2.0 * p.coilover(axle).rate * r * r + p.arb(axle) * t * t
            }
        };
        let tyres = p.tyre(axle).k_radial * t * t / 2.0;
        total += 1.0 / (1.0 / suspension + 1.0 / tyres);
    }
    total
}

/// What this proves: every builder that takes occupants, given the default ones, equals the
/// plain builder, so the two cannot drift apart. It compares today's code with itself (the
/// plain builders call the others with the default), so it cannot show that the default car
/// is the car from before occupants were data. The evidence for that is the roadster's
/// hashed trace (`tests/regression.rs`) and, for the other cars, the self-test's lines
/// compared with those saved before the change; `default_drivers_are_the_written_ones` adds
/// the drivers' rows, written out from the earlier code.
#[test]
fn default_occupants_give_the_existing_parameters() {
    let race = Case::of("la Peperina (race)", "peperina");
    for c in cases().iter().chain([&race]) {
        assert!(!c.default().passenger, "{}", c.name);
        let p = c.with(c.default());
        assert_same(&p, &c.file.params(), c.name);
        assert!(p.body.frame.aboard.is_empty(), "{}", c.name);
        // On every tyre set too: only the tyres and their rims are others.
        for t in &c.file.physics.tyres {
            let on = CarParams { tyres: t.key.clone(), tyre_front: t.front.clone(), tyre_rear: t.rear.clone(), rim: t.rim.clone(), ..p.clone() };
            assert_same(&c.file.params_on(&t.key).unwrap(), &on, c.name);
        }
        let seat = if c.name == "la Scheggia" { Seat::Right } else { Seat::Left };
        assert_eq!(c.default().driver, seat, "{}", c.name);
    }
}

/// The drivers' masses at their nodes as they were before occupants were data (written out
/// here a second time): the default path keeps them, in order, and at the same places in a
/// mass list of the same length (lengths and indices counted from the code before the
/// change, commit 0a29957).
#[test]
fn default_drivers_are_the_written_ones() {
    let shares = [("SB_l", 0.13), ("TM", 0.24), ("TF", 0.03), ("BM_l", 0.47), ("AM_l", 0.13)];
    // A row of `MASS_ITEMS` puts a node without a side in as two halves.
    let rows = |kg: f64| -> Vec<(String, f64)> {
        let mut v = Vec::new();
        for (n, s) in shares {
            if n.ends_with("_l") {
                v.push((n.to_string(), kg * s));
            } else {
                v.push((n.to_string(), kg * s * 0.5));
                v.push((n.to_string(), kg * s * 0.5));
            }
        }
        v
    };
    let own = |l: &[(&str, f64)]| -> Vec<(String, f64)> { l.iter().map(|(n, kg)| (n.to_string(), *kg)).collect() };
    let frame = |key: &str| CarFile::of_the_repository(key).params().body.frame;
    let want = [
        (
            "la Scheggia",
            frame("scheggia"),
            (78, 8..18),
            own(&[
                ("CB_r", 6.0), ("MB_r", 6.0), ("BB_r", 6.0), ("AB_r", 6.0), ("BM_r", 12.0), ("AT_r", 12.0), ("BT_r", 10.0), ("CU_r", 9.0),
                ("MT_r", 4.0), ("HT_r", 4.0),
            ]),
        ),
        ("la Piera", frame("piera"), (113, 54..59), own(&[("SB_l", 20.0), ("TM", 20.0), ("TF", 3.0), ("BM_l", 25.0), ("AM_l", 7.0)])),
        ("il Camoscio", frame("camoscio"), (130, 47..52), own(&[("SB_l", 10.0), ("TM", 18.0), ("TF", 2.0), ("BM_l", 35.0), ("AM_l", 10.0)])),
        ("la Paciosa", frame("paciosa"), (230, 143..150), rows(75.0)),
        ("la Peperina (road)", road_trim().params().body.frame, (250, 167..174), rows(75.0)),
        ("la Peperina (race)", frame("peperina"), (213, 130..137), rows(80.0)),
        ("berta", frame("berta"), (201, 104..105), own(&[("SE_l", 75.0)])),
    ];
    for (name, f, (len, at), w) in want {
        let got: Vec<(String, f64)> = f.masses.iter().filter(|m| is_driver(&m.2)).map(|m| (f.names[m.0].clone(), m.1)).collect();
        assert_same(&got, &w, name);
        let places: Vec<usize> = f.masses.iter().enumerate().filter(|(_, m)| is_driver(&m.2)).map(|(i, _)| i).collect();
        assert_eq!(f.masses.len(), len, "{name}: rows in the mass list");
        assert_eq!(places, at.collect::<Vec<usize>>(), "{name}: the driver's rows");
    }
}

#[test]
fn a_passenger_is_75_kg_on_the_seat_beside_the_driver() {
    assert_eq!(OCCUPANT_KG, 75.0);
    for c in &cases() {
        for driver_seat in [Seat::Left, Seat::Right] {
            let alone = c.with(Occupants::driver_only(driver_seat));
            let two = Occupants::driver_only(driver_seat).with_passenger();
            let p = c.with(two);
            let seat = two.passenger_seat().unwrap();
            assert_eq!(seat, driver_seat.other());
            let f = &p.body.frame;
            // The masses before stay as they are: no item, no remainder, no shell share moves.
            assert_same(&f.masses, &alone.body.frame.masses, c.name);
            assert!(f.aboard.iter().all(|m| m.2 == "passenger"), "{}", c.name);
            let (m, at) = centre(f, f.aboard.iter());
            let (md, d) = driver(f);
            println!(
                "{} (driver {driver_seat:?}): driver {md:.1} kg at x {:+.3} y {:.3} z {:+.3} m, passenger {m:.1} kg at x {:+.3} y {:.3} z {:+.3} m",
                c.name, d.x, d.y, d.z, at.x, at.y, at.z
            );
            assert!((m - OCCUPANT_KG).abs() < 1e-9 && (md - OCCUPANT_KG).abs() < 1e-9, "{} {m} {md}", c.name);
            // The driver's place, mirrored.
            assert!((at - Vector3::new(d.x, d.y, -d.z)).norm() < 1e-9, "{}", c.name);
            assert!(at.z * side(seat) > 0.1, "{}", c.name);
        }
    }
    // No passenger in the files' own masses. (That these close on each car's published mass is
    // in the cars' own tests.)
    use m7_physics::car_file::Mass;
    for c in cases() {
        for m in &c.file.physics.chassis.masses {
            if let Mass::Both(_, _, label) | Mass::At(_, _, label) | Mass::WithDriver(_, _, label) = m {
                assert_ne!(label, "passenger", "{}", c.name);
            }
        }
    }
}

/// What an axle's geometry does beside its springs' rates, by hand from the poses its linkage gives the wheels.
struct Geometry {
    /// What a spring's leverage, changing as the wheel moves, adds to the wheel's rate under the load the spring carries [N/m]. Taken as nil
    /// for torsion bars, whose arms stand level or nearly; the leaf across the car presses straight up on its eyes.
    lever: f64,
    /// The wheels' travel [m] that takes `load` more [N] a wheel, by the springs' rates along the way their feet really go.
    travel: f64,
    /// How far a contact patch goes outwards per metre of heave. A tyre's side force works on it.
    widens: f64,
    /// Height of the roll centre above the ground [m], negative below it.
    roll_centre: f64,
}

fn geometry(car: &Car, axle: usize, load: f64) -> Geometry {
    let (p, i) = (car.params(), car.info());
    let (left, h) = (2 * axle, 0.004);
    let poses = |l: f64, r: f64| {
        let mut s = [0.0; 4];
        (s[left], s[left + 1]) = (l, r);
        car.wheel_poses_at(s, 0.0).expect("a pose")
    };
    // A spring's length with its foot carried by the wheel. (Where the wheel stands is found by its height: `wheel_pose` has its spin too.)
    let mut links = Vec::new();
    car.links(&mut links);
    let chassis = car.chassis_pose().inverse();
    let stands = [left, left + 1].map(|w| {
        let (up, mut s) = ((chassis * car.wheel_pose(w)).translation.y, 0.0);
        for _ in 0..8 {
            s += up - poses(s, s)[w].translation.y;
        }
        poses(s, s)[w].inverse()
    });
    let length = |w: usize, s: f64| {
        let (top, foot) = links[car.spring_link(w)];
        (chassis * top - poses(s, s)[w] * (stands[w - left] * (chassis * foot))).norm()
    };
    let eye = |w: usize, s: f64, eye: Vector3<f64>| {
        let mirrored = Vector3::new(eye.x, eye.y, if w == left { -eye.z } else { eye.z });
        -(poses(s, s)[w] * poses(0.0, 0.0)[w].inverse() * m7_physics::nalgebra::Point3::from(mirrored)).y
    };
    let length = |w: usize, s: f64| match &p.axle(axle).suspension {
        Suspension::TwinTrailingArm(_) | Suspension::SwingAxle(_) => None,
        Suspension::TransverseLeaf(leaf) => Some(eye(w, s, leaf.lower_joint)),
        _ => Some(length(w, s)),
    };
    let (mut lever, mut travel) = (0.0, 0.0);
    for w in [left, left + 1] {
        let rate = i.wheel_rate[axle];
        let Some(rest) = length(w, 0.0) else {
            travel += 0.5 * load / rate;
            continue;
        };
        let ratio = |s: f64| (length(w, s - h).unwrap() - length(w, s + h).unwrap()) / (2.0 * h);
        assert!((ratio(0.0) - i.motion_ratio[w]).abs() < 0.005, "wheel {w}: motion ratio {}, the car's {}", ratio(0.0), i.motion_ratio[w]);
        lever += 0.5 * i.spring_preload[w] * (ratio(h) - ratio(-h)) / (2.0 * h);
        let force = |s: f64| (i.spring_preload[w] + rate / ratio(0.0).powi(2) * (rest - length(w, s).unwrap())) * ratio(s);
        let mut s = 0.0;
        for _ in 0..30 {
            s += (load - (force(s) - force(0.0))) / rate;
        }
        travel += 0.5 * s;
    }
    // Where the tyre stands, across the car.
    let tyre = p.tyre(axle);
    let patch = |wheel: &Isometry3<f64>| {
        let axle = wheel.rotation * Vector3::z();
        wheel.translation.vector.z + (axle * axle.y - Vector3::y()).normalize().z * tyre.radius
    };
    let [up, down, one, other] = [(h, h), (-h, -h), (h, -h), (-h, h)].map(|(l, r)| {
        let q = poses(l, r);
        [patch(&q[left]), patch(&q[left + 1])]
    });
    let widens = ((up[1] - up[0]) - (down[1] - down[0])) / (4.0 * h);
    let aside = ((one[0] + one[1]) - (other[0] + other[1])) / (4.0 * h);
    let track = [p.track_front, p.track_rear][axle];
    Geometry { lever, travel, widens, roll_centre: -aside * track / 2.0 }
}

/// A car at rest with a passenger, against the same car without: the springs are set for
/// the driver alone (same loads, same preloads), so the car sinks and leans to the
/// passenger's side.
#[test]
fn a_passenger_sinks_and_leans_the_car_at_rest() {
    let g = 9.81;
    for c in &cases() {
        let base = Car::new(c.with(c.default()));
        let two = c.default().with_passenger();
        let car = Car::new(c.with(two));
        assert_eq!((base.fault(), car.fault()), (None, None), "{}", c.name);
        let (a, b) = (base.info(), car.info());
        let right = side(two.passenger_seat().unwrap());

        // Mass and mass centre.
        assert!((b.total_mass - a.total_mass - OCCUPANT_KG).abs() < 1e-6, "{}: {} kg", c.name, b.total_mass - a.total_mass);
        assert!((b.cg.z - a.cg.z) * right > 0.005, "{}: centre {} -> {}", c.name, a.cg.z, b.cg.z);
        // The springs' setting does not know the passenger; nor does the frame's stiffness.
        for w in 0..4 {
            assert!((b.design_loads[w] / a.design_loads[w] - 1.0).abs() < 1e-9, "{}: design load {w}", c.name);
            assert!((b.spring_preload[w] / a.spring_preload[w] - 1.0).abs() < 1e-9, "{}: preload {w}", c.name);
        }
        assert_eq!(a.torsional_stiffness, b.torsional_stiffness, "{}", c.name);
        // The ground carries the car.
        let fz: f64 = car.telemetry().wheels.iter().map(|w| w.fz).sum();
        assert!((fz / (b.total_mass * g) - 1.0).abs() < 0.01, "{}: {fz} N", c.name);

        // Sag at mid-wheelbase, by hand: the passenger's weight shared between the axles by
        // where they sit, each axle's share over its two wheels' rates in series with their
        // tyres'. A wheel's rate is its spring's with what the axle's geometry adds (`Geometry`).
        // Taken from the run and not by hand: the tyres' side forces, so the sag does not test them (printed as `held`).
        // Left out: the frame's own flexibility; the body's further lean on its tyres, and the side forces' part in the lean; that
        // rubber cones stiffen as they are pressed; a rigid axle's leverage in roll where it is not the one in heave. Friction in
        // leaves and struts goes with sliding speed and is nil at rest.
        let x = (b.cg.x * b.total_mass - a.cg.x * a.total_mass) / OCCUPANT_KG;
        let p = car.params();
        let front = 0.5 + x / p.wheelbase;
        // (How far the body sinks at an axle: what the tyres' side forces hold is not left to the springs.)
        let sinks = |axle: usize, share: f64| {
            let load = 0.5 * OCCUPANT_KG * g * share;
            let inwards = |car: &Car| {
                let w = car.telemetry().wheels;
                0.5 * (w[2 * axle].fy - w[2 * axle + 1].fy)
            };
            let held = (inwards(&car) - inwards(&base)) * geometry(&base, axle, 0.0).widens;
            (geometry(&base, axle, load - held).travel + load / p.tyre(axle).k_radial, held)
        };
        let [(ahead, held_ahead), (behind, held_behind)] = [sinks(0, front), sinks(1, 1.0 - front)];
        let hand = 0.5 * (ahead + behind);
        let sag = base.chassis_pose().translation.vector.y - car.chassis_pose().translation.vector.y;
        let lean = roll(&car) - roll(&base);
        // Lean by hand: the passenger's moment about the centreline over the car's roll
        // stiffness.
        let z = centre(&p.body.frame, p.body.frame.aboard.iter()).1.z;
        let hand_lean = OCCUPANT_KG * g * z / roll_stiffness(&car);
        println!(
            "{}: passenger at x {x:+.3} m ({:.0} % front); sag {:.2} mm (by hand {:.2}, ratio {:.2}), lean {:+.3} deg (right side down; by hand {:+.3}, ratio {:.2}), alone {:+.3} deg, held {held_ahead:.0} and {held_behind:.0} N a wheel",
            c.name,
            100.0 * front,
            1e3 * sag,
            1e3 * hand,
            sag / hand,
            lean.to_degrees(),
            hand_lean.to_degrees(),
            lean / hand_lean,
            roll(&base).to_degrees()
        );
        assert!(sag > 0.001, "{}: sag {sag}", c.name);
        assert!(lean * right > 0.0005, "{}: lean {lean}", c.name);
        // Measured on 30 December 2026 (settled with the brakes off), every car: 0.98 to 1.07 of the estimate
        // for the sag, 0.91 to 1.02 for the lean. La Piera has the 1.07 (the next is 1.03) and la Berta the 0.91 (0.95): why is not found.
        // The bands are for every car: one that leaves them has something this estimate does not know, to be found and not allowed for.
        assert!((0.97..1.08).contains(&(sag / hand)), "{}: sag {sag} against {hand}", c.name);
        assert!((0.90..1.03).contains(&(lean / hand_lean)), "{}: lean {lean} against {hand_lean}", c.name);
    }
}

/// `Car::new` hands over a car that has finished sinking under its passenger: hardly any
/// velocity left, and the same height and roll after two more seconds at rest.
#[test]
fn a_car_with_a_passenger_is_built_at_rest() {
    // Ride height: 0.1 mm, about 1 % of the smallest sag. Roll: 0.1 mm of height between the
    // two sides of the track. Speeds: 0.3 mm/s, the residual motion the cars without a
    // passenger are built with (`tests/built`), and as roll the same at half the track.
    const HEIGHT: f64 = 1e-4;
    const SPEED: f64 = 3e-4;
    let mut failed = Vec::new();
    for c in &cases() {
        let mut car = Car::new(c.with(c.default().with_passenger()));
        let track = car.params().track_front;
        let (sinking, rolling) = (car.velocity().y, car.angular_velocity().x);
        let (y, r) = (car.chassis_pose().translation.vector.y, roll(&car));
        for _ in 0..2000 {
            car.step(0.001, &Controls::default());
        }
        let (dy, dr) = (car.chassis_pose().translation.vector.y - y, roll(&car) - r);
        println!(
            "{}: as built {:+.4} mm/s up, roll {:+.5} deg/s; over 2 s more at rest {:+.4} mm, roll {:+.5} deg (limits {:.1} mm/s, {:.4} deg/s, {:.1} mm, {:.4} deg)",
            c.name,
            1e3 * sinking,
            rolling.to_degrees(),
            1e3 * dy,
            dr.to_degrees(),
            1e3 * SPEED,
            (SPEED / (0.5 * track)).to_degrees(),
            1e3 * HEIGHT,
            (HEIGHT / track).to_degrees()
        );
        let still = sinking.abs() < SPEED && rolling.abs() < SPEED / (0.5 * track) && dy.abs() < HEIGHT && dr.abs() < HEIGHT / track;
        if car.fault().is_some() || !still {
            failed.push(c.name);
        }
    }
    assert!(failed.is_empty(), "not at rest as built: {failed:?}");
}

/// A set-up change that rebuilds the car does not level the passenger away, in any car.
#[test]
fn a_rebuild_keeps_the_passengers_sag_and_lean() {
    let change = |p: &mut CarParams| p.front.static_camber_deg -= 0.5;
    for c in &cases() {
        let name = c.name;
        let two = c.default().with_passenger();
        let right = side(two.passenger_seat().unwrap());
        let base = {
            let mut p = c.with(c.default());
            change(&mut p);
            Car::new(p)
        };
        let mut car = Car::new(c.with(two));
        let before = roll(&car);
        let mut p = car.params().clone();
        change(&mut p);
        assert!(car.needs_rebuild(&p), "{name}");
        if let Err(e) = car.apply_params(p) {
            panic!("{name}: {e}");
        }
        let hold = Controls { brake: 1.0, handbrake: 1.0, ..Default::default() };
        for _ in 0..2000 {
            car.step(0.001, &hold);
        }
        assert_eq!(car.fault(), None, "{name}");
        assert!((car.info().total_mass - base.info().total_mass - OCCUPANT_KG).abs() < 1e-6, "{name}");
        for w in 0..4 {
            assert!((car.info().design_loads[w] / base.info().design_loads[w] - 1.0).abs() < 1e-9, "{name}: wheel {w}");
        }
        let sag = base.chassis_pose().translation.vector.y - car.chassis_pose().translation.vector.y;
        let lean = roll(&car) - roll(&base);
        println!(
            "{name}: after a camber change: sag {:.2} mm, lean {:+.3} deg, roll {:+.3} deg (before the change {:+.3})",
            1e3 * sag,
            lean.to_degrees(),
            roll(&car).to_degrees(),
            before.to_degrees()
        );
        assert!(sag > 0.001, "{name}: {sag}");
        assert!(lean * right > 0.0005, "{name}: {lean}");
        // A passenger getting in is itself a rebuild.
        let mut p = c.with(two);
        change(&mut p);
        assert!(base.needs_rebuild(&p), "{name}");
    }
}

#[test]
fn a_driver_on_the_other_seat_is_the_mirror_image() {
    let race = Case::of("la Peperina (race)", "peperina");
    for c in cases().iter().chain([&race]) {
        let p = c.with(c.default());
        let q = c.with(Occupants::driver_only(c.default().driver.other()));
        let (f, h) = (&p.body.frame, &q.body.frame);
        assert_eq!(f.masses.len(), h.masses.len(), "{}", c.name);
        // Same masses with the same labels in the same order; the driver's nodes (and the
        // race car's one seat's) mirrored, all others where they were.
        let mut moved = 0.0;
        for (a, b) in f.masses.iter().zip(&h.masses) {
            assert_eq!((a.1.to_bits(), &a.2), (b.1.to_bits(), &b.2), "{}", c.name);
            if is_driver(&a.2) || a.2.starts_with("race seat") {
                assert_eq!(mirrored(&f.names[a.0]), h.names[b.0], "{}: {}", c.name, a.2);
                moved += a.1 * f.nodes[a.0].z;
            } else {
                assert_eq!(a.0, b.0, "{}: {}", c.name, a.2);
            }
        }
        let (d, e) = (driver(f).1, driver(h).1);
        assert!((e - Vector3::new(d.x, d.y, -d.z)).norm() < 1e-12, "{}", c.name);
        // The whole sprung mass: its lateral moment changes by twice what moved, the rest
        // of its centre stays.
        let fm = |p: &CarParams| FrameModel::new(p.body.frame.clone(), &p.frame_params, 0, p.flex_cap_hz);
        let (m, n) = (fm(&p), fm(&q));
        println!("{}: sprung centre z {:+.4} m, driver on the other seat {:+.4} m", c.name, m.cg.z, n.cg.z);
        assert!((m.mass - n.mass).abs() < 1e-6, "{}", c.name);
        assert!((n.mass * n.cg.z - m.mass * m.cg.z + 2.0 * moved).abs() < 1e-6, "{}", c.name);
        assert!((m.cg.x - n.cg.x).abs() < 1e-9 && (m.cg.y - n.cg.y).abs() < 1e-9, "{}", c.name);
    }
}

#[test]
fn the_race_trim_refuses_a_passenger() {
    let (race, road) = (CarFile::of_the_repository("peperina"), road_trim());
    assert_eq!(race.physics.chassis.seats, [race.default_occupants().driver]);
    assert_eq!(road.physics.chassis.seats.len(), 2);
    for driver in [Seat::Left, Seat::Right] {
        let two = Occupants::driver_only(driver).with_passenger();
        assert_eq!(race.params_for(two).err(), Some(NoPassengerSeat));
        assert!(road.params_for(two).is_ok());
        assert!(race.params_for(Occupants::driver_only(driver)).is_ok());
    }
}

/// The driver's mass centre as the shares give it, for the two cars whose comment states
/// the centre that was intended. By hand from the node coordinates (kg × m over 75 kg; Z is
/// right, the driver on the left):
///
/// City car: SB_l 20 kg at (-0.300, 0.200, -0.640), TM 20 at (-0.300, 0.180, 0), TF 3 at
/// (0.550, 0.180, 0), BM_l 25 at (-0.300, 0.800, -0.630), AM_l 7 at (0.550, 0.550, -0.630).
/// - x: (-0.300 × 65 + 0.550 × 10) / 75 = -14.0 / 75 = -0.187 m;
/// - y: (4.00 + 3.60 + 0.54 + 20.00 + 3.85) / 75 = 31.99 / 75 = 0.427 m;
/// - z: -(12.80 + 15.75 + 4.41) / 75 = -32.96 / 75 = -0.439 m.
///
/// Hatchback 4x4: SB_l 10 kg at (-0.250, 0.220, -0.700), TM 18 at (-0.250, 0.220, 0), TF 2
/// at (0.700, 0.220, 0), BM_l 35 at (-0.250, 0.850, -0.660), AM_l 10 at (0.700, 0.600,
/// -0.670).
/// - x: (-0.250 × 63 + 0.700 × 12) / 75 = -7.35 / 75 = -0.098 m;
/// - y: (2.20 + 3.96 + 0.44 + 29.75 + 6.00) / 75 = 42.35 / 75 = 0.565 m;
/// - z: -(7.00 + 23.10 + 6.70) / 75 = -36.80 / 75 = -0.491 m.
///
/// Band: 10 mm on each axis.
#[test]
fn driver_centre_from_the_shares() {
    let frame = |key: &str| CarFile::of_the_repository(key).params().body.frame;
    for (name, f, hand, intent) in [
        ("la Piera", frame("piera"), Vector3::new(-0.187, 0.427, -0.439), Vector3::new(-0.20, 0.50, -0.27)),
        ("il Camoscio", frame("camoscio"), Vector3::new(-0.098, 0.565, -0.491), Vector3::new(-0.10, 0.57, -0.35)),
    ] {
        let (m, c) = driver(&f);
        println!(
            "{name}: driver {m:.1} kg, centre from the shares x {:+.3} y {:.3} z {:+.3} m (intent x {:+.2} y {:.2} z {:+.2})",
            c.x, c.y, c.z, intent.x, intent.y, intent.z
        );
        assert!((c - hand).amax() < 0.010, "{name}: {c:?}");
        // Further outboard than intended, as the cars' comments say.
        assert!(c.z < intent.z - 0.05, "{name}: {}", c.z);
    }
}

/// The cars there were before la Lepre stand when their settling ends, alone and with a passenger: the time given after it to a car
/// that still moves changes nothing of theirs.
#[test]
fn the_earlier_cars_stand_without_more_time() {
    let earlier = ["la Scheggia", "il Camoscio", "la Piera", "la Peperina (road)", "la Paciosa", "la Berta", "la Gipippa"];
    let cases = cases();
    for name in earlier {
        assert!(cases.iter().any(|c| c.name == name), "{name} is not among the cars");
    }
    for c in cases {
        for who in [c.default(), c.default().with_passenger()] {
            let t = Car::new(c.with(who)).info().stood_after;
            println!("{}: {t:.3} s", c.name);
            assert!(t == 0.0 || !earlier.contains(&c.name), "{}: {t} s", c.name);
        }
    }
}

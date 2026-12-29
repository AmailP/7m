//! Bit-exact regression of the roadster: scripted manoeuvres whose full trace (state
//! vector, telemetry, gear, fault, link and wheel poses, energy, derived car data) is
//! hashed as raw f64 bit patterns. Any change in the floating-point result of the
//! physics, however small, changes a hash.
//!
//! The reference was recorded from the code before the car description was made
//! multi-car. A deliberate physics change must update it: run
//! `M7_REGRESSION_PRINT=1 cargo test --release -p m7-physics --test regression -- --nocapture`
//! and paste the printed table over `REFERENCE`.
//!
//! Each manoeuvre stores the hash of the whole trace, a hash per simulated second (to
//! find where a difference starts) and a few final values (bit patterns) for diagnosis.
//!
//! The hashes are of a macOS arm64 build and are compared there: elsewhere the last digits
//! differ, by the system's maths library and by the matrix products of the frame, whose code
//! is chosen by the processor. On every system the same drives are also compared with values
//! (`data/scheggia-values.txt`, written with `M7_REGRESSION_VALUES=1` after any change of
//! `REFERENCE`) within a tolerance (`STATE`, `ENDS`);
//! `a_small_change_is_outside_the_tolerance` shows how small a change it still sees.

use m7_physics::nalgebra::{Point3, UnitQuaternion, Vector3};
use m7_physics::{BumpProfile, Car, CarFile, CarParams, Composite, Controls, Edge, Feature, Telemetry, Terrain};
use std::sync::Arc;

#[path = "common/near.rs"]
mod near;
use near::{Near, EXACT_HERE};

const DT: f64 = 0.001;

/// FNV-1a over 64-bit words.
#[derive(Clone, Copy)]
struct Hash(u64);

impl Hash {
    fn new() -> Hash {
        Hash(0xcbf2_9ce4_8422_2325)
    }
}

/// What the trace is written to: the hash, or the values compared within a tolerance.
trait Sink {
    fn word(&mut self, w: u64);
    fn f(&mut self, v: f64);
    fn v3(&mut self, v: &Vector3<f64>) {
        self.f(v.x);
        self.f(v.y);
        self.f(v.z);
    }
    fn p3(&mut self, p: &Point3<f64>) {
        self.v3(&p.coords);
    }
    fn bytes(&mut self, s: &[u8]) {
        for &b in s {
            self.word(b as u64);
        }
    }
}

impl Sink for Hash {
    fn word(&mut self, w: u64) {
        for b in w.to_le_bytes() {
            self.0 ^= b as u64;
            self.0 = self.0.wrapping_mul(0x0000_0100_0000_01b3);
        }
    }
    fn f(&mut self, v: f64) {
        self.word(v.to_bits());
    }
}

impl Sink for Near {
    fn word(&mut self, w: u64) {
        Near::word(self, w);
    }
    fn f(&mut self, v: f64) {
        Near::f(self, v);
    }
}

fn hash_telemetry(h: &mut impl Sink, t: &Telemetry) {
    for v in [
        t.time,
        t.speed,
        t.rpm,
        t.throttle_actual,
        t.engine_torque,
        t.long_g,
        t.lat_g,
        t.vert_g,
        t.yaw_rate,
        t.rack_torque,
        t.rack,
        t.frame_twist_deg,
        t.clutch_slip,
        t.clutch_torque,
        t.underbody_force,
        t.lsd_torque,
        t.road_wheel_angle,
    ] {
        h.f(v);
    }
    h.word(t.gear as u64);
    h.word(t.n_modes as u64);
    for m in t.modal {
        h.f(m);
    }
    for c in t.coil_defl {
        h.f(c);
    }
    for w in &t.wheels {
        for v in [w.fz, w.fx, w.fy, w.kappa, w.alpha, w.camber, w.travel, w.spin_speed, w.sliding, w.terrain_height] {
            h.f(v);
        }
        h.p3(&w.contact);
        h.v3(&w.normal);
    }
}

/// One step's worth of trace.
fn hash_step(h: &mut impl Sink, car: &Car) {
    for &v in car.state().iter() {
        h.f(v);
    }
    h.word(car.gear() as u64);
    h.f(car.time());
    h.bytes(format!("{:?}", car.fault()).as_bytes());
    hash_telemetry(h, car.telemetry());
}

/// Geometry outputs (links, wheel poses, deformed nodes) and energy: hashed less often.
fn hash_geometry(h: &mut impl Sink, car: &Car) {
    let mut links = Vec::new();
    car.links(&mut links);
    for (a, b) in &links {
        h.p3(a);
        h.p3(b);
    }
    for w in 0..4 {
        let p = car.wheel_pose(w);
        h.v3(&p.translation.vector);
        let q = p.rotation.quaternion();
        for v in [q.w, q.i, q.j, q.k] {
            h.f(v);
        }
    }
    let mut nodes = Vec::new();
    car.deformed_nodes(10.0, &mut nodes);
    for n in &nodes {
        h.p3(n);
    }
    let mut strain = Vec::new();
    car.tube_strain(&mut strain);
    for s in strain {
        h.f(s);
    }
    h.f(car.energy());
    let c = car.chassis_pose();
    h.v3(&c.translation.vector);
}

fn hash_info(h: &mut impl Sink, car: &Car) {
    let i = car.info();
    for v in [i.total_mass, i.sprung_mass, i.unsprung_mass, i.frame_tube_mass, i.frame_panel_mass, i.torsional_stiffness, i.full_lock_deg] {
        h.f(v);
    }
    h.v3(&i.sprung_cg);
    h.v3(&i.cg);
    for v in i.sprung_inertia.iter() {
        h.f(*v);
    }
    for v in i.design_loads.iter().chain(&i.motion_ratio).chain(&i.wheel_rate).chain(&i.ride_freq_hz).chain(&i.spring_preload) {
        h.f(*v);
    }
    for v in i.front_toe_deg.iter().chain(&i.front_camber_deg).chain(&i.elastic_freqs_hz).chain(&i.retained_freqs_hz) {
        h.f(*v);
    }
    for n in [i.frame_nodes, i.frame_tubes, i.frame_elements, i.rigid_modes] {
        h.word(n as u64);
    }
}

/// Records a manoeuvre: whole-trace hash plus one hash per simulated second.
struct Rec {
    all: Hash,
    second: Hash,
    seconds: Vec<u64>,
    steps: usize,
    values: Vec<String>,
}

impl Rec {
    fn new(car: &Car) -> Rec {
        let mut r = Rec { all: Hash::new(), second: Hash::new(), seconds: Vec::new(), steps: 0, values: Vec::new() };
        hash_info(&mut r.all, car);
        hash_step(&mut r.all, car);
        hash_geometry(&mut r.all, car);
        r
    }

    fn step(&mut self, car: &mut Car, c: &Controls) {
        car.step(DT, c);
        hash_step(&mut self.all, car);
        hash_step(&mut self.second, car);
        self.steps += 1;
        if self.steps % 100 == 0 {
            hash_geometry(&mut self.all, car);
        }
        if self.steps % 1000 == 0 {
            self.seconds.push(self.second.0);
            self.second = Hash::new();
            self.values.push(state_line(car));
        }
    }

    fn finish(mut self, car: &Car) -> Outcome {
        hash_geometry(&mut self.all, car);
        if self.steps % 1000 != 0 {
            self.seconds.push(self.second.0);
        }
        let mut ends = [Near::default(), Near::default(), Near::default()];
        hash_telemetry(&mut ends[0], car.telemetry());
        hash_geometry(&mut ends[1], car);
        hash_info(&mut ends[2], car);
        self.values.push(state_line(car));
        self.values.extend(ENDS.iter().zip(&ends).map(|((name, _), e)| {
            let (words, [a, b]) = e.kept();
            format!("{name} {words:016x} {a:?} {b:?}")
        }));
        let t = car.telemetry();
        let p = car.cg_position();
        Outcome {
            hash: self.all.0,
            seconds: self.seconds,
            values: self.values,
            finals: [t.speed.to_bits(), p.x.to_bits(), p.z.to_bits(), car.engine_speed().to_bits()],
        }
    }
}

struct Outcome {
    hash: u64,
    seconds: Vec<u64>,
    finals: [u64; 4],
    /// The state after each second and at the end, then the lines of `ENDS`.
    values: Vec<String>,
}

/// The parts of the car's state compared within a tolerance: name, place and number in the
/// state vector (`Car::state`), and the tolerance (SI units). Measured at whole seconds over
/// the 13 drives, the largest move from the recorded build on one Linux x86-64 machine, and on
/// the Mac with two portable maths libraries (25 December 2026): places 5.6e-12 m, attitude 7.0e-14, speeds 2.2e-12 m/s,
/// turning 5.1e-13 rad/s, springs 1.5e-14 m, rack 1.5e-16 m, wheels 3.4e-12 rad/s, engine
/// 3.0e-11 rad/s, manifold 2.9e-14. The tolerance is ten times that (assumed margin: Windows
/// and older processors were not measured; Linux on ARM then ran this test and used at most a
/// tenth of it). The springs' rates, the wheels' angles, the tyres'
/// carcasses and the frame's bending are not here: they act on these.
const STATE: [(&str, std::ops::Range<usize>, f64); 9] = [
    ("place", 0..3, 6e-11),
    ("attitude", 3..7, 7e-13),
    ("speed", 7..10, 2e-11),
    ("turning", 10..13, 5e-12),
    ("springs", 13..17, 1.5e-13),
    ("rack", 21..22, 1.5e-15),
    ("wheels", 22..26, 3.5e-11),
    ("engine", 38..39, 3e-10),
    ("manifold", 39..40, 3e-13),
];

/// What the car says of itself at the end of a drive, as averages (`near.rs`), and their
/// tolerances: the telemetry (its averages moved by 2.0e-11 at most, measured as above; ten
/// times that), the drawn links, wheels and frame with the energy, and the car's figures (both
/// estimated, not measured: the test prints what it finds).
const ENDS: [(&str, f64); 3] = [("telemetry", 2e-10), ("geometry", 1e-9), ("figures", 1e-8)];

fn state_line(car: &Car) -> String {
    let s = car.state();
    let v: Vec<String> = STATE.iter().flat_map(|(_, r, _)| r.clone()).map(|i| format!("{:?}", s[i])).collect();
    // (gear and fault: no spaces, compared as they are)
    format!("state {}/{} {}", car.gear(), format!("{:?}", car.fault()).replace(' ', "_"), v.join(" "))
}

/// How far `now` is from `was`: the largest difference as a share of its tolerance (over 1 is
/// beyond it), and where. Another gear, fault or count is infinitely far.
fn distance(now: &[String], was: &[&str]) -> (f64, String) {
    if now.len() != was.len() {
        return (f64::INFINITY, format!("{} lines, recorded {}", now.len(), was.len()));
    }
    let mut most = (0.0, "no difference".to_string());
    let numbers = |l: &str| l.split(' ').skip(2).map(|v| v.parse::<f64>().expect("a number")).collect::<Vec<_>>();
    for (k, (n, w)) in now.iter().zip(was).enumerate() {
        let head = |l: &str| l.split(' ').take(2).map(str::to_string).collect::<Vec<_>>();
        if head(n) != head(w) {
            return (f64::INFINITY, format!("line {k}: {:?}, recorded {:?}", head(n), head(w)));
        }
        let (a, b) = (numbers(n), numbers(w));
        let parts: Vec<(&str, f64)> = match ENDS.iter().find(|e| e.0 == head(w)[0]) {
            Some(&e) => vec![e; 2],
            None => STATE.iter().flat_map(|(name, r, tol)| r.clone().map(move |_| (*name, *tol))).collect(),
        };
        assert!(a.len() == parts.len() && b.len() == parts.len(), "line {k}: {} and {} numbers, {} parts", a.len(), b.len(), parts.len());
        for ((x, y), (name, tol)) in a.iter().zip(&b).zip(parts) {
            let off = (x - y).abs();
            let share = if off.is_nan() { f64::INFINITY } else { off / tol };
            if share > most.0 {
                most = (share, format!("line {k} (one a second): {name} {x:?}, recorded {y:?}: {off:.2e} apart, {tol:.1e} allowed"));
            }
        }
    }
    most
}

const VALUES: &str = include_str!("data/scheggia-values.txt");

/// The recorded lines of a drive.
fn recorded(name: &str) -> Vec<&'static str> {
    VALUES.lines().filter_map(|l| l.split_once(": ")).filter(|l| l.0 == name).map(|l| l.1).collect()
}

#[derive(Clone, Copy)]
enum Config {
    Base,
    Engine16,
    Rigid,
}

fn params(cfg: Config) -> CarParams {
    let mut p = CarFile::of_the_repository("scheggia").params();
    match cfg {
        Config::Base => {}
        Config::Engine16 => p.engine = CarFile::of_the_repository("scheggia").engine("1.6").unwrap().clone(),
        Config::Rigid => p.n_flex = 0,
    }
    p
}

/// Slip-limited full-throttle launch with red-line upshifts, then a braking run down
/// through the gears (auto-blip downshifts).
fn launch(mut car: Car) -> Outcome {
    let mut r = Rec::new(&car);
    let mut thr: f64 = 1.0;
    let mut last_shift = -1.0;
    let mut t = 0.0;
    while t < 14.0 {
        let tl = *car.telemetry();
        let k = 0.5 * (tl.wheels[2].kappa + tl.wheels[3].kappa);
        thr = (thr + 0.04 * (0.12 - k)).clamp(0.05, 1.0);
        let mut c = Controls { throttle: thr, steer: 0.02 * (t * 0.7_f64).sin(), ..Default::default() };
        if tl.rpm > car.params().engine.limiter_rpm - 250.0 && car.gear() >= 1 && car.gear() < 5 && t - last_shift > 0.4 {
            c.shift_up = true;
            last_shift = t;
        }
        r.step(&mut car, &c);
        t += DT;
    }
    // Brake and change down every 0.8 s.
    let mut next = 0.0;
    while t < 20.0 {
        let mut c = Controls { brake: 0.7, ..Default::default() };
        if t >= next + 14.0 && car.gear() > 1 {
            c.shift_down = true;
            next += 0.8;
        }
        r.step(&mut car, &c);
        t += DT;
    }
    r.finish(&car)
}

/// Full brake from 110 km/h with a little steer, lock-up included.
fn braking(mut car: Car) -> Outcome {
    car.set_motion(Vector3::new(31.0, 0.0, 0.0), Vector3::zeros());
    let mut r = Rec::new(&car);
    for i in 0..4500 {
        let t = i as f64 * DT;
        let c = Controls { brake: if t < 0.2 { t / 0.2 } else { 1.0 }, steer: 0.05 * (t * 2.0).sin(), shift_down: i == 1500 || i == 2500, ..Default::default() };
        r.step(&mut car, &c);
    }
    r.finish(&car)
}

/// Slalom at about 70 km/h: sinusoidal steer with a PI speed hold.
fn slalom(mut car: Car) -> Outcome {
    car.set_motion(Vector3::new(19.0, 0.0, 0.0), Vector3::zeros());
    let mut r = Rec::new(&car);
    let mut ie = 0.0;
    for i in 0..7000 {
        let t = i as f64 * DT;
        let e = 19.0 - car.telemetry().speed;
        ie += e * DT;
        let thr = (0.3 + 0.3 * e + 0.2 * ie).clamp(0.0, 1.0);
        let c = Controls { throttle: thr, steer: 0.55 * (t * std::f64::consts::TAU * 0.6).sin(), ..Default::default() };
        r.step(&mut car, &c);
    }
    r.finish(&car)
}

/// Turn-in, handbrake pull, power oversteer held with countersteer, then a spin.
fn drift(mut car: Car) -> Outcome {
    car.set_motion(Vector3::new(15.0, 0.0, 0.0), Vector3::zeros());
    let mut r = Rec::new(&car);
    for i in 0..8000 {
        let t = i as f64 * DT;
        let (steer, throttle, handbrake, clutch) = if t < 0.6 {
            (-0.6 * t / 0.6, 0.3, 0.0, 0.0)
        } else if t < 1.1 {
            (-0.6, 0.0, 1.0, 1.0)
        } else if t < 5.0 {
            let yaw = car.telemetry().yaw_rate;
            ((0.35 - 0.25 * yaw).clamp(-1.0, 1.0), 1.0, 0.0, 0.0)
        } else if t < 6.0 {
            (-1.0, 1.0, 0.5, 0.0)
        } else {
            (0.0, 0.0, 0.0, 0.0)
        };
        let c = Controls { steer, throttle, handbrake, clutch, brake: if t > 7.0 { 0.5 } else { 0.0 }, ..Default::default() };
        r.step(&mut car, &c);
    }
    r.finish(&car)
}

/// Bumps, a one-sided kerb, a ramp and a platform on uneven ground.
fn rough(mut car: Car) -> Outcome {
    let feats = [
        Feature::Bump { x: 8.0, z: 0.0, half_x: 0.5, half_z: 3.0, yaw: 0.0, height: 0.08, profile: BumpProfile::Sine, side: 0.3 },
        Feature::Block { x: 20.0, z: 0.75, half_x: 3.0, half_z: 0.4, yaw: 0.05, height: 0.10, edge: Edge::Chamfer { width: 0.05 } },
        Feature::Ramp { x: 34.0, z: -0.3, half_x: 2.0, half_z: 1.5, yaw: -0.1, height: 0.18 },
        Feature::Block { x: 46.0, z: 0.0, half_x: 2.5, half_z: 3.0, yaw: 0.0, height: 0.12, edge: Edge::Square { width: 0.012 } },
        Feature::Bump { x: 58.0, z: -0.6, half_x: 0.4, half_z: 0.7, yaw: 0.3, height: 0.07, profile: BumpProfile::Trapezoid { ramp: 0.15 }, side: 0.2 },
    ];
    let t: Arc<dyn Terrain> = Arc::new(Composite::new(0.0, &feats).with_mu_scale(0.9));
    car.set_terrain(t);
    car.set_motion(Vector3::new(11.0, 0.0, 0.0), Vector3::zeros());
    let mut r = Rec::new(&car);
    let mut ie = 0.0;
    for i in 0..6500 {
        let t = i as f64 * DT;
        let e = 11.0 - car.telemetry().speed;
        ie += e * DT;
        let thr = (0.2 + 0.4 * e + 0.3 * ie).clamp(0.0, 1.0);
        let c = Controls { throttle: thr, steer: 0.04 * (t * 1.3).sin(), ..Default::default() };
        r.step(&mut car, &c);
    }
    r.finish(&car)
}

/// Dropped on its side with some motion: body contacts, rims, sidewall sliding, then a
/// reset and a reverse with the clutch pedal.
fn tumble(mut car: Car) -> Outcome {
    let rot = UnitQuaternion::from_axis_angle(&Vector3::x_axis(), 1.7) * UnitQuaternion::from_axis_angle(&Vector3::y_axis(), 0.3);
    car.set_pose(Vector3::new(0.0, 1.2, 0.0), rot);
    car.set_motion(Vector3::new(6.0, -1.0, 2.0), Vector3::new(1.5, 0.5, -0.8));
    let mut r = Rec::new(&car);
    for i in 0..3000 {
        let t = i as f64 * DT;
        let c = Controls { throttle: if t > 1.0 { 0.5 } else { 0.0 }, steer: 0.3, ..Default::default() };
        r.step(&mut car, &c);
    }
    car.reset(Vector3::new(5.0, 0.0, -3.0), 0.7);
    hash_step(&mut r.all, &car);
    for i in 0..4000 {
        let t = i as f64 * DT;
        let c = Controls {
            clutch: if t < 0.3 || (2.0..2.4).contains(&t) { 1.0 } else { 0.0 },
            throttle: if t > 0.4 { 0.4 } else { 0.0 },
            steer: -0.4,
            shift_down: i == 50 || i == 400 || i == 2100,
            shift_up: i == 2050,
            ..Default::default()
        };
        r.step(&mut car, &c);
    }
    r.finish(&car)
}

/// Set-up changes while driving: a cheap swap, a full rebuild, an engine change, and an
/// external force.
fn retune(mut car: Car) -> Outcome {
    car.set_motion(Vector3::new(14.0, 0.0, 0.0), Vector3::zeros());
    let mut r = Rec::new(&car);
    for i in 0..5000 {
        let t = i as f64 * DT;
        if i == 1000 {
            let mut p = car.params().clone();
            p.front_arb = 9000.0;
            p.driveline.lsd_preload = 80.0;
            p.tyre_rear.mux *= 0.95;
            car.apply_params(p).expect("cheap change");
        }
        if i == 2000 {
            let mut p = car.params().clone();
            p.front.static_camber_deg = -2.3;
            p.rear.static_toe_in_deg = 0.2;
            p.rear_coilover.perch_offset = 0.004;
            p.cross_weight = 0.51;
            car.apply_params(p).expect("rebuild");
            hash_info(&mut r.all, &car);
        }
        if i == 3000 {
            car.set_engine(CarFile::of_the_repository("scheggia").engine("1.6").unwrap().clone());
        }
        if (3500..3600).contains(&i) {
            car.add_external_force(Vector3::new(0.0, 0.0, 2500.0), Point3::new(car.cg_position().x + 1.0, 0.6, car.cg_position().z));
        }
        let c = Controls { throttle: 0.5 + 0.3 * (t * 1.7).sin(), steer: 0.25 * (t * 0.9).sin(), ..Default::default() };
        r.step(&mut car, &c);
    }
    r.finish(&car)
}

type Manoeuvre = fn(Car) -> Outcome;

fn cases() -> Vec<(&'static str, Config, Manoeuvre)> {
    vec![
        ("launch", Config::Base, launch as Manoeuvre),
        ("braking", Config::Base, braking),
        ("slalom", Config::Base, slalom),
        ("drift", Config::Base, drift),
        ("rough", Config::Base, rough),
        ("tumble", Config::Base, tumble),
        ("retune", Config::Base, retune),
        ("launch_1600", Config::Engine16, launch),
        ("drift_1600", Config::Engine16, drift),
        ("launch_rigid", Config::Rigid, launch),
        ("slalom_rigid", Config::Rigid, slalom),
        ("rough_rigid", Config::Rigid, rough),
        ("tumble_rigid", Config::Rigid, tumble),
    ]
}

/// (name, trace hash, per-second hashes, final speed, x, z, engine speed as bit patterns)
type Ref = (&'static str, u64, &'static [u64], [u64; 4]);

#[rustfmt::skip]
const REFERENCE: &[Ref] = &[
    ("launch", 0x7c74e67d277a9bd4, &[0x91dc8a2ec3bc7003, 0x06521b5448e19055, 0xa7c27885ae95558b, 0x3f24776520f0af8b, 0xdaf002017c6878f6, 0x7fa749d0dc44b44f, 0x4a9c35c50ef7dbc0, 0x1e1ea1cc97e2aea4, 0x4e8feabc0b7e7b28, 0x030ad6a805f92a9b, 0xaeffe61dd6b13f76, 0xdc7ad9d14b507c1f, 0x4461e1f307d6340b, 0x0f4ede4a89060a7e, 0x786fd1df98696144, 0xc2ecf40530c5187d, 0x93c47311ecf13336, 0x654c25201f728c10, 0x5f91973290544d43, 0xf0a30896b18ec64c], [0xbef2e9b8628ea378, 0x4080be1c9f00bb84, 0x40470ba0d0b18547, 0x40579c0b2a5ccf2a]),
    ("braking", 0xc7b7a6d89957ba8f, &[0x64aab5f8bfe7c19f, 0x0a85a18cdd751088, 0x055eb00d8c442dde, 0xdc4b32e4ed6b8a6e, 0xf88f32fca310c35d], [0xbf1a47e9ea415be2, 0x4043d878d7de6a92, 0x3faa2863e9a97788, 0x40579bff5ccc7d35]),
    ("slalom", 0x04823e4463ca3feb, &[0x06222becdf734b7e, 0x6ec41d7f3eea6fd8, 0xb9dafe6951d3736e, 0xe0791aa42945aac7, 0x81692b74cd2a09e8, 0x0b236ba9f277a030, 0x6707431221de8966], [0x4030c5ae89645f8d, 0x4057fe4491597d5e, 0xc03836ef0503b27d, 0x408909993b90c134]),
    ("drift", 0x45c48b79db889da1, &[0x203b2040c6e7c33f, 0xd171f513fc49e58a, 0x6e08fee102a8ab4c, 0xf90adc4de30e01f2, 0xc3b9894da239ef54, 0x3844d691f8a8aad8, 0x05ad3c41a5a2da42, 0xd29dfffb459d3df4], [0xbf84013e0f3013b3, 0x40304435dd7f6cb9, 0x400f58e767721146, 0x4057b2812a341647]),
    ("rough", 0x482a31b9d672495f, &[0x3fd18fdeb4a4f12a, 0xe38d4ef1ed79adb9, 0xf6b30cb6094d19a4, 0x5dcdedf9ea3f468a, 0xdace14804fa082b6, 0xa4c59f837f32368a, 0x08aa56575af41de5], [0x402602b9b9b765bc, 0x4051d2368ac2faba, 0x4008d0e483fa33ef, 0x407fb1c712edfa82]),
    ("tumble", 0x20db68ea1d028b9d, &[0x0d8b214bd770f828, 0x3503bb45c5f84b8a, 0x69f6be124e156b45, 0x1b7d670aba120918, 0x6b664ebd35cca063, 0x5ab916044becd395, 0x7bc2b2a8528a09dd], [0xc028b8c49ba3a69c, 0xc0315f2a78155f94, 0xc00e3225ec443d3d, 0x408700f8ce6f244a]),
    ("retune", 0x8782dfac92e743eb, &[0x7725dd52a1436a23, 0x905f716ac26c4335, 0xfb3861dabddf48bf, 0x9e13e6581ae51cb3, 0x5a8ffb3b13c4853b], [0x40301b1755833ed8, 0x4049d68b8b7e5c04, 0x404a995f6dca7843, 0x4087751daf3ebd68]),
    ("launch_1600", 0xf4023ef708f6418c, &[0x013538debab7c554, 0x890e2e2368dc408a, 0x353dc1a3ad0b87db, 0x3b969d1168087ed4, 0x433dd03f86673d72, 0x8fc6829c58219c90, 0xb3aca096eecae660, 0xe0fb6add747e4901, 0x94618dd1446c45c0, 0xb42d6305efe848dd, 0xc6d8f0e73a9f487a, 0xb56db7faa33ce193, 0xa569a5bae593214c, 0x85105e16a54e7539, 0x868823d103e061af, 0xb24c2415f6360be3, 0x74508cefb0cd24a7, 0xbd73fc393a5ba14f, 0x34d21a96cc6c9b5f, 0x39882cb55c2fd688], [0xbef2c671e8eaf385, 0x407e0709a2ba09f1, 0x4043c5fbb6459031, 0x40579a59e871120d]),
    ("drift_1600", 0xf121a42bd5a7b23e, &[0x26c01ebfa43c14b5, 0x9a9d5800e68055c5, 0x7b8ed256a5021364, 0x4fc38196a7f20907, 0x2662c6b9fda49b06, 0x5aa1074acd0cfe3a, 0xd79cdd13babd8ffa, 0x369fb96aa495342c], [0xbf66f9ed5b102769, 0x402e5c5bdfda7a39, 0xbfcb111ba59bf862, 0x40579a6c01dab75c]),
    ("launch_rigid", 0x9090e54445d88b68, &[0x22cb880590aa188c, 0xc7fc289b3505966a, 0xec11d9c96a47d11a, 0xc77240b785690dc4, 0xc5e2d19c60b79756, 0xe411a201373b79a3, 0x09b42fa773211f2c, 0x7aca3f106caac550, 0xde05b20ca8aa30e6, 0x720b9bb7ceaf1dba, 0x65b7996c299b4bf1, 0xee30386a2936221f, 0xeb899e7ad72a6625, 0x671de3afba19dfd5, 0x5f93c3a4f126fc16, 0xd7065f8540862680, 0x907cdf679e56f9d5, 0xb4763bdf352d001a, 0xa2eb6d31c6ba7cab, 0x912fc1149fa7eca3], [0xbef3eb0c7871367c, 0x4080c435b9ef8a0b, 0x4044a7397b8fe130, 0x40579c0b2a5ccf0a]),
    ("slalom_rigid", 0x1244bff63601514a, &[0xbf017fcc0c393d6c, 0x2a370b9ce76d9225, 0xcb79bd00f2f0cb51, 0x26f33d298bfab698, 0x5423f563567eadeb, 0x39b61df0fa680ea6, 0x45b2c29458c3e4c8], [0x4030191c07342cc0, 0x405a493ac551d884, 0xc02c784b189b38b6, 0x408905108111edb9]),
    ("rough_rigid", 0xefd06156fa9316a5, &[0x893062e56ee943d0, 0x46d41beacf159f77, 0x56e6604b7b1aa54f, 0xeb2d8cba50dc4d27, 0x8857a3262f5c6540, 0xf55dd1c24a740c68, 0xf107d132037d2bfe], [0x402602bd162777ac, 0x4051d2d505b7bfe4, 0x40081539fcebb7b0, 0x407fb1e0a66be76b]),
    ("tumble_rigid", 0x15ad8ee7ed2bd7ac, &[0x6cd237e414f757c6, 0xd170fed3046ebac1, 0xb1533da4d6825043, 0xf2e5012bdc272903, 0x13583cfa563aee52, 0x3a0b5dcff85b8249, 0x3378541387efe490], [0xc02902eceba1eac6, 0xc0319e1f6a4a8000, 0xc00c0c6fdd96039a, 0x4086d710c1be7a28]),
];

/// La Scheggia drives as recorded: to the last bit on the system the hashes are of, within
/// the tolerance on every system. `M7_REGRESSION_VALUES=1` writes the values' file anew, on
/// that system and from drives whose hashes hold.
#[test]
fn roadster_trace_is_bit_identical_to_reference() {
    let print = std::env::var_os("M7_REGRESSION_PRINT").is_some();
    let write = std::env::var_os("M7_REGRESSION_VALUES").is_some();
    let mut failures = Vec::new();
    let (mut table, mut values) = (String::new(), String::new());
    for (name, cfg, run) in cases() {
        let out = run(Car::new(params(cfg)));
        table += &format!(
            "    (\"{name}\", 0x{:016x}, &[{}], [{}]),\n",
            out.hash,
            out.seconds.iter().map(|h| format!("0x{h:016x}")).collect::<Vec<_>>().join(", "),
            out.finals.iter().map(|h| format!("0x{h:016x}")).collect::<Vec<_>>().join(", ")
        );
        values.extend(out.values.iter().map(|l| format!("{name}: {l}\n")));
        if !write {
            let (share, what) = distance(&out.values, &recorded(name));
            println!("{name}: at most {share:.2} of the tolerance: {what}");
            if share > 1.0 {
                failures.push(format!("{name}: {share:.2} times the tolerance: {what}"));
            }
        }
        let Some(&(_, hash, seconds, finals)) = REFERENCE.iter().find(|r| r.0 == name) else {
            failures.push(format!("{name}: no reference"));
            continue;
        };
        if hash != out.hash && EXACT_HERE {
            let first = seconds.iter().zip(&out.seconds).position(|(a, b)| a != b);
            let f = |b: &[u64; 4]| b.map(f64::from_bits);
            failures.push(format!(
                "{name}: trace differs (first differing second: {first:?}); final speed/x/z/engine reference {:?} now {:?}",
                f(&finals),
                f(&out.finals)
            ));
        }
    }
    if print {
        println!("const REFERENCE: &[Ref] = &[\n{table}];");
    }
    assert!(failures.is_empty(), "{}", failures.join("\n"));
    if write {
        assert!(EXACT_HERE, "the values are written where the hashes are of: a macOS arm64 build");
        std::fs::write(concat!(env!("CARGO_MANIFEST_DIR"), "/tests/data/scheggia-values.txt"), values).unwrap();
    }
}

/// How small a change the tolerance still sees, by five of them: four figures larger by one
/// part in a hundred million and a spring's perch by 1e-10 m each take the slalom out of it,
/// and the car as she is stays inside.
#[test]
fn a_small_change_is_outside_the_tolerance() {
    const MORE: f64 = 1.0 + 1e-8;
    type Change = (&'static str, fn(&mut CarParams));
    let changes: [Change; 5] = [
        ("the front tyres' lengthwise grip", |p| p.tyre_front.mux *= MORE),
        ("the front anti-roll bar", |p| p.front_arb *= MORE),
        ("the front camber", |p| p.front.static_camber_deg *= MORE),
        ("the differential's preload", |p| p.driveline.lsd_preload *= MORE),
        ("the rear springs' perches", |p| p.rear_coilover.perch_offset += 1e-10),
    ];
    let (share, what) = distance(&slalom(Car::new(params(Config::Base))).values, &recorded("slalom"));
    assert!(share <= 1.0, "the car as she is: {share:.2} times the tolerance: {what}");
    let mut seen = Vec::new();
    for (what, change) in changes {
        let mut p = params(Config::Base);
        change(&mut p);
        let out = slalom(Car::new(p));
        let (share, e) = distance(&out.values, &recorded("slalom"));
        println!("{what}: {share:.1} times the tolerance: {e}");
        seen.push((what, share > 1.0 && share.is_finite()));
    }
    assert!(seen.iter().all(|s| s.1), "changes the tolerance lets through: {seen:?}");
}

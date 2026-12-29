//! The circuit and the yard driven by the physics: every car in through both gates (and
//! the timed run starting), the wet pad's grip against its source band, the step cost;
//! on the Scrub Loop the R key (along the lap and the Trial, stuck in the bog, beyond a
//! windrow), the handbrake where R puts a car, the cuts across the land between the
//! lap's legs, and the windrows crossed, climbed and got off. The lap driver is
//! `loop_tests`'.

use crate::cars::CarKind;
use crate::circuit::Circuit;
use crate::controls::settings::Settings;
use crate::controls::shaping::RawInput;
use crate::course_run::{self, step, step_with, Frame, Runs};
use crate::courses::{Course, Phase, Place};
use crate::loop_tests as lt;
use crate::sim::{Sim, DT};
use crate::test_yard::{TestYard, WET_BAND, WET_MU};
use crate::training::Look;
use m7_physics::nalgebra::{Point3, Vector3};

const CARS: [(&str, CarKind, bool); 9] = [
    ("scheggia", CarKind::Scheggia, false),
    ("il Camoscio, lever out", CarKind::Camoscio, false),
    ("il Camoscio, lever in", CarKind::Camoscio, true),
    ("la Piera", CarKind::Piera, false),
    ("la Peperina", CarKind::Peperina, false),
    ("paciosa", CarKind::Paciosa, false),
    ("berta", CarKind::Berta, false),
    ("la Gipippa, lever out", CarKind::Gipippa, false),
    ("la Gipippa, lever in", CarKind::Gipippa, true),
];

/// A frame with the reset key (R) pressed on a place or not.
fn reset(on: bool) -> Frame {
    Frame {
        reset: on,
        ..Frame::default()
    }
}

fn sim_for(kind: CarKind, lever: bool) -> Sim {
    let mut sim = Sim::new();
    sim.set_car(0, kind);
    if lever {
        sim.cars[0].toggle_transfer();
    }
    sim
}

fn settle(sim: &mut Sim) {
    for _ in 0..300 {
        sim.tick(&RawInput::default());
    }
}

/// Steering towards a world point (as the training tests' driver).
fn steer_to(sim: &Sim, target: [f64; 2]) -> f64 {
    let l = sim.cars[0]
        .car
        .chassis_pose()
        .inverse_transform_point(&Point3::new(target[0], 0.0, target[1]));
    (3.0 * l.z.atan2(l.x.max(0.1))).clamp(-1.0, 1.0)
}

/// A driver holding `target` m/s towards `aim`, feathering against wheelspin (the fastest
/// rim at most 25 % plus 0.1 m/s ahead of the car, as the training tests' driver), braking
/// when too fast. State: (integral, feather).
fn drive(sim: &Sim, aim: [f64; 2], target: f64, st: &mut (f64, f64)) -> RawInput {
    let v = sim.cars[0].car.telemetry().speed.max(0.0);
    let p = sim.cars[0].car.params();
    let r = [
        p.tyre_front.radius,
        p.tyre_front.radius,
        p.tyre_rear.radius,
        p.tyre_rear.radius,
    ];
    let w = sim.cars[0].car.telemetry().wheels;
    let rim = (0..4)
        .map(|k| w[k].spin_speed * r[k])
        .fold(f64::MIN, f64::max);
    st.0 = (st.0 + (target - v) * 0.8 * DT).clamp(0.0, 1.0);
    st.1 = (st.1 + (1.25 * v + 0.1 - rim) * DT).clamp(0.0, 1.0);
    let th = (st.0 + 0.4 * (target - v)).clamp(0.0, 1.0).min(st.1);
    let brake = if v > target + 1.0 {
        (0.3 * (v - target)).clamp(0.0, Settings::fixture().keys.brake.full_press)
    } else {
        0.0
    };
    RawInput {
        steer: steer_to(sim, aim),
        throttle: if brake > 0.0 { 0.0 } else { th },
        brake,
        direct_pedals: true,
        ..Default::default()
    }
}

fn pos(sim: &Sim) -> [f64; 2] {
    let c = sim.cars[0].car.cg_position();
    [c.x, c.z]
}

fn runs() -> Runs {
    Runs::for_tests()
}

/// Follow waypoints at `v`; a waypoint counts as passed within 3 m. Steps the timed run
/// every tick. Returns whether all were reached within `secs`.
fn follow(sim: &mut Sim, r: &mut Runs, pts: &[[f64; 2]], v: f64, secs: f64) -> bool {
    let mut st = (0.0, 1.0);
    let mut k = 0;
    for _ in 0..(secs / DT) as usize {
        if k == pts.len() {
            return true;
        }
        let p = pos(sim);
        if (p[0] - pts[k][0]).hypot(p[1] - pts[k][1]) < 3.0 {
            k += 1;
            continue;
        }
        let raw = drive(sim, pts[k], v, &mut st);
        sim.tick(&raw);
        assert!(sim.cars[0].fault.is_none(), "{:?}", sim.cars[0].fault);
        step(r, sim, false);
    }
    k == pts.len()
}

fn stop(sim: &mut Sim, r: &mut Runs, secs: f64) {
    for _ in 0..(secs / DT) as usize {
        sim.tick(&RawInput {
            brake: Settings::fixture().keys.brake.full_press,
            direct_pedals: true,
            ..Default::default()
        });
        step(r, sim, false);
    }
}

fn phase(r: &Runs) -> Option<(Place, Phase)> {
    r.run
        .as_ref()
        .map(|(k, run)| (r.courses[*k].place, run.phase))
}

/// From the lot through the east gate into the circuit's start box, armed there, and over
/// the start line; and from the lot through the south gate into the yard's start box,
/// armed, and out of it. (Place, phase) after each.
fn enter_both(kind: CarKind, lever: bool) -> [Option<(Place, Phase)>; 2] {
    let c = Circuit::new();
    let mut sim = sim_for(kind, lever);
    let mut r = runs();
    sim.teleport(0, [80.0, -8.0], 0.0);
    settle(&mut sim);
    let s0 = &c.stations[0];
    let mz = 0.5 * (s0.a[1] + s0.b[1]);
    let mx = 0.5 * (s0.a[0] + s0.b[0]);
    // Through the gate, into the start box (its centre `[mx, -5]`, where the gate's way
    // meets the home straight), stopped there.
    let ok = follow(&mut sim, &mut r, &[[96.0, -8.0], [106.0, -8.0]], 6.0, 30.0);
    assert!(ok, "{kind:?} through the gate at {:?}", pos(&sim));
    let ok = follow(&mut sim, &mut r, &[[mx + 0.5, -5.0]], 3.0, 30.0);
    assert!(ok, "{kind:?} to the loop's start box at {:?}", pos(&sim));
    stop(&mut sim, &mut r, 2.0);
    assert_eq!(
        phase(&r),
        Some((Place::Circuit, Phase::Ready)),
        "{kind:?} in the loop's box at {:?}",
        pos(&sim)
    );
    assert!(course_run::arm(&mut r, Some("Test".into())));
    // (The cones come out before the run is armed: `CONE_FADE_S`.)
    stop(&mut sim, &mut r, crate::courses::CONE_FADE_S + 0.1);
    assert_eq!(phase(&r).map(|p| p.1), Some(Phase::Armed), "{kind:?} armed");
    let ok = follow(&mut sim, &mut r, &[[mx, mz + 8.0]], 6.0, 40.0);
    assert!(ok, "{kind:?} onto the circuit at {:?}", pos(&sim));
    let circuit = phase(&r);

    let y = TestYard::new();
    let mut sim = sim_for(kind, lever);
    let mut r = runs();
    let b = y.start_box;
    let xg = 0.5 * (b[0] + b[1]);
    sim.teleport(0, [xg, 40.0], -std::f64::consts::FRAC_PI_2);
    settle(&mut sim);
    let inside = 0.5 * (b[2] + b[3]);
    let ok = follow(
        &mut sim,
        &mut r,
        &[[xg, 55.0], [xg, inside + 1.0]],
        3.0,
        40.0,
    );
    assert!(ok, "{kind:?} to the yard's start box at {:?}", pos(&sim));
    stop(&mut sim, &mut r, 2.0);
    assert_eq!(
        phase(&r),
        Some((Place::Yard, Phase::Ready)),
        "{kind:?} in the box at {:?}",
        pos(&sim)
    );
    assert!(course_run::arm(&mut r, Some("Test".into())));
    // (The cones come out before the run is armed: `CONE_FADE_S`.)
    stop(&mut sim, &mut r, crate::courses::CONE_FADE_S + 0.1);
    assert_eq!(phase(&r).map(|p| p.1), Some(Phase::Armed), "{kind:?} armed");
    let ok = follow(&mut sim, &mut r, &[[xg, b[3] + 6.0]], 4.0, 20.0);
    assert!(ok, "{kind:?} out of the box");
    [circuit, phase(&r)]
}

#[test]
fn every_car_enters_both_places() {
    let rows: Vec<_> = std::thread::scope(|sc| {
        let hs: Vec<_> = CARS
            .iter()
            .map(|&(name, kind, lever)| sc.spawn(move || (name, enter_both(kind, lever))))
            .collect();
        hs.into_iter().map(|h| h.join().unwrap()).collect()
    });
    for (name, [c, y]) in rows {
        println!("  {name:26} circuit {c:?}, yard {y:?}");
        assert_eq!(c, Some((Place::Circuit, Phase::Running)), "{name}");
        assert_eq!(y, Some((Place::Yard, Phase::Running)), "{name}");
    }
}

/// Straight-line braking, the pedal down, from 12 to 3 m/s on the yard's dry
/// asphalt and on its wet pad: mean deceleration [m/s²].
fn braking(kind: CarKind, wet: bool) -> f64 {
    let y = TestYard::new();
    let (pc, _) = y.pad;
    let mut sim = sim_for(kind, false);
    let mut r = runs();
    // East along the pad's centre line (wet), or 40 m south of it (dry), from 45 m west.
    let z = if wet { pc[1] } else { pc[1] + 40.0 };
    sim.teleport(0, [y.area.bounds[0] + 5.0, z], 0.0);
    settle(&mut sim);
    let mut st = (0.0, 1.0);
    let brake_at = pc[0] - 12.0;
    let mut next_shift = 0;
    for _ in 0..(30.0 / DT) as usize {
        if pos(&sim)[0] >= brake_at {
            break;
        }
        let raw = drive(&sim, [pos(&sim)[0] + 15.0, z], 12.5, &mut st);
        // Up through the gears (first gear tops out at about 7 m/s in the city car).
        let tl = sim.cars[0].car.telemetry();
        if sim.ticks >= next_shift
            && ((tl.gear == 1 && tl.speed > 6.0) || (tl.gear == 2 && tl.speed > 10.5))
        {
            sim.cars[0].queue_shift(true);
            next_shift = sim.ticks + 1500;
        }
        sim.tick(&raw);
    }
    let v0 = sim.cars[0].car.telemetry().speed;
    assert!(v0 > 12.0, "{kind:?} reached {v0} m/s");
    let (mut t, mut t14, mut t4) = (0.0, None, None);
    for _ in 0..(10.0 / DT) as usize {
        sim.tick(&RawInput {
            brake: 1.0,
            direct_pedals: true,
            ..Default::default()
        });
        step(&mut r, &mut sim, false);
        t += DT;
        let v = sim.cars[0].car.telemetry().speed;
        if t14.is_none() && v <= 12.0 {
            t14 = Some(t);
        }
        if v <= 3.0 {
            t4 = Some(t);
            break;
        }
    }
    let (a, b) = (t14.unwrap(), t4.unwrap());
    if wet {
        // Still on the pad when down to 3 m/s.
        let x = pos(&sim)[0];
        assert!(x < pc[0] + 18.0, "{kind:?} off the pad at x {x}");
    }
    9.0 / (b - a)
}

#[test]
fn wet_pad_grip_against_its_source() {
    println!(
        "wet pad: friction scale {WET_MU:.3} (published wet / dry asphalt peak friction \
         band {:.3} .. {:.3})",
        WET_BAND[0], WET_BAND[1]
    );
    for (name, kind) in [
        ("scheggia", CarKind::Scheggia),
        ("la Piera", CarKind::Piera),
    ] {
        let (dry, wet) = (braking(kind, false), braking(kind, true));
        let ratio = wet / dry;
        println!(
            "  {name:10} braking 12 -> 3 m/s: dry {dry:.2} m/s² ({:.2} g), wet {wet:.2} m/s² \
             ({:.2} g), wet / dry {ratio:.3}",
            dry / 9.81,
            wet / 9.81
        );
        assert!(
            ratio >= WET_BAND[0] && ratio <= WET_BAND[1],
            "{name}: wet / dry {ratio:.3} outside the source band"
        );
    }
}

#[test]
fn step_cost_on_the_courses() {
    // Wall time per tick of the 4x4 (lever in) driving on the lot's asphalt, along the
    // Scrub Loop from its stations' start points and from the Trial's bog, and at the
    // yard's (printed; one thread): the physics tick and the timed run's step, the
    // driver's sums apart.
    let c = Circuit::shared();
    // (name, place, heading, the way it follows: the lap 0, the Trial 1)
    let mut spots: Vec<(String, [f64; 2], f64, Option<usize>)> =
        vec![("lot asphalt".into(), [-80.0, 0.0], 0.0, None)];
    for k in [
        "circuit-ford",
        "circuit-bowl",
        "circuit-whoops",
        "circuit-climb",
        "circuit-ruts",
        "circuit-knoll",
    ] {
        let (p, yaw) = crate::challenges::lot_start(k).unwrap();
        spots.push((k.into(), p, yaw, Some(0)));
    }
    let bog = c.geo.ways[1].at(c.geo.bog.c - c.geo.bog.half);
    spots.push(("the Trial's bog".into(), bog.p, yaw_of(bog.t), Some(1)));
    for k in ["yard-slalom", "yard-wet-pad"] {
        let (p, yaw) = crate::challenges::lot_start(k).unwrap();
        spots.push((k.into(), p, yaw, None));
    }
    for (name, p, yaw, way) in spots {
        let mut sim = sim_for(CarKind::Camoscio, true);
        let mut r = runs();
        sim.teleport(0, p, yaw);
        settle(&mut sim);
        let f = [yaw.cos(), -yaw.sin()];
        let mut st = (0.0, 1.0);
        let n = 4000;
        let mut aim = [p[0] + 12.0 * f[0], p[1] + 12.0 * f[1]];
        let mut spent = 0.0;
        for i in 0..n {
            let q = pos(&sim);
            aim = match way {
                Some(j) if i % 100 == 0 => {
                    let w = &c.geo.ways[j];
                    w.at(w.along(q) + 12.0).p
                }
                Some(_) => aim,
                None => [q[0] + 12.0 * f[0], q[1] + 12.0 * f[1]],
            };
            let raw = drive(&sim, aim, 2.0, &mut st);
            let t0 = std::time::Instant::now();
            sim.tick(&raw);
            step(&mut r, &mut sim, false);
            spent += t0.elapsed().as_secs_f64();
        }
        let us = spent / n as f64 * 1e6;
        println!("  4x4 at {name:16}: {us:6.1} µs a tick (with the timed run)");
    }
    println!(
        "  (the loop before this one, on this machine: 97 to 105 µs a tick at its stations, \
         164 at its ruts; the lot 97)"
    );
}

#[test]
fn step_cost_stuck_in_the_mud() {
    // The worst case on the courses: a car stuck flat out with every wheel spinning (the
    // soil model at every contact), in the Trial's bog. Wall time per tick and per frame
    // at 60 frames a second (16.7 ticks), printed; one thread.
    let c = Circuit::shared();
    let p = c.geo.ways[1].at(c.geo.bog.c);
    // (The 4x4 with the lever in: the one car that drives all four wheels.)
    let kind = CarKind::Camoscio;
    let mut sim = sim_for(kind, true);
    sim.teleport(0, p.p, yaw_of(p.t));
    settle(&mut sim);
    let pr = sim.cars[0].car.params();
    let rad = [
        pr.tyre_front.radius,
        pr.tyre_front.radius,
        pr.tyre_rear.radius,
        pr.tyre_rear.radius,
    ];
    let raw = RawInput {
        throttle: 1.0,
        direct_pedals: true,
        ..Default::default()
    };
    let (mut n, mut all, mut sum, mut peak) = (0, 0, 0.0f64, 0.0f64);
    for _ in 0..3000 {
        let t0 = std::time::Instant::now();
        sim.tick(&raw);
        let us = t0.elapsed().as_secs_f64() * 1e6;
        let tl = sim.cars[0].car.telemetry();
        let v = tl.speed.abs();
        let spinning = (0..4).all(|k| (tl.wheels[k].spin_speed * rad[k]).abs() > v + 1.0);
        n += 1;
        if spinning {
            all += 1;
            sum += us;
            peak = peak.max(us);
        }
    }
    let q = pos(&sim);
    let on = c.area.look_at(q[0], q[1]);
    let mean = if all > 0 { sum / all as f64 } else { 0.0 };
    println!(
        "  {} stuck in the Trial's bog: {all} of {n} ticks with every wheel spinning, {mean:.0} \
         µs a tick (peak {peak:.0}), {:.1} ms a frame at 60 Hz; ends on {on:?}",
        kind.key(),
        mean * 1000.0 / 60.0 / 1000.0,
    );
}

#[test]
fn reset_keeps_another_places_run_ending() {
    // A Test Yard run with its clock going while the car stands on the loop: R there puts
    // the car back on the loop but leaves the yard run's grace timer alone, so the yard
    // run still ends (and a loop run starts) however often R is pressed.
    let mut sim = sim_for(CarKind::Piera, false);
    let mut r = runs();
    step(&mut r, &mut sim, false);
    let ky = r
        .courses
        .iter()
        .position(|c| c.place == Place::Yard)
        .unwrap();
    let kc = r
        .courses
        .iter()
        .position(|c| c.place == Place::Circuit)
        .unwrap();
    let q = r.courses[kc].spots[r.courses[kc].spots.len() / 3].p;
    sim.teleport(0, q, 0.0);
    settle(&mut sim);
    step(&mut r, &mut sim, false);
    let mut run = crate::courses::Run::new(&r.courses[ky]);
    run.phase = Phase::Running;
    r.run = Some((ky, run));
    let mut ended = None;
    for i in 0..((crate::course_run::OUT_S + 5.0) / DT) as usize {
        sim.tick(&RawInput::default());
        step_with(&mut r, &mut sim, false, reset(i % 2000 == 1999));
        if r.run.as_ref().map(|x| x.0) != Some(ky) {
            ended = Some(i as f64 * DT);
            break;
        }
    }
    let t = ended.expect("the yard run ends while R is pressed on the loop");
    assert!(t > crate::course_run::OUT_S - 0.5, "{t}");
    assert_eq!(r.run.as_ref().map(|x| x.0), Some(kc));
}

#[test]
fn reset_elsewhere() {
    // The lot and the training area are no place for the course reset: R there (the
    // input asks the course only on a place) puts the car back on its wheels where it is.
    let lot = {
        let sim = Sim::new();
        pos(&sim)
    };
    let train = crate::training::Area::shared();
    let mut tp = None;
    'grid: for i in -100..100 {
        for k in -100..100 {
            let q = [i as f64 * 5.0, k as f64 * 5.0];
            if train.holds(q[0], q[1]) && train.height(q[0], q[1]).abs() < 0.01 {
                tp = Some(q);
                break 'grid;
            }
        }
    }
    let tp = tp.expect("a point in the training area");
    assert!(!crate::course_run::in_a_place(lot));
    assert!(!crate::course_run::in_a_place(tp));
    for p in [lot, tp] {
        let mut a = Sim::new();
        let mut b = Sim::new();
        let mut r = runs();
        for s in [&mut a, &mut b] {
            s.teleport(0, p, 0.3);
            settle(s);
        }
        a.reset_in_place(0);
        step_with(&mut r, &mut b, false, reset(true));
        let (pa, pb) = (pos(&a), pos(&b));
        assert!((pa[0] - pb[0]).hypot(pa[1] - pb[1]) < 1e-9, "{p:?}");
    }

    // In the test yard, R puts the car on its way through the challenges.
    let course = Course::lot(crate::challenges::Place::Yard, 0);
    let mut sim = sim_for(CarKind::Piera, false);
    let mut r = runs();
    let q = course.spots[course.spots.len() / 2].p;
    sim.teleport(0, [q[0] + 2.0, q[1] + 1.0], 1.0);
    settle(&mut sim);
    step(&mut r, &mut sim, false);
    step_with(&mut r, &mut sim, false, reset(true));
    let a = pos(&sim);
    let d = course
        .spots
        .iter()
        .map(|s| (s.p[0] - a[0]).hypot(s.p[1] - a[1]))
        .fold(f64::INFINITY, f64::min);
    assert!(d < 0.3, "{a:?} {d}");
    assert!(sim.cars[0].car.telemetry().speed.abs() < 0.1);
}

// ---- The Scrub Loop: R, the handbrake, the bog, the cuts, the windrows.

fn d2(a: [f64; 2], b: [f64; 2]) -> f64 {
    (a[0] - b[0]).hypot(a[1] - b[1])
}

/// The yaw of a heading (unit, x z; yaw turns +X towards −Z).
fn yaw_of(t: [f64; 2]) -> f64 {
    -t[1].atan2(t[0])
}

/// The car's heading on the ground (unit, x z).
fn heading(sim: &Sim) -> [f64; 2] {
    let v = sim.cars[0].car.chassis_pose().rotation * Vector3::x();
    let l = v.x.hypot(v.z).max(1e-9);
    [v.x / l, v.z / l]
}

/// The way (`circuit::Geo::ways`) of a line (`Course::line_at`).
fn way_of(line: Option<&str>) -> Option<usize> {
    match line {
        Some("A") => Some(0),
        Some("trial") => Some(1),
        _ => None,
    }
}

/// How far `b` is behind `a` along way `w` [m] (negative: ahead).
fn back_along(w: usize, a: [f64; 2], b: [f64; 2]) -> f64 {
    let way = &Circuit::shared().geo.ways[w];
    let d = way.along(a) - way.along(b);
    if way.closed {
        d - way.len * (d / way.len).round()
    } else {
        d
    }
}

/// The run's state on the loop after R: (phase, step, resets, penalties [s]).
fn run_state(r: &Runs) -> (Phase, usize, u32, f64) {
    let (k, run) = r.run.as_ref().expect("a run on the loop");
    assert_eq!(r.courses[*k].place, Place::Circuit);
    (run.phase, run.step, run.resets, run.penalties())
}

/// One press of R on the loop: the car before and after, the line it was on and is on,
/// its heading and speed after, and the run's state after.
struct RPress {
    before: [f64; 2],
    after: [f64; 2],
    line: Option<&'static str>,
    line_after: Option<&'static str>,
    heading: [f64; 2],
    speed: f64,
    run: (Phase, usize, u32, f64),
}

/// The car stopped at `q` facing `yaw` (held on the brake for a second), a run going
/// that waits at step `tag` (as it would there): R pressed once.
fn r_press(sim: &mut Sim, q: [f64; 2], yaw: f64, tag: usize) -> RPress {
    sim.teleport(0, q, yaw);
    for _ in 0..(1.0 / DT) as usize {
        sim.tick(&RawInput {
            brake: Settings::fixture().keys.brake.full_press,
            direct_pedals: true,
            ..Default::default()
        });
    }
    let mut r = runs();
    step(&mut r, sim, false);
    {
        let (_, run) = r.run.as_mut().expect("a run on the loop");
        run.phase = Phase::Running;
        run.step = tag;
    }
    let before = pos(sim);
    let course = &r.courses[0];
    let line = course.line_at(before);
    step_with(&mut r, sim, false, reset(true));
    let after = pos(sim);
    RPress {
        before,
        after,
        line,
        line_after: r.courses[0].line_at(after),
        heading: heading(sim),
        speed: sim.cars[0].car.telemetry().speed.abs(),
        run: run_state(&r),
    }
}

/// R on the Scrub Loop with a run going: the hatchback 4x4 (lever in) stopped every
/// 20 m round the lap, on its line and 2.5 m to either side of it, and every 10 m along
/// the Trial (in its bog too), R pressed. The car comes down on the way it was on, on
/// its line, facing along it, on firm ground, at rest, never more than 40 m back along
/// the way (`RESET_CLEAR`, `firm_and_level`'s rolling ground) and never ahead by more than
/// `R_AHEAD`; the run goes on at the same step with R's 5 s. The furthest back on each
/// way is held to what was measured (`FAR_BACK`).
#[test]
fn r_along_the_lap_and_the_trial() {
    let c = Circuit::shared();
    let (lap, trial) = (&c.geo.ways[0], &c.geo.ways[1]);
    // The step a run is at, from where the car is (worked out here from the stations'
    // places, not from the course's own tags): on the lap the first station ahead (the
    // course's steps are the stations after the start, then the finish); on the Trial
    // the knoll until its line across the Trial, then the last turn.
    let key_step = |key: &str| c.stations.iter().position(|s| s.key == key).unwrap() - 1;
    let lap_step = |s: f64| {
        c.stations
            .iter()
            .position(|st| st.s > s)
            .map_or(c.stations.len() - 1, |i| i - 1)
    };
    let knoll = c.stations.iter().find(|s| s.key == "knoll").unwrap();
    let alt = knoll.alt.unwrap();
    let knoll_on_trial =
        trial.along([0.5 * (alt[0][0] + alt[1][0]), 0.5 * (alt[0][1] + alt[1][1])]);
    assert!(trial.along(c.routes[1].pts[0]) < 1.0);
    let fork = lap.along(c.routes[1].pts[0]);
    assert!(fork > c.stations.iter().find(|s| s.key == "ruts").unwrap().s && fork < knoll.s);
    // (way, along it, off its line to the right)
    let mut stops = Vec::new();
    let mut s = 0.0;
    while s < lap.len {
        for off in [0.0, -2.5, 2.5] {
            stops.push((0, s, off));
        }
        s += 20.0;
    }
    let mut s = 0.0;
    while s <= trial.len {
        stops.push((1, s, 0.0));
        s += 10.0;
    }
    stops.push((1, c.geo.bog.c, 0.0));
    let threads = 8;
    let rows: Vec<_> = std::thread::scope(|sc| {
        let hs: Vec<_> = (0..threads)
            .map(|t| {
                let stops = &stops;
                let (lap_step, key_step) = (&lap_step, &key_step);
                sc.spawn(move || {
                    let mut sim = sim_for(CarKind::Camoscio, true);
                    stops
                        .iter()
                        .skip(t)
                        .step_by(threads)
                        .map(|&(w, s, off)| {
                            let p = c.geo.ways[w].at(s);
                            let q = [p.p[0] - off * p.t[1], p.p[1] + off * p.t[0]];
                            let tag = if w == 0 {
                                lap_step(s)
                            } else if s < knoll_on_trial {
                                key_step("knoll")
                            } else {
                                key_step("last")
                            };
                            (w, s, off, tag, r_press(&mut sim, q, yaw_of(p.t), tag))
                        })
                        .collect::<Vec<_>>()
                })
            })
            .collect();
        hs.into_iter().flat_map(|h| h.join().unwrap()).collect()
    });
    let name = |w: usize| if w == 0 { "lap" } else { "Trial" };
    // The way a stop is measured along: the one whose ground the car stood on (the
    // Trial's two ends run on the lap's ground, and R there is the lap's).
    let on = |w: usize, rp: &RPress| match rp.line {
        Some("A") => 0,
        Some("trial") => 1,
        _ => w,
    };
    let mut bad = Vec::new();
    let (mut far, mut ahead) = ((f64::MIN, String::new()), (f64::MAX, String::new()));
    for (w, s, off, tag, rp) in &rows {
        let at = format!(
            "{} {s:.0} m{}",
            name(*w),
            if *off == 0.0 {
                String::new()
            } else {
                format!(", {off:+.1} m off")
            }
        );
        if way_of(rp.line_after).is_none() {
            bad.push(format!(
                "{at}: put on {:?} at {:.1?}",
                rp.line_after, rp.after
            ));
            continue;
        }
        // On a way's line, facing along it: the lap's or the Trial's (where the Trial's
        // ends lie on the lap's ground, a spot of either).
        let (lateral, facing) = [0, 1]
            .map(|j| {
                let way = &c.geo.ways[j];
                let pt = way.at(way.along(rp.after));
                (
                    d2(pt.p, rp.after),
                    rp.heading[0] * pt.t[0] + rp.heading[1] * pt.t[1],
                )
            })
            .into_iter()
            .min_by(|a, b| a.0.total_cmp(&b.0))
            .unwrap();
        let back = back_along(on(*w, rp), rp.before, rp.after);
        let soil = c.area.ground(rp.after[0], rp.after[1]).soil;
        let (phase, step_after, resets, pen) = rp.run;
        let ok = (rp.line.is_none() || rp.line_after == rp.line)
            && lateral < 1.0
            && facing > 20f64.to_radians().cos()
            && back <= 40.0
            && back >= -(crate::courses::R_AHEAD + 0.5)
            && soil.is_none_or(|x| x.depth <= crate::courses::FIRM_DEPTH)
            && rp.speed < 0.1
            && phase == Phase::Running
            && step_after == *tag
            && resets == 1
            && (pen - crate::courses::RESET_S).abs() < 1e-9;
        if !ok {
            bad.push(format!(
                "{at}: from {:?} on {:.1?} to {:?} on {:.1?}, {back:.1} m back, {lateral:.2} m off \
                 the line, facing {facing:.3}, {:.2} m/s, run {phase:?} step {step_after} (was \
                 {tag}), {resets} resets, {pen} s",
                rp.line, rp.before, rp.line_after, rp.after, rp.speed
            ));
        }
        if back > far.0 {
            far = (back, at.clone());
        }
        if back < ahead.0 {
            ahead = (back, at.clone());
        }
    }
    println!(
        "R with a run going, {} stops: the furthest back {:.1} m ({}), the furthest ahead {:.1} m \
         ({}); {} not as they should be",
        rows.len(),
        far.0,
        far.1,
        -ahead.0,
        ahead.1,
        bad.len()
    );
    let mut by = rows
        .iter()
        .map(|(w, s, off, _, rp)| (back_along(on(*w, rp), rp.before, rp.after), *w, *s, *off))
        .collect::<Vec<_>>();
    by.sort_by(|a, b| b.0.total_cmp(&a.0));
    for (b, w, s, off) in by.iter().take(8) {
        println!(
            "  {b:5.1} m back from the {} at {s:.0} m, {off:+.1} m off",
            name(*w)
        );
    }
    for b in &bad {
        println!("  {b}");
    }
    assert!(bad.is_empty(), "{} stops", bad.len());
    // Never ahead by more than a metre (`R_AHEAD` and the half metre to the spot beside
    // the car), and the furthest back on each way in a band round what was measured.
    assert!(-ahead.0 <= crate::courses::R_AHEAD + 0.5, "{ahead:?}");
    let far_on = |w: usize| {
        by.iter()
            .filter(|b| b.1 == w)
            .map(|b| b.0)
            .fold(0.0, f64::max)
    };
    assert!(
        (FAR_BACK[0] - far_on(0)).abs() <= 2.0,
        "the lap: {} m",
        far_on(0)
    );
    assert!(
        (FAR_BACK[1] - far_on(1)).abs() <= 2.0,
        "the Trial: {} m",
        far_on(1)
    );
}

/// The furthest back R put the car in `r_along_the_lap_and_the_trial`, on the lap and on
/// the Trial [m] (measured; held within 2 m).
const FAR_BACK: [f64; 2] = [13.0, 32.5];

/// R's steady grade (`courses::GRADE_MAX`) against the handbrake: the steepest spots R
/// accepts on the Scrub Loop, facing up and facing down, and every car stood on each
/// with the handbrake on and its foot off the brake: held (it moves less than 10 cm in
/// the 10 s after the first 2; a car whose handbrake lets go slides metres, while a tyre
/// held at rest creeps a little in the model: the minibus 1 to 2 cm in 10 s on its foot
/// brake on 9 %). Printed: how far each car moved.
#[test]
fn the_handbrake_holds_every_car_where_r_puts_it() {
    use crate::courses::{firm_and_level, Lie, LEVEL_HALF};
    let c = Circuit::shared();
    let course = Course::lot(crate::challenges::Place::Circuit, 0);
    let grade = |p: [f64; 2], yaw: f64| {
        let f = [yaw.cos(), -yaw.sin()];
        let h = |u: f64| c.area.height(p[0] + u * f[0], p[1] + u * f[1]);
        (h(LEVEL_HALF[0]) - h(-LEVEL_HALF[0])) / (2.0 * LEVEL_HALF[0])
    };
    let (mut up, mut down) = ((0.0, [0.0; 2], 0.0), (0.0, [0.0; 2], 0.0));
    let ground = Sim::new().terrain;
    for s in &course.spots {
        if firm_and_level(ground.as_ref(), s.p, s.yaw, Lie::Rolling) {
            let g = grade(s.p, s.yaw);
            if g > up.0 {
                up = (g, s.p, s.yaw);
            }
            if g < down.0 {
                down = (g, s.p, s.yaw);
            }
        }
    }
    let mut bad = Vec::new();
    for (way, (g, p, yaw)) in [("up", up), ("down", down)] {
        let rows = lt::every_car(|n| {
            let mut sim = lt::car(n);
            sim.teleport(0, p, yaw);
            let hold = RawInput {
                handbrake: 1.0,
                direct_pedals: true,
                ..Default::default()
            };
            for _ in 0..(2.0 / DT) as usize {
                sim.tick(&hold);
            }
            let a = pos(&sim);
            for _ in 0..(10.0 / DT) as usize {
                sim.tick(&hold);
            }
            (d2(a, pos(&sim)), sim.cars[0].car.telemetry().gear)
        });
        println!(
            "The steepest spot R accepts facing {way}: {:+.1} % at {p:.1?}; with the handbrake on:",
            100.0 * g
        );
        for (n, (moved, gear)) in rows.iter().enumerate() {
            println!(
                "  {:26} moved {:.3} m in 10 s (gear {gear})",
                lt::LAPS[n].0,
                moved
            );
            if *moved >= 0.1 {
                bad.push((lt::LAPS[n].0, way, *moved));
            }
        }
    }
    assert!(up.0 > 0.0 && down.0 < 0.0);
    assert!(up.0 <= crate::courses::GRADE_MAX && -down.0 <= crate::courses::GRADE_MAX);
    assert!(bad.is_empty(), "{bad:?}");
}

/// A car stuck in the Trial's bog (asked the Trial's 6 m/s into it, as `loop_tests`'
/// Trial driver; the roadster and the cup hatchback on slicks stick there) gets out with R: put back on
/// the Trial behind where it stuck, out of the bog's mud, on firm ground, the run going
/// with R's 5 s, and it makes way again from there.
#[test]
fn a_car_stuck_in_the_bog_gets_out_with_r() {
    let c = Circuit::shared();
    let trial = &c.geo.ways[1];
    let (plan, mark) = lt::trial_plan(c);
    // (Rows of `loop_tests::LAPS`: the roadster, the cup hatchback on slicks.)
    let rows: Vec<_> = std::thread::scope(|sc| {
        let hs: Vec<_> = [2usize, 4]
            .into_iter()
            .map(|n| {
                let plan = &plan;
                sc.spawn(move || {
                    let mut sim = lt::car(n);
                    let (p0, yaw0) = crate::challenges::lot_start("circuit").unwrap();
                    sim.teleport(0, p0, yaw0);
                    settle(&mut sim);
                    let mut r = runs();
                    let l = lt::drive_on(&mut sim, &mut r, plan, 0, Some(mark[1]), &[]);
                    let Some(stuck) = l.stuck else {
                        return (n, None);
                    };
                    let look = c.area.look_at(stuck[0], stuck[1]);
                    let (_, _, _, pen0) = run_state(&r);
                    step_with(&mut r, &mut sim, false, reset(true));
                    let after = pos(&sim);
                    let line = r.courses[0].line_at(after);
                    let ground = c.area.ground(after[0], after[1]);
                    let run = run_state(&r);
                    // On from there: 5 s at 2 m/s along the Trial.
                    let mut st = (0.0, 1.0);
                    for _ in 0..(5.0 / DT) as usize {
                        let q = pos(&sim);
                        let aim = trial.at(trial.along(q) + 8.0).p;
                        let raw = lt::drive(&sim, aim, 2.0, &mut st);
                        sim.tick(&raw);
                        step(&mut r, &mut sim, false);
                    }
                    let way = d2(after, pos(&sim));
                    (
                        n,
                        Some((stuck, look, after, line, ground, run, run.3 - pen0, way)),
                    )
                })
            })
            .collect();
        hs.into_iter().map(|h| h.join().unwrap()).collect()
    });
    let mut stuck_in_bog = 0;
    for (n, row) in &rows {
        let name = lt::LAPS[*n].0;
        let Some((stuck, look, after, line, ground, run, pen, way)) = row else {
            println!("  {name:10} gets through the Trial");
            continue;
        };
        println!(
            "  {name:10} stuck on {look:?} at {stuck:.1?} ({:.1} m along the Trial); R put it \
             on {line:?} at {after:.1?} ({:.1} m along), then it made {way:.1} m in 5 s; R \
             cost {pen} s",
            trial.along(*stuck),
            trial.along(*after)
        );
        stuck_in_bog += usize::from(*look == Look::Mud);
        assert_eq!(*line, Some("trial"), "{name}");
        assert!(
            trial.along(*after) < trial.along(*stuck),
            "{name}: behind where it stuck"
        );
        assert_ne!(
            c.area.look_at(after[0], after[1]),
            Look::Mud,
            "{name}: out of the bog"
        );
        assert!(
            ground
                .soil
                .is_none_or(|s| s.depth <= crate::courses::FIRM_DEPTH),
            "{name}: {ground:?}"
        );
        assert_eq!(run.0, Phase::Running, "{name}");
        assert!((pen - crate::courses::RESET_S).abs() < 1e-9, "{name}");
        assert!(*way > 3.0, "{name}: made {way} m");
    }
    assert!(
        stuck_in_bog > 0,
        "neither la Scheggia nor la Paciosa stuck in the bog"
    );
}

// ---- Cuts across the land.

/// The lap's legs that come within 80 m of each other across the land and lie more than
/// 100 m apart along it (either way round): the nearest points of each pair, along the
/// lap [m], and how far apart across [m]. (Points every 2 m; a pair is a local least
/// distance, and the pairs within 30 m along of a nearer one are the same pair.)
fn close_legs() -> Vec<(f64, f64, f64)> {
    let lap = &Circuit::shared().geo.ways[0];
    let step = 2.0;
    let n = (lap.len / step) as usize;
    let p: Vec<[f64; 2]> = (0..n).map(|i| lap.at(i as f64 * step).p).collect();
    let d = |i: usize, j: usize| d2(p[i % n], p[j % n]);
    let apart = |i: usize, j: usize| {
        let g = (j as f64 - i as f64).rem_euclid(n as f64) * step;
        g.min(lap.len - g)
    };
    let mut mins = Vec::new();
    for i in 0..n {
        for j in i + 1..n {
            let x = d(i, j);
            if x >= 80.0 || apart(i, j) <= 100.0 {
                continue;
            }
            let local = [
                (n - 1, 0),
                (1, 0),
                (0, n - 1),
                (0, 1),
                (1, 1),
                (n - 1, n - 1),
            ]
            .iter()
            .all(|&(a, b)| d(i + a, j + b) >= x);
            if local {
                mins.push((i as f64 * step, j as f64 * step, x));
            }
        }
    }
    mins.sort_by(|a, b| a.2.total_cmp(&b.2));
    let near = |a: f64, b: f64| {
        let g = (a - b).rem_euclid(lap.len);
        g.min(lap.len - g) < 30.0
    };
    let mut out: Vec<(f64, f64, f64)> = Vec::new();
    for m in mins {
        if !out.iter().any(|o| near(o.0, m.0) && near(o.1, m.1)) {
            out.push(m);
        }
    }
    out
}

/// The careful lap driver's plan twice round (from 15 m before the line), with the
/// first time round cut from `from` straight across the land to `to` (along the lap
/// [m]; `to` before `from`: on the next time round) at `v` m/s. The turns off the lap and
/// back onto it are taken as the lap's bends are (across at most √(`lat` R), the
/// curvature over 8 m either way, within 10 m of each turn) and slowed for in time.
/// None for `cut`: the lap twice round, as it is.
fn cut_plan(cut: Option<(f64, f64, f64)>) -> Vec<([f64; 2], f64)> {
    let c = Circuit::shared();
    let lap = &c.geo.ways[0];
    let pace = &lt::CAREFUL;
    let (vs, _) = lt::lap_speeds(c, pace);
    let n = vs.len() as i64;
    let at = |k: i64| {
        (
            lap.at(k as f64 * lap.len / n as f64).p,
            vs[k.rem_euclid(n) as usize],
        )
    };
    let Some((from, to, v)) = cut else {
        return (-15..2 * n + 20).map(at).collect();
    };
    let ia = (from * n as f64 / lap.len).round() as i64;
    let mut jb = (to * n as f64 / lap.len).round() as i64;
    if jb <= ia {
        jb += n;
    }
    let mut plan: Vec<([f64; 2], f64)> = (-15..ia).map(at).collect();
    let (pa, pb) = (at(ia).0, at(jb).0);
    let m = d2(pa, pb).ceil() as usize;
    let k0 = plan.len();
    plan.extend((0..m).map(|k| {
        let f = k as f64 / m as f64;
        (
            [pa[0] + f * (pb[0] - pa[0]), pa[1] + f * (pb[1] - pa[1])],
            v,
        )
    }));
    let k1 = plan.len();
    plan.extend((jb..2 * n + 20).map(at));
    let dir = |a: [f64; 2], b: [f64; 2]| (b[1] - a[1]).atan2(b[0] - a[0]);
    for k in [k0, k1] {
        for i in k - 10..k + 10 {
            // (The heading's turn over the 16 m round the point.)
            let a = dir(plan[i].0, plan[i + 8].0) - dir(plan[i - 8].0, plan[i].0);
            let a =
                (a + std::f64::consts::PI).rem_euclid(std::f64::consts::TAU) - std::f64::consts::PI;
            let curv = a.abs() / 16.0;
            plan[i].1 = plan[i].1.min((pace.lat / curv.max(1e-6)).sqrt());
        }
    }
    for i in (0..plan.len() - 1).rev() {
        let next = plan[i + 1].1;
        plan[i].1 = plan[i].1.min((next * next + 2.0 * pace.decel).sqrt());
    }
    plan
}

/// Cutting across the land from one leg of the lap to another that comes within 80 m of
/// it (`close_legs`, each way round): the hatchback 4x4, lever in, the careful driver on
/// the way and straight across the land at 6, 9, 12 and 15 m/s (the careful pace's most
/// is 12) where no station lies on the stretch cut off, at 6 and 12 m/s where one does
/// (a lap through it misses the station at any speed; a car stuck on the land at one
/// speed may get through at the other). Every
/// cut lap either takes no less time than the lap on the way (its time with its
/// penalties) or is caught: a station missed whole (no time). Printed: each cut and how
/// it went.
#[test]
fn cutting_across_the_land() {
    let c = Circuit::shared();
    let lap = &c.geo.ways[0];
    let legs = close_legs();
    println!("The lap's legs within 80 m across the land, more than 100 m apart along it:");
    for (a, b, d) in &legs {
        println!("  {a:6.0} m and {b:6.0} m: {d:5.1} m apart");
    }
    // Each pair, each way round: (from, to, the stations on the stretch cut off).
    let mut cuts = Vec::new();
    for &(a, b, _) in &legs {
        for (from, to) in [(a, b), (b, a)] {
            let off = |s: f64| (s - from).rem_euclid(lap.len) < (to - from).rem_euclid(lap.len);
            let between: Vec<&str> = c
                .stations
                .iter()
                .filter(|s| off(s.s))
                .map(|s| if s.key == "start" { "finish" } else { s.key })
                .collect();
            cuts.push((from, to, between));
        }
    }
    let mut jobs = vec![None];
    for (from, to, between) in &cuts {
        let speeds: &[f64] = if between.is_empty() {
            &[6.0, 9.0, 12.0, 15.0]
        } else {
            &[6.0, 12.0]
        };
        jobs.extend(speeds.iter().map(|&v| Some((*from, *to, v))));
    }
    let laps: Vec<_> = std::thread::scope(|sc| {
        let hs: Vec<_> = jobs
            .iter()
            .map(|&cut| sc.spawn(move || lt::drive_plan(lt::car(0), &cut_plan(cut), &[])))
            .collect();
        hs.into_iter().map(|h| h.join().unwrap()).collect()
    });
    let (base_t, base_pen, base_missed) = laps[0]
        .done
        .unwrap_or_else(|| panic!("the lap on the way: {:?} {}", laps[0].stuck, laps[0].why));
    assert_eq!((base_pen, base_missed), (0.0, 0));
    println!("The lap on the way: {}", crate::courses::clock_text(base_t));
    let mut pays = Vec::new();
    for (job, l) in jobs.iter().zip(&laps).skip(1) {
        let (from, to, v) = job.unwrap();
        let between = &cuts.iter().find(|x| x.0 == from && x.1 == to).unwrap().2;
        let skip = (to - from).rem_euclid(lap.len);
        let what = match l.done {
            None => format!(
                "stuck{}",
                l.stuck.map_or(String::new(), |q| format!(
                    " on {:?} at {q:.0?}",
                    c.area.look_at(q[0], q[1])
                ))
            ),
            Some((t, pen, missed)) => {
                let verdict = if missed > 0 {
                    format!("caught: {missed} stations missed whole, no time")
                } else if t + pen >= base_t {
                    format!("{:+.1} s on the lap on the way", t + pen - base_t)
                } else {
                    pays.push((from, to, v, t, pen, base_t));
                    format!("PAYS: {:.1} s quicker", base_t - t - pen)
                };
                format!(
                    "lap {} with {pen:.0} s of penalties: {verdict}",
                    crate::courses::clock_text(t)
                )
            }
        };
        println!(
            "  {from:6.0} m -> {to:6.0} m ({skip:4.0} m of the lap cut off, stations on it \
             {between:?}) at {v:4.1} m/s: {what}"
        );
    }
    assert!(pays.is_empty(), "cuts that pay: {pays:?}");
}

// ---- The windrows.

/// A straight of the lap lined by a windrow on both sides for 30 m, the way straight
/// for 15 m before that (where a car running off turns), and beyond the windrow on one side (`left`, else
/// the right) open land (no way, nothing solid within 2.5 m) from 1.5 m to 26.5 m past
/// the windrow's foot, from 12 m before its middle to 32 m after (where the cars of
/// `over_a_windrow` drive): its middle, the way's direction, that side's edge, verge and
/// windrow there, and how far along the lap its middle is.
#[derive(Clone, Copy, Debug)]
struct Straight {
    s: f64,
    m: [f64; 2],
    f: [f64; 2],
    left: bool,
    side: crate::circuit::Side,
}

impl Straight {
    /// Towards that side, square to the way.
    fn r(&self) -> [f64; 2] {
        if self.left {
            [self.f[1], -self.f[0]]
        } else {
            [-self.f[1], self.f[0]]
        }
    }
    /// Its edge, the windrow's outer foot and its crest, off the centre line [m].
    fn edge(&self) -> f64 {
        self.side.half
    }
    fn foot(&self) -> f64 {
        self.side.half + self.side.verge + self.side.row_w
    }
    fn crest(&self) -> f64 {
        self.side.half + self.side.verge + 0.5 * self.side.row_w
    }
}

fn windrow_straight() -> Straight {
    static S: std::sync::OnceLock<Straight> = std::sync::OnceLock::new();
    *S.get_or_init(|| {
        let c = Circuit::shared();
        let lap = &c.geo.ways[0];
        let field = c.area.field.as_ref().unwrap();
        let on_row = |q: [f64; 2]| field.surface(q[0], q[1]).look == Look::Windrow;
        let mut s = 60.0;
        while s < lap.len - 40.0 {
            let (p0, p1) = (lap.at(s - 15.0).p, lap.at(s + 30.0).p);
            // (Not the ford, the whoops or the ruts, whose shapes a low car's floor
            // touches, and not on a grade of more than 3 %: the windrow alone.)
            let plain = || {
                let g = &c.geo;
                ((lap.at(s + 30.0).y - lap.at(s).y).abs() <= 0.9)
                    && (0..=30).all(|k| {
                        [&g.ford, &g.whoops, &g.ruts]
                            .iter()
                            .all(|sp| sp.amount(s + k as f64, Some(lap.len)) == 0.0)
                    })
            };
            let lined = || {
                (0..=30).all(|k| {
                    let pt = lap.at(s + k as f64);
                    let r = [-pt.t[1], pt.t[0]];
                    (0..2).all(|j| {
                        let sd = pt.side[j];
                        let w =
                            (sd.half + sd.verge + 0.5 * sd.row_w) * if j == 0 { -1.0 } else { 1.0 };
                        on_row([pt.p[0] + w * r[0], pt.p[1] + w * r[1]])
                    })
                })
            };
            for j in [1, 0] {
                if !(d2(p0, p1) > 44.9 && plain() && lined()) {
                    break;
                }
                let mid = lap.at(s + 15.0);
                let st = Straight {
                    s: s + 15.0,
                    m: mid.p,
                    f: [(p1[0] - p0[0]) / d2(p0, p1), (p1[1] - p0[1]) / d2(p0, p1)],
                    left: j == 0,
                    side: mid.side[j],
                };
                let r = st.r();
                let open = (-12..=32).all(|u| {
                    (0..=25).all(|k| {
                        let w = st.foot() + 1.5 + k as f64;
                        let q = [
                            st.m[0] + u as f64 * st.f[0] + w * r[0],
                            st.m[1] + u as f64 * st.f[1] + w * r[1],
                        ];
                        let sf = field.surface(q[0], q[1]);
                        sf.line.is_none()
                            && sf.look != Look::Windrow
                            && c.area.holds(q[0], q[1])
                            && c.solids.iter().all(|sh| match *sh {
                                crate::layout::Shape::Circle { c: o, r } => d2(o, q) > r + 2.5,
                                crate::layout::Shape::Aabb { c: o, half } => {
                                    (q[0] - o[0]).abs() > half[0] + 2.5
                                        || (q[1] - o[1]).abs() > half[1] + 2.5
                                }
                                // (None on the loop.)
                                crate::layout::Shape::Turned { .. } | crate::layout::Shape::Segment { .. } => false,
                            })
                    })
                });
                if open {
                    // (Pinned: where the tests stand decides what they find, so a
                    // move of it, by the layout or the props, is reported as one.)
                    assert!((st.s - 629.0).abs() < 0.5 && st.left, "moved: {st:?}");
                    return st;
                }
            }
            s += 1.0;
        }
        panic!("no straight lined by windrows with open land beside it")
    })
}

/// A car driven over the windrow beside that straight: `out` off the track onto the land
/// (up to `v` m/s along the track's middle, then turned `deg` off the way, towards the
/// windrow: a car running off), else from the land onto the track, from rest 25 m past
/// the windrow's foot (a run-up; at 15 m the cup hatchback on slicks did not climb the
/// lap before this one's) at `deg` off square to it, on at most throttle `v` (feathered
/// against wheelspin on the land's loose soil; the speed held under 8 m/s). The time it took from the turn or the start to get across (None: not across in
/// 30 s, stuck), the most force on its floor [N], and where it ended, across the way from
/// the straight's middle line towards the windrow [m].
fn over_a_windrow(
    kind: CarKind,
    lever: bool,
    road: bool,
    out: bool,
    deg: f64,
    v: f64,
) -> (Option<f64>, f64, f64) {
    let st = windrow_straight();
    let (m, f, r) = (st.m, st.f, st.r());
    let (edge, foot) = (st.edge(), st.foot());
    let a = deg.to_radians();
    // Out: along the way, then `a` off it towards the windrow (+r). Back: square to the
    // windrow inwards (−r), turned `a` towards the way.
    let d = if out {
        [
            f[0] * a.cos() + r[0] * a.sin(),
            f[1] * a.cos() + r[1] * a.sin(),
        ]
    } else {
        [
            -r[0] * a.cos() + f[0] * a.sin(),
            -r[1] * a.cos() + f[1] * a.sin(),
        ]
    };
    // (Out: turned where the way at `d` meets the windrow's inner foot at the straight's
    // middle, from a run-up of 60 m along the lap; back: the car's centre 25 m past the
    // outer foot.)
    let lap = &Circuit::shared().geo.ways[0];
    let turn = [m[0] - edge / a.tan() * f[0], m[1] - edge / a.tan() * f[1]];
    let (start, head) = if out {
        let p = lap.at(st.s - edge / a.tan() - 60.0);
        (p.p, p.t)
    } else {
        let w = foot + 25.0;
        ([m[0] + w * r[0], m[1] + w * r[1]], d)
    };
    let mut sim = sim_for(kind, lever);
    if road {
        lt::on_road_tyres(&mut sim);
    }
    sim.teleport(0, start, -head[1].atan2(head[0]));
    settle(&mut sim);
    let mut st = (0.0, 1.0);
    let mut floor: f64 = 0.0;
    let mut ahead = start;
    let w_of = |q: [f64; 2]| (q[0] - m[0]) * r[0] + (q[1] - m[1]) * r[1];
    let across = |q: [f64; 2]| {
        let w = w_of(q);
        if out {
            w > foot + 1.5
        } else {
            w < edge - 1.5
        }
    };
    let mut turned = !out;
    let mut t0 = 0;
    for k in 0..(60.0 / DT) as usize {
        let q = pos(&sim);
        if !turned && (q[0] - turn[0]) * f[0] + (q[1] - turn[1]) * f[1] >= 0.0 {
            turned = true;
            t0 = k;
        }
        if turned && k - t0 > (30.0 / DT) as usize {
            break;
        }
        if turned && across(q) {
            return (Some((k - t0) as f64 * DT), floor, w_of(q));
        }
        if k % 50 == 0 {
            ahead = lap.at(lap.along(q) + 20.0).p;
        }
        let aim = if turned {
            [q[0] + 20.0 * d[0], q[1] + 20.0 * d[1]]
        } else {
            ahead
        };
        let raw = if out {
            drive(&sim, aim, v, &mut st)
        } else {
            // (Towards 8 m/s, feathered against wheelspin, at most the throttle `v`.)
            let mut raw = drive(&sim, aim, 8.0, &mut st);
            raw.throttle = raw.throttle.min(v);
            raw
        };
        sim.tick(&raw);
        floor = floor.max(sim.cars[0].car.telemetry().underbody_force);
    }
    let q = pos(&sim);
    (None, floor, w_of(q))
}

/// The cars the windrow tests drive: every row of `loop_tests::LAPS`.
fn windrow_cars() -> &'static [(&'static str, CarKind, bool, bool)] {
    &lt::LAPS[..]
}

#[test]
fn windrows_are_crossed_and_climbed() {
    // Every car over a windrow: from the track out onto the land at 8 m/s (a car running
    // off), turned 20 and 45 degrees off the way, and back from the land onto the track,
    // square and at 45 degrees, on 0.15 to full throttle. Each gets out at both angles,
    // but for the one miss pinned at the end, and climbs back in one of these ways at
    // least (a low car scraping its floor, at an angle if need be).
    let cases = [
        (true, 20.0, 8.0),
        (true, 45.0, 8.0),
        (false, 0.0, 0.15),
        (false, 0.0, 0.25),
        (false, 0.0, 0.4),
        (false, 0.0, 0.6),
        (false, 0.0, 1.0),
        (false, 45.0, 0.15),
        (false, 45.0, 0.25),
        (false, 45.0, 0.4),
        (false, 45.0, 0.6),
        (false, 45.0, 1.0),
    ];
    println!("The windrow beside {:?}", windrow_straight());
    let rows: Vec<_> = std::thread::scope(|sc| {
        let hs: Vec<_> = windrow_cars()
            .iter()
            .flat_map(|&(name, kind, lever, road)| {
                cases.map(move |(out, deg, v)| (name, kind, lever, road, out, deg, v))
            })
            .map(|(name, kind, lever, road, out, deg, v)| {
                sc.spawn(move || {
                    (
                        name,
                        out,
                        deg,
                        over_a_windrow(kind, lever, road, out, deg, v),
                        v,
                    )
                })
            })
            .collect();
        hs.into_iter().map(|h| h.join().unwrap()).collect()
    });
    let mut fails = Vec::new();
    for &(name, ..) in windrow_cars() {
        let mine: Vec<_> = rows.iter().filter(|r| r.0 == name).collect();
        let st = windrow_straight();
        for (_, out, deg, (t, floor, w), v) in &mine {
            let way = if *out { "out " } else { "back" };
            println!(
                "  {name:26} {way} {deg:2.0} deg {v:4.2}: {} floor {floor:6.0} N{}",
                t.map_or("STUCK   ".to_string(), |t| format!("{t:5.1} s ")),
                if t.is_none() {
                    format!(
                        ", left {w:.1} m out (the windrow from {:.1} to {:.1} m)",
                        st.edge() + st.side.verge,
                        st.foot()
                    )
                } else {
                    String::new()
                }
            );
        }
        if mine.iter().any(|r| r.1 && r.3 .0.is_none()) {
            fails.push((name, "stuck going out"));
        }
        if mine.iter().all(|r| r.1 || r.3 .0.is_none()) {
            fails.push((name, "cannot climb back"));
        }
    }
    // A MISS, pinned: the cup hatchback on slicks run off at 20 degrees is turned back by
    // the windrow, slides across the track and stops astride the one on the other side
    // (6.5 m beyond the way's line). R brings it back. Every other car gets out at both
    // angles and climbs back.
    assert_eq!(fails, [("la Peperina, slicks", "stuck going out")]);
}

/// A car left on a windrow lengthwise, astride its crest (the floor on it): the driver
/// steers off towards the track on a light throttle, and if it has not moved off in 10 s
/// reverses, steering the other way, and tries again (twice). The time until it is off
/// the windrow and its verge (None: still on it after both tries).
fn off_a_windrow(kind: CarKind, lever: bool, road: bool) -> Option<f64> {
    let s = windrow_straight();
    let (m, f, r) = (s.m, s.f, s.r());
    let (edge, crest, foot) = (s.edge(), s.crest(), s.foot());
    let mut sim = sim_for(kind, lever);
    if road {
        lt::on_road_tyres(&mut sim);
    }
    sim.teleport(
        0,
        [m[0] + crest * r[0], m[1] + crest * r[1]],
        -f[1].atan2(f[0]),
    );
    settle(&mut sim);
    let off = |sim: &Sim| {
        let q = pos(sim);
        let w = (q[0] - m[0]) * r[0] + (q[1] - m[1]) * r[1];
        w < edge - 0.5 || w > foot + 1.5
    };
    let mut t = 0.0;
    for _ in 0..2 {
        for back in [false, true] {
            // (Into reverse or first, waiting for the box.)
            let want = if back { -1 } else { 1 };
            for _ in 0..3000 {
                let g = sim.cars[0].car.telemetry().gear;
                if g == want {
                    break;
                }
                if !sim.cars[0].shift_busy() {
                    sim.cars[0].queue_shift(g < want);
                }
                sim.tick(&RawInput {
                    brake: 0.3,
                    direct_pedals: true,
                    ..Default::default()
                });
                t += DT;
            }
            for _ in 0..(10.0 / DT) as usize {
                if off(&sim) {
                    return Some(t);
                }
                let speed = sim.cars[0].car.telemetry().speed.abs();
                // Forward: towards the track, 8 m on and 4 m in; back: the wheel the
                // other way.
                let q = pos(&sim);
                let aim = [
                    q[0] + 8.0 * f[0] - 4.0 * r[0],
                    q[1] + 8.0 * f[1] - 4.0 * r[1],
                ];
                let steer = steer_to(&sim, aim);
                sim.tick(&RawInput {
                    steer: if back { -steer.signum() } else { steer },
                    throttle: if speed > 3.0 { 0.0 } else { 0.4 },
                    direct_pedals: true,
                    ..Default::default()
                });
                t += DT;
            }
        }
    }
    None
}

/// The cars that stay beached astride a windrow's crest (measured, an open diff's
/// unloaded driven wheel spinning or the floor carrying the car). It goes by the place:
/// the windrows' height wanders along the way (`circuit::ROW_VARY`, and the field's 1 m
/// cells), and where the test stands, at 629 m of the lap (0.33 m there), it is these
/// five, the roadster getting off in 27 s; on a 0.31 m stretch at 901 m, measured before
/// the trees were moved back from the ways, it was the roadster, the cup hatchback on
/// slicks and the saloon. The hatchback 4x4 and the city car got off both; the open one needs its lever in. The owner's call on the
/// lap before: it stands, R brings them back.
const BEACHED_ASTRIDE: [&str; 5] = [
    "la Peperina, slicks",
    "la Peperina, road tyres",
    "paciosa",
    "berta",
    "la Gipippa, lever out",
];

#[test]
fn a_car_left_on_a_windrow_gets_off() {
    // A car left astride a windrow's crest (beached, its floor on it): which get off it
    // on their own, forward or backing off first (`BEACHED_ASTRIDE` do not).
    let rows: Vec<_> = std::thread::scope(|sc| {
        let hs: Vec<_> = windrow_cars()
            .iter()
            .map(|&(name, kind, lever, road)| {
                sc.spawn(move || (name, off_a_windrow(kind, lever, road)))
            })
            .collect();
        hs.into_iter().map(|h| h.join().unwrap()).collect()
    });
    for (name, t) in &rows {
        println!(
            "  {name:26} off the windrow: {}",
            t.map_or("STUCK".into(), |t| format!("{t:.1} s"))
        );
    }
    let stuck: Vec<_> = rows.iter().filter(|r| r.1.is_none()).map(|r| r.0).collect();
    assert_eq!(stuck, BEACHED_ASTRIDE);
}

/// R from the land beyond a windrow (a car that went over one and is stuck or beached
/// outside it): along the lap and the Trial every 10 m, either side, 2 m past the
/// windrow's outer foot, the spot R picks (no run going: any spot) is on the line the
/// car left (`Course::line_at`) and on that way's ground, and no further than
/// R from the way there would put the car, plus the step out. With a run going:
/// `r_off_the_track_with_a_run_going`. (The owner's call: no gaps in the windrows;
/// R brings a car back.)
#[test]
fn r_from_beyond_a_windrow_is_back_on_the_way() {
    let c = Circuit::shared();
    let course = Course::lot(crate::challenges::Place::Circuit, 0);
    let field = c.area.field.as_ref().unwrap();
    let is_row = |q: [f64; 2]| field.surface(q[0], q[1]).look == Look::Windrow;
    let sim = Sim::new();
    let ground = sim.terrain.as_ref();
    let (mut n, mut worst_back, mut worst_off) = (0, 0.0f64, 0.0f64);
    let mut skipped = 0;
    let mut bad = Vec::new();
    for r in &c.routes {
        let p = &r.pts;
        for i in (1..p.len() - 1).step_by(10) {
            let (a, b) = (p[i - 1], p[i + 1]);
            let l = d2(a, b).max(1e-9);
            for side in [-1.0, 1.0] {
                let nrm = [-(b[1] - a[1]) / l * side, (b[0] - a[0]) / l * side];
                let at = |o: f64| [p[i][0] + o * nrm[0], p[i][1] + o * nrm[1]];
                // Out to the windrow, then over it.
                let mut o = 0.5;
                while o < 14.0 && !is_row(at(o)) {
                    o += 0.25;
                }
                if o >= 14.0 {
                    continue;
                }
                while is_row(at(o)) {
                    o += 0.25;
                }
                let q = at(o + 2.0);
                // On the land there (not another way's ground, berm or windrow).
                if is_row(q) || !c.area.holds(q[0], q[1]) {
                    continue;
                }
                if course.line_at(q).is_some() {
                    skipped += usize::from(field.surface(q[0], q[1]).line.is_none());
                    continue;
                }
                n += 1;
                // (The line the car was on before it went over: this way's.)
                let was_on = course.line_at(p[i]);
                let Some((s, _, _)) = course.safe_spot(ground, q, None, &[], was_on) else {
                    bad.push(format!("{} {q:.0?}: no spot", r.key));
                    continue;
                };
                let back = d2(s, q);
                let to_route =
                    |pts: &[[f64; 2]]| pts.iter().map(|&x| d2(x, s)).fold(f64::MAX, f64::min);
                let off = to_route(p);
                // The spot is on the line the car left and on this way's ground (within
                // 4 m of its middle; where the Trial's ends run on the lap's ground, a
                // spot of the Trial's there is the lap's line too).
                let other = c
                    .routes
                    .iter()
                    .filter(|o| o.key != r.key)
                    .map(|o| to_route(&o.pts))
                    .fold(f64::MAX, f64::min);
                let own = course.line_at(s) == was_on && off <= 4.0;
                worst_back = worst_back.max(back);
                worst_off = worst_off.max(off);
                // Close: as close as R from the way beside it would put it, plus the
                // step out to the land.
                let from_way = course
                    .safe_spot(ground, p[i], None, &[], None)
                    .map_or(f64::MAX, |(w, _, _)| d2(w, p[i]));
                if !own || back > from_way + d2(q, p[i]) + 1.0 {
                    bad.push(format!(
                        "{} {q:.0?}: to {s:.0?} (line {:?}, left {was_on:?}), {back:.1} m \
                         away, {off:.1} m from its way, {other:.1} m from another",
                        r.key,
                        course.line_at(s)
                    ));
                }
            }
        }
    }
    println!(
        "R beyond a windrow: {n} points, the spot at most {worst_back:.1} m away and \
         {worst_off:.1} m off the way's line; {} not back on their way",
        bad.len()
    );
    for b in bad.iter().take(30) {
        println!("  {b}");
    }
    assert!(n > 100, "{n}");
    // (One lies on the foot of the lap's berm beside the Trial, its cell of the ground on
    // the land.)
    assert!(skipped <= 1, "{skipped} on the land called a way");
    assert!(bad.is_empty());
    // (As the manual has it: measured, and 2 m of margin.)
    assert!(worst_back <= BEYOND_A_WINDROW + 2.0, "{worst_back}");
}

/// The furthest from the car R's spot was from the land beyond a windrow [m] (measured).
const BEYOND_A_WINDROW: f64 = 35.2;

/// R after the car was moved (a teleport, here; a reset, a new car or scene alike) onto
/// the land: the line it was on before is forgotten, and R goes to the line nearest it,
/// not back to that old one (the Trial).
#[test]
fn r_from_the_land_after_a_move_goes_to_the_nearest_line() {
    let c = Circuit::shared();
    let mut sim = sim_for(CarKind::Camoscio, true);
    let mut r = runs();
    // On the Trial: a tick there records it.
    let trial = &c.routes.iter().find(|x| x.key == "trial").unwrap().pts;
    let k = trial.len() / 2;
    let (a, b) = (trial[k], trial[k + 1]);
    sim.teleport(0, a, -(b[1] - a[1]).atan2(b[0] - a[0]));
    settle(&mut sim);
    step(&mut r, &mut sim, false);
    let course = r.courses[0].clone();
    assert_eq!(course.line_at(pos(&sim)), Some("trial"));
    // Put down on the land beyond the lap's windrow, far from the Trial.
    let s = windrow_straight();
    let out = s.foot() + 2.0;
    let q = [s.m[0] + out * s.r()[0], s.m[1] + out * s.r()[1]];
    assert!(
        trial.iter().all(|&x| d2(x, q) > 30.0),
        "{q:?} near the Trial"
    );
    sim.teleport(0, q, -s.f[1].atan2(s.f[0]));
    settle(&mut sim);
    step(&mut r, &mut sim, false);
    assert_eq!(course.line_at(pos(&sim)), None, "on the land");
    step_with(&mut r, &mut sim, false, reset(true));
    let after = pos(&sim);
    assert_eq!(course.line_at(after), Some("A"), "{after:?}");
    assert!(d2(after, q) < 15.0, "{after:?} from {q:?}");
}

/// R with a run going, the car driven off the track over a windrow onto the land: back
/// on the track beside where it went off, the run going on with 5 s more.
#[test]
fn r_off_the_track_with_a_run_going() {
    let c = Circuit::shared();
    let plan = lt::lap_plan(c, &lt::CAREFUL);
    let s = windrow_straight();
    let (m, f, side) = (s.m, s.f, s.r());
    let target = (0..plan.len() / 2)
        .min_by(|&a, &b| d2(plan[a].0, m).total_cmp(&d2(plan[b].0, m)))
        .unwrap();
    let mut sim = sim_for(CarKind::Camoscio, true);
    let (p0, yaw0) = crate::challenges::lot_start("circuit").unwrap();
    sim.teleport(0, p0, yaw0);
    settle(&mut sim);
    let mut r = runs();
    let l = lt::drive_on(&mut sim, &mut r, &plan, 0, Some(target), &[]);
    assert!(l.reached.is_some(), "{:?} {}", l.stuck, l.why);
    let course = r.courses[0].clone();
    let pen0 = run_state(&r).3;
    let field = c.area.field.as_ref().unwrap();
    // Off to the side, over the windrow, until on the land (or 20 s).
    let aim = [
        m[0] + 15.0 * f[0] + 20.0 * side[0],
        m[1] + 15.0 * f[1] + 20.0 * side[1],
    ];
    let mut st = (0.0, 1.0);
    let mut off_at = None;
    for _ in 0..(20.0 / DT) as usize {
        let raw = drive(&sim, aim, 5.0, &mut st);
        sim.tick(&raw);
        step(&mut r, &mut sim, false);
        let q = pos(&sim);
        let sf = field.surface(q[0], q[1]);
        if sf.line.is_none() && sf.look != Look::Windrow {
            off_at = Some(q);
            break;
        }
    }
    let q = off_at.expect("on the land");
    step_with(&mut r, &mut sim, false, reset(true));
    let after = pos(&sim);
    assert_eq!(course.line_at(after), Some("A"), "{after:?}");
    assert!(d2(after, q) < 20.0, "{after:?} from {q:?}");
    let (phase, _, resets, pen) = run_state(&r);
    assert_eq!(phase, Phase::Running);
    assert_eq!(resets, 1);
    assert!((pen - pen0 - 5.0).abs() < 1e-9);
}

/// A lap of the loop through the run's own timing is its car's ghost, and the next lap is
/// being recorded. With `M7_KEEP_GHOST` set the ghost is saved in the tests'
/// scratch folder and its path printed, for pictures.
#[test]
fn a_lap_driven_is_a_ghost() {
    let lap = &Circuit::shared().geo.ways[0];
    let mut sim = sim_for(CarKind::Camoscio, true);
    let (p, yaw) = crate::challenges::lot_start("circuit").unwrap();
    sim.teleport(0, p, yaw);
    settle(&mut sim);
    let mut r = runs();
    crate::course_run::arm_here(&mut r, &mut sim);
    let mut g = crate::ghost::Ghosts::default();
    // (At 9 m/s towards the line 8 m ahead, looked at 60 times a second, as in the game.)
    let mut s = lap.along(pos(&sim)) - lap.len;
    let mut st = (0.0, 1.0);
    for tick in 0.. {
        let near = lap.along(pos(&sim));
        s += (near - s + 0.5 * lap.len).rem_euclid(lap.len) - 0.5 * lap.len;
        if s > lap.len + 6.0 {
            break;
        }
        assert!((tick as f64) * DT < 300.0, "stuck at {s:.0} m");
        sim.aids.traction = (40.0..42.0).contains(&s);
        let raw = drive(&sim, lap.at((s + 8.0).rem_euclid(lap.len)).p, 9.0, &mut st);
        sim.tick(&raw);
        step(&mut r, &mut sim, false);
        if tick % 16 == 0 {
            crate::ghost::step(&mut g, &mut r, &sim);
        }
    }
    let best = r.bests.get(Place::Circuit, "camoscio").total.expect("a best lap");
    let ghost = g.best().expect("a ghost");
    assert_eq!(ghost.total(), best);
    let entry = &ghost.entry;
    assert_eq!(entry["challenge"], "circuit");
    assert_eq!(entry["version"], r.ghost_key(&sim).unwrap().course);
    assert_eq!(entry["class"]["car"], "camoscio");
    // (The aid was on for a moment of the lap only: it is a lap with the aid.)
    assert_eq!(entry["class"]["aid"], true);
    let splits = entry["splits_s"].as_array().unwrap();
    let steps = r.courses.iter().find(|c| c.place == Place::Circuit).unwrap().steps.len();
    assert_eq!(splits.len(), steps - 1, "the finish is the total");
    assert!(splits.iter().all(|s| s.as_f64().is_some_and(|s| s < best)), "{splits:?} {best}");
    let o = [0.0; 2];
    assert!(ghost.view(best - 0.05, o).is_some() && ghost.view(best + 0.05, o).is_none());
    assert!(g.recording(), "the next lap");
    println!("a lap: {best:.1} s");
    if std::env::var_os("M7_KEEP_GHOST").is_some() {
        g.save();
    }
}

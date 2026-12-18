//! The circuit and the yard driven by the physics: every car in through both gates (and
//! the timed run starting), the circuit's hill, crest and ruts for the 4x4 and the
//! two-wheel-drive cars, the wet pad's grip against its source band, and the step cost.

use crate::cars::CarKind;
use crate::circuit::Circuit;
use crate::course_run::{self, step, Runs};
use crate::courses::{Phase, Place};
use crate::shaping::{RawInput, KEY_BRAKE};
use crate::sim::{Sim, DT};
use crate::test_yard::{TestYard, WET_BAND, WET_MU};
use m7_physics::nalgebra::Point3;

const CARS: [(&str, CarKind, bool); 7] = [
    ("roadster", CarKind::Roadster, false),
    ("hatchback 4x4, lever out", CarKind::Hatchback4x4, false),
    ("hatchback 4x4, lever in", CarKind::Hatchback4x4, true),
    ("city car", CarKind::CityCar, false),
    ("cup hatchback", CarKind::CupHatchback, false),
    ("saloon", CarKind::Saloon, false),
    ("bus", CarKind::Bus, false),
];

fn sim_for(kind: CarKind, lever: bool) -> Sim {
    let mut sim = Sim::new();
    sim.set_car(kind);
    if lever {
        sim.toggle_transfer();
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
    let l = sim
        .car
        .chassis_pose()
        .inverse_transform_point(&Point3::new(target[0], 0.0, target[1]));
    (3.0 * l.z.atan2(l.x.max(0.1))).clamp(-1.0, 1.0)
}

/// A driver holding `target` m/s towards `aim`, feathering against wheelspin (the fastest
/// rim at most 25 % plus 0.1 m/s ahead of the car, as the training tests' driver), braking
/// when too fast. State: (integral, feather).
fn drive(sim: &Sim, aim: [f64; 2], target: f64, st: &mut (f64, f64)) -> RawInput {
    let v = sim.car.telemetry().speed.max(0.0);
    let p = sim.car.params();
    let r = [
        p.tyre_front.radius,
        p.tyre_front.radius,
        p.tyre_rear.radius,
        p.tyre_rear.radius,
    ];
    let w = sim.car.telemetry().wheels;
    let rim = (0..4)
        .map(|k| w[k].spin_speed * r[k])
        .fold(f64::MIN, f64::max);
    st.0 = (st.0 + (target - v) * 0.8 * DT).clamp(0.0, 1.0);
    st.1 = (st.1 + (1.25 * v + 0.1 - rim) * DT).clamp(0.0, 1.0);
    let th = (st.0 + 0.4 * (target - v)).clamp(0.0, 1.0).min(st.1);
    let brake = if v > target + 1.0 {
        (0.3 * (v - target)).clamp(0.0, KEY_BRAKE)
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
    let c = sim.car.cg_position();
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
        assert!(sim.fault.is_none(), "{:?}", sim.fault);
        step(r, sim, false);
    }
    k == pts.len()
}

fn stop(sim: &mut Sim, r: &mut Runs, secs: f64) {
    for _ in 0..(secs / DT) as usize {
        sim.tick(&RawInput {
            brake: KEY_BRAKE,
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
    sim.teleport([80.0, -8.0], 0.0);
    settle(&mut sim);
    let s0 = &c.stations[0];
    let mz = 0.5 * (s0.a[1] + s0.b[1]);
    let mx = 0.5 * (s0.a[0] + s0.b[0]);
    // Through the gate, into the start box (its centre `[mx, -5]`), stopped there.
    let ok = follow(&mut sim, &mut r, &[[96.0, -8.0], [106.0, -8.0]], 6.0, 30.0);
    assert!(ok, "{kind:?} through the gate at {:?}", pos(&sim));
    let ok = follow(&mut sim, &mut r, &[[mx + 2.5, -5.0]], 3.0, 30.0);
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
    sim.teleport([xg, 40.0], -std::f64::consts::FRAC_PI_2);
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

/// The circuit's hill from 15 m before its station: up the 30 % loam climb (at 6 m/s
/// asked; or at 2.5 m/s with a stop in the stop box half way and a restart), over the
/// 40 % crest and down the rut valley.
/// (reached the stop box, rolled back at the restart [m], over the crest, through the
/// ruts, seconds from the restart to the ruts' end, largest underbody force [N], largest
/// offset from the centre line in the ruts [m], µs a tick.)
struct HillRow {
    stop_box: bool,
    back: f64,
    crest: bool,
    ruts: bool,
    time: Option<f64>,
    /// Furthest along the track [m] (on it: within its half width of the centre line).
    reach: f64,
    under: f64,
    off: f64,
    us: f64,
}

fn hill_run(kind: CarKind, lever: bool, stop_half_way: bool) -> HillRow {
    let c = Circuit::new();
    let hill = c.stations.iter().find(|s| s.key == "hill").unwrap();
    let crest = c.stations.iter().find(|s| s.key == "crest").unwrap();
    let ruts = c.stations.iter().find(|s| s.key == "ruts").unwrap();
    let (p, yaw) = c.start("circuit-hill").unwrap();
    let f = [yaw.cos(), -yaw.sin()];
    let m = [0.5 * (hill.a[0] + hill.b[0]), 0.5 * (hill.a[1] + hill.b[1])];
    // Along the straight from the hill's station.
    let u = |q: [f64; 2]| (q[0] - m[0]) * f[0] + (q[1] - m[1]) * f[1];
    let side = |q: [f64; 2]| (q[0] - m[0]) * f[1] - (q[1] - m[1]) * f[0];
    let at = |s: f64| [m[0] + s * f[0], m[1] + s * f[1]];
    let u_crest = crest.s - hill.s;
    let u_ruts = ruts.s - hill.s;
    // Stop box: half way up the climb; ruts to the descent's end (`circuit::Hill`).
    let u_box = crate::circuit::hill_stop_box_u() - 1.0;
    let u_end = crate::circuit::hill_ruts_end_u();
    let mut sim = sim_for(kind, lever);
    let mut r = runs();
    sim.teleport(p, yaw);
    settle(&mut sim);
    let mut st = (0.0, 1.0);
    let mut row = HillRow {
        stop_box: false,
        back: 0.0,
        crest: false,
        ruts: false,
        time: None,
        reach: f64::MIN,
        under: 0.0,
        off: 0.0,
        us: 0.0,
    };
    let t0 = std::time::Instant::now();
    let mut ticks = 0usize;
    for _ in 0..(40.0 / DT) as usize {
        let q = pos(&sim);
        let on = side(q).abs() <= crate::circuit::STD;
        if on {
            row.reach = row.reach.max(u(q));
        }
        if on && u(q) >= u_box {
            row.stop_box = true;
            break;
        }
        let raw = drive(
            &sim,
            at(u(q) + 12.0),
            if stop_half_way { 2.5 } else { 6.0 },
            &mut st,
        );
        sim.tick(&raw);
        ticks += 1;
        assert!(sim.fault.is_none(), "{kind:?}: {:?}", sim.fault);
        row.under = row.under.max(sim.car.telemetry().underbody_force);
    }
    if !row.stop_box {
        return row;
    }
    if stop_half_way {
        stop(&mut sim, &mut r, 3.0);
    }
    let u1 = u(pos(&sim));
    let mut low = u1;
    let mut st = (0.0, 1.0);
    for i in 0..(60.0 / DT) as usize {
        let q = pos(&sim);
        low = low.min(u(q));
        // (How far up the track, and the stations passed: a car that has slid off it
        // sideways onto the banks or the land beside the hill does not count.)
        let on = side(q).abs() <= crate::circuit::STD;
        if on {
            row.reach = row.reach.max(u(q));
        }
        if on && u(q) > u_crest + 2.0 {
            row.crest = true;
        }
        if u(q) > u_ruts && u(q) < u_end {
            row.off = row.off.max(side(q).abs());
        }
        if on && u(q) >= u_end {
            row.ruts = true;
            row.time = Some(i as f64 * DT);
            break;
        }
        // Up to the brow with some way on (as one takes a steep brow), slow over the
        // top and down the ruts.
        let v = if u(q) > u_crest + 3.0 { 2.0 } else { 4.0 };
        let raw = drive(&sim, at(u(q) + 12.0), v, &mut st);
        sim.tick(&raw);
        ticks += 1;
        assert!(sim.fault.is_none(), "{kind:?}: {:?}", sim.fault);
        row.under = row.under.max(sim.car.telemetry().underbody_force);
    }
    row.back = u1 - low;
    row.us = t0.elapsed().as_secs_f64() / ticks.max(1) as f64 * 1e6;
    row
}

#[test]
fn cars_on_the_circuits_hill_and_ruts() {
    let rows: Vec<_> = std::thread::scope(|sc| {
        let hs: Vec<_> = CARS
            .iter()
            .flat_map(|&(name, kind, lever)| {
                [false, true].map(|stop| {
                    sc.spawn(move || (name, lever, kind, stop, hill_run(kind, lever, stop)))
                })
            })
            .collect();
        hs.into_iter().map(|h| h.join().unwrap()).collect()
    });
    println!(
        "Scrub Loop hill: up the 30 % loam at 6 m/s asked (flying), or at 2.5 m/s with a stop \
         in the box half way and a restart (box); then 4 m/s asked up to the 40 % brow, 2 m/s \
         over it and down the 20 cm ruts:"
    );
    println!(
        "  {:26} {:>6} {:>8} {:>13} {:>6} {:>6} {:>13} {:>7} {:>9} {:>9} {:>8}",
        "car",
        "run",
        "stop box",
        "restart: back",
        "crest",
        "ruts",
        "to ruts' end",
        "reach",
        "floor N",
        "rut off",
        "µs/tick"
    );
    for (name, _, _, stop, h) in &rows {
        println!(
            "  {:26} {:>6} {:>8} {:>11.2} m {:>6} {:>6} {:>13} {:>5.1} m {:>9.0} {:>7.2} m {:>8.1}",
            name,
            if *stop { "box" } else { "flying" },
            if h.stop_box { "yes" } else { "no" },
            h.back,
            if h.crest { "yes" } else { "no" },
            if h.ruts { "yes" } else { "no" },
            h.time.map_or("no".to_string(), |t| format!("{t:.1} s")),
            h.reach,
            h.under,
            h.off,
            h.us
        );
        assert!(h.back.is_finite() && h.under.is_finite());
    }
    // The 4x4 with its lever in is the car the circuit is made for: all the way, taken
    // at a run.
    for (name, lever, kind, stop, h) in &rows {
        if *kind == CarKind::Hatchback4x4 && *lever && !*stop {
            assert!(h.stop_box && h.crest && h.ruts, "{name}");
        }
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
    sim.teleport([y.area.bounds[0] + 5.0, z], 0.0);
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
        let tl = sim.car.telemetry();
        if sim.ticks >= next_shift
            && ((tl.gear == 1 && tl.speed > 6.0) || (tl.gear == 2 && tl.speed > 10.5))
        {
            sim.queue_shift(true);
            next_shift = sim.ticks + 1500;
        }
        sim.tick(&raw);
    }
    let v0 = sim.car.telemetry().speed;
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
        let v = sim.car.telemetry().speed;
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
        ("roadster", CarKind::Roadster),
        ("city car", CarKind::CityCar),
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
    // Wall time per tick of the 4x4 (lever in) driving on the lot's asphalt and at the
    // circuit's and the yard's stations (printed; one thread).
    let c = Circuit::new();
    let y = TestYard::new();
    let mut spots: Vec<(String, [f64; 2], f64)> = vec![("lot asphalt".into(), [-80.0, 0.0], 0.0)];
    for k in [
        "circuit-splash",
        "circuit-hill",
        "circuit-ruts",
        "circuit-moguls",
        "circuit-mud",
        "circuit-logs",
    ] {
        let (p, yaw) = c.start(k).unwrap();
        spots.push((k.into(), p, yaw));
    }
    for k in ["yard-slalom", "yard-wet-pad"] {
        let (p, yaw) = y.start(k).unwrap();
        spots.push((k.into(), p, yaw));
    }
    for (name, p, yaw) in spots {
        let mut sim = sim_for(CarKind::Hatchback4x4, true);
        let mut r = runs();
        sim.teleport(p, yaw);
        settle(&mut sim);
        let f = [yaw.cos(), -yaw.sin()];
        let mut st = (0.0, 1.0);
        let n = 4000;
        let t0 = std::time::Instant::now();
        for _ in 0..n {
            let q = pos(&sim);
            let raw = drive(&sim, [q[0] + 12.0 * f[0], q[1] + 12.0 * f[1]], 2.0, &mut st);
            sim.tick(&raw);
            step(&mut r, &mut sim, false);
        }
        let us = t0.elapsed().as_secs_f64() / n as f64 * 1e6;
        println!("  4x4 at {name:16}: {us:6.1} µs a tick (with the timed run)");
    }
}

#[test]
fn step_cost_stuck_in_the_mud() {
    // The worst case on the courses: a car stuck in the mud hairpin, flat out, every
    // wheel spinning (the soil model at every contact). Wall time per tick and per
    // frame at 60 frames a second (16.7 ticks), printed; one thread.
    let c = Circuit::new();
    let piece = c
        .area
        .pieces
        .iter()
        .find(|p| p.key == "circuit-mud-hairpin")
        .unwrap();
    let r = piece.rect();
    let mut pts = Vec::new();
    let mut x = r[0];
    while x < r[1] {
        let mut z = r[2];
        while z < r[3] {
            if c.area.piece_at(x, z).is_some_and(|p| p.key == piece.key)
                && c.area
                    .piece_at(x + 3.0, z)
                    .is_some_and(|p| p.key == piece.key)
                && c.area
                    .piece_at(x - 3.0, z)
                    .is_some_and(|p| p.key == piece.key)
            {
                pts.push([x, z]);
            }
            z += 0.5;
        }
        x += 0.5;
    }
    assert!(!pts.is_empty());
    let p = pts[pts.len() / 2];
    // (The 4x4 with the lever in: the one car that drives all four wheels.)
    {
        let kind = CarKind::Hatchback4x4;
        let mut sim = sim_for(kind, true);
        sim.teleport(p, 0.0);
        settle(&mut sim);
        let pr = sim.car.params();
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
            let tl = sim.car.telemetry();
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
        let in_mud = c.area.piece_at(q[0], q[1]).map(|p| p.key);
        let mean = if all > 0 { sum / all as f64 } else { 0.0 };
        println!(
            "  {} stuck in the mud: {all} of {n} ticks with every wheel spinning, {mean:.0} µs \
             a tick (peak {peak:.0}), {:.1} ms a frame at 60 Hz; ends on {in_mud:?}",
            kind.key(),
            mean * 1000.0 / 60.0 / 1000.0,
        );
    }
}

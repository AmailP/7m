//! Headless crash scenarios against barriers (the real car, the real contact, flat ground):
//! peak decelerations, contact forces, rebound and exit speed / angle. Run with
//! `cargo test --release -p m7-app crash_ -- --nocapture` to see the numbers.

use crate::contact::friction;
use crate::controls::shaping::RawInput;
use crate::layout::{Layout, Obstacle, ObstacleKind, Shape};
use crate::sim::{Sim, DT};
use m7_physics::nalgebra::Vector3;
use m7_physics::Composite;
use std::sync::Arc;

/// Standard g [m/s^2].
const G: f64 = 9.80665;

/// SAE J211 channel-frequency-class filter (2-pole Butterworth run forward and backward,
/// phaseless; CFC 60 for whole-vehicle accelerations).
pub fn cfc(x: &[f64], class: f64, dt: f64) -> Vec<f64> {
    let wd = 2.0 * std::f64::consts::PI * class * 2.0775;
    let wa = (wd * dt / 2.0).tan();
    let s2 = std::f64::consts::SQRT_2;
    let den = 1.0 + s2 * wa + wa * wa;
    let a0 = wa * wa / den;
    let (a1, a2) = (2.0 * a0, a0);
    let b1 = -2.0 * (wa * wa - 1.0) / den;
    let b2 = (-1.0 + s2 * wa - wa * wa) / den;
    let pass = |x: &[f64]| {
        let mut y = vec![0.0; x.len()];
        for i in 0..x.len() {
            let xm1 = if i >= 1 { x[i - 1] } else { x[0] };
            let xm2 = if i >= 2 { x[i - 2] } else { x[0] };
            let ym1 = if i >= 1 { y[i - 1] } else { x[0] };
            let ym2 = if i >= 2 { y[i - 2] } else { x[0] };
            y[i] = a0 * x[i] + a1 * xm1 + a2 * xm2 + b1 * ym1 + b2 * ym2;
        }
        y
    };
    let mut f = pass(x);
    f.reverse();
    let mut b = pass(&f);
    b.reverse();
    b
}

/// What kind of barrier the straight test obstacle is (heights as `Layout::road` makes
/// them, on ground at y = 0).
#[derive(Clone, Copy, Debug)]
pub enum Barrier {
    /// W-beam guard rail (as `Layout::road` makes it from a scene rail: r 0.12 m).
    GuardRail,
    /// Concrete barrier (as `Layout::road` makes it from a scene barrier: r 0.35 m).
    Concrete,
}

#[derive(Clone, Copy, Debug, Default)]
pub struct CrashResult {
    pub impact_kmh: f64,
    /// Peak horizontal CG deceleration: raw 1 kHz, 10 ms moving average, CFC 60 [g].
    pub g_raw: f64,
    pub g_ma10: f64,
    pub g_cfc60: f64,
    /// Peak of the car's own 1 kHz telemetry |(long_g, lat_g)| (sprung-mass specific
    /// force, unfiltered: what the drive recorder logs) [g].
    pub g_tele: f64,
    /// Peak total contact force [kN] and deepest overlap [m].
    pub max_force_kn: f64,
    pub max_depth: f64,
    /// Speed and velocity angle to the barrier line (positive: away from it) when the
    /// impact ended (the first break in contact of at least 100 ms; else the run's end).
    pub exit_kmh: f64,
    pub exit_angle_deg: f64,
    /// Largest speed away from the barrier after first contact [km/h].
    pub rebound_kmh: f64,
    /// Duration of the impact (first contact to that break) [ms].
    pub contact_ms: f64,
    /// Final speed [km/h].
    pub final_kmh: f64,
    /// When the car first runs along the barrier, by the way it travels and by the way it
    /// points (`PARALLEL_DEG`): ms after the first contact, and its speed then [km/h].
    /// None: never.
    pub travels_along: Option<(f64, f64)>,
    pub points_along: Option<(f64, f64)>,
    /// Which way it points when the run ends [deg from the barrier's line, positive: towards
    /// the barrier], and whether it still touches the barrier then. Printed only.
    pub final_heading_deg: f64,
    pub touches_at_end: bool,
    /// Largest permanent car crush and guard-rail deflection [m], car mass [kg].
    pub crush: f64,
    pub rail_deflection: f64,
    pub mass: f64,
    /// Largest ratio of the total contact force to what the structure model allows for
    /// the faces in contact (`ContactStats::force_bound`; at most 1).
    pub force_ratio: f64,
    /// Physics faults (0), largest tilt of the car's vertical axis [deg], and the largest
    /// rise of the car's mechanical energy over its start value [J] (`Car::energy`).
    pub faults: u32,
    pub max_tilt_deg: f64,
    pub energy_gain: f64,
}

/// The car runs along the barrier from the first moment that it is turned towards it by no
/// more than this [deg] (a choice: a moment that is easy to name, for the printed lines).
const PARALLEL_DEG: f64 = 1.0;

/// The real car (neutral, no inputs) on flat ground, moving at `kmh` with its heading at
/// `angle_deg` to a straight barrier along world X at z = 0 (the car comes from z < 0).
/// Runs until 0.6 s after the contact ends or 2.5 s in all.
pub fn crash(barrier: Barrier, kmh: f64, angle_deg: f64) -> CrashResult {
    crash_on(barrier, kmh, angle_deg, 600.0)
}

/// `crash` against a barrier made of collinear pieces `piece` m long (as a baked scene's
/// polylines are).
pub fn crash_on(barrier: Barrier, kmh: f64, angle_deg: f64, piece: f64) -> CrashResult {
    let (r, kind, y) = match barrier {
        Barrier::GuardRail => (0.12, ObstacleKind::Rail, crate::layout::RAIL_BEAM),
        Barrier::Concrete => (0.35, ObstacleKind::Barrier, crate::layout::BARRIER_Y),
    };
    let n_pieces = (600.0 / piece).round() as usize;
    let x = |k: usize| -300.0 + 600.0 * k as f64 / n_pieces as f64;
    let obstacles: Vec<Obstacle> = (0..n_pieces)
        .map(|k| Obstacle {
            shape: Shape::Segment {
                a: [x(k), 0.0],
                b: [x(k + 1), 0.0],
                r,
                y,
            },
            kind,
        })
        .collect();
    let layout = Layout {
        grid: Some(crate::layout::ObstacleGrid::build(&obstacles)),
        obstacles,
        ..Default::default()
    };
    let mut sim = Sim::new();
    let mut p = crate::cars::CarKind::Scheggia.params();
    p.start_gear = 0;
    sim.cars[0].car = crate::sim_car::built(p);
    sim.layout = layout;
    sim.terrain = Arc::new(Composite::new(0.0, &[]));
    sim.cars[0].car.set_terrain(sim.terrain.clone());
    sim.cones.clear();
    // Heading: yaw a about +Y sends chassis +X to (cos a, 0, -sin a); toward +z at angle.
    let a = angle_deg.to_radians();
    let yaw = -a;
    // Start so the nearest footprint corner is ~0.6 m from the barrier face.
    let (hl, hw) = (1.75, 0.82);
    let reach = hl * a.sin() + hw * a.cos();
    let z0 = -(r + reach + 0.6);
    // Back the start up along the path so the car is at speed in a straight line.
    sim.teleport(0, [0.0, z0], yaw);
    sim.cars[0]
        .car
        .set_motion(Vector3::new(kmh / 3.6, 0.0, 0.0), Vector3::zeros());
    sim.cars[0].stats = Default::default();
    let raw = RawInput {
        direct_pedals: true,
        direct_steer: true,
        ..Default::default()
    };
    let mut res = CrashResult::default();
    let mut ax = Vec::new();
    let mut az = Vec::new();
    let mut v_prev = sim.cars[0].car.velocity();
    let mut first: Option<usize> = None;
    let mut last_contact = 0usize;
    let mut exit: Option<Vector3<f64>> = None;
    let mut gap_v: Option<Vector3<f64>> = None;
    let e0 = sim.cars[0].car.energy();
    let n = (2.5 / DT) as usize;
    for i in 0..n {
        sim.tick(&raw);
        let v = sim.cars[0].car.velocity();
        if sim.cars[0].stats.force > 0.0 {
            res.force_ratio = res
                .force_ratio
                .max(sim.cars[0].stats.force / sim.cars[0].stats.force_bound);
        }
        res.max_tilt_deg = res.max_tilt_deg.max(
            (sim.cars[0].car.chassis_pose().rotation * Vector3::y())
                .y
                .clamp(-1.0, 1.0)
                .acos()
                .to_degrees(),
        );
        res.energy_gain = res.energy_gain.max(sim.cars[0].car.energy() - e0);
        let tl = sim.cars[0].car.telemetry();
        res.g_tele = res.g_tele.max(tl.long_g.hypot(tl.lat_g));
        ax.push((v.x - v_prev.x) / DT);
        az.push((v.z - v_prev.z) / DT);
        v_prev = v;
        if sim.cars[0].stats.active > 0 {
            if first.is_none() {
                first = Some(i);
                res.impact_kmh = v.norm() * 3.6;
            }
            if exit.is_none() {
                last_contact = i;
                gap_v = None;
            }
        } else if first.is_some() && exit.is_none() {
            let vg = *gap_v.get_or_insert(v);
            if i >= last_contact + 100 {
                exit = Some(vg);
            }
        }
        if let Some(first) = first {
            let ahead = sim.cars[0].car.chassis_pose().rotation * Vector3::x();
            let now = Some(((i - first) as f64 * DT * 1000.0, v.norm() * 3.6));
            let along = |d: &Vector3<f64>| d.z.atan2(d.x).to_degrees() <= PARALLEL_DEG;
            if res.travels_along.is_none() && along(&v) {
                res.travels_along = now;
            }
            if res.points_along.is_none() && along(&ahead) {
                res.points_along = now;
            }
            res.final_heading_deg = ahead.z.atan2(ahead.x).to_degrees();
            res.touches_at_end = sim.cars[0].stats.active > 0;
            res.rebound_kmh = res.rebound_kmh.max(-v.z * 3.6);
        }
        assert!(sim.cars[0].car_is_finite(), "car state not finite");
        if exit.is_some() && i > last_contact + 700 {
            break;
        }
    }
    let first = first.expect("never touched the barrier");
    let horiz = |x: &[f64], z: &[f64]| {
        x.iter()
            .zip(z)
            .map(|(a, b)| a.hypot(*b))
            .collect::<Vec<f64>>()
    };
    let from = first.saturating_sub(20);
    res.g_raw = horiz(&ax, &az)[from..].iter().cloned().fold(0.0, f64::max) / G;
    let ma = |x: &[f64]| {
        (0..x.len())
            .map(|i| {
                x[i.saturating_sub(9)..=i].iter().sum::<f64>()
                    / (i + 1 - i.saturating_sub(9)) as f64
            })
            .collect::<Vec<f64>>()
    };
    res.g_ma10 = horiz(&ma(&ax), &ma(&az))[from..]
        .iter()
        .cloned()
        .fold(0.0, f64::max)
        / G;
    res.g_cfc60 = horiz(&cfc(&ax, 60.0, DT), &cfc(&az, 60.0, DT))[from..]
        .iter()
        .cloned()
        .fold(0.0, f64::max)
        / G;
    res.max_force_kn = sim.cars[0].stats.peak_force / 1000.0;
    res.max_depth = sim.cars[0].stats.peak_depth;
    let ve = exit.unwrap_or(sim.cars[0].car.velocity());
    let vh = ve.x.hypot(ve.z);
    res.exit_kmh = vh * 3.6;
    res.exit_angle_deg = if vh > 0.1 {
        (-ve.z).atan2(ve.x).to_degrees()
    } else {
        0.0
    };
    res.contact_ms = (last_contact + 1 - first) as f64;
    let vf = sim.cars[0].car.velocity();
    res.final_kmh = vf.x.hypot(vf.z) * 3.6;
    res.crush = sim.cars[0].contact_state.max_crush();
    res.rail_deflection = crate::contact::max_rail_deflection(&sim.changes);
    res.mass = sim.cars[0].car.info().total_mass;
    res.faults = sim.cars[0].faults;
    res
}

pub fn show(name: &str, r: &CrashResult) {
    eprintln!(
        "{name}: impact {:.1} km/h | peak g raw {:.1} / ma10 {:.1} / CFC60 {:.1} / telemetry {:.1} | max force {:.0} kN ({:.2} of bound) | max depth {:.3} m | contact {:.0} ms | exit {:.1} km/h at {:+.1} deg | rebound {:.1} km/h | final {:.1} km/h | crush {:.3} m | rail {:.3} m | tilt {:.1} deg | energy gain {:.0} J | faults {} | mass {:.0} kg",
        r.impact_kmh, r.g_raw, r.g_ma10, r.g_cfc60, r.g_tele, r.max_force_kn, r.force_ratio, r.max_depth, r.contact_ms, r.exit_kmh, r.exit_angle_deg, r.rebound_kmh, r.final_kmh, r.crush, r.rail_deflection, r.max_tilt_deg, r.energy_gain, r.faults, r.mass
    );
    let when = |at: Option<(f64, f64)>| match at {
        Some((ms, kmh)) => format!("{kmh:.1} km/h after {ms:.0} ms"),
        None => "never".into(),
    };
    eprintln!(
        "    along the barrier (within {PARALLEL_DEG} deg): travels {}, points {} | at the end points {:+.1} deg towards it, {}",
        when(r.travels_along),
        when(r.points_along),
        r.final_heading_deg,
        if r.touches_at_end { "touching it" } else { "clear of it" }
    );
}

// Plausible ranges (CFC 60 peaks of the car's CG deceleration; the light car is 640 kg):
// a W-beam rail hit by a small car gives 10-25 g lateral, a light car into a rigid wall
// at 50 km/h 20-50 g over 0.3-0.7 m of crush, at 94 km/h 40-80 g. Rebound speeds of
// real barrier crashes are 5-20 % of the impact speed (normal to the barrier).

/// Lateral speed toward the barrier at impact [km/h].
fn lateral(kmh: f64, angle_deg: f64) -> f64 {
    kmh * angle_deg.to_radians().sin()
}

#[test]
fn crash_a_glancing_guard_rail_10deg_90kmh() {
    let r = crash(Barrier::GuardRail, 90.0, 10.0);
    show("(a) guard rail 10 deg 90 km/h", &r);
    assert!(r.g_cfc60 < 20.0, "glancing rail hit {:.1} g", r.g_cfc60);
    // Redirected along the rail, speed scrubbed, not stopped.
    assert!(
        r.exit_kmh > 0.65 * r.impact_kmh && r.exit_kmh < 0.97 * r.impact_kmh,
        "exit {:.1} km/h",
        r.exit_kmh
    );
    assert!(
        r.exit_angle_deg > -1.0 && r.exit_angle_deg < 8.0,
        "exit angle {:.1} deg",
        r.exit_angle_deg
    );
    assert!(
        r.rebound_kmh < 0.6 * lateral(90.0, 10.0),
        "rebound {:.1} km/h",
        r.rebound_kmh
    );
    assert!(
        r.rail_deflection > 0.0 && r.rail_deflection < 0.5,
        "rail {:.3} m",
        r.rail_deflection
    );
}

#[test]
fn crash_b_head_on_concrete_50kmh() {
    let r = crash(Barrier::Concrete, 50.0, 90.0);
    show("(b) concrete head-on 50 km/h", &r);
    assert!(
        r.g_cfc60 > 20.0 && r.g_cfc60 < 50.0,
        "head-on 50 km/h {:.1} g",
        r.g_cfc60
    );
    assert!(r.crush > 0.3 && r.crush < 0.7, "crush {:.3} m", r.crush);
    assert!(
        r.rebound_kmh < 0.2 * r.impact_kmh,
        "rebound {:.1} km/h",
        r.rebound_kmh
    );
    assert!(r.max_force_kn < 400.0);
}

#[test]
fn crash_c_guard_rail_25deg_87kmh() {
    let r = crash(Barrier::GuardRail, 87.0, 25.0);
    show("(c) guard rail 25 deg 87 km/h", &r);
    let angle = 25f64.to_radians();
    assert!(r.g_cfc60 < 40.0, "rail hit {:.1} g", r.g_cfc60);
    // The speed the hit itself leaves: when the rail has turned her along it. What the rail's
    // friction can take at the most while it stops the speed towards it, by hand: 87 km/h x
    // (cos 25 - 0.4 sin 25) = 64 km/h. (The tyres' scrub in those 0.2 s is left out: it comes on
    // top. After that she slides along the rail with nobody at the wheel, and how much speed
    // that takes hangs on the small angle she lies at: printed above, not held.)
    let (ms, along) = r.travels_along.expect("the rail turns her");
    let left = r.impact_kmh * angle.cos() - friction(ObstacleKind::Rail) * lateral(r.impact_kmh, 25.0);
    assert!(ms < 300.0 && along > left, "along the rail after {ms:.0} ms at {along:.1} km/h, {left:.1} left by friction");
    assert!(
        r.exit_angle_deg > -2.0 && r.exit_angle_deg < 12.0,
        "exit angle {:.1} deg",
        r.exit_angle_deg
    );
    assert!(
        r.rebound_kmh < 0.25 * lateral(87.0, 25.0),
        "rebound {:.1} km/h",
        r.rebound_kmh
    );
    assert!(
        r.rail_deflection > 0.05 && r.rail_deflection < 1.1,
        "rail {:.3} m",
        r.rail_deflection
    );
}

#[test]
fn crash_c2_guard_rail_25deg_87kmh_4m_pieces() {
    // A baked rail is a polyline: its joints must not snag the car.
    let r = crash_on(Barrier::GuardRail, 87.0, 25.0, 4.0);
    show("(c2) guard rail of 4 m pieces 25 deg 87 km/h", &r);
    let one = crash(Barrier::GuardRail, 87.0, 25.0);
    assert!(
        (r.g_cfc60 - one.g_cfc60).abs() < 0.15 * one.g_cfc60,
        "{:.1} g vs {:.1} g in one piece",
        r.g_cfc60,
        one.g_cfc60
    );
    assert!(
        (r.exit_kmh - one.exit_kmh).abs() < 5.0,
        "exit {:.1} vs {:.1} km/h",
        r.exit_kmh,
        one.exit_kmh
    );
}

#[test]
fn crash_d_end_barrier_concrete_94kmh() {
    let r = crash(Barrier::Concrete, 94.0, 80.0);
    show("(d) end barrier concrete 80 deg 94 km/h", &r);
    assert!(
        r.g_cfc60 > 30.0 && r.g_cfc60 < 80.0,
        "end barrier {:.1} g",
        r.g_cfc60
    );
    assert!(r.crush < 1.2, "crush {:.3} m", r.crush);
    assert!(
        r.rebound_kmh < 0.2 * lateral(94.0, 80.0),
        "rebound {:.1} km/h",
        r.rebound_kmh
    );
}

#[test]
fn crash_is_deterministic() {
    let (a, b) = (
        crash(Barrier::GuardRail, 87.0, 25.0),
        crash(Barrier::GuardRail, 87.0, 25.0),
    );
    assert_eq!(
        (a.g_raw, a.exit_kmh, a.crush, a.rail_deflection),
        (b.g_raw, b.exit_kmh, b.crush, b.rail_deflection)
    );
}

/// Every angle from glancing to head-on, guard rail at 87 km/h and concrete at 94 km/h:
/// the worst case stays a survivable-crash pulse (not hundreds of g).
#[test]
fn crash_sweep_angles() {
    let mut worst = (0.0f64, String::new());
    let barriers = [(Barrier::GuardRail, 87.0), (Barrier::Concrete, 94.0)];
    let angles = [10.0, 20.0, 30.0, 45.0, 60.0, 75.0, 90.0];
    // (Every crash in its own thread: the runs are independent.)
    let jobs: Vec<_> = barriers
        .iter()
        .flat_map(|&(barrier, kmh)| angles.map(|angle| (barrier, kmh, angle)))
        .collect();
    let mut runs =
        crate::par::par_map(&jobs, |&(barrier, kmh, angle)| crash(barrier, kmh, angle)).into_iter();
    for (barrier, kmh) in barriers {
        for angle in angles {
            let r = runs.next().unwrap();
            let name = format!("sweep {barrier:?} {kmh} km/h {angle} deg");
            show(&name, &r);
            if r.g_cfc60 > worst.0 {
                worst = (r.g_cfc60, name.clone());
            }
            assert!(
                r.rebound_kmh < 0.3 * lateral(kmh, angle) + 3.0,
                "{name}: rebound {:.1} km/h",
                r.rebound_kmh
            );
            if let Barrier::GuardRail = barrier {
                assert!(
                    r.rail_deflection < 1.1,
                    "{name}: rail {:.3} m",
                    r.rail_deflection
                );
            }
        }
    }
    eprintln!("worst CFC60 {:.1} g: {}", worst.0, worst.1);
    assert!(worst.0 < 80.0, "worst {:.1} g: {}", worst.0, worst.1);
}

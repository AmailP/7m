//! Headless self-test (`--selftest`): drives the real `Sim` (physics, input shaping,
//! contacts, cones) through a scripted run and checks it stays sane. No window, no Bevy.

use crate::shaping::{RawInput, KEY_BRAKE};
use crate::sim::{Sim, DT};
use m7_physics::nalgebra::Vector3;
use std::time::Instant;

struct Checker {
    failures: Vec<String>,
    max_speed: f64,
    max_lat_g: f64,
    max_strain: f64,
    min_node_y: f64,
    strain: Vec<f64>,
    nodes: Vec<m7_physics::nalgebra::Point3<f64>>,
}

impl Checker {
    fn fail(&mut self, msg: String) {
        if self.failures.len() < 20 {
            println!("  FAIL: {msg}");
        }
        self.failures.push(msg);
    }

    /// Per-tick invariants.
    fn check(&mut self, sim: &Sim, phase: &str) {
        let t = sim.car.telemetry();
        if !sim.car_is_finite() || sim.nan_resets > 0 {
            self.fail(format!("{phase}: non-finite car state"));
            return;
        }
        if sim.faults > 0 {
            self.fail(format!(
                "{phase}: physics fault: {}",
                sim.fault_message().unwrap_or("?")
            ));
            return;
        }
        let pose = sim.car.chassis_pose();
        let p = pose.translation.vector;
        if p.x.abs() > 100.0 || p.z.abs() > 60.0 {
            self.fail(format!(
                "{phase}: car left the lot at ({:.1}, {:.1})",
                p.x, p.z
            ));
        }
        if p.y < -0.15 || p.y > 1.5 {
            self.fail(format!("{phase}: chassis origin height {:.3} m", p.y));
        }
        let up = pose.rotation * Vector3::y();
        if up.y < 0.7 {
            self.fail(format!("{phase}: car tipped (up.y = {:.2})", up.y));
        }
        self.max_speed = self.max_speed.max(t.speed.abs());
        self.max_lat_g = self.max_lat_g.max(t.lat_g.abs());
        if sim.ticks % 10 == 0 {
            sim.car.deformed_nodes(1.0, &mut self.nodes);
            // Lowest frame node above the terrain under it (kerbs, islands, bumps).
            let low = self
                .nodes
                .iter()
                .map(|n| {
                    let w = pose * n;
                    w.y - sim.terrain.height(w.x, w.z)
                })
                .fold(f64::INFINITY, f64::min);
            self.min_node_y = self.min_node_y.min(low);
            if low < -0.02 {
                self.fail(format!("{phase}: frame below ground ({low:.3} m)"));
            }
            sim.car.tube_strain(&mut self.strain);
            let s = self.strain.iter().fold(0.0f64, |a, b| a.max(b.abs()));
            self.max_strain = self.max_strain.max(s);
        }
        for (i, c) in sim.cones.iter().enumerate() {
            if !c.is_finite() || c.min_height() < -0.03 {
                self.fail(format!(
                    "{phase}: cone {i} broken (min height {:.3})",
                    c.min_height()
                ));
            }
        }
    }
}

/// Simple pursuit driver producing *raw* keyboard-style input (the shaper still applies).
fn steer_to(sim: &Sim, target: [f64; 2]) -> f64 {
    let pose = sim.car.chassis_pose();
    let l = pose.inverse_transform_point(&m7_physics::nalgebra::Point3::new(
        target[0], 0.0, target[1],
    ));
    // Positive steer = right = +Z in the chassis frame.
    (3.0 * l.z.atan2(l.x.max(0.1))).clamp(-1.0, 1.0)
}

fn auto_shift(sim: &mut Sim, max_gear: i32) {
    let t = sim.car.telemetry();
    // (6900 rpm on the roadster; 400 under a lower limiter.)
    let up = 6900f64.min(sim.car.params().engine.limiter_rpm - 400.0);
    if t.rpm > up && t.gear >= 1 && t.gear < max_gear {
        sim.queue_shift(true);
    }
}

fn speed_throttle(sim: &Sim, target: f64) -> (f64, f64) {
    let v = sim.car.telemetry().speed;
    let e = target - v;
    if e > 0.0 {
        ((e * 0.4).clamp(0.0, 1.0), 0.0)
    } else if e < -2.0 {
        (0.0, KEY_BRAKE)
    } else {
        (0.0, 0.0)
    }
}

fn run_for(
    sim: &mut Sim,
    ck: &mut Checker,
    phase: &str,
    secs: f64,
    mut f: impl FnMut(&mut Sim) -> RawInput,
) {
    let n = (secs / DT).round() as usize;
    for _ in 0..n {
        let raw = f(sim);
        sim.tick(&raw);
        ck.check(sim, phase);
        trace(sim, phase);
    }
}

fn trace(sim: &Sim, phase: &str) {
    if std::env::var_os("M7_TRACE").is_some() && sim.ticks % 250 == 0 {
        let t = sim.car.telemetry();
        let p = pos2(sim);
        let fwd = sim.car.chassis_pose().rotation * Vector3::x();
        println!(
            "    [{phase}] t={:.2} pos=({:.1},{:.1}) hdg={:.0}deg v={:.1} gear={} rpm={:.0} steer={:.2} thr={:.2} brk={:.2} lat={:.2} slide={:.2},{:.2},{:.2},{:.2}",
            sim.ticks as f64 * DT, p[0], p[1], (-fwd.z).atan2(fwd.x).to_degrees(), t.speed, t.gear, t.rpm,
            sim.controls.steer, sim.controls.throttle, sim.controls.brake, t.lat_g,
            t.wheels[0].sliding, t.wheels[1].sliding, t.wheels[2].sliding, t.wheels[3].sliding
        );
    }
}

fn pos2(sim: &Sim) -> [f64; 2] {
    let p = sim.car.chassis_pose().translation.vector;
    [p.x, p.z]
}

#[derive(Default)]
struct DriveStats {
    max_speed: f64,
    /// Highest terrain under each wheel seen [m].
    wheel_ground: [f64; 4],
    peak_fz: [f64; 4],
    underbody: f64,
    time: f64,
    reached: bool,
}

/// Drive through `wps` at about `speed` [m/s] (first gear / second), from `start` heading
/// `yaw`; a waypoint counts as passed within 1.5 m or once it is behind the car.
#[allow(clippy::too_many_arguments)]
fn drive_path(
    sim: &mut Sim,
    ck: &mut Checker,
    phase: &str,
    start: [f64; 2],
    yaw: f64,
    wps: &[[f64; 2]],
    speed: f64,
    secs: f64,
) -> DriveStats {
    sim.teleport(start, yaw);
    sim.stats = Default::default();
    run_for(sim, ck, phase, 0.3, |_| RawInput::default());
    let mut st = DriveStats::default();
    let mut i = 0;
    let n = (secs / DT) as usize;
    for _ in 0..n {
        if i >= wps.len() {
            st.reached = true;
            break;
        }
        let target = wps[i];
        let (th, br) = speed_throttle(sim, speed);
        auto_shift(sim, 2);
        let raw = RawInput {
            steer: steer_to(sim, target),
            throttle: th,
            brake: br,
            ..Default::default()
        };
        sim.tick(&raw);
        ck.check(sim, phase);
        trace(sim, phase);
        st.time += DT;
        let t = sim.car.telemetry();
        st.max_speed = st.max_speed.max(t.speed.abs());
        st.underbody = st.underbody.max(t.underbody_force);
        for w in 0..4 {
            st.wheel_ground[w] = st.wheel_ground[w].max(t.wheels[w].terrain_height);
            st.peak_fz[w] = st.peak_fz[w].max(t.wheels[w].fz);
        }
        let p = pos2(sim);
        let l = sim
            .car
            .chassis_pose()
            .inverse_transform_point(&m7_physics::nalgebra::Point3::new(
                target[0], 0.0, target[1],
            ));
        if (p[0] - target[0]).hypot(p[1] - target[1]) < 1.5 || l.x < 0.0 {
            i += 1;
        }
    }
    // Stop.
    run_for(sim, ck, phase, 2.5, |_| RawInput {
        brake: KEY_BRAKE,
        ..Default::default()
    });
    st
}

fn report(name: &str, st: &DriveStats, sim: &Sim) {
    let pose = sim.car.chassis_pose();
    let p = pose.translation.vector;
    let up = (pose.rotation * Vector3::y()).y;
    println!(
        "  {name}: {:.1} s, max {:.1} km/h, wheel ground max [{:.3} {:.3} {:.3} {:.3}] m, peak Fz [{:.0} {:.0} {:.0} {:.0}] N, underbody {:.0} N, end ({:.1}, {:.1}) up {:.3}, origin {:.3} m above ground",
        st.time, st.max_speed * 3.6, st.wheel_ground[0], st.wheel_ground[1], st.wheel_ground[2], st.wheel_ground[3],
        st.peak_fz[0], st.peak_fz[1], st.peak_fz[2], st.peak_fz[3], st.underbody, p.x, p.z, up, p.y - sim.terrain.height(p.x, p.z)
    );
}

fn terrain_cases(sim: &mut Sim, ck: &mut Checker) {
    use std::f64::consts::{FRAC_PI_2, PI};
    let bounded = |ck: &mut Checker, name: &str, st: &DriveStats, vmax: f64| {
        if st.max_speed > vmax {
            ck.fail(format!(
                "{name}: speed {:.1} m/s above {vmax:.1}",
                st.max_speed
            ));
        }
        for w in 0..4 {
            if st.peak_fz[w] > 25_000.0 {
                ck.fail(format!(
                    "{name}: wheel {w} load spike {:.0} N",
                    st.peak_fz[w]
                ));
            }
        }
    };
    let up_ok = |ck: &mut Checker, name: &str, sim: &Sim| {
        let pose = sim.car.chassis_pose();
        let p = pose.translation.vector;
        if (pose.rotation * Vector3::y()).y < 0.95 {
            ck.fail(format!("{name}: car not upright at the end"));
        }
        let above = p.y - sim.terrain.height(p.x, p.z);
        if !(-0.1..0.5).contains(&above) {
            ck.fail(format!(
                "{name}: chassis origin {above:.3} m above the surface"
            ));
        }
    };

    // Speed bump in the north outer lane (x = -20), 30 km/h.
    let st = drive_path(
        sim,
        ck,
        "bump",
        [-45.0, 48.2],
        0.0,
        &[[-12.0, 48.2], [-2.0, 48.2]],
        30.0 / 3.6,
        12.0,
    );
    report("speed bump 30 km/h", &st, sim);
    bounded(ck, "bump", &st, 10.0);
    up_ok(ck, "bump", sim);
    if !st.reached || st.wheel_ground.iter().any(|&h| h < 0.05) {
        ck.fail(format!(
            "bump: wheels did not all ride over the 60 mm bump ({:?})",
            st.wheel_ground
        ));
    }

    // Low red/white kerb strip (45 mm) north of the open area, crossed square at 15 km/h.
    let st = drive_path(
        sim,
        ck,
        "kerb strip",
        [21.0, 3.0],
        -FRAC_PI_2,
        &[[21.0, 9.0], [21.0, 17.0]],
        15.0 / 3.6,
        10.0,
    );
    report("kerb strip 15 km/h", &st, sim);
    bounded(ck, "kerb strip", &st, 6.0);
    up_ok(ck, "kerb strip", sim);
    if !st.reached || st.wheel_ground.iter().any(|&h| h < 0.04) {
        ck.fail(format!(
            "kerb strip: wheels did not climb the strip ({:?})",
            st.wheel_ground
        ));
    }

    // Up the dropped kerb at the east end of the north island, along the top, then off
    // the square side into a free bay.
    let side = {
        let busy = |zc: f64| {
            sim.layout
                .parked
                .iter()
                .any(|p| (p.c[0] - 61.0).abs() < 5.0 && (p.c[1] - zc).abs() < 3.0)
        };
        if !busy(39.0) {
            1.0
        } else if !busy(31.0) {
            -1.0
        } else {
            0.0
        }
    };
    if side == 0.0 {
        ck.fail("island: no free bay next to the north island's east end".into());
    } else {
        let mut on_island = 0.0f64;
        let st = {
            let wps = [
                [69.0, 35.0],
                [65.5, 35.0],
                [62.5, 35.0 + side * 2.5],
                [60.5, 35.0 + side * 5.5],
            ];
            let s0 = drive_path(
                sim,
                ck,
                "island",
                [82.0, 35.0],
                PI,
                &wps[..2],
                10.0 / 3.6,
                10.0,
            );
            // Front wheels on the island top at this point.
            let t = sim.car.telemetry();
            on_island = on_island.max(t.wheels[0].terrain_height.min(t.wheels[1].terrain_height));
            let p = pos2(sim);
            let yaw = {
                let f = sim.car.chassis_pose().rotation * Vector3::x();
                (-f.z).atan2(f.x)
            };
            // Continue from where it stopped (no teleport: keep the car on the island).
            let mut st = DriveStats {
                reached: s0.reached,
                ..s0
            };
            let _ = (p, yaw);
            let n = (8.0 / DT) as usize;
            let mut i = 2;
            for _ in 0..n {
                if i >= wps.len() {
                    break;
                }
                let (th, br) = speed_throttle(sim, 2.5);
                let raw = RawInput {
                    steer: steer_to(sim, wps[i]),
                    throttle: th,
                    brake: br,
                    ..Default::default()
                };
                sim.tick(&raw);
                ck.check(sim, "island");
                let t = sim.car.telemetry();
                st.max_speed = st.max_speed.max(t.speed.abs());
                st.underbody = st.underbody.max(t.underbody_force);
                for w in 0..4 {
                    st.wheel_ground[w] = st.wheel_ground[w].max(t.wheels[w].terrain_height);
                    st.peak_fz[w] = st.peak_fz[w].max(t.wheels[w].fz);
                }
                st.time += DT;
                let q = pos2(sim);
                if (q[0] - wps[i][0]).hypot(q[1] - wps[i][1]) < 1.2 {
                    i += 1;
                }
            }
            st.reached = i >= wps.len();
            run_for(sim, ck, "island", 2.5, |_| RawInput {
                brake: KEY_BRAKE,
                ..Default::default()
            });
            st
        };
        report("dropped kerb up, square side down", &st, sim);
        bounded(ck, "island", &st, 4.5);
        up_ok(ck, "island", sim);
        let end = sim.car.telemetry();
        let end_ground = end
            .wheels
            .iter()
            .map(|w| w.terrain_height)
            .fold(0.0, f64::max);
        if on_island < 0.09 || !st.reached || end_ground > 0.01 {
            ck.fail(format!(
                "island: front wheels on top {on_island:.3} m (want ~0.10), reached {}, ground under wheels at the end {end_ground:.3}",
                st.reached
            ));
        }
    }

    // Square 120 mm island kerb at walking pace (the small island at (88, 18)).
    let st = drive_path(
        sim,
        ck,
        "square kerb",
        [88.0, 9.0],
        -FRAC_PI_2,
        &[[88.0, 18.0]],
        1.4,
        8.0,
    );
    report("square 120 mm kerb at walking pace", &st, sim);
    bounded(ck, "square kerb", &st, 3.0);
    up_ok(ck, "square kerb", sim);
}

/// Crash test: from `start` heading `yaw`, full throttle at `aim` for up to `secs`, then
/// check that contact stopped the car without an explosion.
fn crash(
    sim: &mut Sim,
    ck: &mut Checker,
    name: &str,
    start: [f64; 2],
    yaw: f64,
    aim: [f64; 2],
    secs: f64,
) {
    sim.teleport(start, yaw);
    sim.stats = Default::default();
    let mut impact_speed = 0.0;
    let mut hit_at: Option<u64> = None;
    let mut max_after = 0.0f64;
    let mut separation: Option<f64> = None;
    let n = (secs / DT) as usize;
    for _ in 0..n {
        let in_contact = sim.stats.active > 0;
        if in_contact && hit_at.is_none() {
            hit_at = Some(sim.ticks);
            impact_speed = sim.car.velocity().norm();
        }
        let raw = if hit_at.is_some() {
            RawInput {
                brake: KEY_BRAKE,
                ..Default::default()
            }
        } else {
            auto_shift(sim, 3);
            RawInput {
                steer: steer_to(sim, aim),
                throttle: 1.0,
                ..Default::default()
            }
        };
        sim.tick(&raw);
        ck.check(sim, name);
        trace(sim, name);
        if let Some(t0) = hit_at {
            // Kinetic energy must not grow after the impact; note the speed at separation.
            if sim.ticks > t0 + 5 {
                max_after = max_after.max(sim.car.velocity().norm());
            }
            if separation.is_none() && sim.stats.active == 0 {
                separation = Some(sim.car.velocity().norm());
            }
            if sim.ticks > t0 + 2500 {
                break;
            }
        }
    }
    let p = pos2(sim);
    let final_speed = sim.car.velocity().norm();
    let dist = (p[0] - aim[0]).hypot(p[1] - aim[1]);
    println!(
        "  {name}: impact {:.1} m/s ({:.0} km/h), peak contact {:.1} kN, max depth {:.3} m, crush {:.3} m, max speed after {:.2} m/s, speed at separation {:.2} m/s, final {:.2} m/s, {:.2} m from target",
        impact_speed,
        impact_speed * 3.6,
        sim.stats.peak_force / 1000.0,
        sim.stats.peak_depth,
        sim.stats.peak_crush,
        max_after,
        separation.unwrap_or(0.0),
        final_speed,
        dist
    );
    if hit_at.is_none() {
        ck.fail(format!("{name}: never touched the obstacle"));
        return;
    }
    if impact_speed < 5.0 {
        ck.fail(format!(
            "{name}: impact too slow to be a test ({impact_speed:.1} m/s)"
        ));
    }
    if sim.stats.peak_depth > 0.45 {
        ck.fail(format!("{name}: penetration {:.3} m", sim.stats.peak_depth));
    }
    if max_after > impact_speed * 1.02 + 0.3 {
        ck.fail(format!(
            "{name}: {max_after:.2} m/s after impact at {impact_speed:.2} m/s (energy gain)"
        ));
    }
    if final_speed > 0.5 {
        ck.fail(format!(
            "{name}: car still moving at {final_speed:.2} m/s 2.5 s after impact"
        ));
    }
}

/// The hatchback 4x4 on the same lot: launch in front drive and with the lever in, a
/// slalom, a stop from 60 km/h, the speed bump and the 120 mm kerb, back to the start.
/// The hatchback's slalom line: a weave through the gates that passes each cone at
/// `AMP` to alternate sides (the first to the right, +Z), easing in over the wavelength
/// before the first cone and out over the one after the last, then straight
/// on along the cones' line. Driven by pure pursuit of a point a speed-dependent distance
/// ahead on it, with the line's own curvature fed forward (the slow steering lags).
struct HatchSlalom {
    /// First and last cone [m along x], half the spacing, the end of the run.
    x0: f64,
    x1: f64,
    half: f64,
    x_end: f64,
    z_line: f64,
    /// Offset of the line at the cones [m] and the speed held [m/s] (the hatchback's:
    /// `AMP`, `SPEED`).
    amp: f64,
    speed: f64,
}

impl HatchSlalom {
    /// Offset of the line at the cones [m]: the car's half width and a cone's, and room.
    const AMP: f64 = 1.45;
    /// Speed held through it [m/s] (about 0.55 g on the weave; the tyres give about 0.74).
    const SPEED: f64 = 6.0;

    fn new(cones: &[[f64; 2]]) -> HatchSlalom {
        Self::with(cones, Self::AMP, Self::SPEED)
    }

    /// The same weave for another car: its own offset at the cones and speed.
    fn with(cones: &[[f64; 2]], amp: f64, speed: f64) -> HatchSlalom {
        let (x0, x1) = (cones[0][0], cones[cones.len() - 1][0]);
        let half = (x1 - x0) / (cones.len() - 1).max(1) as f64;
        HatchSlalom {
            x0,
            x1,
            half,
            x_end: x1 + 4.0 * half,
            z_line: cones[0][1],
            amp,
            speed,
        }
    }

    /// The line's offset at `x`.
    fn z(&self, x: f64) -> f64 {
        let smooth = |u: f64| {
            let u = u.clamp(0.0, 1.0);
            u * u * (3.0 - 2.0 * u)
        };
        let env = smooth((x - (self.x0 - 2.0 * self.half)) / (2.0 * self.half))
            * (1.0 - smooth((x - self.x1) / (2.0 * self.half)));
        self.z_line + self.amp * env * (std::f64::consts::PI * (x - self.x0) / self.half).cos()
    }

    fn drive(&self, sim: &mut Sim) -> RawInput {
        let p = pos2(sim);
        let v = sim.car.telemetry().speed;
        let pose = sim.car.chassis_pose();
        // The line's curvature a little ahead (the steering and the tyres lag), plus
        // corrections for being off the line and for heading across it.
        let (xa, h) = (p[0] + 0.4 * v, 0.5);
        let k_line = (self.z(xa + h) - 2.0 * self.z(xa) + self.z(xa - h)) / (h * h);
        let f = pose.rotation * m7_physics::nalgebra::Vector3::x();
        let slope = (self.z(p[0] + h) - self.z(p[0] - h)) / (2.0 * h);
        let e = self.z(p[0]) - p[1];
        let e_heading = slope.atan() - f.z.atan2(f.x);
        let k = k_line + 0.5 * e + 0.8 * e_heading;
        let wb = sim.car.params().wheelbase;
        let lock = sim.car.info().full_lock_deg.abs().to_radians();
        // Positive steer = right = +Z; a little extra for the tyres' slip.
        let steer = (1.2 * (k * wb).atan() / lock).clamp(-1.0, 1.0);
        let (th, br) = speed_throttle(sim, self.speed);
        auto_shift(sim, 2);
        RawInput {
            steer,
            throttle: th,
            brake: br,
            direct_steer: true,
            ..Default::default()
        }
    }
}

fn hatch_cases(sim: &mut Sim, ck: &mut Checker) {
    use crate::cars::CarKind;
    let wall = Instant::now();
    let t0 = sim.ticks;
    let mut hk = Checker {
        failures: Vec::new(),
        max_speed: 0.0,
        max_lat_g: 0.0,
        max_strain: 0.0,
        min_node_y: f64::INFINITY,
        strain: Vec::new(),
        nodes: Vec::new(),
    };
    sim.set_car(CarKind::Hatchback4x4);
    sim.reset_cones();
    if sim.car.transfer_engaged() {
        hk.fail("hatchback 4x4: starts with the 4x4 lever in".into());
    }
    run_for(sim, &mut hk, "hatch idle", 1.0, |_| RawInput::default());
    let p0 = pos2(sim);
    if (p0[0] - sim.layout.spawn.0[0]).hypot(p0[1] - sim.layout.spawn.0[1]) > 0.05 {
        hk.fail(format!("hatch idle: car crept to ({:.2}, {:.2})", p0[0], p0[1]));
    }
    let first_cone = sim.layout.cones[0];
    let launch = |sim: &mut Sim, hk: &mut Checker, phase: &str| {
        run_for(sim, hk, phase, 3.0, |s| {
            auto_shift(s, 2);
            RawInput {
                steer: steer_to(s, [first_cone[0] - 12.0, 0.0]),
                throttle: 1.0,
                ..Default::default()
            }
        });
        let t = sim.car.telemetry();
        (t.speed, t.gear, pos2(sim)[0])
    };
    let (v2, g2, x2) = launch(sim, &mut hk, "hatch launch");
    sim.reset_to_start();
    run_for(sim, &mut hk, "hatch idle", 1.0, |_| RawInput::default());
    sim.toggle_transfer();
    let engaged = sim.car.transfer_engaged();
    let (v4, g4, x4) = launch(sim, &mut hk, "hatch launch 4x4");
    println!(
        "  hatchback 4x4 launch: 3 s full throttle -> {:.1} km/h in gear {g2} (front drive), {:.1} km/h in gear {g4} (4x4 in), at x = {x2:.1} / {x4:.1} m",
        v2 * 3.6,
        v4 * 3.6
    );
    if !engaged {
        hk.fail("hatch: the 4x4 lever did not engage".into());
    }
    if v2 < 6.0 || v4 < 6.0 {
        hk.fail(format!("hatch launch: only {v2:.1} / {v4:.1} m/s after 3 s"));
    }
    sim.toggle_transfer();
    if sim.car.transfer_engaged() {
        hk.fail("hatch: the 4x4 lever did not come out".into());
    }

    // Slalom as a driver would take it: along a smooth weave through the gates at a speed
    // with margin under the grip of the M+S tyres, then straight on past the platform.
    let slalom: Vec<[f64; 2]> = sim.layout.cones[..sim.layout.slalom_cones].to_vec();
    let path = HatchSlalom::new(&slalom);
    sim.teleport([path.x0 - 25.0, 0.0], 0.0);
    run_for(sim, &mut hk, "hatch slalom", 0.3, |_| RawInput::default());
    let (mut time, mut lat, mut off, mut z_after) = (0.0, 0.0f64, 0.0f64, 0.0f64);
    let trace = std::env::var_os("M7_TRACE").is_some();
    while pos2(sim)[0] < path.x_end && time < 40.0 {
        let p = pos2(sim);
        let raw = path.drive(sim);
        sim.tick(&raw);
        hk.check(sim, "hatch slalom");
        time += DT;
        let t = sim.car.telemetry();
        if p[0] >= path.x0 - 2.0 * path.half {
            lat = lat.max(t.lat_g.abs());
            off = off.max((p[1] - path.z(p[0])).abs());
        }
        if p[0] > path.x1 + 2.0 * path.half {
            z_after = z_after.max(p[1].abs());
        }
        if trace && sim.ticks % 400 == 0 {
            println!(
                "    hatch slalom t {time:5.1} s  x {:7.2}  z {:6.2}  path {:6.2}  lat {:+.2} g  {:.1} km/h  steer {:+.2}",
                p[0],
                p[1],
                path.z(p[0]),
                t.lat_g,
                t.speed * 3.6,
                raw.steer
            );
        }
    }
    let hits = sim.cones[..sim.layout.slalom_cones].iter().filter(|c| c.hit).count();
    println!(
        "  hatchback 4x4 slalom: {} cones 10 m apart at {:.0} km/h in {:.1} s, peak lateral {lat:.2} g, \
         off the line by up to {off:.2} m, {:.2} m off the centre line after the last cone, cones touched {hits}",
        slalom.len(),
        HatchSlalom::SPEED * 3.6,
        time,
        z_after
    );
    if pos2(sim)[0] < path.x_end {
        hk.fail("hatch slalom: did not finish within 40 s".into());
    }
    if hits > 0 || off > 0.6 || z_after > 1.0 {
        hk.fail(format!(
            "hatch slalom: {hits} cones touched, {off:.2} m off the line, {z_after:.2} m off after"
        ));
    }

    // A straight stop from 60 km/h along the inner lane (z = 26 m, eastbound).
    sim.teleport([-80.0, 26.0], 0.0);
    run_for(sim, &mut hk, "hatch brake", 0.3, |_| RawInput::default());
    let mut t_run = 0.0;
    while sim.car.telemetry().speed < 60.0 / 3.6 && t_run < 25.0 {
        auto_shift(sim, 4);
        let raw = RawInput {
            steer: steer_to(sim, [pos2(sim)[0] + 30.0, 26.0]),
            throttle: 1.0,
            ..Default::default()
        };
        sim.tick(&raw);
        hk.check(sim, "hatch brake");
        t_run += DT;
    }
    let (x0, v0) = (pos2(sim)[0], sim.car.telemetry().speed);
    let mut t_stop = 0.0;
    while sim.car.velocity().norm() > 0.05 && t_stop < 10.0 {
        let raw = RawInput {
            steer: steer_to(sim, [pos2(sim)[0] + 30.0, 26.0]),
            brake: 1.0,
            ..Default::default()
        };
        sim.tick(&raw);
        hk.check(sim, "hatch brake");
        t_stop += DT;
    }
    let dist = pos2(sim)[0] - x0;
    println!(
        "  hatchback 4x4 brake: 0-{:.0} km/h in {t_run:.1} s, stop in {dist:.1} m ({t_stop:.1} s), heading at rest {:.1} deg (straight ahead: 0)",
        v0 * 3.6,
        {
            let f = sim.car.chassis_pose().rotation * Vector3::x();
            (-f.z).atan2(f.x).to_degrees()
        }
    );
    if t_run >= 25.0 || t_stop >= 10.0 || !(10.0..60.0).contains(&dist) {
        hk.fail(format!(
            "hatch brake: 0-60 in {t_run:.1} s, stop {dist:.1} m in {t_stop:.1} s"
        ));
    }

    // The speed bump at 30 km/h and the square 120 mm kerb at walking pace.
    let st = drive_path(
        sim,
        &mut hk,
        "hatch bump",
        [-45.0, 48.2],
        0.0,
        &[[-12.0, 48.2], [-2.0, 48.2]],
        30.0 / 3.6,
        12.0,
    );
    report("hatchback 4x4 speed bump 30 km/h", &st, sim);
    if !st.reached || st.wheel_ground.iter().any(|&h| h < 0.05) {
        hk.fail(format!("hatch bump: wheels did not all ride over ({:?})", st.wheel_ground));
    }
    // (The same island kerb as the roadster's last terrain case.)
    let st = drive_path(
        sim,
        &mut hk,
        "hatch kerb",
        [88.0, 9.0],
        -std::f64::consts::FRAC_PI_2,
        &[[88.0, 18.0]],
        1.4,
        8.0,
    );
    report("hatchback 4x4 square 120 mm kerb at walking pace", &st, sim);

    sim.reset_to_start();
    run_for(sim, &mut hk, "hatch reset", 3.0, |_| RawInput::default());
    let p = pos2(sim);
    let s0 = sim.layout.spawn.0;
    if (p[0] - s0[0]).hypot(p[1] - s0[1]) > 0.1 || sim.car.velocity().norm() > 0.05 {
        hk.fail("hatch reset: car not settled at the start".into());
    }
    let secs = (sim.ticks - t0) as f64 * DT;
    println!(
        "  hatchback 4x4 totals: {:.1} s simulated in {:.2} s wall ({:.0}x real time), max speed {:.0} km/h, max lat {:.2} g, lowest frame node {:.3} m, max beam strain {:.1e}, NaN resets {}, physics faults {}",
        secs,
        wall.elapsed().as_secs_f64(),
        secs / wall.elapsed().as_secs_f64(),
        hk.max_speed * 3.6,
        hk.max_lat_g,
        hk.min_node_y,
        hk.max_strain,
        sim.nan_resets,
        sim.faults
    );
    ck.failures.append(&mut hk.failures);
}

/// The city car on the same lot: launch, its gearbox without synchromesh (an assisted
/// change timed, a change that would over-rev refused), a slalom along the smooth line at
/// a speed with margin under its 0.71 g, a stop from 40 km/h, the speed bump and the
/// 120 mm kerb, back to the start.
fn city_cases(sim: &mut Sim, ck: &mut Checker) {
    use crate::cars::CarKind;
    use m7_physics::driveline::ShiftPhase;
    let wall = Instant::now();
    let t0 = sim.ticks;
    let mut hk = Checker {
        failures: Vec::new(),
        max_speed: 0.0,
        max_lat_g: 0.0,
        max_strain: 0.0,
        min_node_y: f64::INFINITY,
        strain: Vec::new(),
        nodes: Vec::new(),
    };
    sim.set_car(CarKind::CityCar);
    sim.reset_cones();
    run_for(sim, &mut hk, "city idle", 1.0, |_| RawInput::default());
    let p0 = pos2(sim);
    if (p0[0] - sim.layout.spawn.0[0]).hypot(p0[1] - sim.layout.spawn.0[1]) > 0.05 {
        hk.fail(format!("city idle: car crept to ({:.2}, {:.2})", p0[0], p0[1]));
    }
    // Launch in first, straight along the cones' line but stopping short of them.
    let first_cone = sim.layout.cones[0];
    run_for(sim, &mut hk, "city launch", 3.0, |s| RawInput {
        steer: steer_to(s, [first_cone[0] - 12.0, 0.0]),
        throttle: 1.0,
        ..Default::default()
    });
    let (v1, g1, x1) = {
        let t = sim.car.telemetry();
        (t.speed, t.gear, pos2(sim)[0])
    };
    println!(
        "  city car launch: 3 s full throttle -> {:.1} km/h in gear {g1}, at x = {x1:.1} m",
        v1 * 3.6
    );
    if v1 < 3.0 {
        hk.fail(format!("city launch: only {v1:.1} m/s after 3 s"));
    }

    // The gearbox, along the inner lane: first to second with the assist (timed from the
    // lever to the dogs home, the HUD saying what it is doing), then at speed in second a
    // change down to first, which would over-rev the engine: refused, second stays in.
    sim.teleport([-80.0, 26.0], 0.0);
    run_for(sim, &mut hk, "city gearbox", 0.3, |_| RawInput::default());
    let straight = |s: &Sim, throttle: f64| RawInput {
        steer: steer_to(s, [pos2(s)[0] + 30.0, 26.0]),
        throttle,
        ..Default::default()
    };
    let mut t_run = 0.0;
    while sim.car.telemetry().rpm < 4000.0 && t_run < 10.0 {
        let raw = straight(sim, 1.0);
        sim.tick(&raw);
        hk.check(sim, "city gearbox");
        t_run += DT;
    }
    let engaged0 = sim.car.gearbox().engagements;
    sim.queue_shift(true);
    let (mut t_shift, mut said, mut ground) = (0.0, 0usize, 0.0f64);
    loop {
        let raw = straight(sim, 1.0);
        sim.tick(&raw);
        hk.check(sim, "city gearbox");
        t_shift += DT;
        let gb = sim.car.gearbox();
        ground = ground.max(gb.grind_rate);
        if matches!(gb.phase, ShiftPhase::Dog { .. }) {
            said += crate::hud::shift_note(&sim.car).is_some_and(|n| n.starts_with("SHIFT 1 > 2")) as usize;
        } else if gb.gear != 1 || t_shift > 6.0 {
            // (The dogs are home; the clutch is coming back.)
            break;
        }
    }
    let up_ok = sim.car.gearbox().gear == 2 && sim.car.gearbox().engagements == engaged0 + 1;
    let mut t_run = 0.0;
    while sim.car.telemetry().rpm < 3700.0 && t_run < 20.0 {
        let raw = straight(sim, 1.0);
        sim.tick(&raw);
        hk.check(sim, "city gearbox");
        t_run += DT;
    }
    let (v_down, refused0) = (sim.car.telemetry().speed, sim.car.gearbox().refusals);
    sim.queue_shift(false);
    run_for(sim, &mut hk, "city gearbox", 0.5, |s| straight(s, 0.5));
    let (gear, code, refused) = {
        let t = sim.car.telemetry();
        (t.gear, t.shift_refusal, sim.car.gearbox().refusals - refused0)
    };
    println!(
        "  city car gearbox: 1 > 2 with the assist in {t_shift:.2} s (shown on the HUD for {:.2} s, dogs clashing at up to {ground:.0} /s), 2 > 1 at {:.0} km/h refused {refused} time(s) ({}), gear {gear} kept",
        said as f64 * DT,
        v_down * 3.6,
        crate::hud::refusal_note(code).unwrap_or("no reason given")
    );
    if !up_ok || !(0.8..3.0).contains(&t_shift) || (said as f64 * DT) < 0.9 * t_shift - 0.1 {
        hk.fail(format!(
            "city gearbox: the change up took {t_shift:.2} s, shown {:.2} s, gear {}",
            said as f64 * DT,
            sim.car.telemetry().gear
        ));
    }
    if gear != 2 || code != 1 || refused != 1 {
        hk.fail(format!("city gearbox: change down at {:.0} km/h not refused (gear {gear}, code {code})", v_down * 3.6));
    }

    // Slalom along the smooth weave: narrower than the hatchback's (a 1.32 m car), at a
    // speed that asks about 0.45 g of tyres that give 0.71.
    let slalom: Vec<[f64; 2]> = sim.layout.cones[..sim.layout.slalom_cones].to_vec();
    let path = HatchSlalom::with(&slalom, 1.25, 6.0);
    sim.teleport([path.x0 - 30.0, 0.0], 0.0);
    run_for(sim, &mut hk, "city slalom", 0.3, |_| RawInput::default());
    let (mut time, mut lat, mut off, mut z_after, mut camber) = (0.0, 0.0f64, 0.0f64, 0.0f64, [0.0f64; 2]);
    while pos2(sim)[0] < path.x_end && time < 60.0 {
        let p = pos2(sim);
        let raw = path.drive(sim);
        sim.tick(&raw);
        hk.check(sim, "city slalom");
        time += DT;
        let t = sim.car.telemetry();
        if p[0] >= path.x0 - 2.0 * path.half {
            lat = lat.max(t.lat_g.abs());
            off = off.max((p[1] - path.z(p[0])).abs());
            for (c, w) in camber.iter_mut().zip([2, 3]) {
                *c = c.max(t.wheels[w].camber.abs().to_degrees());
            }
        }
        if p[0] > path.x1 + 2.0 * path.half {
            z_after = z_after.max(p[1].abs());
        }
    }
    let hits = sim.cones[..sim.layout.slalom_cones].iter().filter(|c| c.hit).count();
    println!(
        "  city car slalom: {} cones 10 m apart at {:.0} km/h in {:.1} s, peak lateral {lat:.2} g, \
         off the line by up to {off:.2} m, {:.2} m off the centre line after the last cone, rear camber up to {:.1} / {:.1} deg, cones touched {hits}",
        slalom.len(),
        path.speed * 3.6,
        time,
        z_after,
        camber[0],
        camber[1]
    );
    if pos2(sim)[0] < path.x_end {
        hk.fail("city slalom: did not finish within 60 s".into());
    }
    if hits > 0 || off > 0.6 || z_after > 1.0 || lat > 0.66 {
        hk.fail(format!(
            "city slalom: {hits} cones touched, {off:.2} m off the line, {z_after:.2} m off after, {lat:.2} g"
        ));
    }

    // A straight stop from 40 km/h along the inner lane.
    sim.teleport([-80.0, 26.0], 0.0);
    run_for(sim, &mut hk, "city brake", 0.3, |_| RawInput::default());
    let mut t_run = 0.0;
    while sim.car.telemetry().speed < 40.0 / 3.6 && t_run < 30.0 {
        auto_shift(sim, 4);
        let raw = straight(sim, 1.0);
        sim.tick(&raw);
        hk.check(sim, "city brake");
        t_run += DT;
    }
    let (x0, v0) = (pos2(sim)[0], sim.car.telemetry().speed);
    let mut t_stop = 0.0;
    while sim.car.velocity().norm() > 0.05 && t_stop < 10.0 {
        let raw = RawInput {
            steer: steer_to(sim, [pos2(sim)[0] + 30.0, 26.0]),
            brake: 1.0,
            ..Default::default()
        };
        sim.tick(&raw);
        hk.check(sim, "city brake");
        t_stop += DT;
    }
    let dist = pos2(sim)[0] - x0;
    println!(
        "  city car brake: 0-{:.0} km/h in {t_run:.1} s, stop in {dist:.1} m ({t_stop:.1} s), heading at rest {:.1} deg (straight ahead: 0)",
        v0 * 3.6,
        {
            let f = sim.car.chassis_pose().rotation * Vector3::x();
            (-f.z).atan2(f.x).to_degrees()
        }
    );
    if t_run >= 30.0 || t_stop >= 10.0 || !(4.0..30.0).contains(&dist) {
        hk.fail(format!(
            "city brake: 0-40 in {t_run:.1} s, stop {dist:.1} m in {t_stop:.1} s"
        ));
    }

    // The speed bump at 30 km/h and the square 120 mm kerb at walking pace.
    let st = drive_path(
        sim,
        &mut hk,
        "city bump",
        [-60.0, 48.2],
        0.0,
        &[[-12.0, 48.2], [-2.0, 48.2]],
        30.0 / 3.6,
        16.0,
    );
    report("city car speed bump 30 km/h", &st, sim);
    if !st.reached || st.wheel_ground.iter().any(|&h| h < 0.05) {
        hk.fail(format!("city bump: wheels did not all ride over ({:?})", st.wheel_ground));
    }
    let st = drive_path(
        sim,
        &mut hk,
        "city kerb",
        [88.0, 9.0],
        -std::f64::consts::FRAC_PI_2,
        &[[88.0, 18.0]],
        1.4,
        8.0,
    );
    report("city car square 120 mm kerb at walking pace", &st, sim);

    sim.reset_to_start();
    run_for(sim, &mut hk, "city reset", 3.0, |_| RawInput::default());
    let p = pos2(sim);
    let s0 = sim.layout.spawn.0;
    if (p[0] - s0[0]).hypot(p[1] - s0[1]) > 0.1 || sim.car.velocity().norm() > 0.05 {
        hk.fail("city reset: car not settled at the start".into());
    }
    let secs = (sim.ticks - t0) as f64 * DT;
    println!(
        "  city car totals: {:.1} s simulated in {:.2} s wall ({:.0}x real time), max speed {:.0} km/h, max lat {:.2} g, lowest frame node {:.3} m, max beam strain {:.1e}, NaN resets {}, physics faults {}",
        secs,
        wall.elapsed().as_secs_f64(),
        secs / wall.elapsed().as_secs_f64(),
        hk.max_speed * 3.6,
        hk.max_lat_g,
        hk.min_node_y,
        hk.max_strain,
        sim.nan_resets,
        sim.faults
    );
    ck.failures.append(&mut hk.failures);
}

/// The body's contact points nearest the ground in a drive: for each named underbody
/// point (`BodyContact::points`, its own offset included) the least clearance seen over the
/// terrain under it [m].
#[derive(Default)]
struct Clearance {
    nodes: Vec<m7_physics::nalgebra::Point3<f64>>,
    min: Vec<(String, f64)>,
}

impl Clearance {
    fn sample(&mut self, sim: &Sim) {
        let p = sim.car.params();
        let names = &sim.car.frame_model().def.names;
        if self.min.is_empty() {
            self.min = names.iter().map(|n| (n.clone(), f64::INFINITY)).collect();
        }
        sim.car.deformed_nodes(1.0, &mut self.nodes);
        let pose = sim.car.chassis_pose();
        for (i, n) in names.iter().enumerate() {
            let base = n.trim_end_matches("_l").trim_end_matches("_r");
            let Some(&(_, dy)) = p.body.contact.points.iter().find(|(c, _)| c == base) else {
                continue;
            };
            let w = pose * (self.nodes[i] + Vector3::new(0.0, dy, 0.0));
            let h = w.y - sim.terrain.height(w.x, w.z);
            if h < self.min[i].1 {
                self.min[i].1 = h;
            }
        }
    }

    /// The lowest point and its clearance, and the points that came within `touch` [m].
    fn lowest(&self, touch: f64) -> (String, f64, Vec<String>) {
        let (n, h) = self
            .min
            .iter()
            .min_by(|a, b| a.1.total_cmp(&b.1))
            .cloned()
            .unwrap_or_default();
        let near = self
            .min
            .iter()
            .filter(|(_, h)| *h < touch)
            .map(|(n, _)| n.clone())
            .collect();
        (n, h, near)
    }
}

/// `drive_path` watching the underbody's clearance at every tick.
#[allow(clippy::too_many_arguments)]
fn drive_path_low(
    sim: &mut Sim,
    ck: &mut Checker,
    phase: &str,
    start: [f64; 2],
    yaw: f64,
    wps: &[[f64; 2]],
    speed: f64,
    secs: f64,
) -> (DriveStats, Clearance) {
    sim.teleport(start, yaw);
    sim.stats = Default::default();
    run_for(sim, ck, phase, 0.3, |_| RawInput::default());
    let mut st = DriveStats::default();
    let mut cl = Clearance::default();
    let mut i = 0;
    let n = (secs / DT) as usize;
    for _ in 0..n {
        if i >= wps.len() {
            st.reached = true;
            break;
        }
        let target = wps[i];
        let (th, br) = speed_throttle(sim, speed);
        auto_shift(sim, 2);
        let raw = RawInput {
            steer: steer_to(sim, target),
            throttle: th,
            brake: br,
            ..Default::default()
        };
        sim.tick(&raw);
        ck.check(sim, phase);
        cl.sample(sim);
        st.time += DT;
        let t = sim.car.telemetry();
        st.max_speed = st.max_speed.max(t.speed.abs());
        st.underbody = st.underbody.max(t.underbody_force);
        for w in 0..4 {
            st.wheel_ground[w] = st.wheel_ground[w].max(t.wheels[w].terrain_height);
            st.peak_fz[w] = st.peak_fz[w].max(t.wheels[w].fz);
        }
        let p = pos2(sim);
        let l = sim
            .car
            .chassis_pose()
            .inverse_transform_point(&m7_physics::nalgebra::Point3::new(target[0], 0.0, target[1]));
        if (p[0] - target[0]).hypot(p[1] - target[1]) < 1.5 || l.x < 0.0 {
            i += 1;
        }
    }
    run_for(sim, ck, phase, 2.5, |_| RawInput {
        brake: KEY_BRAKE,
        ..Default::default()
    });
    (st, cl)
}

/// How far the bottom of wheel `i`'s tyre is off the ground under it [m] (positive: in the
/// air): the wheel centre's height over the terrain less the tyre's unloaded radius.
fn tyre_lift(sim: &Sim, i: usize) -> f64 {
    let w = sim.car.wheel_pose(i).translation.vector;
    let r = if i < 2 { sim.car.params().tyre_front.radius } else { sim.car.params().tyre_rear.radius };
    w.y - sim.terrain.height(w.x, w.z) - r
}

/// The cup hatchback on the same lot: launch (the traction aid on the front wheels it
/// drives), a slalom along the smooth line at a speed with margin under its grip, a stop
/// from 80 km/h, a constant-radius lap round the donut circle with the speed rising until
/// the inside rear wheel goes light (its lift off the road measured), the speed bump and the 120 mm kerb with the underbody's
/// clearance, back to the start.
fn cup_cases(sim: &mut Sim, ck: &mut Checker) {
    use crate::cars::CarKind;
    let wall = Instant::now();
    let t0 = sim.ticks;
    let mut hk = Checker {
        failures: Vec::new(),
        max_speed: 0.0,
        max_lat_g: 0.0,
        max_strain: 0.0,
        min_node_y: f64::INFINITY,
        strain: Vec::new(),
        nodes: Vec::new(),
    };
    sim.set_car(CarKind::CupHatchback);
    sim.reset_cones();
    run_for(sim, &mut hk, "cup idle", 1.0, |_| RawInput::default());
    let p0 = pos2(sim);
    if (p0[0] - sim.layout.spawn.0[0]).hypot(p0[1] - sim.layout.spawn.0[1]) > 0.05 {
        hk.fail(format!("cup idle: car crept to ({:.2}, {:.2})", p0[0], p0[1]));
    }
    // Launch: 3 s full throttle on the keys, straight along the cones' line, with the
    // traction aid (watching the front wheels the car drives) and without.
    let first_cone = sim.layout.cones[0];
    let launch = |sim: &mut Sim, hk: &mut Checker, aid: bool| {
        sim.reset_to_start();
        run_for(sim, hk, "cup launch", 1.0, |_| RawInput::default());
        sim.shaper.traction_aid = aid;
        let (mut spin, mut spinning) = (0.0f64, 0.0);
        run_for(sim, hk, "cup launch", 3.0, |s| {
            auto_shift(s, 2);
            let t = s.car.telemetry();
            let k = t.wheels[0].kappa.max(t.wheels[1].kappa);
            spin = spin.max(k);
            if k > 0.3 {
                spinning += DT;
            }
            RawInput {
                steer: steer_to(s, [first_cone[0] - 12.0, 0.0]),
                throttle: 1.0,
                ..Default::default()
            }
        });
        sim.shaper.traction_aid = true;
        let t = sim.car.telemetry();
        (t.speed, t.gear, pos2(sim)[0], spin, spinning)
    };
    let (v0, _, _, spin0, spinning0) = launch(sim, &mut hk, false);
    let (v1, g1, x1, spin, spinning) = launch(sim, &mut hk, true);
    println!(
        "  cup hatchback launch: 3 s full throttle -> {:.1} km/h in gear {g1}, at x = {x1:.1} m, front wheel slip up to {spin:.2} (over 0.3 for {spinning:.2} s); traction aid off: {:.1} km/h, slip up to {spin0:.2} (over 0.3 for {spinning0:.2} s)",
        v1 * 3.6,
        v0 * 3.6
    );
    if v1 < 8.0 || spinning > spinning0 {
        hk.fail(format!("cup launch: only {v1:.1} m/s after 3 s, or the aid spun the wheels longer"));
    }

    // Slalom along the smooth weave (a 1.63 m car: 1.5 m off the line at the cones), at
    // a speed that asks about 0.95 g of slicks that give about 1.3.
    let slalom: Vec<[f64; 2]> = sim.layout.cones[..sim.layout.slalom_cones].to_vec();
    let path = HatchSlalom::with(&slalom, 1.5, 8.0);
    sim.teleport([path.x0 - 30.0, 0.0], 0.0);
    run_for(sim, &mut hk, "cup slalom", 0.3, |_| RawInput::default());
    let (mut time, mut lat, mut off, mut z_after) = (0.0, 0.0f64, 0.0f64, 0.0f64);
    while pos2(sim)[0] < path.x_end && time < 60.0 {
        let p = pos2(sim);
        let raw = path.drive(sim);
        sim.tick(&raw);
        hk.check(sim, "cup slalom");
        time += DT;
        let t = sim.car.telemetry();
        if p[0] >= path.x0 - 2.0 * path.half {
            lat = lat.max(t.lat_g.abs());
            off = off.max((p[1] - path.z(p[0])).abs());
        }
        if p[0] > path.x1 + 2.0 * path.half {
            z_after = z_after.max(p[1].abs());
        }
    }
    let hits = sim.cones[..sim.layout.slalom_cones].iter().filter(|c| c.hit).count();
    println!(
        "  cup hatchback slalom: {} cones 10 m apart at {:.0} km/h in {:.1} s, peak lateral {lat:.2} g, \
         off the line by up to {off:.2} m, {:.2} m off the centre line after the last cone, cones touched {hits}",
        slalom.len(),
        path.speed * 3.6,
        time,
        z_after
    );
    if pos2(sim)[0] < path.x_end {
        hk.fail("cup slalom: did not finish within 60 s".into());
    }
    if hits > 0 || off > 0.6 || z_after > 1.0 || lat > 1.15 {
        hk.fail(format!(
            "cup slalom: {hits} cones touched, {off:.2} m off the line, {z_after:.2} m off after, {lat:.2} g"
        ));
    }

    // A straight stop from 80 km/h along the inner lane.
    sim.teleport([-85.0, 26.0], 0.0);
    run_for(sim, &mut hk, "cup brake", 0.3, |_| RawInput::default());
    let straight = |s: &Sim, throttle: f64| RawInput {
        steer: steer_to(s, [pos2(s)[0] + 30.0, 26.0]),
        throttle,
        ..Default::default()
    };
    let mut t_run = 0.0;
    while sim.car.telemetry().speed < 80.0 / 3.6 && t_run < 25.0 {
        auto_shift(sim, 4);
        let raw = straight(sim, 1.0);
        sim.tick(&raw);
        hk.check(sim, "cup brake");
        t_run += DT;
    }
    let (x0, v0) = (pos2(sim)[0], sim.car.telemetry().speed);
    let mut t_stop = 0.0;
    let mut locked = [false; 4];
    while sim.car.velocity().norm() > 0.05 && t_stop < 10.0 {
        let raw = RawInput {
            steer: steer_to(sim, [pos2(sim)[0] + 30.0, 26.0]),
            brake: 1.0,
            ..Default::default()
        };
        sim.tick(&raw);
        hk.check(sim, "cup brake");
        t_stop += DT;
        let t = sim.car.telemetry();
        if t.speed > 3.0 {
            for (l, w) in locked.iter_mut().zip(&t.wheels) {
                *l |= w.kappa < -0.5;
            }
        }
    }
    let dist = pos2(sim)[0] - x0;
    println!(
        "  cup hatchback brake: 0-{:.0} km/h in {t_run:.1} s, stop in {dist:.1} m ({t_stop:.1} s), wheels locked (FL FR RL RR) {:?}, heading at rest {:.1} deg (straight ahead: 0)",
        v0 * 3.6,
        locked.map(|l| l as u8),
        {
            let f = sim.car.chassis_pose().rotation * Vector3::x();
            (-f.z).atan2(f.x).to_degrees()
        }
    );
    if t_run >= 25.0 || t_stop >= 10.0 || !(10.0..50.0).contains(&dist) {
        hk.fail(format!(
            "cup brake: 0-80 in {t_run:.1} s, stop {dist:.1} m in {t_stop:.1} s"
        ));
    }

    // Constant radius: right-handed round the donut circle 16 m out, the speed rising
    // slowly (0.25 m/s each second) until the front tyres give up and the car runs wide;
    // the inside (right) rear wheel's height off the ground watched all the way.
    let (c, radius) = (sim.layout.circle_centre, 16.0);
    sim.teleport([c[0] - 8.0, c[1] - radius], 0.0);
    run_for(sim, &mut hk, "cup circle", 0.3, |_| RawInput::default());
    let (mut time, mut steady, mut lift, mut lift_g, mut lift_v) = (0.0, 0.0f64, 0.0f64, 0.0f64, 0.0f64);
    let mut wide = 0.0f64;
    while time < 45.0 {
        let p = pos2(sim);
        let v = sim.car.telemetry().speed;
        let th = (p[1] - c[1]).atan2(p[0] - c[0]);
        let ld = (0.6 * v).max(6.0);
        let a = th + ld / radius;
        let target = [c[0] + radius * a.cos(), c[1] + radius * a.sin()];
        let l = sim
            .car
            .chassis_pose()
            .inverse_transform_point(&m7_physics::nalgebra::Point3::new(target[0], 0.0, target[1]));
        let d2 = (l.x * l.x + l.z * l.z).max(1.0);
        let wb = sim.car.params().wheelbase;
        let lock = sim.car.info().full_lock_deg.abs().to_radians();
        let steer = (1.2 * (2.0 * l.z / d2 * wb).atan() / lock).clamp(-1.0, 1.0);
        let want = (8.0f64 + 0.25 * time).min(18.0);
        let (th_, br) = speed_throttle(sim, want);
        auto_shift(sim, 3);
        let raw = RawInput {
            steer,
            throttle: th_,
            brake: br,
            direct_steer: true,
            ..Default::default()
        };
        sim.tick(&raw);
        hk.check(sim, "cup circle");
        time += DT;
        let t = sim.car.telemetry();
        let r_now = (p[0] - c[0]).hypot(p[1] - c[1]);
        if time > 3.0 {
            wide = wide.max(r_now - radius);
            if r_now - radius < 1.0 {
                steady = steady.max(t.lat_g.abs());
            }
            let h = tyre_lift(sim, 3);
            if h > lift {
                (lift, lift_g, lift_v) = (h, t.lat_g.abs(), t.speed);
            }
        }
        if r_now - radius > 4.0 {
            break;
        }
    }
    println!(
        "  cup hatchback constant radius 16 m: held up to {steady:.2} g within 1 m of the line, ran {wide:.1} m wide after {time:.1} s; inside rear tyre off the ground by up to {:.0} mm (at {lift_g:.2} g, {:.0} km/h)",
        lift * 1000.0,
        lift_v * 3.6
    );
    // (The inside rear's lift is measured, not required: at this roll stiffness it goes
    // light and may just clear the road at the limit.)
    if steady < 0.9 {
        hk.fail(format!("cup circle: {steady:.2} g held"));
    }
    run_for(sim, &mut hk, "cup circle", 3.0, |_| RawInput {
        brake: KEY_BRAKE,
        ..Default::default()
    });

    // The speed bump at 30 km/h and the square 120 mm kerb at walking pace, the
    // underbody's clearance watched (a lowered car).
    let (st, cl) = drive_path_low(
        sim,
        &mut hk,
        "cup bump",
        [-60.0, 48.2],
        0.0,
        &[[-12.0, 48.2], [-2.0, 48.2]],
        30.0 / 3.6,
        16.0,
    );
    report("cup hatchback speed bump 30 km/h", &st, sim);
    let (n, h, near) = cl.lowest(0.02);
    println!("    lowest body point over the bump: {n} {:.0} mm clear; within 20 mm: {near:?}", h * 1000.0);
    if !st.reached || st.wheel_ground.iter().any(|&h| h < 0.05) {
        hk.fail(format!("cup bump: wheels did not all ride over ({:?})", st.wheel_ground));
    }
    let (st, cl) = drive_path_low(
        sim,
        &mut hk,
        "cup kerb",
        [88.0, 9.0],
        -std::f64::consts::FRAC_PI_2,
        &[[88.0, 18.0]],
        1.4,
        8.0,
    );
    report("cup hatchback square 120 mm kerb at walking pace", &st, sim);
    let (n, h, near) = cl.lowest(0.02);
    println!("    lowest body point over the kerb: {n} {:.0} mm clear; within 20 mm: {near:?}", h * 1000.0);
    let (st, cl) = drive_path_low(
        sim,
        &mut hk,
        "cup kerb strip",
        [5.0, 10.5],
        0.0,
        &[[14.0, 10.5], [32.0, 10.5]],
        30.0 / 3.6,
        10.0,
    );
    report("cup hatchback along the 45 mm kerb strip at 30 km/h", &st, sim);
    let (n, h, near) = cl.lowest(0.02);
    println!("    lowest body point on the strip: {n} {:.0} mm clear; within 20 mm: {near:?}", h * 1000.0);

    sim.reset_to_start();
    run_for(sim, &mut hk, "cup reset", 3.0, |_| RawInput::default());
    let p = pos2(sim);
    let s0 = sim.layout.spawn.0;
    if (p[0] - s0[0]).hypot(p[1] - s0[1]) > 0.1 || sim.car.velocity().norm() > 0.05 {
        hk.fail("cup reset: car not settled at the start".into());
    }
    let secs = (sim.ticks - t0) as f64 * DT;
    println!(
        "  cup hatchback totals: {:.1} s simulated in {:.2} s wall ({:.0}x real time), max speed {:.0} km/h, max lat {:.2} g, lowest frame node {:.3} m, max beam strain {:.1e}, NaN resets {}, physics faults {}",
        secs,
        wall.elapsed().as_secs_f64(),
        secs / wall.elapsed().as_secs_f64(),
        hk.max_speed * 3.6,
        hk.max_lat_g,
        hk.min_node_y,
        hk.max_strain,
        sim.nan_resets,
        sim.faults
    );
    ck.failures.append(&mut hk.failures);
}

pub fn run() -> bool {
    println!("7m self-test: physics + input shaping + contacts + cones, no rendering");
    let wall = Instant::now();
    let mut sim = Sim::new();
    let mut ck = Checker {
        failures: Vec::new(),
        max_speed: 0.0,
        max_lat_g: 0.0,
        max_strain: 0.0,
        min_node_y: f64::INFINITY,
        strain: Vec::new(),
        nodes: Vec::new(),
    };

    // 1. Settle at the start, then launch.
    run_for(&mut sim, &mut ck, "idle", 1.0, |_| RawInput::default());
    let p0 = pos2(&sim);
    if (p0[0] - sim.layout.spawn.0[0]).hypot(p0[1] - sim.layout.spawn.0[1]) > 0.05 {
        ck.fail(format!("idle: car crept to ({:.2}, {:.2})", p0[0], p0[1]));
    }
    let first_cone = sim.layout.cones[0];
    run_for(&mut sim, &mut ck, "launch", 3.0, |s| {
        auto_shift(s, 2);
        RawInput {
            steer: steer_to(s, [first_cone[0] - 12.0, 0.0]),
            throttle: 1.0,
            ..Default::default()
        }
    });
    let t = sim.car.telemetry();
    println!(
        "  launch: 3 s full throttle -> {:.1} km/h in gear {}, at x = {:.1} m",
        t.speed * 3.6,
        t.gear,
        pos2(&sim)[0]
    );
    if t.speed < 8.0 {
        ck.fail(format!("launch: only {:.1} m/s after 3 s", t.speed));
    }

    // 2. Slalom: weave through the cones on alternating sides at ~45 km/h.
    let slalom: Vec<[f64; 2]> = sim.layout.cones[..sim.layout.slalom_cones].to_vec();
    let mut wp: Vec<[f64; 2]> = slalom
        .iter()
        .enumerate()
        .map(|(k, c)| [c[0], if k % 2 == 0 { 2.6 } else { -2.6 }])
        .collect();
    wp.push([slalom.last().unwrap()[0] + 12.0, 0.0]);
    let mut idx = 0;
    let mut slalom_time = 0.0;
    while idx < wp.len() && slalom_time < 25.0 {
        let target = wp[idx];
        let raw = {
            let (th, br) = speed_throttle(&sim, 12.5);
            auto_shift(&mut sim, 2);
            RawInput {
                steer: steer_to(&sim, target),
                throttle: th,
                brake: br,
                ..Default::default()
            }
        };
        sim.tick(&raw);
        ck.check(&sim, "slalom");
        trace(&sim, "slalom");
        slalom_time += DT;
        if pos2(&sim)[0] > target[0] {
            idx += 1;
        }
    }
    let slalom_hits = sim.cones[..sim.layout.slalom_cones]
        .iter()
        .filter(|c| c.hit)
        .count();
    println!(
        "  slalom: {} cones in {:.1} s, max lat {:.2} g, cones touched {}",
        slalom.len(),
        slalom_time,
        ck.max_lat_g,
        slalom_hits
    );
    if idx < wp.len() {
        ck.fail("slalom: did not finish within 25 s".into());
    }

    // 3. Hit a cone of the donut circle on purpose.
    let ci = sim.layout.slalom_cones + 8; // the cone at angle pi (nearest the slalom)
    let cone_start = sim.cones[ci].base_position();
    let target = [cone_start.x, cone_start.z];
    let mut hit_time = 0.0;
    while !sim.cones[ci].hit && hit_time < 10.0 {
        let (th, br) = speed_throttle(&sim, 11.0);
        auto_shift(&mut sim, 2);
        let raw = RawInput {
            steer: steer_to(&sim, target),
            throttle: th,
            brake: br,
            ..Default::default()
        };
        sim.tick(&raw);
        ck.check(&sim, "cone");
        hit_time += DT;
    }
    run_for(&mut sim, &mut ck, "cone", 0.8, |s| {
        let (th, br) = speed_throttle(s, 11.0);
        RawInput {
            throttle: th,
            brake: br,
            ..Default::default()
        }
    });
    run_for(&mut sim, &mut ck, "cone", 3.0, |_| RawInput {
        brake: KEY_BRAKE,
        ..Default::default()
    });
    let moved = (sim.cones[ci].base_position() - cone_start).norm();
    let max_cone_h = sim.cones[ci].x.y;
    println!(
        "  cone: hit after {:.1} s, knocked {:.1} m (CoM now {:.2} m up)",
        hit_time, moved, max_cone_h
    );
    if !sim.cones[ci].hit || moved < 0.5 {
        ck.fail(format!(
            "cone: not knocked (hit {}, moved {moved:.2} m)",
            sim.cones[ci].hit
        ));
    }

    // 4. Into a free-standing pole, 5. into the east wall.
    crash(
        &mut sim,
        &mut ck,
        "pole",
        [-30.0, -8.0],
        -std::f64::consts::FRAC_PI_2,
        [-30.0, 20.0],
        8.0,
    );
    crash(
        &mut sim,
        &mut ck,
        "wall",
        [62.0, 4.0],
        0.0,
        [101.0, 4.0],
        8.0,
    );
    // Into a parked car, side-on, if there is one on the north wall row.
    if let Some(pc) = sim.layout.parked.iter().find(|p| p.c[1] > 50.0).copied() {
        crash(
            &mut sim,
            &mut ck,
            "parked car",
            [pc.c[0], 44.0],
            -std::f64::consts::FRAC_PI_2,
            [pc.c[0], pc.c[1]],
            8.0,
        );
    }

    // 6. Terrain: speed bump, low kerb strip, dropped kerb onto an island and off its
    //    square side, a square island kerb at walking pace.
    let (t0, w0) = (sim.ticks, Instant::now());
    terrain_cases(&mut sim, &mut ck);
    let secs = (sim.ticks - t0) as f64 * DT;
    println!(
        "  terrain cases: {:.1} s simulated in {:.2} s wall ({:.0}x real time)",
        secs,
        w0.elapsed().as_secs_f64(),
        secs / w0.elapsed().as_secs_f64()
    );

    // 7. Reset to the start and settle.
    sim.reset_to_start();
    run_for(&mut sim, &mut ck, "reset", 3.0, |_| RawInput::default());
    let p = pos2(&sim);
    let v = sim.car.velocity().norm();
    println!(
        "  reset: back at ({:.2}, {:.2}), speed {:.3} m/s, gear {}",
        p[0],
        p[1],
        v,
        sim.car.telemetry().gear
    );
    let s = sim.layout.spawn.0;
    if (p[0] - s[0]).hypot(p[1] - s[1]) > 0.1 || v > 0.05 {
        ck.fail("reset: car not settled at the start".into());
    }

    // Cones must come to rest.
    run_for(&mut sim, &mut ck, "cones settle", 3.0, |_| {
        RawInput::default()
    });
    let moving: Vec<usize> = sim
        .cones
        .iter()
        .enumerate()
        .filter(|(_, c)| !c.at_rest())
        .map(|(i, _)| i)
        .collect();
    let knocked = sim.cones.iter().filter(|c| c.hit).count();
    let lying = sim
        .cones
        .iter()
        .filter(|c| (c.q * Vector3::y()).y < 0.5)
        .count();
    // (The lot's own cones: the circuit's and the yard's, outside the walls, are after
    // them and never reached here.)
    println!(
        "  cones: {} total, {} knocked, {} lying down, {} still moving",
        sim.layout.lot_cones,
        knocked,
        lying,
        moving.len()
    );
    if !moving.is_empty() {
        ck.fail(format!("cones still moving: {moving:?}"));
    }

    let sim_time = sim.ticks as f64 * DT;
    println!(
        "  totals: {:.1} s simulated in {:.2} s wall ({:.0}x real time), max speed {:.0} km/h, max lat {:.2} g, lowest frame node {:.3} m, max tube strain {:.1e}, NaN resets {}, physics faults {}",
        sim_time,
        wall.elapsed().as_secs_f64(),
        sim_time / wall.elapsed().as_secs_f64(),
        ck.max_speed * 3.6,
        ck.max_lat_g,
        ck.min_node_y,
        ck.max_strain,
        sim.nan_resets,
        sim.faults
    );
    // The hatchback 4x4 (after the roadster's cases, whose lines stay as they were).
    hatch_cases(&mut sim, &mut ck);
    city_cases(&mut sim, &mut ck);
    cup_cases(&mut sim, &mut ck);

    // User files: the self-test runs with M7_HOME pointing at a temporary folder.
    let d = crate::paths::dirs();
    let home = std::env::var_os(crate::paths::HOME_ENV).map(std::path::PathBuf::from);
    println!("  files: {}", crate::paths::describe().replace('\n', "; "));
    if home.as_deref() != Some(d.data.as_path()) || d.config != d.data {
        ck.fail(format!(
            "user files resolve to {} instead of $M7_HOME",
            d.data.display()
        ));
    }
    if ck.failures.is_empty() {
        println!("SELFTEST PASSED");
        true
    } else {
        println!("SELFTEST FAILED ({} failures)", ck.failures.len());
        false
    }
}

//! The cup hatchback's part of the self-test (`cars::CarDef::selftest`).

use crate::selftest::*;
use crate::shaping::{RawInput, KEY_BRAKE};
use crate::sim::{Sim, DT};
use m7_physics::nalgebra::Vector3;
use std::time::Instant;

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
/// (`cars::CarDef::selftest`.)
pub(super) fn cases(sim: &mut Sim, ck: &mut Checker, kind: crate::cars::CarKind) {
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
    sim.set_car(kind);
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

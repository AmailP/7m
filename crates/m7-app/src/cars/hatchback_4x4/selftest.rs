//! The hatchback 4x4's part of the self-test (`cars::CarDef::selftest`), after the
//! roadster's (the run's own lines).

use crate::selftest::*;
use crate::shaping::RawInput;
use crate::sim::{Sim, DT};
use m7_physics::nalgebra::Vector3;
use std::time::Instant;

/// The hatchback 4x4 on the same lot: launch in front drive and with the lever in, a
/// slalom, a stop from 60 km/h, the speed bump and the 120 mm kerb, back to the start.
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

//! The city car's part of the self-test (`cars::CarDef::selftest`).

use crate::selftest::*;
use crate::shaping::RawInput;
use crate::sim::{Sim, DT};
use m7_physics::nalgebra::Vector3;
use std::time::Instant;

/// The city car on the same lot: launch, its gearbox without synchromesh (an assisted
/// change timed, a change that would over-rev refused), a slalom along the smooth line at
/// a speed with margin under its 0.71 g, a stop from 40 km/h, the speed bump and the
/// 120 mm kerb, back to the start.
/// (`cars::CarDef::selftest`.)
pub(super) fn cases(sim: &mut Sim, ck: &mut Checker, kind: crate::cars::CarKind) {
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
    sim.set_car(kind);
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

//! The bus's part of the self-test (`cars::CarDef::selftest`).

use crate::selftest::*;
use crate::shaping::{RawInput, KEY_BRAKE};
use crate::sim::{Sim, DT};
use m7_physics::nalgebra::Vector3;
use std::time::Instant;

/// The bus on the same lot: launch (the traction aid on the rear wheels it drives), up
/// through its four gears and a stop, a slalom along the smooth line at a speed under
/// the 0.35 g where its tail begins to step out, a stop from 60 km/h (the lot is too
/// short for 44 PS to reach 80) with the order the wheels lock in, a constant-radius lap
/// round the donut circle with the speed rising until the tail steps out (how far the
/// swing axles lift the tail measured), the speed bump and the 120 mm kerb, back to the
/// start. (`cars::CarDef::selftest`.)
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
    run_for(sim, &mut hk, "bus idle", 1.0, |_| RawInput::default());
    let p0 = pos2(sim);
    if (p0[0] - sim.layout.spawn.0[0]).hypot(p0[1] - sim.layout.spawn.0[1]) > 0.05 {
        hk.fail(format!(
            "bus idle: car crept to ({:.2}, {:.2})",
            p0[0], p0[1]
        ));
    }
    // Launch: 3 s full throttle on the keys, straight along the cones' line, with the
    // traction aid (watching the rear wheels the car drives) and without.
    let first_cone = sim.layout.cones[0];
    let launch = |sim: &mut Sim, hk: &mut Checker, aid: bool| {
        sim.reset_to_start();
        run_for(sim, hk, "bus launch", 1.0, |_| RawInput::default());
        sim.shaper.traction_aid = aid;
        let (mut spin, mut spinning) = (0.0f64, 0.0);
        run_for(sim, hk, "bus launch", 3.0, |s| {
            auto_shift(s, 2);
            let t = s.car.telemetry();
            let k = t.wheels[2].kappa.max(t.wheels[3].kappa);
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
        "  bus launch: 3 s full throttle -> {:.1} km/h in gear {g1}, at x = {x1:.1} m, rear wheel slip up to {spin:.2} (over 0.3 for {spinning:.2} s); traction aid off: {:.1} km/h, slip up to {spin0:.2} (over 0.3 for {spinning0:.2} s)",
        v1 * 3.6,
        v0 * 3.6
    );
    if v1 < 4.0 || spinning > spinning0 {
        hk.fail(format!(
            "bus launch: only {v1:.1} m/s after 3 s, or the aid spun the wheels longer"
        ));
    }

    // Up through the four gears along the inner lane at full throttle, changing up at
    // 3000 rpm (short of the 3400 rpm of its peak power, to have fourth within the lot),
    // until fourth pulls at 60 km/h; then a stop on the brake key.
    sim.teleport([-90.0, 26.0], 0.0);
    run_for(sim, &mut hk, "bus gears", 0.3, |_| RawInput::default());
    let mut gears: Vec<(i32, f64)> = Vec::new();
    let (mut t_run, x_from) = (0.0, pos2(sim)[0]);
    while t_run < 30.0 {
        let t = *sim.car.telemetry();
        if gears.last().map(|g| g.0) != Some(t.gear) && t.gear >= 1 {
            gears.push((t.gear, t.speed * 3.6));
        }
        if t.gear == 4 && t.speed > 60.0 / 3.6 {
            break;
        }
        if t.rpm > 3000.0 && (1..4).contains(&t.gear) {
            sim.queue_shift(true);
        }
        let raw = RawInput {
            steer: steer_to(sim, [pos2(sim)[0] + 30.0, 26.0]),
            throttle: 1.0,
            ..Default::default()
        };
        sim.tick(&raw);
        hk.check(sim, "bus gears");
        t_run += DT;
    }
    let (v_top, x_top) = (sim.car.telemetry().speed, pos2(sim)[0]);
    run_for(sim, &mut hk, "bus gears", 5.0, |s| RawInput {
        steer: steer_to(s, [pos2(s)[0] + 30.0, 26.0]),
        brake: KEY_BRAKE,
        ..Default::default()
    });
    println!(
        "  bus gears: changing up at 3000 rpm at full throttle, into {}; {:.0} km/h in fourth after {t_run:.1} s and {:.0} m; stopped {:.0} m further on (brake key), {:.1} km/h at the end",
        gears
            .iter()
            .map(|(g, v)| format!("{g} at {v:.0} km/h"))
            .collect::<Vec<_>>()
            .join(", "),
        v_top * 3.6,
        x_top - x_from,
        pos2(sim)[0] - x_top,
        sim.car.telemetry().speed * 3.6
    );
    if gears.iter().map(|g| g.0).collect::<Vec<_>>() != [1, 2, 3, 4]
        || t_run >= 30.0
        || sim.car.telemetry().speed > 0.5
    {
        hk.fail(format!(
            "bus gears: {gears:?} in {t_run:.1} s, {:.1} m/s after braking",
            sim.car.telemetry().speed
        ));
    }

    // Slalom along the smooth weave (a 1.72 m body: 1.55 m off the line at the cones), at
    // a speed that asks about 0.3 g: under the 0.35 g where the tail begins to step out.
    let slalom: Vec<[f64; 2]> = sim.layout.cones[..sim.layout.slalom_cones].to_vec();
    let path = HatchSlalom::with(&slalom, 1.55, 4.4);
    sim.teleport([path.x0 - 30.0, 0.0], 0.0);
    run_for(sim, &mut hk, "bus slalom", 0.3, |_| RawInput::default());
    let (mut time, mut lat, mut off, mut z_after) = (0.0, 0.0f64, 0.0f64, 0.0f64);
    while pos2(sim)[0] < path.x_end && time < 60.0 {
        let p = pos2(sim);
        let raw = path.drive(sim);
        sim.tick(&raw);
        hk.check(sim, "bus slalom");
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
    let hits = sim.cones[..sim.layout.slalom_cones]
        .iter()
        .filter(|c| c.hit)
        .count();
    println!(
        "  bus slalom: {} cones 10 m apart at {:.0} km/h in {:.1} s, peak lateral {lat:.2} g, \
         off the line by up to {off:.2} m, {:.2} m off the centre line after the last cone, cones touched {hits}",
        slalom.len(),
        path.speed * 3.6,
        time,
        z_after
    );
    if pos2(sim)[0] < path.x_end {
        hk.fail("bus slalom: did not finish within 60 s".into());
    }
    if hits > 0 || off > 0.6 || z_after > 1.0 || lat > 0.5 {
        hk.fail(format!(
            "bus slalom: {hits} cones touched, {off:.2} m off the line, {z_after:.2} m off after, {lat:.2} g"
        ));
    }

    // A straight stop from 60 km/h along the inner lane.
    sim.teleport([-85.0, 26.0], 0.0);
    run_for(sim, &mut hk, "bus brake", 0.3, |_| RawInput::default());
    let mut t_run = 0.0;
    while sim.car.telemetry().speed < 60.0 / 3.6 && t_run < 25.0 {
        auto_shift(sim, 4);
        let raw = RawInput {
            steer: steer_to(sim, [pos2(sim)[0] + 30.0, 26.0]),
            throttle: 1.0,
            ..Default::default()
        };
        sim.tick(&raw);
        hk.check(sim, "bus brake");
        t_run += DT;
    }
    let (x0, v0) = (pos2(sim)[0], sim.car.telemetry().speed);
    let mut t_stop = 0.0;
    let mut locked = [false; 4];
    // (When each wheel first locks, from the brake going on [s].)
    let mut locked_at = [f64::NAN; 4];
    while sim.car.velocity().norm() > 0.05 && t_stop < 10.0 {
        let raw = RawInput {
            steer: steer_to(sim, [pos2(sim)[0] + 30.0, 26.0]),
            brake: 1.0,
            ..Default::default()
        };
        sim.tick(&raw);
        hk.check(sim, "bus brake");
        t_stop += DT;
        let t = sim.car.telemetry();
        if t.speed > 3.0 {
            for (i, (l, w)) in locked.iter_mut().zip(&t.wheels).enumerate() {
                if w.kappa < -0.5 && !*l {
                    locked_at[i] = t_stop;
                }
                *l |= w.kappa < -0.5;
            }
        }
    }
    let dist = pos2(sim)[0] - x0;
    let order = {
        let mut o: Vec<usize> = (0..4).filter(|&i| locked[i]).collect();
        o.sort_by(|&a, &b| locked_at[a].total_cmp(&locked_at[b]));
        let s: Vec<String> = o
            .iter()
            .map(|&i| format!("{} at {:.2} s", ["FL", "FR", "RL", "RR"][i], locked_at[i]))
            .collect();
        if s.is_empty() {
            "none".to_string()
        } else {
            s.join(", ")
        }
    };
    println!(
        "  bus brake: 0-{:.0} km/h in {t_run:.1} s, stop in {dist:.1} m ({t_stop:.1} s), wheels locked (FL FR RL RR) {:?} in the order {order}, heading at rest {:.1} deg (straight ahead: 0)",
        v0 * 3.6,
        locked.map(|l| l as u8),
        {
            let f = sim.car.chassis_pose().rotation * Vector3::x();
            (-f.z).atan2(f.x).to_degrees()
        }
    );
    if t_run >= 25.0 || t_stop >= 10.0 || !(10.0..40.0).contains(&dist) {
        hk.fail(format!(
            "bus brake: 0-60 in {t_run:.1} s, stop {dist:.1} m in {t_stop:.1} s"
        ));
    }

    // Constant radius: right-handed round the donut circle 16 m out in second gear, the
    // speed rising slowly (0.15 m/s each second from 5 m/s) until the tail steps out
    // (the body's slip angle past 10 degrees) or the bus is 4 m off the line; what it
    // held before that with the body's slip under 6 degrees, the inside (right) rear
    // wheel's spin on the open differential and the tail's rise on its swing axles (the
    // rear wheel centres' mean height under the chassis against where it stood at rest)
    // watched all the way.
    let (c, radius) = (sim.layout.circle_centre, 16.0);
    sim.teleport([c[0] - 8.0, c[1] - radius], 0.0);
    run_for(sim, &mut hk, "bus circle", 0.3, |_| RawInput::default());
    let (mut time, mut steady, mut wide) = (0.0, 0.0f64, 0.0f64);
    let (mut spin, mut spin_g, mut spinning) = (0.0f64, 0.0f64, 0.0f64);
    // (The rear wheel centres' mean height in the chassis frame [m].)
    let rear_height = |s: &Sim| {
        let pose = s.car.chassis_pose();
        let y = |i: usize| {
            let w = s.car.wheel_pose(i).translation.vector;
            pose.inverse_transform_point(&m7_physics::nalgebra::Point3::from(w))
                .y
        };
        0.5 * (y(2) + y(3))
    };
    let (h0, mut jack, mut jack_g) = (rear_height(sim), 0.0f64, 0.0f64);
    // (The body's slip angle [deg]: the velocity's direction in the chassis frame.)
    let slip_deg = |s: &Sim| {
        let v = s.car.chassis_pose().rotation.inverse() * s.car.velocity();
        v.z.atan2(v.x.abs().max(0.5)).abs().to_degrees()
    };
    let (mut slip_max, mut out) = (0.0f64, None);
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
            .inverse_transform_point(&m7_physics::nalgebra::Point3::new(
                target[0], 0.0, target[1],
            ));
        let d2 = (l.x * l.x + l.z * l.z).max(1.0);
        let wb = sim.car.params().wheelbase;
        let lock = sim.car.info().full_lock_deg.abs().to_radians();
        let steer = (1.2 * (2.0 * l.z / d2 * wb).atan() / lock).clamp(-1.0, 1.0);
        let want = (5.0f64 + 0.15 * time).min(12.0);
        let (th_, br) = speed_throttle(sim, want);
        auto_shift(sim, 2);
        let raw = RawInput {
            steer,
            throttle: th_,
            brake: br,
            direct_steer: true,
            ..Default::default()
        };
        sim.tick(&raw);
        hk.check(sim, "bus circle");
        time += DT;
        let t = sim.car.telemetry();
        let r_now = (p[0] - c[0]).hypot(p[1] - c[1]);
        if time > 3.0 {
            let slip = slip_deg(sim);
            slip_max = slip_max.max(slip);
            wide = wide.max((r_now - radius).abs());
            if (r_now - radius).abs() < 1.0 && slip < 6.0 {
                steady = steady.max(t.lat_g.abs());
            }
            if slip > 10.0 {
                out = Some((t.speed * 3.6, time));
                break;
            }
            let k = t.wheels[3].kappa;
            if k > spin {
                (spin, spin_g) = (k, t.lat_g.abs());
            }
            if k > 0.3 {
                spinning += DT;
            }
            let j = h0 - rear_height(sim);
            if j > jack && (r_now - radius).abs() < 1.0 {
                (jack, jack_g) = (j, t.lat_g.abs());
            }
        }
        if (r_now - radius).abs() > 4.0 {
            break;
        }
    }
    println!(
        "  bus constant radius 16 m: held up to {steady:.2} g within 1 m of the line with the body's slip under 6 deg, at most {wide:.1} m off it; {}; the tail up to {:.0} mm higher on its swing axles (at {jack_g:.2} g); inside rear wheel slip up to {spin:.2} (at {spin_g:.2} g; over 0.3 for {spinning:.1} s)",
        match out {
            Some((kmh, at)) => format!("the tail stepped out (slip past 10 deg) at {kmh:.0} km/h after {at:.1} s"),
            None if time >= 45.0 => format!("the run ended on its 45 s limit, the body's slip up to {slip_max:.1} deg"),
            None => format!("ended 4 m off the line after {time:.1} s, the body's slip up to {slip_max:.1} deg"),
        },
        jack * 1000.0
    );
    // (The inside rear's spin is measured, not required: an open differential lets it go
    // when the load comes off it.)
    if steady < 0.35 {
        hk.fail(format!("bus circle: {steady:.2} g held"));
    }
    run_for(sim, &mut hk, "bus circle", 3.0, |_| RawInput {
        brake: KEY_BRAKE,
        ..Default::default()
    });

    // The speed bump at 30 km/h and the square 120 mm kerb at walking pace.
    let st = drive_path(
        sim,
        &mut hk,
        "bus bump",
        [-50.0, 48.2],
        0.0,
        &[[-12.0, 48.2], [-2.0, 48.2]],
        30.0 / 3.6,
        14.0,
    );
    report("bus speed bump 30 km/h", &st, sim);
    if !st.reached || st.wheel_ground.iter().any(|&h| h < 0.05) {
        hk.fail(format!(
            "bus bump: wheels did not all ride over ({:?})",
            st.wheel_ground
        ));
    }
    let st = drive_path(
        sim,
        &mut hk,
        "bus kerb",
        [88.0, 9.0],
        -std::f64::consts::FRAC_PI_2,
        &[[88.0, 18.0]],
        1.4,
        8.0,
    );
    report(
        "bus square 120 mm kerb at walking pace, front wheels",
        &st,
        sim,
    );

    sim.reset_to_start();
    run_for(sim, &mut hk, "bus reset", 3.0, |_| RawInput::default());
    let p = pos2(sim);
    let s0 = sim.layout.spawn.0;
    if (p[0] - s0[0]).hypot(p[1] - s0[1]) > 0.1 || sim.car.velocity().norm() > 0.05 {
        hk.fail("bus reset: car not settled at the start".into());
    }
    let secs = (sim.ticks - t0) as f64 * DT;
    println!(
        "  bus totals: {:.1} s simulated in {:.2} s wall ({:.0}x real time), max speed {:.0} km/h, max lat {:.2} g, lowest frame node {:.3} m, max beam strain {:.1e}, NaN resets {}, physics faults {}",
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

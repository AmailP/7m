//! Whole-car behaviour tests (run with `cargo test -p m7-physics --release`).

mod built;
mod common;
use built::as_built;
use common::*;
use m7_physics::nalgebra::Vector3;
use m7_physics::{Car, CarFile, CarParams, Controls};

#[test]
fn car_at_rest_settles_carries_its_weight_and_stays_put() {
    let mut car = car();
    let info = car.info().clone();
    let tl = *car.telemetry();
    let fz: Vec<f64> = tl.wheels.iter().map(|w| w.fz).collect();
    let sum: f64 = fz.iter().sum();
    let mg = info.total_mass * car.params().gravity;
    assert!((sum - mg).abs() / mg < 0.005, "ΣFz {sum} vs mg {mg}");
    let rear = (fz[2] + fz[3]) / sum;
    assert!((0.53..=0.57).contains(&rear), "rear weight {rear}");
    let p0 = car.chassis_pose();
    let still = Controls::default();
    let mut max_acc: f64 = 0.0;
    for i in 0..10_000 {
        car.step(DT, &still);
        if i > 1000 {
            let t = car.telemetry();
            max_acc = max_acc.max(t.long_g.abs()).max(t.lat_g.abs()).max((t.vert_g - 1.0).abs());
        }
    }
    let p1 = car.chassis_pose();
    let drift = (p1.translation.vector - p0.translation.vector).norm();
    let rot = p1.rotation.angle_to(&p0.rotation);
    assert!(drift < 1e-3, "drifted {drift} m in 10 s");
    assert!(rot < 1e-4, "rotated {rot} rad in 10 s");
    assert!(car.velocity().norm() < 1e-4, "still moving {}", car.velocity().norm());
    assert!(max_acc < 1e-3, "buzzing: {max_acc} g");
    assert!(finite(&car));
}

#[test]
fn zero_to_100_kmh() {
    let mut car = car();
    let t = accelerate(&mut car, 15.0, |c, _| c.telemetry().speed * 3.6 >= 100.0).expect("never reached 100 km/h");
    println!("0-100 km/h: {t:.2} s");
    assert!((4.2..=5.8).contains(&t), "0-100 in {t} s");
}

/// Stop from 100 km/h. The test driver tries several constant pedal pressures (ramped in
/// over 0.15 s, clutch pressed) and keeps the shortest stop, as a tester would.
#[test]
fn hundred_to_zero_braking_distance() {
    let mut best = f64::MAX;
    let mut locked_distance = 0.0;
    let mut car = car();
    for pedal in [0.45, 0.5, 0.55, 0.6, 1.0] {
        as_built(&mut car);
        drive_to(&mut car, 100.0);
        let v0 = car.telemetry().speed;
        let p0 = car.cg_position();
        let mut t = 0.0;
        while car.telemetry().speed > 0.05 && t < 10.0 {
            let c = Controls { brake: (t / 0.15f64).min(1.0) * pedal, clutch: 1.0, ..Default::default() };
            car.step(DT, &c);
            t += DT;
        }
        assert!(finite(&car));
        let d = (car.cg_position() - p0).norm() * (100.0 / 3.6 / v0).powi(2);
        if pedal == 1.0 {
            locked_distance = d;
        }
        best = best.min(d);
    }
    println!("100-0 km/h: best {best:.1} m, full pedal (locked) {locked_distance:.1} m");
    assert!((32.0..=42.0).contains(&best), "braking distance {best} m");
}

/// Constant speed, slowly increasing steer; the highest 0.5 s-filtered lateral
/// acceleration the car sustains is its steady-state lateral grip.
#[test]
fn steady_state_lateral_grip() {
    let mut car = car();
    drive_to(&mut car, 72.0);
    let mut v_prev = car.velocity();
    let mut filt = 0.0;
    let mut best: f64 = 0.0;
    hold_speed(&mut car, 20.0, 18.0, |t| -(t / 30.0) * 0.8, |c, _| {
        let v = c.velocity();
        filt += (lateral_accel(v_prev, v, DT) - filt) * DT / 0.5;
        v_prev = v;
        best = best.max(filt);
    });
    let g = best / 9.81;
    println!("steady-state lateral grip: {g:.3} g");
    assert!((0.95..=1.3).contains(&g), "lateral grip {g} g");
}

#[test]
fn top_speed() {
    let mut car = car();
    let mut vmax: f64 = 0.0;
    accelerate(&mut car, 70.0, |c, _| {
        vmax = vmax.max(c.telemetry().speed);
        false
    });
    let kmh = vmax * 3.6;
    println!("top speed: {kmh:.1} km/h");
    assert!((190.0..=215.0).contains(&kmh), "top speed {kmh} km/h");
}

/// 60 s of scripted aggressive inputs: launches, slaloms, lock-ups, handbrake turns,
/// spins, reverse. No NaN, bounded speeds, unit quaternion.
#[test]
fn sixty_seconds_of_abuse() {
    let mut car = car();
    let mut t: f64 = 0.0;
    let mut max_speed: f64 = 0.0;
    let mut max_spin: f64 = 0.0;
    let mut thr: f64 = 1.0;
    while t < 60.0 {
        let phase = (t / 5.0) as i32 % 6;
        let s = (t * 1.7).sin();
        let mut c = if t < 12.0 {
            // Flat out (throttle modulated against wheelspin), shifting at the red line.
            let tl = car.telemetry();
            thr = (thr + 0.04 * (0.12 - 0.5 * (tl.wheels[2].kappa + tl.wheels[3].kappa))).clamp(0.05, 1.0);
            let up = tl.rpm > 7200.0 && car.gear() < 5 && ((t * 1000.0).round() as i64) % 300 == 0;
            Controls { throttle: thr, shift_up: up, ..Default::default() }
        } else if t < 15.0 {
            // Lift off and swerve at high speed, then stamp on the brakes.
            Controls { steer: 0.7 * (t * 2.0).sin(), brake: if t > 13.5 { 1.0 } else { 0.0 }, ..Default::default() }
        } else {
            match phase {
            0 => Controls { throttle: 1.0, steer: 0.6 * s, ..Default::default() },
            1 => Controls { throttle: 1.0, steer: if s > 0.0 { 1.0 } else { -1.0 }, ..Default::default() },
            2 => Controls { brake: 1.0, steer: 0.5 * s, ..Default::default() },
            3 => Controls { throttle: 0.5, handbrake: 1.0, steer: -1.0, ..Default::default() },
            4 => Controls { throttle: (t * 5.0).sin().abs(), clutch: if s > 0.5 { 1.0 } else { 0.0 }, steer: s, ..Default::default() },
            _ => Controls { throttle: 0.8, steer: 0.3 * s, ..Default::default() },
            }
        };
        let k = (t * 1000.0).round() as i64;
        // Shifts: up at the red line while accelerating, rapid downshifts while braking,
        // and down into reverse during phase 4.
        if t >= 15.0 && matches!(phase, 0 | 1 | 5) && car.telemetry().rpm > 7000.0 && k % 200 == 0 {
            c.shift_up = true;
        }
        if t >= 15.0 && ((phase == 2 && k % 400 == 0) || (phase == 4 && car.gear() > -1 && k % 300 == 0)) {
            c.shift_down = true;
        }
        if t >= 15.0 && phase == 5 && car.gear() < 1 && k % 300 == 0 {
            c.shift_up = true;
        }
        car.step(DT, &c);
        t += DT;
        assert!(finite(&car), "NaN at t={t}");
        max_speed = max_speed.max(car.velocity().norm());
        for w in 0..4 {
            max_spin = max_spin.max(car.telemetry().wheels[w].spin_speed.abs());
        }
        assert!((car.quaternion_norm() - 1.0).abs() < 1e-9);
        assert!(car.engine_speed().abs() < 1000.0, "engine speed {}", car.engine_speed());
    }
    println!("abuse: max speed {:.1} m/s, max wheel spin {:.0} rad/s", max_speed, max_spin);
    assert!(max_speed < 70.0);
    assert!(max_spin < 400.0);
    // The chassis is still on its wheels or at least near the ground.
    let y = car.cg_position().y;
    assert!(y > -0.5 && y < 3.0, "cg height {y}");
}

/// Hard braking locks the wheels; a handbrake turn spins the car, which then comes to
/// rest (possibly backwards) and stays at rest.
#[test]
fn locks_wheels_spins_and_comes_to_rest() {
    let mut car = car();
    drive_to(&mut car, 80.0);
    let mut locked = false;
    let mut t = 0.0;
    while t < 0.8 {
        car.step(DT, &Controls { brake: 1.0, clutch: 1.0, ..Default::default() });
        t += DT;
        locked |= car.telemetry().wheels.iter().all(|w| w.kappa < -0.9);
    }
    assert!(locked, "full pedal should lock all four wheels");
    // Release, turn in hard with the handbrake: the car spins.
    let mut yaw: f64 = 0.0;
    let mut t = 0.0;
    while t < 1.5 {
        car.step(DT, &Controls { steer: -1.0, handbrake: 1.0, clutch: 1.0, ..Default::default() });
        t += DT;
        yaw += car.angular_velocity().y * DT;
    }
    assert!(yaw.abs() > 1.0, "car should rotate: {yaw} rad");
    // Brakes on until stopped.
    let mut t = 0.0;
    while t < 8.0 {
        car.step(DT, &Controls { brake: 1.0, clutch: 1.0, ..Default::default() });
        t += DT;
    }
    assert!(finite(&car));
    assert!(car.velocity().norm() < 1e-3, "not at rest: {}", car.velocity().norm());
    assert!(car.angular_velocity().norm() < 1e-3);
    // Releasing the brakes lets the stuck tyre carcasses unwind once (a millimetre or
    // so); after that the car must not creep.
    let p_release = car.chassis_pose().translation.vector;
    for _ in 0..1000 {
        car.step(DT, &Controls::default());
    }
    let unwind = (car.chassis_pose().translation.vector - p_release).norm();
    assert!(unwind < 5e-3, "carcass unwind {unwind}");
    let p0 = car.chassis_pose().translation.vector;
    for _ in 0..5000 {
        car.step(DT, &Controls::default());
    }
    let d = (car.chassis_pose().translation.vector - p0).norm();
    println!("after spin: unwind {unwind:.4} m, then drift {d:.2e} m in 5 s");
    assert!(d < 2e-4, "creeping after the spin: {d}");
}

#[test]
fn reverses() {
    let mut car = car();
    // 1st → N → R.
    car.step(DT, &Controls { shift_down: true, ..Default::default() });
    for _ in 0..300 {
        car.step(DT, &Controls::default());
    }
    car.step(DT, &Controls { shift_down: true, ..Default::default() });
    for _ in 0..300 {
        car.step(DT, &Controls::default());
    }
    assert_eq!(car.gear(), -1);
    let x0 = car.chassis_pose().translation.vector;
    for _ in 0..3000 {
        car.step(DT, &Controls { throttle: 0.4, ..Default::default() });
    }
    let fwd = car.chassis_pose().rotation * Vector3::x();
    let moved = (car.chassis_pose().translation.vector - x0).dot(&fwd);
    assert!(car.telemetry().speed < -2.0, "reverse speed {}", car.telemetry().speed);
    assert!(moved < -2.0, "moved {moved}");
    assert!(finite(&car));
}

/// Frame flex changes the diagonal wheel-load distribution in a steady corner. The effect
/// is carried by the front roll moment (anti-roll bar) twisting the frame, so it is
/// measured with a stiff 16 kN/m front bar (the default bar is thin, which halves it).
#[test]
fn flex_changes_diagonal_load_transfer() {
    let diag = |n_flex: usize| {
        let mut p = CarFile::of_the_repository("scheggia").params();
        p.front_arb = 16_000.0;
        p.n_flex = n_flex;
        let mut car = Car::new(p);
        drive_to(&mut car, 72.0);
        let mut acc = 0.0;
        let mut n = 0.0;
        hold_speed(&mut car, 20.0, 8.0, |t| -0.25 * (t / 2.0).min(1.0), |c, t| {
            if t > 6.0 {
                let w = &c.telemetry().wheels;
                acc += (w[0].fz + w[3].fz) - (w[1].fz + w[2].fz);
                n += 1.0;
            }
        });
        acc / n
    };
    let rigid = diag(0);
    let flex = diag(6);
    println!("diagonal (FL+RR)-(FR+RL): rigid {rigid:.1} N, flexible {flex:.1} N");
    assert!((rigid - flex).abs() > 20.0, "flex makes no measurable difference: {rigid} vs {flex}");
}

#[test]
fn performance_well_above_real_time() {
    let mut car = car();
    let c = Controls { throttle: 0.6, steer: 0.2, ..Default::default() };
    // (20 s timed when the throughput is asserted, 2 s otherwise.)
    let n = if std::env::var_os("M7_PERF_ASSERT").is_some() { 20_000 } else { 2_000 };
    let t0 = std::time::Instant::now();
    for _ in 0..n {
        car.step(DT, &c);
    }
    let sps = n as f64 / t0.elapsed().as_secs_f64();
    println!("{sps:.0} steps/s");
    // (A timing: asserted only with M7_PERF_ASSERT set, on an idle machine.)
    assert!(std::env::var_os("M7_PERF_ASSERT").is_none() || sps > 5_000.0, "only {sps} steps/s");
}

// ---- Throttle balance regressions ------------------------------------------------------

/// Body sideslip at the chassis origin [deg].
fn sideslip_deg(car: &Car) -> f64 {
    let v = car.chassis_pose().rotation.inverse() * car.velocity();
    v.z.atan2(v.x.abs().max(0.5)).to_degrees()
}

/// Accelerate in 1st and shift up to `gear`, gently, until `speed` [m/s].
fn get_into(gear: i32, speed: f64) -> Car {
    let mut car = car();
    let mut t = 0.0;
    let mut last = -1.0;
    while car.telemetry().speed < speed && t < 30.0 {
        let tl = *car.telemetry();
        let mut c = Controls { throttle: 0.5, ..Default::default() };
        if tl.rpm > 5000.0 && car.gear() < gear && t - last > 0.4 {
            c.shift_up = true;
            last = t;
        }
        car.step(DT, &c);
        t += DT;
    }
    assert_eq!(car.gear(), gear);
    car
}

/// Settle on a left-hand circle at `speed` and `ay` [g] with a closed-loop steer on yaw rate
/// and a PI throttle; returns the car and the settled steer.
fn steady_circle(gear: i32, speed: f64, ay: f64) -> (Car, f64) {
    let mut car = get_into(gear, speed);
    let r_target = ay * 9.81 / speed;
    let ff = -(car.params().wheelbase * r_target / speed) / car.info().full_lock_deg.to_radians();
    let (mut ie, mut iv, mut steer) = (0.0, 0.0, 0.0);
    for _ in 0..8000 {
        let tl = *car.telemetry();
        let e = r_target - tl.yaw_rate;
        ie += e * DT;
        steer = (ff - e - 2.0 * ie).clamp(-1.0, 1.0);
        let ev = speed - tl.speed;
        iv += ev * DT;
        let thr = (0.15 + 0.3 * ev + 0.3 * iv).clamp(0.0, 1.0);
        car.step(DT, &Controls { steer, throttle: thr, ..Default::default() });
    }
    let lat = car.telemetry().yaw_rate * car.telemetry().speed / 9.81;
    assert!((lat - ay).abs() < 0.05, "circle not settled: {lat} g");
    (car, steer)
}

/// Max |sideslip| [deg] over `dur` s of `pedal` with the steer held.
fn pedal_step_max_sideslip(mut car: Car, steer: f64, pedal: f64, dur: f64) -> f64 {
    let mut max: f64 = 0.0;
    for _ in 0..(dur / DT) as usize {
        car.step(DT, &Controls { steer, throttle: pedal, ..Default::default() });
        assert!(finite(&car));
        max = max.max(sideslip_deg(&car).abs());
    }
    max
}

#[test]
fn part_throttle_on_a_circle_in_second_does_not_spin() {
    let (car, steer) = steady_circle(2, 15.0, 0.6);
    let beta = pedal_step_max_sideslip(car, steer, 0.3, 3.0);
    assert!(beta < 10.0, "30 % pedal on a 0.6 g circle in 2nd: sideslip {beta:.1} deg");
}

/// With the mild (torque-biasing, TBR ≈ 1.9) LSD, flooring it on a gentle 0.6 g circle
/// mostly spins the inside rear; power oversteer needs the rear near its limit, so this is
/// checked from a 0.95 g circle (at 0.6 g it gives inside-wheel spin and ~5° only;
/// tests/handling.rs covers the drift itself). Since the progressive LSD (25 Nm preload,
/// ramp 0.10) and 0.15 kg m² engine inertia this holds at parking-lot speed (40 km/h);
/// at 55 km/h flooring it from 0.95 g only reaches ~8°.
#[test]
fn full_throttle_on_a_circle_in_second_gives_power_oversteer() {
    let (car, steer) = steady_circle(2, 40.0 / 3.6, 0.95);
    let beta = pedal_step_max_sideslip(car, steer, 1.0, 3.0);
    assert!(beta > 15.0, "100 % pedal on a 0.95 g circle in 2nd (40 km/h): sideslip only {beta:.1} deg");
}

#[test]
fn launch_wheelspin_recovers_on_part_throttle() {
    let mut car = car();
    let rear_kappa = |c: &Car| 0.5 * (c.telemetry().wheels[2].kappa + c.telemetry().wheels[3].kappa);
    // Well past the peak slip ratio (≈ 0.14 for the rear tyre). Full pedal until the rears
    // are spinning (with the 0.15 kg m² engine inertia the wheelspin of a floored standing
    // start peaks early and partly dies out as the engine bogs, so not a fixed 1.5 s).
    let pk = car.params().tyre_rear.peak_slips(car.params().tyre_rear.fz0).0;
    let mut spun_up = false;
    for _ in 0..1500 {
        car.step(DT, &Controls { throttle: 1.0, ..Default::default() });
        if rear_kappa(&car) > 2.0 * pk && car.telemetry().speed > 1.0 {
            spun_up = true;
            break;
        }
    }
    assert!(spun_up, "expected wheelspin in 1st at full throttle, kappa {} (peak {pk})", rear_kappa(&car));
    let mut recovered = None;
    for i in 0..1500 {
        car.step(DT, &Controls { throttle: 0.4, ..Default::default() });
        if rear_kappa(&car) < 0.15 {
            recovered = Some(i as f64 * DT);
            break;
        }
    }
    assert!(recovered.is_some(), "wheelspin did not recover within 1.5 s at 40 % pedal (kappa {})", rear_kappa(&car));
}

#[test]
fn full_throttle_start_in_second_hooks_up() {
    // The auto clutch takes up drive progressively: no clutch dump, no burnout.
    let mut car = car();
    car.step(DT, &Controls { shift_up: true, ..Default::default() });
    for _ in 0..300 {
        car.step(DT, &Controls::default());
    }
    assert_eq!(car.gear(), 2);
    let mut max_kappa: f64 = 0.0;
    for _ in 0..4000 {
        car.step(DT, &Controls { throttle: 1.0, ..Default::default() });
        let tl = car.telemetry();
        if tl.speed > 3.0 {
            max_kappa = max_kappa.max(tl.wheels[2].kappa.max(tl.wheels[3].kappa));
        }
    }
    assert!(car.telemetry().speed > 15.0);
    assert!(max_kappa < 0.15, "rear wheelspin in a 2nd-gear start: kappa {max_kappa}");
}

#[test]
fn understeer_gradient_is_mild_and_positive() {
    let mut car = get_into(3, 20.0);
    let l = car.params().wheelbase;
    let (mut iv, mut pts) = (0.0, Vec::new());
    for i in 0..12000 {
        let t = i as f64 * DT;
        let ev = 20.0 - car.telemetry().speed;
        iv += ev * DT;
        let thr = (0.15 + 0.3 * ev + 0.3 * iv).clamp(0.0, 1.0);
        car.step(DT, &Controls { steer: -(t / 20.0) * 0.5, throttle: thr, ..Default::default() });
        let tl = car.telemetry();
        let ay = tl.yaw_rate * tl.speed / 9.81;
        if i % 50 == 0 && (0.1..=0.5).contains(&ay) {
            pts.push((ay, (tl.road_wheel_angle - l * tl.yaw_rate / tl.speed).to_degrees()));
        }
    }
    let n = pts.len() as f64;
    assert!(n > 10.0);
    let (mx, my) = (pts.iter().map(|p| p.0).sum::<f64>() / n, pts.iter().map(|p| p.1).sum::<f64>() / n);
    let k = pts.iter().map(|p| (p.0 - mx) * (p.1 - my)).sum::<f64>() / pts.iter().map(|p| (p.0 - mx).powi(2)).sum::<f64>();
    assert!((0.3..=3.0).contains(&k), "understeer gradient {k:.2} deg/g");
}

// ---- Pad-driver drivability regressions (2nd gear, stick at the app's full-stick lock) ----

fn pad_ok(ev: PadEvent) {
    let p = CarFile::of_the_repository("scheggia").params();
    for kmh in [40.0, 60.0] {
        let r = pad_run(&p, kmh, ev);
        assert!(
            r.peak_beta < 15.0 && r.final_beta.abs() < 8.0,
            "{ev:?} at {kmh} km/h: peak body slip {:.1} deg, final {:.1} deg",
            r.peak_beta,
            r.final_beta
        );
    }
}

#[test]
fn pad_full_throttle_stab_does_not_spin() {
    pad_ok(PadEvent::Stab);
}

#[test]
fn pad_sixty_percent_does_not_spin() {
    pad_ok(PadEvent::Sixty);
}

#[test]
fn pad_abrupt_lift_does_not_spin() {
    pad_ok(PadEvent::Lift);
}

#[test]
fn pad_sustained_full_throttle_still_power_oversteers() {
    // The slide now builds over ~1.5 s from 5° to 30° (was 20° in 1.5 s before the
    // progressive LSD); at 40 km/h 1.5 s of full pedal gives ~11°, at 50 km/h ~10°.
    let r = pad_run(&CarFile::of_the_repository("scheggia").params(), 40.0, PadEvent::Full);
    assert!(r.peak_beta > 10.0, "1.5 s full throttle at the limit in 2nd: only {:.1} deg", r.peak_beta);
}

#[test]
fn slide_recovers_hands_off_and_with_opposite_lock() {
    let p = CarFile::of_the_repository("scheggia").params();
    let (hands_off, _) = slide_recovery(&p, 0.0);
    assert!(hands_off.is_some_and(|t| t < 1.5), "hands-off recovery {hands_off:?}");
    let (opp, _) = slide_recovery(&p, 1.0);
    assert!(opp.is_some_and(|t| t < 0.6), "opposite-lock recovery {opp:?}");
}

#[test]
fn apply_params_mid_corner_is_continuous() {
    let (mut car, steer) = steady_circle(2, 15.0, 0.6);
    let c = Controls { steer, throttle: car.telemetry().throttle_actual, ..Default::default() };
    let check = |car: &mut Car, p: CarParams, what: &str| {
        car.step(DT, &c);
        let (v0, r0, t0) = (car.telemetry().speed, car.telemetry().yaw_rate, car.time());
        car.apply_params(p).unwrap_or_else(|e| panic!("{what}: {e}"));
        assert_eq!(car.time(), t0);
        car.step(DT, &c);
        let (v1, r1) = (car.telemetry().speed, car.telemetry().yaw_rate);
        assert!((v1 - v0).abs() < 0.01 && (r1 - r0).abs() < 0.005, "{what}: speed {v0}->{v1}, yaw {r0}->{r1}");
        for _ in 0..500 {
            car.step(DT, &c);
            assert!(finite(car));
        }
        assert!((car.telemetry().yaw_rate - r0).abs() < 0.1, "{what}: yaw rate drifted to {}", car.telemetry().yaw_rate);
    };
    // Per-step parameter (cheap swap): front anti-roll bar.
    let mut p = car.params().clone();
    p.front_arb *= 0.5;
    check(&mut car, p, "ARB");
    // Geometry/spring change (rebuild): rear camber and rear spring rate.
    let mut p = car.params().clone();
    p.rear.static_camber_deg = -1.0;
    p.rear_coilover.rate = 24_000.0;
    check(&mut car, p, "rear camber + spring");
    // Invalid parameters are rejected and leave the car untouched.
    let before = *car.state();
    let mut p = car.params().clone();
    p.front_arb = f64::NAN;
    assert!(car.apply_params(p).is_err());
    assert_eq!(*car.state(), before);
}

/// Measurement behind the gamepad's stick limit (`m7-app`, `shaping::StickLaw`):
/// constant speed, steer ramped to 10 deg in 25 s; prints the road-wheel angle at which the
/// 0.5 s-filtered lateral acceleration peaks and how far that is past the kinematic angle.
/// Run with `cargo test --release -p m7-physics --test vehicle steer_angle -- --ignored --nocapture`.
#[test]
#[ignore]
fn steer_angle_at_the_grip_peak() {
    for kmh in [60.0, 80.0, 100.0, 130.0, 160.0, 190.0] {
        let mut car = car();
        let lock = car.info().full_lock_deg.abs();
        drive_to(&mut car, kmh);
        let v0: f64 = kmh / 3.6;
        let mut v_prev = car.velocity();
        let (mut filt, mut best, mut at, mut t_now) = (0.0f64, 0.0f64, 0.0f64, 0.0f64);
        let top = 10.0 / lock;
        hold_speed(&mut car, v0, 25.0, |t| -(t / 25.0) * top, |c, _| {
            t_now += DT;
            let v = c.velocity();
            filt += (lateral_accel(v_prev, v, DT) - filt) * DT / 0.5;
            v_prev = v;
            if filt > best {
                best = filt;
                at = (t_now / 25.0) * 10.0;
            }
        });
        let kin = (2.225 * best / (v0 * v0)).atan().to_degrees();
        println!(
            "{kmh:.0} km/h: peak {:.2} g at {at:.1} deg, {:.1} deg past the kinematic {kin:.1}",
            best / 9.81,
            at - kin
        );
        assert!((0.9..=1.35).contains(&(best / 9.81)) && at - kin > 2.0 && at - kin < 8.0);
    }
}

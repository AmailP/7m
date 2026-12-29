//! Closed-loop drivability targets with the human-like wheel driver
//! (tests/common/handling.rs). Left turns from ~0.95 g steady cornering in 2nd
//! (55 km/h, R 25 m) unless noted; the pedal goes to full in ~0.2 s.
mod common;

use common::clumsy::*;
use common::handling::*;
use m7_physics::CarFile;

fn c2() -> Case {
    Case { eng: Eng::L20, gear: 2, kmh: 55.0, radius: 25.0 }
}

#[test]
fn full_throttle_in_second_starts_a_slide_at_parking_lot_speed() {
    // (b) 1.0 g steady corner, throttle step to full, hands fixed: body slip must pass
    // 30° at 35 and 40 km/h and 15° at 45 km/h (2.0 l). With the progressive LSD and the
    // realistic engine inertia it no longer drifts on power from 0.95 g at 55 km/h in
    // 2nd or in 1st at 35 km/h R10 (the inside rear spins up instead).
    let p = CarFile::of_the_repository("scheggia").params();
    let d = Clumsy::default();
    for (kmh, min) in [(35.0, 30.0), (40.0, 30.0), (45.0, 15.0)] {
        let o = corner(&p, Eng::L20, 2, kmh, 1.0, 3.0, &d, true, 3.5);
        println!("{kmh} km/h: {}", row("fixed", &o));
        assert!(o.ok && o.max_abs() > min, "{kmh} km/h: no slide on power ({:.1}°)", o.max_abs());
    }
}

#[test]
fn clumsy_driver_slides_develop_slowly_and_are_recovered() {
    // The clumsy wheel driver (tests/common/clumsy.rs): 2nd gear, 1.0 g, throttle step held
    // 1.0 s, countersteer at 0.5 lock/s starting 0.35 s after the slip passes 5°.
    // Every 30–50 km/h slide is recovered, at least three stay below 35°, and wherever
    // the slip passes 30° it took at least 1.2 s from 5°. Hands fixed and flat for 3 s
    // the slip still takes at least 1.2 s from 5° to 30°.
    let p = CarFile::of_the_repository("scheggia").params();
    let d = Clumsy::default();
    let mut caught = 0;
    for &kmh in &SPEEDS {
        let o = corner(&p, Eng::L20, 2, kmh, 1.0, 1.0, &d, false, 5.0);
        let f = corner(&p, Eng::L20, 2, kmh, 1.0, 3.0, &d, true, 3.5);
        println!("{kmh} km/h: {} | {}", row("clumsy", &o), row("fixed", &f));
        assert!(o.ok && o.recovered(), "{kmh} km/h: clumsy driver lost it (peak {:.1}°)", o.max_abs());
        assert!(o.prog() >= 1.2 && f.prog() >= 1.2, "{kmh} km/h: 5→30° in {:.2} / {:.2} s", o.prog(), f.prog());
        caught += o.caught() as usize;
    }
    assert!(caught >= 3, "only {caught} of 5 caught below 35°");
}

#[test]
fn shift_and_launch_abuse_and_the_small_engine_stay_civil() {
    // Wheelspin launch in 1st, upshift at the limiter, turn-in at 0.3 lock: caught.
    // The 1.6 l in 2nd at 1.0 g with the clumsy driver never spins.
    let p = CarFile::of_the_repository("scheggia").params();
    let d = Clumsy::default();
    let l = launch(&p, Eng::L20, &d);
    println!("{}", row("launch", &l));
    assert!(l.ok && l.caught(), "launch: peak {:.1}°", l.max_abs());
    for &kmh in &SPEEDS {
        let o = corner(&p, Eng::L16, 2, kmh, 1.0, 1.0, &d, false, 5.0);
        println!("1.6 {kmh} km/h: {}", row("clumsy", &o));
        assert!(o.ok && !o.spun && o.max_abs() < 20.0, "1.6 {kmh} km/h: peak {:.1}°", o.max_abs());
    }
}

#[test]
fn power_oversteer_develops_progressively_in_second() {
    // (c) Time from 5° to 30° body slip with the throttle held flat and hands fixed: at
    // least 0.9 s (or the slide settles below 30°), and bounded yaw acceleration.
    let p = CarFile::of_the_repository("scheggia").params();
    let e = throttle_event(&p, &c2(), 1.0, Hold::Fixed, 3.5);
    println!("{e:?} prog {:.2}", e.prog());
    assert!(e.prog() >= 0.9, "5→30° in {:.2} s", e.prog());
    assert!(e.peak_yaw_acc < 2.5, "peak yaw acceleration {:.2} rad/s²", e.peak_yaw_acc);
}

#[test]
fn power_slide_is_catchable_by_a_human() {
    // (d) Countersteer towards the front-axle velocity + lift to 30 %, with 0.25 s and
    // 0.15 s reactions: caught below 35°. With the throttle kept flat 0.5 s after the
    // onset (clumsy) it may go further but must not spin.
    let p = CarFile::of_the_repository("scheggia").params();
    for (name, d, max) in [("normal", Driver::normal(), 35.0), ("ffb", Driver::ffb(), 35.0), ("clumsy", Driver::clumsy(), 80.0)] {
        let e = throttle_event(&p, &c2(), 1.0, Hold::Driver(d), 4.0);
        println!("{name}: peak {:.1}° final {:.1}° spun {}", e.peak_beta, e.final_beta, e.spun);
        assert!(e.ok && !e.spun && e.peak_beta < max, "{name}: peak {:.1}°", e.peak_beta);
        assert!(e.final_beta.abs() < 12.0, "{name}: not recovered ({:.1}°)", e.final_beta);
    }
}

#[test]
fn lift_off_tucks_in_mildly_and_recovers() {
    // (f) Lift at ~0.95 g, hands fixed.
    let p = CarFile::of_the_repository("scheggia").params();
    let e = throttle_event(&p, &c2(), 0.0, Hold::Fixed, 3.0);
    println!("{e:?}");
    assert!(e.peak_beta - e.steady_beta < 7.0 && !e.spun);
    assert!(e.final_beta.abs() < 6.0);
}

#[test]
fn balance_is_mild_understeer() {
    // (a) Front minus rear slip angle on a 30 m circle in 3rd.
    let b = balance(&CarFile::of_the_repository("scheggia").params(), 3, 30.0);
    println!("{b:?}");
    assert!(b.d10 > 0.0 && b.d10 < 2.5, "Δα at 1.0 g {:.2}", b.d10);
    assert!(b.lim_g > 1.05, "limit {:.3} g", b.lim_g);
}

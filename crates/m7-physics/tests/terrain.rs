//! Tyre/road contact on 3D terrain: kerbs, platforms, drops, speed bumps.
mod common;

use common::*;
use m7_physics::nalgebra::Vector3;
use m7_physics::{BumpProfile, Car, Composite, Controls, Edge, Feature, Terrain};
use std::sync::Arc;

/// A full-width obstacle across the road with its near face `ahead` m in front of the
/// front contact patches.
fn across(car: &Car, ahead: f64, depth: f64, height: f64, edge: Edge) -> Feature {
    let x0 = car.telemetry().wheels[0].contact.x + ahead;
    Feature::Block { x: x0 + depth / 2.0, z: 0.0, half_x: depth / 2.0, half_z: 3.0, yaw: 0.0, height, edge }
}

fn face(car: &Car, ahead: f64) -> f64 {
    car.telemetry().wheels[0].contact.x + ahead
}

#[derive(Debug, Default)]
struct Strike {
    peak_fz_front: f64,
    peak_fz_rear: f64,
    /// Peak |vertical acceleration of the sprung CG| minus g removed [m/s²].
    peak_az: f64,
    peak_under: f64,
    max_travel: f64,
    min_travel: f64,
    peak_pitch_deg: f64,
    final_speed: f64,
    /// Lowest speed after the first 0.3 s [km/h].
    min_speed: f64,
    front_climbed: bool,
    rear_climbed: bool,
    finite: bool,
}

/// Approach `feat` at `kmh` holding speed with a PI throttle (capped at `max_thr`), for `dur` s.
/// An axle has "climbed" once its wheel centres are 50 mm past world x = `face` with the
/// hub raised by more than half the feature height.
fn strike(feat: Feature, face: f64, kmh: f64, dur: f64, max_thr: f64) -> Strike {
    let mut car = car();
    let t: Arc<dyn Terrain> = Arc::new(Composite::new(0.0, &[feat]));
    car.set_terrain(t.clone());
    car.set_motion(Vector3::new(kmh / 3.6, 0.0, 0.0), Vector3::zeros());
    let mut s = Strike { finite: true, min_speed: f64::INFINITY, min_travel: f64::INFINITY, max_travel: f64::NEG_INFINITY, ..Default::default() };
    let v_set = kmh / 3.6;
    let mut ie = 0.0;
    let mut vy0 = car.velocity().y;
    let hub0: Vec<f64> = (0..4).map(|w| car.wheel_pose(w).translation.vector.y).collect();
    let mut time = 0.0;
    while time < dur {
        let e = v_set - car.telemetry().speed;
        ie += e * DT;
        let thr = (0.15 + 0.5 * e + 0.5 * ie).clamp(0.0, max_thr);
        car.step(DT, &Controls { throttle: thr, ..Default::default() });
        time += DT;
        let tl = car.telemetry();
        let vy = car.velocity().y;
        // Skip the first 50 ms (initial settling of the set_motion state).
        if time > 0.3 {
            s.min_speed = s.min_speed.min(tl.speed * 3.6);
        }
        if time > 0.05 {
            s.peak_az = s.peak_az.max(((vy - vy0) / DT).abs());
        }
        vy0 = vy;
        for (w, wt) in tl.wheels.iter().enumerate() {
            if w < 2 {
                s.peak_fz_front = s.peak_fz_front.max(wt.fz);
            } else {
                s.peak_fz_rear = s.peak_fz_rear.max(wt.fz);
            }
            s.max_travel = s.max_travel.max(wt.travel);
            s.min_travel = s.min_travel.min(wt.travel);
            s.finite &= wt.fz.is_finite() && wt.travel.is_finite();
        }
        let q = car.chassis_pose().rotation;
        let fwd = q * Vector3::x();
        s.peak_pitch_deg = s.peak_pitch_deg.max(fwd.y.asin().to_degrees().abs());
        s.peak_under = s.peak_under.max(tl.underbody_force);
        for (w, flag) in [(0, &mut s.front_climbed), (2, &mut s.rear_climbed)] {
            let c = car.wheel_pose(w).translation.vector;
            *flag |= c.x > face + 0.05 && c.y > hub0[w] + 0.5 * height_of(&feat);
        }
        s.finite &= car.velocity().iter().all(|v| v.is_finite());
        if !s.finite {
            break;
        }
    }
    s.final_speed = car.telemetry().speed * 3.6;
    s
}

fn height_of(f: &Feature) -> f64 {
    match *f {
        Feature::Block { height, .. } | Feature::Bump { height, .. } | Feature::Ramp { height, .. } => height,
    }
}

#[test]
fn flat_terrain_composite_matches_default_ground() {
    // A Composite whose features are far away must give the same static state as the
    // default flat ground (the enveloping model reduces to the radial spring on flat).
    let mut a = car();
    let mut b = car();
    b.set_terrain(Arc::new(Composite::new(
        0.0,
        &[Feature::Block { x: 50.0, z: 0.0, half_x: 1.0, half_z: 1.0, yaw: 0.3, height: 0.1, edge: Edge::Square { width: 0.012 } }],
    )));
    for _ in 0..500 {
        a.step(DT, &Default::default());
        b.step(DT, &Default::default());
    }
    for w in 0..4 {
        let (fa, fb) = (a.telemetry().wheels[w].fz, b.telemetry().wheels[w].fz);
        assert!((fa - fb).abs() < 1e-6 * fa, "wheel {w}: {fa} vs {fb}");
        let n = b.telemetry().wheels[w].normal;
        assert!((n - Vector3::y()).norm() < 1e-9);
    }
    // Ray-cast (non-flat-region) path on a level surface: force a query region that is
    // not flat by putting a feature right under the car but with zero height.
    let mut c = car();
    let rest = a.telemetry().wheels.map(|w| w.fz);
    c.set_terrain(Arc::new(Composite::new(
        0.0,
        &[Feature::Block { x: 0.0, z: 0.0, half_x: 5.0, half_z: 5.0, yaw: 0.0, height: 0.0, edge: Edge::Square { width: 0.012 } }],
    )));
    for _ in 0..500 {
        c.step(DT, &Default::default());
    }
    for w in 0..4 {
        let fc = c.telemetry().wheels[w].fz;
        assert!((fc - rest[w]).abs() < 0.01 * rest[w], "ray path wheel {w}: {fc} vs {}", rest[w]);
    }
}

#[test]
fn chamfered_50mm_kerb_is_climbed_at_10_and_30() {
    for kmh in [10.0, 30.0] {
        let probe = car();
        let k = across(&probe, 1.0, 1.0, 0.05, Edge::Chamfer { width: 0.05 });
        let s = strike(k, face(&probe, 1.0), kmh, 1.0 + 4.0 / (kmh / 3.6), 1.0);
        println!("50 mm chamfer at {kmh}: {s:?}");
        assert!(s.finite);
        assert!(s.front_climbed && s.rear_climbed, "did not climb");
        assert!(s.final_speed > 0.5 * kmh, "car stopped: {}", s.final_speed);
        // A 45° 50 mm chamfer: peak wheel load a few times static (static ~1.3–1.8 kN).
        assert!(s.peak_fz_front < 9000.0 && s.peak_fz_rear < 11000.0, "{s:?}");
        assert!(s.peak_az < 60.0, "chassis vertical acceleration {} m/s²", s.peak_az);
        assert!(s.peak_under < 1.0, "should not touch the underbody: {}", s.peak_under);
    }
}

#[test]
fn square_120mm_kerb_struggles_at_5_and_is_hit_hard_at_20() {
    // A 120 mm square kerb is ~45 % of the 270 mm tyre radius. The contact force acts from
    // the kerb arris towards the hub, at asin((r-h)/r) ≈ 34° above the horizontal, so to
    // lift a wheel quasi-statically the horizontal push must be ~1.5 × its load (cot 34°):
    // ~2 kN per front wheel, ~4 kN for the axle, which at walking pace must come from the
    // rear tyres (traction ≈ μ 1.35 × 3.4 kN ≈ 4.6 kN) at well over half throttle in first.
    // Below that, momentum decides: at 5 km/h the car has ½ m v² ≈ 0.6 kJ, enough to lift
    // the front axle (≈ 2.8 kN × 0.12 m ≈ 0.34 kJ) but, after the impact losses, not the
    // rear axle as well; a driven rear wheel then has to climb on its own traction.
    // Once up, the ~100 mm frame/sump clearance means the underbody drags over the kerb.
    let probe = car();
    let k = across(&probe, 0.5, 3.5, 0.12, Edge::Square { width: 0.012 });
    let f = face(&probe, 0.5);
    let crawl = strike(k, f, 3.0, 6.0, 0.15);
    println!("120 mm square at 3, light throttle: {crawl:?}");
    assert!(crawl.finite);
    assert!(!crawl.front_climbed && crawl.final_speed.abs() < 1.0, "a crawling car should be stopped: {crawl:?}");
    let coast = strike(k, f, 5.0, 6.0, 0.0);
    println!("120 mm square at 5, coasting: {coast:?}");
    assert!(coast.finite);
    assert!(coast.front_climbed && !coast.rear_climbed, "front climbs on momentum, rear stalls: {coast:?}");
    let push = strike(k, f, 5.0, 6.0, 0.3);
    println!("120 mm square at 5, with throttle: {push:?}");
    assert!(push.finite);
    assert!(push.front_climbed && push.rear_climbed, "with throttle the car gets up: {push:?}");
    assert!(push.min_speed < 3.0, "should be a struggle (speed dip): {push:?}");
    assert!(push.peak_under > 500.0, "the frame must scrape a 120 mm kerb: {push:?}");
    let fast = strike(k, f, 20.0, 2.0, 1.0);
    println!("120 mm square at 20: {fast:?}");
    assert!(fast.finite);
    assert!(fast.front_climbed && fast.rear_climbed, "at 20 km/h the car climbs");
    // Big hit: several times static load, heavy chassis acceleration (but finite).
    assert!(fast.peak_fz_front > 6000.0 && fast.peak_fz_front < 40000.0, "{fast:?}");
    assert!(fast.peak_az > 15.0 && fast.peak_az < 300.0, "{fast:?}");
}

#[test]
fn block_between_the_wheels_beaches_the_car() {
    // A 150 mm block, narrower than the track, straddled between the wheels: the tyres
    // pass either side, the frame (≈100 mm ground clearance) runs onto it. Approached at
    // 10 km/h the car must ground (underbody force) and not pass through the block.
    let probe = car();
    let x0 = probe.telemetry().wheels[0].contact.x + 1.0;
    let blk = Feature::Block { x: x0 + 1.5, z: 0.0, half_x: 1.5, half_z: 0.35, yaw: 0.0, height: 0.15, edge: Edge::Chamfer { width: 0.02 } };
    let mut car = car();
    let t = Arc::new(Composite::new(0.0, &[blk]));
    car.set_terrain(t.clone());
    car.set_motion(Vector3::new(10.0 / 3.6, 0.0, 0.0), Vector3::zeros());
    let mut peak = 0.0f64;
    let mut worst = f64::INFINITY;
    let mut nodes = Vec::new();
    for _ in 0..4000 {
        car.step(DT, &Controls { throttle: 0.2, ..Default::default() });
        peak = peak.max(car.telemetry().underbody_force);
        car.deformed_nodes(1.0, &mut nodes);
        let pose = car.chassis_pose();
        for p in nodes.iter().map(|p| pose * p) {
            let h = t.height(p.x, p.z);
            if h > 0.05 {
                worst = worst.min(p.y - h);
            }
        }
        assert!(car.velocity().iter().all(|v| v.is_finite()));
    }
    println!("beach: peak underbody {peak:.0} N, worst node clearance over block {:.3} m, speed {:.2} km/h", worst, car.telemetry().speed * 3.6);
    assert!(peak > 500.0, "underbody never touched: {peak}");
    // Frame tube centrelines may sink a few mm into the block (penalty contact, tube radius).
    assert!(worst > -0.03, "frame tunnelled into the block: {worst}");
}

#[test]
fn one_side_on_a_platform_rolls_consistently() {
    // Left wheels on a 100 mm platform. Static roll ≈ atan(0.1/track) of the axle lines
    // minus what the suspension absorbs; the wheel load shift must come from roll
    // stiffness only (diagonal and side totals stay ~ static, no wheel unloaded).
    let probe = car();
    let tl = probe.telemetry();
    let track_f = tl.wheels[1].contact.z - tl.wheels[0].contact.z;
    let zl = 0.5 * (tl.wheels[0].contact.z + tl.wheels[2].contact.z);
    let plat = Feature::Block { x: 0.0, z: zl, half_x: 5.0, half_z: 0.5, yaw: 0.0, height: 0.1, edge: Edge::Chamfer { width: 0.1 } };
    let mut car = car();
    car.set_terrain(Arc::new(Composite::new(0.0, &[plat])));
    car.reset(Vector3::new(0.0, 0.12, 0.0), 0.0);
    for _ in 0..4000 {
        car.step(DT, &Controls { brake: 0.3, ..Default::default() });
    }
    let tl = car.telemetry();
    let q = car.chassis_pose().rotation;
    // Positive = right side down (left wheels are on the platform).
    let roll = -(q * Vector3::z()).y.asin().to_degrees();
    let fz: Vec<f64> = tl.wheels.iter().map(|w| w.fz).collect();
    let sum: f64 = fz.iter().sum();
    let geo = (0.1 / track_f).atan().to_degrees();
    println!("platform: roll {roll:.2}° (ground slope {geo:.2}°), loads {fz:.0?}, sum {sum:.0}");
    for w in 0..4 {
        let n = tl.wheels[w].normal;
        assert!((n - Vector3::y()).norm() < 1e-6, "wheel {w} should be on a flat part: {n:?}");
    }
    assert!((sum - 6275.0).abs() < 30.0);
    // Chassis rolls towards the low (right) side by roughly the ground slope.
    assert!(roll > 0.6 * geo && roll < 1.2 * geo, "roll {roll} vs {geo}");
    for &f in &fz {
        assert!(f > 600.0, "a wheel nearly unloaded: {fz:?}");
    }
    // Loads stay within the static values ± what the roll stiffness transfers.
    let rest = probe.telemetry().wheels.map(|w| w.fz);
    for w in 0..4 {
        assert!((fz[w] - rest[w]).abs() < 600.0, "wheel {w}: {} vs {}", fz[w], rest[w]);
    }
}

#[test]
fn dropping_off_a_120mm_kerb_settles() {
    // Start with the whole car on a 120 mm plateau and roll off its square edge.
    let probe = car();
    let front = probe.telemetry().wheels[0].contact.x;
    let edge = front + 1.0;
    let plat = Feature::Block { x: edge - 5.0, z: 0.0, half_x: 5.0, half_z: 3.0, yaw: 0.0, height: 0.12, edge: Edge::Square { width: 0.012 } };
    let mut car = car();
    let t = Arc::new(Composite::new(0.0, &[plat]));
    car.set_terrain(t);
    car.reset(Vector3::new(0.0, 0.0, 0.0), 0.0);
    for _ in 0..300 {
        car.step(DT, &Default::default());
    }
    car.set_motion(Vector3::new(15.0 / 3.6, 0.0, 0.0), Vector3::zeros());
    let mut peak = 0.0f64;
    let mut droop = f64::INFINITY;
    for _ in 0..5000 {
        car.step(DT, &Controls { throttle: 0.1, ..Default::default() });
        let tl = car.telemetry();
        for w in tl.wheels.iter() {
            peak = peak.max(w.fz);
            droop = droop.min(w.travel);
        }
        assert!(car.velocity().iter().all(|v| v.is_finite()));
    }
    let tl = car.telemetry();
    println!("drop: peak fz {peak:.0} N, min travel {:.3} m, final loads {:.0?}, under {:.0}", droop, tl.wheels.map(|w| w.fz), tl.underbody_force);
    assert!(tl.wheels.iter().all(|w| w.contact.x > edge + 0.2), "car should be off the plateau");
    assert!(peak < 25000.0, "{peak}");
    assert!(car.angular_velocity().norm() < 0.1, "not settled: {:?}", car.angular_velocity());
    assert!(tl.wheels.iter().all(|w| w.fz > 900.0 && w.fz < 2300.0));
}

#[test]
fn speed_bump_60mm_at_30() {
    let probe = car();
    let x = probe.telemetry().wheels[0].contact.x + 3.0;
    let bump = Feature::Bump { x, z: 0.0, half_x: 0.45, half_z: 3.0, yaw: 0.0, height: 0.06, profile: BumpProfile::Sine, side: 0.2 };
    let s = strike(bump, x, 30.0, 1.5, 1.0);
    println!("60 mm bump at 30: {s:?}");
    assert!(s.finite);
    // Travel: a 60 mm, 0.9 m bump at 8.3 m/s is a ~9 Hz input, above wheel hop; expect
    // tens of mm of bump travel, not the full 60 mm and not bottoming hard.
    assert!(s.max_travel > 0.015 && s.max_travel < 0.07, "{s:?}");
    assert!(s.peak_pitch_deg > 0.3 && s.peak_pitch_deg < 5.0, "{s:?}");
    assert!(s.peak_under < 1.0);
    assert!(s.final_speed > 20.0);
}


//! Prints the model's validation numbers and performance.
//! Run: `cargo run -p m7-physics --release --example report`

#[path = "../tests/common/mod.rs"]
mod common;

use common::*;
use m7_physics::nalgebra::Vector3;
use m7_physics::{Car, CarFile, Composite, Controls, Edge, Feature};
use std::sync::Arc;
use std::time::Instant;

fn main() {
    let t0 = Instant::now();
    let car = car();
    let build = t0.elapsed();
    let i = car.info().clone();

    println!("== Frame ==");
    println!("nodes {}, steel tubes {}, elements incl. panel braces {}", i.frame_nodes, i.frame_tubes, i.frame_elements);
    println!("bare frame (steel tubes) {:.1} kg, aluminium panels {:.1} kg", i.frame_tube_mass, i.frame_panel_mass);
    println!("rigid-body modes {}", i.rigid_modes);
    println!("torsional stiffness between axle planes {:.0} Nm/deg", i.torsional_stiffness);
    let f: Vec<String> = i.elastic_freqs_hz.iter().take(10).map(|f| format!("{f:.1}")).collect();
    println!("free-free elastic modes [Hz]: {}", f.join(", "));
    let r: Vec<String> = i.retained_freqs_hz.iter().map(|f| format!("{f:.1}")).collect();
    println!("retained modes [Hz]: {}", r.join(", "));

    println!("\n== Mass properties ==");
    println!("total {:.1} kg (sprung {:.1}, unsprung {:.1})", i.total_mass, i.sprung_mass, i.unsprung_mass);
    let c = i.sprung_cg;
    println!("sprung CG (x, y, z) = ({:.3}, {:.3}, {:.3}) m", c.x, c.y, c.z);
    let c = i.cg;
    println!("whole-car CG (x, y, z) = ({:.3}, {:.3}, {:.3}) m", c.x, c.y, c.z);
    let m = i.sprung_inertia;
    println!("sprung inertia about CG [kg m²]:");
    for r in 0..3 {
        println!("  [{:8.1} {:8.1} {:8.1}]", m[(r, 0)], m[(r, 1)], m[(r, 2)]);
    }

    println!("\n== Suspension ==");
    println!("motion ratios FL {:.3} FR {:.3} rear heave {:.3}", i.motion_ratio[0], i.motion_ratio[1], i.motion_ratio[2]);
    println!("wheel rates F {:.0} R {:.0} N/m; ride frequencies F {:.2} Hz, R {:.2} Hz", i.wheel_rate[0], i.wheel_rate[1], i.ride_freq_hz[0], i.ride_freq_hz[1]);
    println!(
        "front toe-in at -30/0/+30 mm: {:.3}/{:.3}/{:.3} deg; camber {:.2}/{:.2}/{:.2} deg; full lock {:.1} deg",
        i.front_toe_deg[0], i.front_toe_deg[1], i.front_toe_deg[2], i.front_camber_deg[0], i.front_camber_deg[1], i.front_camber_deg[2], i.full_lock_deg
    );

    println!("\n== Static (settled) ==");
    let tl = car.telemetry();
    let fz: Vec<f64> = tl.wheels.iter().map(|w| w.fz).collect();
    let sum: f64 = fz.iter().sum();
    println!("wheel loads FL {:.0} FR {:.0} RL {:.0} RR {:.0} N (sum {:.0} N, m g {:.0} N)", fz[0], fz[1], fz[2], fz[3], sum, i.total_mass * 9.81);
    println!("rear weight {:.1} %, left {:.1} %, cross (FL+RR) {:.1} %", 100.0 * (fz[2] + fz[3]) / sum, 100.0 * (fz[0] + fz[2]) / sum, 100.0 * (fz[0] + fz[3]) / sum);
    println!("ride height of chassis origin {:.4} m, frame twist {:.3} deg", car.chassis_pose().translation.y, tl.frame_twist_deg);
    println!("build + settle time {:.0} ms", build.as_secs_f64() * 1e3);

    println!("\n== Performance ==");
    let mut c0 = car_clone();
    let t = accelerate(&mut c0, 15.0, |c, _| c.telemetry().speed * 3.6 >= 100.0);
    println!("0-100 km/h: {:.2} s", t.unwrap_or(f64::NAN));

    let mut best = f64::MAX;
    let mut best_pedal = 0.0;
    for pedal in [0.45, 0.5, 0.55, 0.6, 1.0] {
        let mut c1 = car_clone();
        drive_to(&mut c1, 100.0);
        let v0 = c1.telemetry().speed;
        let p0 = c1.cg_position();
        let mut t = 0.0;
        while c1.telemetry().speed > 0.05 && t < 10.0 {
            c1.step(DT, &Controls { brake: (t / 0.15f64).min(1.0) * pedal, clutch: 1.0, ..Default::default() });
            t += DT;
        }
        let d = (c1.cg_position() - p0).norm() * (100.0 / 3.6 / v0).powi(2);
        if pedal == 1.0 {
            println!("100-0 km/h with locked wheels (full pedal): {d:.1} m");
        }
        if d < best {
            best = d;
            best_pedal = pedal;
        }
    }
    println!("100-0 km/h best: {best:.1} m (pedal {best_pedal})");

    let mut c2 = car_clone();
    drive_to(&mut c2, 72.0);
    let mut v_prev = c2.velocity();
    let mut filt = 0.0;
    let mut g: f64 = 0.0;
    hold_speed(&mut c2, 20.0, 18.0, |t| -(t / 30.0) * 0.8, |c, _| {
        let v = c.velocity();
        filt += (lateral_accel(v_prev, v, DT) - filt) * DT / 0.5;
        v_prev = v;
        g = g.max(filt);
    });
    println!("steady-state lateral grip (20 m/s, slow steer ramp): {:.3} g", g / 9.81);

    let mut c3 = car_clone();
    let mut vmax: f64 = 0.0;
    accelerate(&mut c3, 70.0, |c, _| {
        vmax = vmax.max(c.telemetry().speed);
        false
    });
    println!("top speed: {:.1} km/h", vmax * 3.6);

    let mut c4 = car_clone();
    let ctl = Controls { throttle: 0.6, steer: 0.15, ..Default::default() };
    let n = 30_000;
    let t = Instant::now();
    for _ in 0..n {
        c4.step(DT, &ctl);
    }
    let sps = n as f64 / t.elapsed().as_secs_f64();
    println!("\nphysics steps per wall-clock second: {:.0} ({:.0}x real time at 1 kHz)", sps, sps / 1000.0);

    kerb_strike();

    println!("\n== Handling (closed-loop human-like driver, tests/common/handling.rs) ==");
    let t = Instant::now();
    common::handling::print_metrics(&common::handling::metrics(&CarFile::of_the_repository("scheggia").params()));
    println!("({:.1} s)", t.elapsed().as_secs_f64());
}

/// Full-width kerbs hit square-on at 20 km/h (part throttle holding speed).
fn kerb_strike() {
    println!("\n== Kerb strike (20 km/h, full-width kerb) ==");
    let static_fz = car_clone().telemetry().wheels.map(|w| w.fz);
    println!("static wheel loads front {:.0} N, rear {:.0} N", static_fz[0], static_fz[2]);
    for (name, h, edge) in [
        ("50 mm square", 0.05, Edge::Square { width: 0.012 }),
        ("50 mm chamfer 50 mm", 0.05, Edge::Chamfer { width: 0.05 }),
        ("100 mm square", 0.10, Edge::Square { width: 0.012 }),
        ("100 mm chamfer 100 mm", 0.10, Edge::Chamfer { width: 0.10 }),
    ] {
        let mut c = car_clone();
        let x0 = c.telemetry().wheels[0].contact.x + 1.0;
        let k = Feature::Block { x: x0 + 2.5, z: 0.0, half_x: 2.5, half_z: 3.0, yaw: 0.0, height: h, edge };
        c.set_terrain(Arc::new(Composite::new(0.0, &[k])));
        c.set_motion(Vector3::new(20.0 / 3.6, 0.0, 0.0), Vector3::zeros());
        let (mut ff, mut fr, mut fx, mut az, mut under, mut bump, mut droop) = (0.0f64, 0.0f64, 0.0f64, 0.0f64, 0.0f64, 0.0f64, 0.0f64);
        let mut vy0 = c.velocity().y;
        let t = Instant::now();
        let n = 2000;
        for i in 0..n {
            let e = 20.0 / 3.6 - c.telemetry().speed;
            c.step(DT, &Controls { throttle: (0.15 + 0.5 * e).clamp(0.0, 1.0), ..Default::default() });
            let tl = c.telemetry();
            ff = ff.max(tl.wheels[0].fz.max(tl.wheels[1].fz));
            fr = fr.max(tl.wheels[2].fz.max(tl.wheels[3].fz));
            for w in &tl.wheels[..2] {
                // Horizontal (world x) resistance from the tilted contact force.
                fx = fx.max(-(w.fx * w.normal.y + w.fz * w.normal.x));
            }
            under = under.max(tl.underbody_force);
            for w in tl.wheels.iter() {
                bump = bump.max(w.travel);
                droop = droop.min(w.travel);
            }
            let vy = c.velocity().y;
            if i > 50 {
                az = az.max(((vy - vy0) / DT).abs());
            }
            vy0 = vy;
        }
        let sps = n as f64 / t.elapsed().as_secs_f64();
        println!(
            "{name:22}: peak Fz front {ff:5.0} N ({:.1}x), rear {fr:5.0} N ({:.1}x), peak front horizontal kick {fx:5.0} N, CG vert accel {az:5.1} m/s², travel +{:.0}/{:.0} mm, underbody {under:.0} N, end {:.1} km/h, {sps:.0} steps/s",
            ff / static_fz[1].max(static_fz[0]),
            fr / static_fz[3].max(static_fz[2]),
            bump * 1e3,
            droop * 1e3,
            c.telemetry().speed * 3.6
        );
    }
}

fn car_clone() -> Car {
    Car::new(CarFile::of_the_repository("scheggia").params())
}

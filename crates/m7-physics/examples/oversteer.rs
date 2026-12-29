//! Oversteer / wheelspin diagnosis: tyre curves, pedal→torque→thrust vs grip, and
//! whole-car manoeuvres with numbers.
//! Run: `cargo run -p m7-physics --release --example oversteer`

#[path = "../tests/common/mod.rs"]
mod common;

use common::*;
use m7_physics::engine::RPM_TO_RADS;
use m7_physics::nalgebra::Vector3;
use m7_physics::{Car, CarFile, CarParams, Controls};

fn main() {
    if std::env::args().nth(1).as_deref() == Some("align") {
        alignment();
        return;
    }
    if std::env::args().nth(1).as_deref() == Some("pad") {
        pad_suite();
        return;
    }
    let base = car();
    let tl = *base.telemetry();
    let fz: Vec<f64> = tl.wheels.iter().map(|w| w.fz).collect();
    let p = base.params().clone();
    tyres(&p, [0.5 * (fz[0] + fz[1]), 0.5 * (fz[2] + fz[3])]);
    engine(&p, &base);
    inertia(&base);
    understeer();
    circles();
    straight();
}

// ---------------------------------------------------------------------------------------
fn tyres(p: &CarParams, fz_static: [f64; 2]) {
    println!("=== (a) Tyre curves ===");
    println!("Reference (typical road/track-day radial): peak mu 1.1-1.25, mu(kappa=1)/peak 0.75-0.85,");
    println!("kappa at peak 0.08-0.15, alpha at peak 6-9 deg, Fy(30deg)/peak ~0.85-0.95,");
    println!("cornering stiffness coefficient ~0.25-0.4 /deg (i.e. 14-23 /rad).");
    for (name, t, fz0) in [("front 185", &p.tyre_front, fz_static[0]), ("rear 215", &p.tyre_rear, fz_static[1])] {
        for scale in [0.5, 1.0, 1.5] {
            let fz = fz0 * scale;
            let fx = |k: f64| t.steady(fz, k, 0.0, 0.0).fx;
            let fy = |a: f64| t.steady(fz, 0.0, a, 0.0).fy;
            let (kp, xp) = argmax(&fx, 1.0);
            let (ap, yp) = argmax(&fy, 0.6);
            println!(
                "{name} Fz {:5.0} N: Fx peak mu {:.3} @kappa {:.3}; mu@0.3 {:.3} @0.5 {:.3} @1.0 {:.3} ({:.0}% of peak)",
                fz, xp / fz, kp, fx(0.3) / fz, fx(0.5) / fz, fx(1.0) / fz, 100.0 * fx(1.0) / xp
            );
            let ca = t.cornering_stiffness(fz);
            println!(
                "    Fy peak mu {:.3} @alpha {:.1} deg; mu@15deg {:.3} @30deg {:.3}; C_alpha {:.0} N/deg = {:.3} /deg per unit load; C_kappa {:.1} Fz",
                yp / fz,
                ap.to_degrees(),
                fy(15f64.to_radians()) / fz,
                fy(30f64.to_radians()) / fz,
                ca.to_radians(),
                ca.to_radians() / fz,
                t.slip_stiffness(fz) / fz
            );
            if scale == 1.0 {
                for a_deg in [3.0, 6.0] {
                    let a = f64::to_radians(a_deg);
                    let pure = fy(a);
                    let keep: Vec<String> = [0.02, 0.05, 0.10, 0.20]
                        .iter()
                        .map(|&k| format!("k={k:.2}: {:.0}%", 100.0 * t.steady(fz, k, a, 0.0).fy / pure))
                        .collect();
                    println!("    combined, Fy kept at alpha {a_deg} deg: {}", keep.join(", "));
                }
                let need: Vec<String> = [0.25, 0.5, 0.75]
                    .iter()
                    .map(|&f| {
                        let k = solve(|k| fx(k) - f * xp, 0.0, kp);
                        format!("{:.0}%: kappa {:.4}", f * 100.0, k)
                    })
                    .collect();
                println!("    kappa for Fx fraction of peak: {}", need.join(", "));
            }
        }
    }
}

fn argmax(f: &dyn Fn(f64) -> f64, hi: f64) -> (f64, f64) {
    let mut best = (0.0, f64::MIN);
    for i in 1..=4000 {
        let s = hi * i as f64 / 4000.0;
        let v = f(s);
        if v > best.1 {
            best = (s, v);
        }
    }
    best
}

fn solve(f: impl Fn(f64) -> f64, mut lo: f64, mut hi: f64) -> f64 {
    for _ in 0..60 {
        let m = 0.5 * (lo + hi);
        if f(m) > 0.0 {
            hi = m;
        } else {
            lo = m;
        }
    }
    0.5 * (lo + hi)
}

// ---------------------------------------------------------------------------------------
fn engine(p: &CarParams, car: &Car) {
    println!("\n=== (b) Pedal -> crank torque [Nm] (steady manifold) ===");
    let e = &p.engine;
    let pedals = [0.0, 0.1, 0.2, 0.3, 0.5, 0.75, 1.0];
    println!("rpm    {}", pedals.iter().map(|p| format!("{:>6.0}%", p * 100.0)).collect::<Vec<_>>().join(""));
    let rpms = [2000.0, 3500.0, 5000.0, 6500.0];
    let torque = |rpm: f64, ped: f64| {
        let w = rpm * RPM_TO_RADS;
        e.torque(w, ped.max(e.idle_demand(w)), 1.0)
    };
    for &rpm in &rpms {
        println!("{rpm:5.0}  {}", pedals.iter().map(|&q| format!("{:7.1}", torque(rpm, q))).collect::<Vec<_>>().join(""));
    }
    let tl = car.telemetry();
    let fzr = tl.wheels[2].fz + tl.wheels[3].fz;
    let m = car.info().total_mass;
    let h = car.info().cg.y;
    let l = p.wheelbase;
    let re = p.tyre_rear.radius - 0.008 / 3.0;
    let mu = p.tyre_rear.mu_x(fzr / 2.0);
    let dl = &p.driveline;
    println!(
        "(d) LSD: preload {:.0} Nm, ramp {:.2} (locking = preload + ramp x input torque; torque bias ratio {:.2} above preload)",
        dl.lsd_preload, dl.lsd_ramp, (1.0 + dl.lsd_ramp) / (1.0 - dl.lsd_ramp)
    );
    println!("rear axle static Fz {fzr:.0} N, peak mu_x {mu:.3}, static grip {:.0} N", mu * fzr);
    println!("rear thrust [N] at the tyres vs dynamic rear grip (with longitudinal transfer), and the pedal that saturates:");
    for gear in 1..=3 {
        let dl = &p.driveline;
        let g = dl.overall_ratio(gear).unwrap();
        let eta = dl.efficiency(gear);
        for &rpm in &rpms {
            let thrust = |q: f64| torque(rpm, q) * g * eta / re;
            let grip = |th: f64| {
                let fz_dyn = fzr + m * (th / m) * h / l;
                p.tyre_rear.mu_x(fz_dyn / 2.0) * fz_dyn
            };
            let wot = thrust(1.0);
            let sat = if wot < grip(wot) { "none".to_string() } else { format!("{:.0}%", 100.0 * solve(|q| thrust(q) - grip(thrust(q)), 0.0, 1.0)) };
            let v = rpm * RPM_TO_RADS / g * re * 3.6;
            println!("  gear {gear} {rpm:5.0} rpm ({v:5.1} km/h): WOT thrust {wot:6.0} N, grip {:6.0} N, saturating pedal {sat}", grip(wot));
        }
    }
}

// ---------------------------------------------------------------------------------------
fn inertia(car: &Car) {
    let p = car.params();
    let i = car.info();
    let cg = i.cg;
    let mut izz = i.sprung_inertia[(1, 1)] + i.sprung_mass * {
        let d = i.sprung_cg - cg;
        d.x * d.x + d.z * d.z
    };
    let (front, rear) = (p.front.double_wishbone().expect("double-wishbone front"), p.rear.de_dion().expect("de Dion rear"));
    for z in [-1.0, 1.0] {
        let c = Vector3::new(front.cg.x, front.cg.y, z * front.cg.z) - cg;
        izz += front.inertia.y + front.mass * (c.x * c.x + c.z * c.z);
    }
    let c = rear.cg - cg;
    izz += rear.inertia.y + rear.mass * (c.x * c.x + c.z * c.z);
    println!("\n=== Yaw inertia ===\nsprung about own CG {:.0} kg m^2, whole car about car CG {:.0} kg m^2 (reference 550-750), k = {:.3} m", i.sprung_inertia[(1, 1)], izz, (izz / i.total_mass).sqrt());
}

// ---------------------------------------------------------------------------------------
fn get_into(gear: i32, speed: f64) -> Car {
    let mut car = car();
    let mut t = 0.0;
    let mut thr: f64 = 1.0;
    let mut last = -1.0;
    while car.telemetry().speed < speed && t < 30.0 {
        let tl = *car.telemetry();
        let k = 0.5 * (tl.wheels[2].kappa + tl.wheels[3].kappa);
        thr = (thr + 0.04 * (0.10 - k)).clamp(0.05, 1.0);
        let mut c = Controls { throttle: thr, ..Default::default() };
        if tl.rpm > 6500.0 && car.gear() >= 1 && car.gear() < gear && t - last > 0.4 {
            c.shift_up = true;
            last = t;
        }
        car.step(DT, &c);
        t += DT;
    }
    while car.gear() != gear {
        let c = Controls { shift_up: car.gear() < gear && car.gear() != 0, shift_down: car.gear() > gear, ..Default::default() };
        car.step(DT, &c);
        for _ in 0..300 {
            car.step(DT, &Controls { throttle: 0.2, ..Default::default() });
        }
    }
    car
}

fn sideslip(car: &Car) -> f64 {
    let v = car.chassis_pose().rotation.inverse() * car.velocity();
    v.z.atan2(v.x.abs().max(0.5))
}

fn heading(car: &Car, w: usize) -> f64 {
    // Road-wheel heading relative to the chassis from the wheel's axle (−Z spin axis).
    let rel = car.chassis_pose().rotation.inverse() * car.wheel_pose(w).rotation;
    let axle = rel * -Vector3::z();
    let f = axle.cross(&Vector3::y());
    (-f.z).atan2(f.x)
}

/// Closed-loop steady left-hand circle at `ay` g and `speed`; returns the settled car and steer.
fn circle(gear: i32, speed: f64, ay: f64) -> (Car, f64) {
    let mut car = get_into(gear, speed);
    let r_target = ay * 9.81 / speed;
    let (mut ie, mut iv) = (0.0, 0.0);
    let mut steer = 0.0;
    let full_lock = car.info().full_lock_deg.to_radians();
    let ff = -(car.params().wheelbase * r_target / speed) / full_lock;
    for _ in 0..8000 {
        let tl = *car.telemetry();
        let e = r_target - tl.yaw_rate;
        ie += e * DT;
        steer = (ff - 1.0 * e - 2.0 * ie).clamp(-1.0, 1.0);
        let ev = speed - tl.speed;
        iv += ev * DT;
        let thr = (0.15 + 0.3 * ev + 0.3 * iv).clamp(0.0, 1.0);
        car.step(DT, &Controls { steer, throttle: thr, ..Default::default() });
    }
    (car, steer)
}

#[derive(Default, Debug)]
struct StepResult {
    max_beta_deg: f64,
    spin_at: Option<f64>,
    max_yaw: f64,
    kin_max: f64,
    kout_max: f64,
    ar_max_deg: f64,
    lsd_mean: f64,
    dw_max: f64,
    final_beta_deg: f64,
}

/// Pedal step from a settled circle. `hold`: steer frozen; otherwise the driver keeps
/// tracking the same lateral acceleration (yaw rate = ay / v, i.e. opens the line as speed
/// rises, countersteering if the rear steps out).
fn pedal_step(mut car: Car, steer0: f64, ay: f64, pedal: f64, dur: f64, hold: bool) -> StepResult {
    let mut r = StepResult::default();
    let n = (dur / DT) as usize;
    let mut ie = 0.0;
    for i in 0..n {
        let tl = *car.telemetry();
        let steer = if hold {
            steer0
        } else {
            let e = ay * 9.81 / tl.speed.max(1.0) - tl.yaw_rate;
            ie += e * DT;
            (steer0 - 1.0 * e - 2.0 * ie).clamp(-1.0, 1.0)
        };
        car.step(DT, &Controls { steer, throttle: pedal, ..Default::default() });
        let tl = car.telemetry();
        let b = sideslip(&car).to_degrees();
        r.max_beta_deg = r.max_beta_deg.max(b.abs());
        if r.spin_at.is_none() && b.abs() > 30.0 {
            r.spin_at = Some(i as f64 * DT);
        }
        r.max_yaw = r.max_yaw.max(tl.yaw_rate.abs());
        r.kin_max = r.kin_max.max(tl.wheels[2].kappa);
        r.kout_max = r.kout_max.max(tl.wheels[3].kappa);
        r.ar_max_deg = r.ar_max_deg.max(tl.wheels[2].alpha.abs().max(tl.wheels[3].alpha.abs()).to_degrees());
        r.lsd_mean += tl.lsd_torque / n as f64;
        r.dw_max = r.dw_max.max((tl.wheels[2].spin_speed - tl.wheels[3].spin_speed).abs());
        r.final_beta_deg = b;
    }
    r
}

fn circles() {
    for hold in [true, false] {
        println!(
            "\n=== (c) Steady left-hand circle, then pedal step for 3 s; {} ===",
            if hold { "steer HELD (line tightens as speed rises)" } else { "driver keeps the lateral acceleration (opens the line, countersteers)" }
        );
        for (gear, speed) in [(2, 15.0), (3, 20.0)] {
            for ay in [0.5, 0.8] {
                let (car, steer) = circle(gear, speed, ay);
                let tl = *car.telemetry();
                if hold {
                    println!(
                        "gear {gear} {speed} m/s target {ay} g: settled lat {:.2} g yaw {:.3} beta {:.2} deg steer {:.3} pedal-hold {:.2}; rear kappa in/out {:.3}/{:.3} alpha {:.2}/{:.2} deg; rear wheel heading {:.3}/{:.3} deg; rpm {:.0}",
                        tl.lat_g.abs(), tl.yaw_rate, sideslip(&car).to_degrees(), steer, tl.throttle_actual, tl.wheels[2].kappa, tl.wheels[3].kappa,
                        tl.wheels[2].alpha.to_degrees(), tl.wheels[3].alpha.to_degrees(), heading(&car, 2).to_degrees(), heading(&car, 3).to_degrees(), tl.rpm
                    );
                } else {
                    println!("gear {gear} {speed} m/s {ay} g:");
                }
                for pedal in [0.2, 0.3, 0.5, 0.7, 1.0] {
                    let c2 = circle(gear, speed, ay).0;
                    let r = pedal_step(c2, steer, ay, pedal, 3.0, hold);
                    println!(
                        "   pedal {:3.0}%: max beta {:5.1} deg (final {:6.1}), spin {:?}, max yaw {:.2}, rear kappa in/out max {:.3}/{:.3}, rear alpha max {:.1} deg, LSD mean {:.0} Nm, max |dw| {:.1} rad/s",
                        pedal * 100.0, r.max_beta_deg, r.final_beta_deg, r.spin_at.map(|t| (t * 100.0).round() / 100.0), r.max_yaw, r.kin_max, r.kout_max, r.ar_max_deg, r.lsd_mean, r.dw_max
                    );
                }
            }
        }
    }
}

fn understeer() {
    println!("\n=== (c) Understeer gradient: 20 m/s, slow left steer ramp ===");
    let mut car = get_into(3, 20.0);
    let l = car.params().wheelbase;
    let mut pts = Vec::new();
    let mut lt = (0.0, 0.0);
    let mut iv = 0.0;
    for i in 0..20000 {
        let t = i as f64 * DT;
        let ev = 20.0 - car.telemetry().speed;
        iv += ev * DT;
        let thr = (0.15 + 0.3 * ev + 0.3 * iv).clamp(0.0, 1.0);
        car.step(DT, &Controls { steer: -(t / 20.0) * 0.5, throttle: thr, ..Default::default() });
        let tl = car.telemetry();
        let ay = tl.yaw_rate * tl.speed / 9.81;
        let delta = tl.road_wheel_angle;
        let kin = l * tl.yaw_rate / tl.speed;
        if i % 50 == 0 {
            pts.push((ay, (delta - kin).to_degrees()));
        }
        if (ay - 0.5).abs() < 0.01 {
            let w = &tl.wheels;
            lt = ((w[1].fz - w[0].fz).abs() / 2.0, (w[3].fz - w[2].fz).abs() / 2.0);
        }
    }
    for band in [(0.1, 0.4), (0.4, 0.7), (0.7, 0.9)] {
        let sel: Vec<&(f64, f64)> = pts.iter().filter(|p| p.0 >= band.0 && p.0 <= band.1).collect();
        if sel.len() > 3 {
            let n = sel.len() as f64;
            let mx = sel.iter().map(|p| p.0).sum::<f64>() / n;
            let my = sel.iter().map(|p| p.1).sum::<f64>() / n;
            let k = sel.iter().map(|p| (p.0 - mx) * (p.1 - my)).sum::<f64>() / sel.iter().map(|p| (p.0 - mx).powi(2)).sum::<f64>();
            println!("understeer gradient {:.1}-{:.1} g: {:.2} deg/g", band.0, band.1, k);
        }
    }
    let ay_max = pts.iter().map(|p| p.0).fold(0.0, f64::max);
    println!("max ay in ramp {:.2} g", ay_max);
    println!(
        "lateral load transfer at 0.5 g: front {:.0} N, rear {:.0} N, front share {:.1}%",
        lt.0, lt.1, 100.0 * lt.0 / (lt.0 + lt.1)
    );
}

fn straight() {
    println!("\n=== (c) Straight-line pedal steps: 100% for 1.5 s, then 50%, then 40% (1.5 s each) ===");
    for old in [true, false] {
        println!("{}", if old { "-- auto clutch WITHOUT sync latch (previous model: drive engagement dumps at high slip)" } else { "-- auto clutch with sync latch (current)" });
        for (gear, speed) in [(1, 0.0), (2, 0.0), (3, 0.0), (2, 3.0), (3, 3.0), (2, 10.0), (3, 7.0)] {
            let mut p = CarFile::of_the_repository("scheggia").params();
            if old {
                p.driveline.sync_rpm = 1e9;
            }
            let mut car = Car::new(p);
            while car.gear() < gear {
                car.step(DT, &Controls { shift_up: true, ..Default::default() });
                for _ in 0..200 {
                    car.step(DT, &Controls::default());
                }
            }
            let mut t = 0.0;
            while car.telemetry().speed < speed && t < 20.0 {
                car.step(DT, &Controls { throttle: 0.25, ..Default::default() });
                t += DT;
            }
            let mut log = Vec::new();
            for (ped, dur) in [(1.0, 1.5), (0.5, 1.5), (0.4, 1.5)] {
                let mut kmax: f64 = 0.0;
                let mut recov = None;
                let n = (dur / DT) as usize;
                for i in 0..n {
                    car.step(DT, &Controls { throttle: ped, ..Default::default() });
                    let tl = car.telemetry();
                    let k = 0.5 * (tl.wheels[2].kappa + tl.wheels[3].kappa);
                    kmax = kmax.max(k);
                    if recov.is_none() && k < 0.15 && kmax > 0.15 {
                        recov = Some((i as f64 * DT * 100.0).round() / 100.0);
                    }
                }
                let tl = car.telemetry();
                log.push(format!(
                    "{:.0}%: kappa max {:.2} end {:.3} (back <0.15 at {:?} s) v {:.1} rpm {:.0} yaw {:.3}",
                    ped * 100.0, kmax, 0.5 * (tl.wheels[2].kappa + tl.wheels[3].kappa), recov, tl.speed, tl.rpm, tl.yaw_rate
                ));
            }
            println!("  gear {gear} from {speed} m/s: {}", log.join(" | "));
        }
    }
}

fn pad_table(name: &str, p: &CarParams) {
    println!("-- {name}");
    for kmh in [40.0, 50.0, 60.0] {
        let mut line = String::new();
        let mut head = String::new();
        for ev in [PadEvent::Stab, PadEvent::Sixty, PadEvent::Full, PadEvent::Lift] {
            let r = pad_run(p, kmh, ev);
            if head.is_empty() {
                head = format!(
                    "lock {:.1} deg: steady {:.2} g beta {:+.1} pedal {:.2}, rear Fz in/out {:.0}/{:.0} N, front {:.0}/{:.0}, front LLT share {:.1}%",
                    pad_lock_deg(kmh / 3.6), r.steady_lat_g, r.steady_beta, r.hold_pedal, r.rear_fz_in, r.rear_fz_out, r.front_fz_in, r.front_fz_out,
                    100.0 * (r.front_fz_out - r.front_fz_in) / (r.front_fz_out - r.front_fz_in + r.rear_fz_out - r.rear_fz_in)
                );
            }
            line += &format!(
                " {:?}: peak {:5.1} final {:+6.1}{} |",
                ev, r.peak_beta, r.final_beta,
                r.spin_at.map(|t| format!(" SPIN (10deg@{:.2} 20deg@{:.2} 30deg@{t:.2})", r.t10.unwrap_or(0.0), r.t20.unwrap_or(0.0))).unwrap_or_default()
            );
        }
        println!("  {kmh:.0} km/h {head}\n     {line}");
    }
    for gain in [0.0, 1.0] {
        let (t, peak) = slide_recovery(p, gain);
        println!(
            "  recovery from 20 deg slide at 45 km/h, opposite lock gain {gain}: {} (peak {peak:.1} deg)",
            t.map(|t| format!("< 5 deg after {t:.2} s")).unwrap_or("SPINS / no recovery".into())
        );
    }
}

/// The setup before the drivability pass (generic road tyre, soft front bar, stiffer rear
/// springs, little rear camber, symmetric LSD), for before/after comparison.
fn previous_setup() -> CarParams {
    use m7_physics::tyre::TyreParams;
    let mut p = CarFile::of_the_repository("scheggia").params();
    let f = TyreParams {
        cx: 1.50, mux: 1.22, mux_load: -0.08, ex: 0.10, kx: 28.0, cy: 1.35, muy: 1.20, muy_load: -0.10, ey: -0.50,
        ky1: 22.0, ky2: 1.5, rbx1: 18.0, rbx2: 12.0, rby1: 14.0, rby2: 9.0, ..p.tyre_front.clone()
    };
    let r = TyreParams { ky1: 23.0, kx: 29.0, ..TyreParams { fz0: p.tyre_rear.fz0, trail0: p.tyre_rear.trail0, carcass_kx: p.tyre_rear.carcass_kx, carcass_ky: p.tyre_rear.carcass_ky, carcass_dx: p.tyre_rear.carcass_dx, carcass_dy: p.tyre_rear.carcass_dy, ..f.clone() } };
    p.tyre_front = f;
    p.tyre_rear = r;
    p.front_arb = 4000.0;
    p.rear_coilover.rate = 27000.0;
    p.front.static_camber_deg = -1.0;
    p.rear.static_camber_deg = -0.5;
    p.rear.static_toe_in_deg = 0.0;
    p.driveline.lsd_preload = 40.0;
    p.driveline.lsd_ramp = 0.35;
    p.driveline.lsd_ramp_coast = 0.35;
    p
}

fn pad_suite() {
    println!("=== Pad driver, 2nd gear, 2.0 l engine ===");
    let base = CarFile::of_the_repository("scheggia").params();
    if std::env::args().any(|a| a == "before") {
        pad_table("previous setup", &previous_setup());
    }
    pad_table("current setup", &base);
    if std::env::args().any(|a| a == "lsd") {
        let mut open = base.clone();
        open.driveline.lsd_preload = 0.0;
        open.driveline.lsd_ramp = 0.0;
        pad_table("open differential", &open);
        let mut old = base.clone();
        old.driveline.lsd_preload = 40.0;
        old.driveline.lsd_ramp_coast = 0.35;
        pad_table("previous LSD (40 Nm, ramp 0.35 both ways)", &old);
        let mut tight = base.clone();
        tight.driveline.lsd_preload = 80.0;
        tight.driveline.lsd_ramp = 0.5;
        tight.driveline.lsd_ramp_coast = 0.5;
        pad_table("tighter LSD (80 Nm, ramp 0.5 both ways)", &tight);
    }
}

/// Static alignment at ride height as the model produces it.
fn alignment() {
    let car = car();
    let p = car.params();
    println!("=== Static alignment at ride height (settled) ===");
    let names = ["FL", "FR", "RL", "RR"];
    for w in 0..4 {
        let tl = car.telemetry();
        let h = heading(&car, w).to_degrees();
        // heading > 0: wheel points to the left of the chassis axis; toe-in points inward.
        let toe_in = if w % 2 == 0 { -h } else { h };
        println!("{}: camber {:+.2} deg, toe-in {:+.3} deg", names[w], tl.wheels[w].camber.to_degrees(), toe_in);
    }
    let front = p.front.double_wishbone().expect("double-wishbone front");
    let (l, u) = (front.lower_ball_joint, front.upper_ball_joint);
    let dy = u.y - l.y;
    println!(
        "front caster {:.2} deg, kingpin inclination {:.2} deg (from ball joints)",
        ((l.x - u.x) / dy).atan().to_degrees(),
        ((l.z - u.z) / dy).atan().to_degrees()
    );
}

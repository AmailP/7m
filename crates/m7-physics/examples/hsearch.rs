//! Random/local search over physical setup knobs against the closed-loop metrics.
//! Run: `cargo run -p m7-physics --release --example hsearch [iterations] [seed]`
#[path = "../tests/common/mod.rs"]
mod common;
#[path = "hsens.rs"]
#[allow(dead_code)]
mod hsens;

use common::knobs;
use hsens::{quick, Quick};
use m7_physics::{CarFile, CarParams};

/// (knob, lo, hi): realistic ranges for a light roadster on road-legal semi-slicks.
const KNOBS: &[(&str, f64, f64)] = &[
    ("farb", 4000.0, 25000.0),
    ("fk", 20000.0, 40000.0),
    ("rk", 16000.0, 36000.0),
    ("fcam", -3.0, -1.0),
    ("rcam", -2.0, 0.0),
    ("rtoe", 0.0, 0.4),
    ("pre", 0.0, 80.0),
    ("ramp", 0.12, 0.35),
    ("coast", 0.05, 0.4),
    ("t.rby1", 5.0, 14.0),
    ("t.rby2", 4.0, 14.0),
    ("t.rbx1", 8.0, 18.0),
    ("t.rbx2", 6.0, 14.0),
    ("f.ky1", 20.0, 42.0),
    ("r.kyr", 1.1, 1.3),
    ("r.dmu", 0.0, 0.06),
    ("r.fz0", 1600.0, 2300.0),
    ("t.cy", 1.30, 1.70),
    ("t.muy_load", -0.25, -0.05),
];

/// Knob values the tuning started from (regularisation anchor), same order as KNOBS.
const ANCHOR: &[f64] = &[12000.0, 28000.0, 24000.0, -2.0, -1.4, 0.15, 30.0, 0.30, 0.20, 9.0, 9.0, 13.5, 11.0, 30.0, 1.05, 0.02, 1900.0, 1.5, -0.15];

fn reg(x: &[f64]) -> f64 {
    let w = std::env::var("REG").ok().and_then(|s| s.parse().ok()).unwrap_or(1.0);
    w * x.iter().zip(KNOBS).zip(ANCHOR).map(|((v, (_, lo, hi)), a)| ((v - a) / (hi - lo)).powi(2)).sum::<f64>()
}

pub fn cost(q: &Quick, p: &CarParams) -> (f64, String) {
    let mut c = 0.0;
    let mut why = String::new();
    let mut add = |v: f64, tag: &str| {
        if v > 1e-6 {
            c += v;
            why.push_str(&format!("{tag}{v:.2} "));
        }
    };
    // Tyre realism: peak slip angle 6–9.5°, peak slip ratio 0.07–0.15 at nominal load.
    for (t, n) in [(&p.tyre_front, "F"), (&p.tyre_rear, "R")] {
        let (k, a) = t.peak_slips(t.fz0);
        let a = a.to_degrees();
        add(((6.0 - a).max(0.0) + (a - 9.5).max(0.0)) * 2.0, &format!("pkα{n}"));
        add(((0.07 - k).max(0.0) + (k - 0.15).max(0.0)) * 40.0, &format!("pkκ{n}"));
    }
    // Combined slip must stay inside the friction ellipse (no free grip).
    for t in [&p.tyre_front, &p.tyre_rear] {
        let e = ellipse(t);
        add(100.0 * (e - 1.05).max(0.0), "ellipse ");
    }
    // Rear tyre is the wider one: higher cornering stiffness and peak force.
    for fz in [800.0, 1600.0, 2600.0] {
        let (f, r) = (&p.tyre_front, &p.tyre_rear);
        add(10.0 * (1.1 * f.cornering_stiffness(fz) - r.cornering_stiffness(fz)).max(0.0) / f.cornering_stiffness(fz), "Cr ");
        let pk = |t: &m7_physics::tyre::TyreParams| (1..400).map(|i| t.steady(fz, 0.0, i as f64 * 0.00125, 0.0).fy).fold(0.0, f64::max);
        add(10.0 * (1.01 * pk(f) - pk(r)).max(0.0) / pk(f), "Fyr ");
    }
    // Initiation on power in 1st and 2nd (2.0 l).
    add(if q.pk20g1 < 15.0 { 5.0 } else { 0.0 }, "init1 ");
    add(if q.pk20g2 < 15.0 { 5.0 } else { 0.0 }, "init2 ");
    add(if q.pk16g2 < 15.0 { 0.5 } else { 0.0 }, "init16 ");
    // Progressivity in 2nd.
    let prog = if q.prog20.is_finite() { q.prog20 } else if q.pk20g2 >= 15.0 { 1.5 } else { 0.0 };
    add(4.0 * (1.0 - prog).max(0.0).powi(2) * 4.0, "prog ");
    // Catchability 2nd (normal, FFB), clumsy should not spin; 1st normal soft.
    add(((q.catch[0] - 35.0).max(0.0) / 10.0).min(5.0), "cn ");
    add(((q.catch[1] - 30.0).max(0.0) / 10.0).min(5.0), "cf ");
    add(((q.catch[2] - 50.0).max(0.0) / 15.0).min(3.0), "cc ");
    add(if q.catch[3] > 90.0 { 0.7 } else { 0.0 }, "c1 ");
    // Balance.
    let d = if q.d10.is_nan() { 6.0 } else { q.d10 };
    add(((d - 1.0).abs() - 0.5).max(0.0).powi(2) * 0.5, "d10 ");
    add(0.3 * (q.dlim - 2.0).max(0.0), "dlim ");
    add(20.0 * (1.02 - q.lim).max(0.0), "lim ");
    add(0.5 * (q.lift - 7.0).max(0.0), "lift ");
    (c, why)
}

/// Worst normalised combined force over a slip grid (as the tyre unit test).
pub fn ellipse(t: &m7_physics::tyre::TyreParams) -> f64 {
    let mut worst: f64 = 0.0;
    for fz in [600.0, t.fz0, 2500.0, 4000.0] {
        let (mut dx, mut dy) = (0.0f64, 0.0f64);
        for i in 0..1000 {
            let s = i as f64 * 0.001;
            dx = dx.max(t.steady(fz, s, 0.0, 0.0).fx);
            dy = dy.max(t.steady(fz, 0.0, s, 0.0).fy);
        }
        for i in -30..=30 {
            for j in -30..=30 {
                let st = t.steady(fz, i as f64 / 30.0, j as f64 / 30.0 * 0.6, 0.0);
                worst = worst.max(((st.fx / dx).powi(2) + (st.fy / dy).powi(2)).sqrt());
            }
        }
    }
    worst
}

struct Rng(u64);
impl Rng {
    fn f(&mut self) -> f64 {
        self.0 = self.0.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
        (self.0 >> 11) as f64 / (1u64 << 53) as f64
    }
}

fn spec(x: &[f64]) -> String {
    KNOBS.iter().zip(x).map(|((n, _, _), v)| format!("{n}={v:.4}")).collect::<Vec<_>>().join(",")
}

pub fn main() {
    let iters: usize = std::env::args().nth(1).map(|s| s.parse().unwrap()).unwrap_or(20);
    let seed: u64 = std::env::args().nth(2).map(|s| s.parse().unwrap()).unwrap_or(1);
    let start = std::env::var("START").unwrap_or_default();
    let base = knobs::apply(&CarFile::of_the_repository("scheggia").params(), &start);
    let get = |p: &CarParams, n: &str| -> f64 {
        // Read back by setting a probe: compare via knobs on a clone (cheap).
        let mut lo = 0.0;
        let mut hi = 0.0;
        for &(k, a, b) in KNOBS {
            if k == n {
                lo = a;
                hi = b;
            }
        }
        let _ = (p, lo, hi);
        f64::NAN
    };
    let _ = get;
    // Current values of the knobs.
    let cur = |p: &CarParams| -> Vec<f64> {
        vec![
            p.front_arb,
            p.front_coilover.rate,
            p.rear_coilover.rate,
            p.front.static_camber_deg,
            p.rear.static_camber_deg,
            p.rear.static_toe_in_deg,
            p.driveline.lsd_preload,
            p.driveline.lsd_ramp,
            p.driveline.lsd_ramp_coast,
            p.tyre_rear.rby1,
            p.tyre_rear.rby2,
            p.tyre_rear.rbx1,
            p.tyre_rear.rbx2,
            p.tyre_front.ky1,
            p.tyre_rear.ky1 / p.tyre_front.ky1,
            p.tyre_rear.muy - p.tyre_front.muy,
            p.tyre_rear.fz0,
            p.tyre_rear.cy,
            p.tyre_rear.muy_load,
        ]
    };
    let mut rng = Rng(seed);
    let mut best_x = cur(&base);
    let eval = |xs: &[Vec<f64>]| -> Vec<(f64, String, Quick)> {
        std::thread::scope(|s| {
            let hs: Vec<_> = xs
                .iter()
                .map(|x| {
                    let p = knobs::apply(&CarFile::of_the_repository("scheggia").params(), &spec(x));
                    s.spawn(move || {
                        let q = quick(&p);
                        let (c, w) = cost(&q, &p);
                        let r = reg(x);
                        (c + r, format!("{w}reg{r:.2}"), q)
                    })
                })
                .collect();
            hs.into_iter().map(|h| h.join().unwrap()).collect()
        })
    };
    let r0 = eval(&[best_x.clone(), ANCHOR.to_vec()]);
    println!("anchor cost {:.3} [{}]", r0[1].0, r0[1].1);
    let mut best_c = r0[0].0;
    println!("start cost {:.3} [{}]", best_c, r0[0].1);
    let batch = 18;
    let mut scale = 0.25;
    for it in 0..iters {
        let xs: Vec<Vec<f64>> = (0..batch)
            .map(|_| {
                best_x
                    .iter()
                    .zip(KNOBS)
                    .map(|(&v, &(_, lo, hi))| {
                        // Perturb a random subset of knobs.
                        if rng.f() < 0.35 {
                            (v + (rng.f() * 2.0 - 1.0) * scale * (hi - lo)).clamp(lo, hi)
                        } else {
                            v
                        }
                    })
                    .collect()
            })
            .collect();
        let rs = eval(&xs);
        let mut improved = false;
        for (x, (c, w, q)) in xs.iter().zip(rs.iter()) {
            if *c < best_c {
                best_c = *c;
                best_x = x.clone();
                improved = true;
                println!(
                    "it {it} cost {c:.3} [{w}] prog {:.2} pk {:.0}/{:.0}/{:.0} catch {:.0}/{:.0}/{:.0}/{:.0} d10 {:.2} lim {:.3} dlim {:.2} lift {:.1}\n  {}",
                    q.prog20, q.pk20g1, q.pk20g2, q.pk16g2, q.catch[0], q.catch[1], q.catch[2], q.catch[3], q.d10, q.lim, q.dlim, q.lift, spec(x)
                );
            }
        }
        if !improved {
            scale = (scale * 0.85).max(0.03);
        }
    }
    println!("BEST {best_c:.3}\n{}", spec(&best_x));
}

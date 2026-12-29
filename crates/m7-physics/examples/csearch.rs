//! Random/local search of physical setup knobs against the clumsy-human grid.
//! Run: `cargo run -p m7-physics --release --example csearch [iters] [seed]` (START env = spec)
#[path = "../tests/common/mod.rs"]
mod common;

use common::clumsy::*;
use common::handling::balance;
use common::knobs;
use m7_physics::CarFile;

/// (knob, lo, hi, anchor): plausible ranges for the 2.0 l car on road semi-slicks.
const KNOBS: &[(&str, f64, f64, f64)] = &[
    ("fk", 18000.0, 40000.0, 28000.0),
    ("rk", 15000.0, 30000.0, 22000.0),
    ("farb", 4000.0, 20000.0, 12000.0),
    ("pre", 0.0, 80.0, 30.0),
    ("ramp", 0.05, 0.45, 0.25),
    ("coast", 0.05, 0.4, 0.15),
    ("visc", 0.0, 20.0, 0.0),
    ("einert", 0.12, 0.16, 0.13),
    ("t.rby1", 7.0, 12.0, 9.5),
    ("t.rby2", 7.0, 12.0, 10.0),
    ("rtoe", 0.0, 0.3, 0.1),
    ("rcam", -1.5, 0.0, -0.6),
];

fn cost_of(g: &Grid, lim: f64) -> (f64, String) {
    let mut c = 0.0;
    let mut why = String::new();
    let mut add = |v: f64, tag: &str| {
        if v > 1e-6 {
            c += v;
            why.push_str(&format!("{tag}{v:.2} "));
        }
    };
    let pen = |o: &Out, spin: f64, over: f64| if o.caught() { 0.0 } else if o.recovered() { over } else { spin };
    for (k, &v) in SPEEDS.iter().enumerate() {
        let o = &g.g2[k];
        if (35.0..=45.0).contains(&v) {
            let d = o.peak - o.steady_beta;
            add(2.0 * ((12.0 - d) / 12.0).max(0.0), "start ");
        }
        add(pen(o, 3.0, 1.5), "c1s ");
        if o.prog().is_finite() {
            add(4.0 * (1.0 - o.prog()).max(0.0), "p1s ");
        }
        let l = &g.late2[k];
        add(pen(l, 1.0, 0.5), "late ");
        if l.prog().is_finite() {
            add(2.0 * (1.0 - l.prog()).max(0.0), "plate ");
        }
        let f = &g.fixed2[k];
        if f.prog().is_finite() {
            add(2.0 * (1.0 - f.prog()).max(0.0), "pfix ");
        }
        if (35.0..=45.0).contains(&v) && f.peak < 15.0 {
            add(1.0, "nofix ");
        }
        add(pen(&g.g2hi[k], 1.0, 0.5), "hi ");
        add(pen(&g.g1[k], 1.0, 0.5), "g1 ");
        add(pen(&g.small_engine[k], 0.3, 0.15), "1.6 ");
    }
    add(pen(&g.up, 2.0, 1.0), "up ");
    add(pen(&g.pend, 2.0, 1.0), "pend ");
    if g.pend.min < -20.0 {
        add(1.0, "snap ");
    }
    add(pen(&g.launch, 2.0, 1.0), "launch ");
    add(20.0 * (1.1 - lim).max(0.0), "lim ");
    (c, why)
}

fn reg(x: &[f64]) -> f64 {
    0.5 * x.iter().zip(KNOBS).map(|(v, (_, lo, hi, a))| ((v - a) / (hi - lo)).powi(2)).sum::<f64>()
}

fn spec(x: &[f64]) -> String {
    KNOBS.iter().zip(x).map(|((n, ..), v)| format!("{n}={v:.4}")).collect::<Vec<_>>().join(",")
}

struct Rng(u64);
impl Rng {
    fn f(&mut self) -> f64 {
        self.0 = self.0.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
        (self.0 >> 11) as f64 / (1u64 << 53) as f64
    }
}

fn eval(base: &str, x: &[f64]) -> (f64, String) {
    let p = knobs::apply(&knobs::apply(&CarFile::of_the_repository("scheggia").params(), base), &spec(x));
    let (g, b) = std::thread::scope(|s| {
        let hb = s.spawn(|| balance(&p, 2, 15.0));
        let g = grid(&p);
        (g, hb.join().unwrap())
    });
    let (c, w) = cost_of(&g, b.lim_g);
    let r = reg(x);
    let caught = g.g2.iter().filter(|o| o.caught()).count();
    let starts = g.g2.iter().map(|o| format!("{:.0}", o.peak - o.steady_beta)).collect::<Vec<_>>().join("/");
    (c + r, format!("{w}reg{r:.2} | caught1s {caught} Δβ {starts} lim {:.3}", b.lim_g))
}

fn main() {
    let iters: usize = std::env::args().nth(1).map(|s| s.parse().unwrap()).unwrap_or(20);
    let seed: u64 = std::env::args().nth(2).map(|s| s.parse().unwrap()).unwrap_or(1);
    let base = std::env::var("BASE").unwrap_or_default();
    let start = std::env::var("START").unwrap_or_default();
    let mut x: Vec<f64> = KNOBS.iter().map(|k| k.3).collect();
    for kv in start.split(',').filter(|s| !s.is_empty()) {
        let (k, v) = kv.split_once('=').unwrap();
        let i = KNOBS.iter().position(|kn| kn.0 == k).expect("knob");
        x[i] = v.parse().unwrap();
    }
    let mut rng = Rng(seed);
    let (mut best, w) = eval(&base, &x);
    println!("start {best:.3} [{w}]\n  {}", spec(&x));
    let mut scale = 0.25;
    for it in 0..iters {
        let cand: Vec<Vec<f64>> = (0..3)
            .map(|_| {
                x.iter()
                    .zip(KNOBS)
                    .map(|(&v, &(_, lo, hi, _))| if rng.f() < 0.35 { (v + (rng.f() * 2.0 - 1.0) * scale * (hi - lo)).clamp(lo, hi) } else { v })
                    .collect()
            })
            .collect();
        let rs: Vec<(f64, String)> = std::thread::scope(|s| {
            let hs: Vec<_> = cand.iter().map(|c| s.spawn(|| eval(&base, c))).collect();
            hs.into_iter().map(|h| h.join().unwrap()).collect()
        });
        let mut improved = false;
        for (c, (v, w)) in cand.iter().zip(rs) {
            if v < best {
                best = v;
                x = c.clone();
                improved = true;
                println!("it {it} {best:.3} [{w}]\n  {}", spec(&x));
            }
        }
        if !improved {
            scale = (scale * 0.9).max(0.04);
        }
    }
    println!("BEST {best:.3}\n{}", spec(&x));
}

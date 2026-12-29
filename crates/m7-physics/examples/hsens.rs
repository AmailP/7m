//! Quick handling metrics for setup variants: `cargo run -p m7-physics --release --example hsens -- "knob=v,knob=v" ...` (knobs: tests/common/knobs.rs; BASE env = common spec).
#[path = "../tests/common/mod.rs"]
mod common;
use common::handling::*;
use m7_physics::{CarFile, CarParams};


pub struct Quick {
    pub prog20: f64,
    pub prog16: f64,
    pub pk20g1: f64,
    pub pk20g2: f64,
    pub pk16g2: f64,
    pub catch: [f64; 4],
    pub d10: f64,
    pub lim: f64,
    pub dlim: f64,
    pub lift: f64,
}

fn pk(e: &Event) -> f64 {
    if e.spun { 99.0 } else { e.peak_beta }
}

pub fn quick(p: &CarParams) -> Quick {
    let _ = 0;
    let c1 = Case { eng: Eng::L20, gear: 1, kmh: 35.0, radius: 10.0 };
    let c2 = Case { eng: Eng::L20, gear: 2, kmh: 55.0, radius: 25.0 };
    let c2b = Case { eng: Eng::L16, gear: 2, kmh: 55.0, radius: 25.0 };
    let e2 = throttle_event(p, &c2, 1.0, Hold::Fixed, 3.0);
    let e2b = throttle_event(p, &c2b, 1.0, Hold::Fixed, 3.0);
    let e1 = throttle_event(p, &c1, 1.0, Hold::Fixed, 3.0);
    let cn = throttle_event(p, &c2, 1.0, Hold::Driver(Driver::normal()), 4.0);
    let cf = throttle_event(p, &c2, 1.0, Hold::Driver(Driver::ffb()), 4.0);
    let cc = throttle_event(p, &c2, 1.0, Hold::Driver(Driver::clumsy()), 4.0);
    let cn1 = throttle_event(p, &c1, 1.0, Hold::Driver(Driver::normal()), 4.0);
    let b = balance(p, 2, 15.0);
    let l = throttle_event(p, &c2, 0.0, Hold::Fixed, 3.0);
    Quick {
        prog20: e2.prog(),
        prog16: e2b.prog(),
        pk20g1: e1.peak_beta,
        pk20g2: e2.peak_beta,
        pk16g2: e2b.peak_beta,
        catch: [pk(&cn), pk(&cf), pk(&cc), pk(&cn1)],
        d10: b.d10,
        lim: b.lim_g,
        dlim: b.d_lim,
        lift: l.peak_beta - l.steady_beta,
    }
}

fn main() {
    // Each argument is a variant "knob=v,knob=v" applied to the base (current defaults
    // plus BASE env spec).
    let base = common::knobs::apply(&CarFile::of_the_repository("scheggia").params(), &std::env::var("BASE").unwrap_or_default());
    let mut specs: Vec<String> = std::env::args().skip(1).collect();
    if specs.is_empty() {
        specs.push(String::new());
    }
    let res: Vec<Quick> = std::thread::scope(|s| {
        let hs: Vec<_> = specs.iter().map(|sp| { let p = common::knobs::apply(&base, sp); s.spawn(move || quick(&p)) }).collect();
        hs.into_iter().map(|h| h.join().unwrap()).collect()
    });
    println!("{:34} {:>6} {:>6} {:>5} {:>5} {:>5} | c20g2 n/ffb/cl g1n | {:>5} {:>5} {:>5} | {:>5}", "variant", "prog20", "prog16", "pkg1", "pkg2", "pk16", "d10", "lim", "dlim", "lift");
    for (n, q) in specs.iter().zip(res.iter()) {
        println!("{:34} {:6.2} {:6.2} {:5.0} {:5.0} {:5.0} | {:4.0} {:4.0} {:4.0} {:4.0} | {:5.2} {:5.3} {:5.2} | {:5.1}", n, q.prog20, q.prog16, q.pk20g1, q.pk20g2, q.pk16g2, q.catch[0], q.catch[1], q.catch[2], q.catch[3], q.d10, q.lim, q.dlim, q.lift);
    }
}

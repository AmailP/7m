//! Clumsy-grid sensitivity: one summary line per variant "knob=v,..." (BASE env = common spec).
#[path = "../tests/common/mod.rs"]
mod common;
use common::clumsy::*;
use m7_physics::CarFile;

fn f(o: &Out) -> String {
    let p = o.prog();
    let tag = if o.spun { "S" } else if o.caught() { "c" } else if o.recovered() { "r" } else { "x" };
    if p.is_finite() { format!("{p:4.2}/{:2.0}{tag}", o.max_abs()) } else { format!("  - /{:2.0}{tag}", o.max_abs()) }
}

fn main() {
    let base = common::knobs::apply(&CarFile::of_the_repository("scheggia").params(), &std::env::var("BASE").unwrap_or_default());
    let mut specs: Vec<String> = std::env::args().skip(1).collect();
    if specs.is_empty() {
        specs.push(String::new());
    }
    let res: Vec<(Grid, f64)> = specs.iter().map(|sp| { let p = common::knobs::apply(&base, sp); std::thread::scope(|s| { let h = s.spawn(|| common::handling::balance(&p, 2, 15.0).lim_g); let g = grid(&p); (g, h.join().unwrap()) }) }).collect();
    println!("{:30} | 2nd clumsy 30..50 (5→30 s / max|β| tag)            | late lift 30..50                                   | fixed-3s t5:5→30/peak                              | 1.15g caught | 1st caught | 1.6 2nd           | up   pend  launch", "variant");
    for (sp, (g, lim)) in specs.iter().zip(res.iter()) {
        let a: Vec<String> = g.g2.iter().map(f).collect();
        let b: Vec<String> = g.fixed2.iter().map(|o| format!("{}:{}/{:2.0}", o.t5.map(|t| format!("{t:3.1}")).unwrap_or(" - ".into()), if o.prog().is_finite() { format!("{:4.2}", o.prog()) } else { "  - ".into() }, o.peak.min(99.0))).collect();
        let late: Vec<String> = g.late2.iter().map(f).collect();
        let hi = g.g2hi.iter().filter(|o| o.caught()).count();
        let g1 = g.g1.iter().filter(|o| o.caught()).count();
        let s16: Vec<String> = g.small_engine.iter().map(|o| format!("{:2.0}{}", o.max_abs(), if o.caught() { "c" } else { "x" })).collect();
        println!("{:30} lim {lim:.3} | {} | {} | {} | {} {} | {} | {} | {} {} {}", sp, a.join(" "), late.join(" "), b.join(" "), hi, g.g2hi.iter().map(|o| format!("{:2.0}", o.max_abs())).collect::<Vec<_>>().join(","), g1, s16.join(" "), f(&g.up), f(&g.pend), f(&g.launch));
    }
}

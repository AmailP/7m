//! Trace one clumsy corner: `ctrace gear kmh g hold fixed(0/1) [spec]` (TRACE=1 implied; CAR=<name>: the car;
//! E16=1: on its engine "1.6", for a car that has one).
#[path = "../tests/common/mod.rs"]
mod common;
use common::clumsy::*;
use common::handling::Eng;
fn main() {
    let a: Vec<String> = std::env::args().collect();
    let f = |i: usize, d: f64| a.get(i).and_then(|s| s.parse().ok()).unwrap_or(d);
    let p = common::knobs::apply(&common::the_car(), a.get(6).map(|s| s.as_str()).unwrap_or(""));
    std::env::set_var("TRACE", "1");
    let eng = if std::env::var("E16").is_ok() { Eng::L16 } else { Eng::L20 };
    if let Ok(w) = std::env::var("CASE") {
        let d = Clumsy::default();
        let o = if w == "up" { upshift(&p, eng, &d) } else if w == "pend" { pendulum(&p, eng, &d) } else { launch(&p, eng, &d) };
        println!("{}", row(&w, &o));
        return;
    }
    let o = corner(&p, eng, f(1, 2.0) as i32, f(2, 40.0), f(3, 1.0), f(4, 1.0), &Clumsy::default(), f(5, 0.0) > 0.5, f(7, 3.0));
    println!("{}", row("trace", &o));
}

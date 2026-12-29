//! Clumsy-human scenario grid (tests/common/clumsy.rs).
//! Run: `cargo run -p m7-physics --release --example clumsy [-- "knob=v,..."]`
#[path = "../tests/common/mod.rs"]
mod common;

use common::clumsy::*;
use m7_physics::CarFile;
use std::time::Instant;

fn main() {
    let spec = std::env::args().nth(1).unwrap_or_default();
    let p = common::knobs::apply(&CarFile::of_the_repository("scheggia").params(), &spec);
    let t = Instant::now();
    let g = grid(&p);
    println!("== {spec} ==");
    print_grid(&g);
    println!("({:.1} s)", t.elapsed().as_secs_f64());
}

//! Closed-loop drivability metrics (see tests/common/handling.rs).
//! Run: `cargo run -p m7-physics --release --example handling [old|current]`

#[path = "../tests/common/mod.rs"]
mod common;

use common::handling::*;
use m7_physics::{CarFile, CarParams};
use std::time::Instant;

/// Defaults before the coordinator's hand tuning (task C state).
pub fn old() -> CarParams {
    let mut p = current();
    p.front.static_camber_deg = -1.6;
    p.rear_coilover.rate = 22_000.0;
    p.front_arb = 16_000.0;
    p
}

/// The coordinator's defaults at the start of the tuning task (linear pedal map).
pub fn current() -> CarParams {
    let mut p = CarFile::of_the_repository("scheggia").params();
    common::knobs::apply_in(&mut p, CURRENT);
    p.engine.throttle_flow_k = 0.0;
    p
}

/// Knob values of the defaults this tuning started from.
pub const CURRENT: &str = "farb=12000,fk=28000,rk=24000,fcam=-2.0,rcam=-1.4,rtoe=0.15,pre=30,ramp=0.35,coast=0.20,\
t.rby1=11,t.rby2=8,t.rbx1=17,t.rbx2=10,f.ky1=25,r.ky1=29,t.muy=1.36,f.mux=1.38,r.mux=1.38,r.fz0=1900,t.cy=1.5,t.muy_load=-0.15";

fn main() {
    let which = std::env::args().nth(1).unwrap_or_else(|| "new".into());
    let p = match which.as_str() {
        "old" => old(),
        "current" => current(),
        "pac" => {
            // Combined-slip coefficients of a published MF (PAC2002) car-tyre data set.
            let mut p = CarFile::of_the_repository("scheggia").params();
            for t in [&mut p.tyre_front, &mut p.tyre_rear] {
                t.rby1 = 7.1;
                t.rby2 = 9.2;
                t.rbx1 = 13.5;
                t.rbx2 = 11.4;
            }
            p
        }
        _ => CarFile::of_the_repository("scheggia").params(),
    };
    let p = match std::env::var("SPEC") {
        Ok(sp) => common::knobs::apply(&p, &sp),
        Err(_) => p,
    };
    let t = Instant::now();
    let m = metrics(&p);
    println!("== {which} ==");
    print_metrics(&m);
    println!("({:.1} s)", t.elapsed().as_secs_f64());
}

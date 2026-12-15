//! Named physical setup knobs for sensitivity studies and searches.
#![allow(dead_code)]

use m7_physics::CarParams;

/// Set a knob by name. Tyre knobs prefixed `t.` apply to both axles (same tyre family),
/// `f.`/`r.` to one axle.
pub fn set(p: &mut CarParams, name: &str, v: f64) {
    let both = |p: &mut CarParams, f: &dyn Fn(&mut m7_physics::tyre::TyreParams)| {
        f(&mut p.tyre_front);
        f(&mut p.tyre_rear);
    };
    match name {
        "farb" => p.front_arb = v,
        "fk" => p.front_coilover.rate = v,
        "rk" => p.rear_coilover.rate = v,
        "fcam" => p.front.static_camber_deg = v,
        "rcam" => p.rear.static_camber_deg = v,
        "ftoe" => p.front.static_toe_in_deg = v,
        "rtoe" => p.rear.static_toe_in_deg = v,
        "pre" => p.driveline.lsd_preload = v,
        "ramp" => p.driveline.lsd_ramp = v,
        "coast" => p.driveline.lsd_ramp_coast = v,
        "einert" => p.engine.inertia = v,
        "visc" => p.driveline.lsd_viscous = v,
        "viscmax" => p.driveline.lsd_viscous_max = v,
        "upcut" => p.driveline.upshift_cut = v,
        "engage" => p.driveline.engage_time = v,
        "synccut" => p.driveline.upshift_sync_cut = v,
        "flowk" => p.engine.throttle_flow_k = v,
        "f.rby1" => p.tyre_front.rby1 = v,
        "r.rby1" => p.tyre_rear.rby1 = v,
        "r.rby2" => p.tyre_rear.rby2 = v,
        "f.cy" => p.tyre_front.cy = v,
        "r.cy" => p.tyre_rear.cy = v,
        "f.ey" => p.tyre_front.ey = v,
        "r.ey" => p.tyre_rear.ey = v,
        "r.ex" => p.tyre_rear.ex = v,
        "r.cx" => p.tyre_rear.cx = v,
        "rrc" => p.rear.de_dion_mut().expect("de Dion rear").a_frame_apex.y = v,
        "t.rby1" => both(p, &|t| t.rby1 = v),
        "t.rby2" => both(p, &|t| t.rby2 = v),
        "t.rbx1" => both(p, &|t| t.rbx1 = v),
        "t.rbx2" => both(p, &|t| t.rbx2 = v),
        "t.rcy1" => both(p, &|t| t.rcy1 = v),
        "t.cy" => both(p, &|t| t.cy = v),
        "t.cx" => both(p, &|t| t.cx = v),
        "t.ey" => both(p, &|t| t.ey = v),
        "t.ex" => both(p, &|t| t.ex = v),
        // Rear relative to front (same compound): ky1 ratio and μ offset. Apply after the
        // front values.
        "r.kyr" => p.tyre_rear.ky1 = p.tyre_front.ky1 * v,
        "r.dmu" => {
            p.tyre_rear.muy = p.tyre_front.muy + v;
            p.tyre_rear.mux = p.tyre_front.mux + v;
        }
        "t.muy" => both(p, &|t| t.muy = v),
        "r.muy" => p.tyre_rear.muy = v,
        "r.mux" => p.tyre_rear.mux = v,
        "f.muy" => p.tyre_front.muy = v,
        "f.mux" => p.tyre_front.mux = v,
        "r.fz0" => p.tyre_rear.fz0 = v,
        "f.fz0" => p.tyre_front.fz0 = v,
        "r.ky1" => p.tyre_rear.ky1 = v,
        "f.ky1" => p.tyre_front.ky1 = v,
        "r.kx" => p.tyre_rear.kx = v,
        "t.muy_load" => both(p, &|t| t.muy_load = v),
        "r.muy_load" => p.tyre_rear.muy_load = v,
        "f.muy_load" => p.tyre_front.muy_load = v,
        "rdamp" => {
            let s = v / p.rear_coilover.bump_damping;
            p.rear_coilover.bump_damping = v;
            p.rear_coilover.rebound_damping *= s;
        }
        "fdamp" => {
            let s = v / p.front_coilover.bump_damping;
            p.front_coilover.bump_damping = v;
            p.front_coilover.rebound_damping *= s;
        }
        _ => panic!("unknown knob {name}"),
    }
}

/// Parse "a=1,b=2" into a modified copy of `base`.
pub fn apply(base: &CarParams, spec: &str) -> CarParams {
    let mut p = base.clone();
    apply_in(&mut p, spec);
    p
}

pub fn apply_in(p: &mut CarParams, spec: &str) {
    for kv in spec.split(',').filter(|s| !s.is_empty()) {
        let (k, v) = kv.split_once('=').expect("knob=value");
        set(p, k.trim(), v.trim().parse().expect("number"));
    }
}

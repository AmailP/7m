//! The roadster: the open-wheel roadster (`m7_physics::cars`, `CarParams::roadster`), the
//! first car, drawn by its own model (`car_view`). Its setups are the setups folder
//! itself and its files are written as before there was a second car.

use super::{Axle, CarCamera, CarDef, CarKind, EngineVoice};
use m7_physics::engine::EngineParams;
use m7_physics::CarParams;

pub static DEF: CarDef = CarDef {
    kind: CarKind::Roadster,
    key: "roadster",
    label: "roadster",
    params: CarParams::roadster,
    engines: &[("2.0", "2.0 l / 180 bhp"), ("1.6", "1.6 l / 135 bhp")],
    engine: |code| match code {
        "2.0" => Some(EngineParams::i4_2000()),
        "1.6" => Some(EngineParams::i4_1600()),
        _ => None,
    },
    engine_hint: "\"2.0\" (2.0 l / 180 bhp) or \"1.6\" (1.6 l / 135 bhp)",
    tyre_sets: None,
    shape: |_| &crate::contact::ROADSTER_SHAPE,
    // Driver's eyes in the right-hand seat, inside the helmet.
    camera: || CarCamera {
        chase_back: 6.0,
        chase_up: 2.1,
        chase_look: 0.7,
        chase_ahead: 2.0,
        eye: [-0.27, 0.97, 0.24],
    },
    speedo: (240.0, 40.0),
    // The 2.0 l twin-cam on open exhausts: deep, burbling, hard-edged on load.
    voice: EngineVoice {
        orders: [0.55, 0.30, 0.18, 0.15],
        edge: 3.0,
        hiss: 0.25,
        volume: 0.18,
        pulse: 0.0,
    },
    // The input shaping's own figure (`shaping::WHEEL_TURN`).
    wheel_turn: |_| crate::shaping::WHEEL_TURN,
    // Rack travel scales the 24.7 deg of the base car.
    autodrive_full_lock: Some(|p| (24.7 * p.steering.rack_travel / 0.050).to_radians()),
    setups_subdir: None,
    builtin_setups: crate::control::BUILTIN_SETUPS,
    body: crate::car_view::Body::Own(crate::car_view::spawn_roadster),
    paint: None,
    drawn_tyre: None,
    traction_axle: Axle::Rear,
    tunables: Vec::new,
    hidden_tunables: &[],
    tunable_ranges: &[],
    options: &[],
    // (The self-test's own lines are the roadster's.)
    selftest: None,
};

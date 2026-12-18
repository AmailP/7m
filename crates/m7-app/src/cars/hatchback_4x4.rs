//! The hatchback 4x4: the small 1980s hatchback with part-time four-wheel drive
//! (`m7_physics::cars::hatchback_4x4`), drawn from its vehicle model with a plain cabin.
//! Its 4x4 lever comes from its parameters (`CarKind::has_transfer`).

use super::{Axle, CarCamera, CarDef, CarKind, EngineVoice};
use crate::contact::CarShape;
use crate::vehicles::VehicleKind;
use m7_physics::CarParams;

mod selftest;

pub static DEF: CarDef = CarDef {
    kind: CarKind::Hatchback4x4,
    key: "hatchback-4x4",
    label: "hatchback 4x4",
    params: CarParams::hatchback_4x4,
    engines: &[("0.97", "965 cc / 48 CV")],
    engine: |code| (code == "0.97").then(m7_physics::cars::hatchback_4x4::engine),
    engine_hint: "\"0.97\", 965 cc / 48 CV",
    tyre_sets: None,
    shape: |_| &SHAPE,
    // A taller car: the chase camera a little further back and higher. The driver sits on
    // the left (left-hand drive), eyes about 1.17 m off the ground under the 1.46 m roof,
    // 0.5 m behind the windscreen's top and 0.6 m behind the steering wheel (`car_view`).
    camera: || CarCamera {
        chase_back: 6.6,
        chase_up: 2.4,
        chase_look: 0.9,
        chase_ahead: 2.0,
        eye: [-0.28, 1.17, -0.33],
    },
    // Top speed about 135 km/h.
    speedo: (160.0, 20.0),
    // A small pushrod four on a silenced exhaust: thinner and buzzier (more of the higher
    // orders), hardly any burble, softer on load, quieter.
    voice: EngineVoice {
        orders: [0.50, 0.40, 0.24, 0.05],
        edge: 1.6,
        hiss: 0.14,
        volume: 0.15,
        pulse: 0.0,
    },
    // From its steering gear: about 3.5 turns lock to lock.
    wheel_turn: super::wheel_turn_from_rack,
    autodrive_full_lock: None,
    setups_subdir: Some("hatchback-4x4"),
    builtin_setups: &[],
    body: crate::car_view::Body::Vehicle(
        VehicleKind::Hatchback4x4,
        &crate::car_view::HATCHBACK_CABIN,
    ),
    // Red.
    paint: Some(2),
    drawn_tyre: None,
    // (In front drive it is still watched at the rear, as before: its tuning and
    // self-test lines rest on that.)
    traction_axle: Axle::Rear,
    tunables: Vec::new,
    hidden_tunables: &[],
    // (Its clutch's default lies under the common range.)
    tunable_ranges: &[("driveline.clutch_capacity", 60.0, 400.0)],
    options: &[],
    selftest: Some(selftest::cases),
};

/// Its contact outline (`contact`; chassis frame: origin mid-wheelbase, the wheelbase 2.17 m, tracks
/// 1.254 / 1.258 m, 145-section tyres): the body is the whole box from bumper to bumper
/// (overhangs 0.585 / 0.635 m), the body's width (1.485 m), from the sills (0.18 m off
/// the ground) to the roof (1.46 m); the wheels sit inside it, so the wheel corners are
/// only the tyres below the sills (where a low kerb or a step meets them first). Ahead
/// of the front wheels the body's lower edge is its front apron's, 0.285 m off the
/// ground (the drawn body's lowest point there, measured: `cones::tests`), the tyres'
/// the ground.
const SHAPE: CarShape = CarShape {
    pieces: [
        (-1.72, 1.67, -0.74, 0.74, 0.285),
        (0.805, 1.365, -0.70, -0.555, 0.0),
        (0.805, 1.365, 0.555, 0.70, 0.0),
        (-1.365, -0.805, -0.70, -0.555, 0.0),
        (-1.365, -0.805, 0.555, 0.70, 0.0),
    ],
    piece_y: [
        (0.18, 1.40),
        (0.0, 0.18),
        (0.0, 0.18),
        (0.0, 0.18),
        (0.0, 0.18),
    ],
};

//! The city car: the small rear-engined city car of the 1960s (`m7_physics::cars::city_car`),
//! drawn from its vehicle model with its own cabin and a fabric roof that opens. Its
//! options: who changes gear on its gearbox without synchromesh, its tyres, its paint
//! (one of the period colours) and its roof.

use super::options::{self, CarOption, Choices, Flag, FlagHelp, Holder, Role, Saved};
use super::{Axle, CarCamera, CarDef, CarKind, EngineVoice, TyreSets};
use crate::contact::CarShape;
use crate::vehicles::VehicleKind;
use m7_physics::cars::city_car::{self as cc, TyreSet};
use m7_physics::tyre::TyreParams;
use m7_physics::CarParams;

mod selftest;

pub static DEF: CarDef = CarDef {
    kind: CarKind::CityCar,
    key: "city-car",
    label: "city car",
    params: CarParams::city_car,
    engines: &[("0.5", "499.5 cc twin / 18 CV")],
    engine: |code| (code == "0.5").then(m7_physics::cars::city_car::engine),
    engine_hint: "\"0.5\", 499.5 cc twin / 18 CV",
    tyre_sets: Some(TyreSets {
        keys: &["radial", "cross-ply"],
        name: |i| TyreSet::ALL[i].name(),
        on: |p| TyreSet::ALL.iter().position(|s| *s == set_of(&p.tyre_front)).unwrap_or(0),
        fit: fit_tyres,
    }),
    shape: |_| &SHAPE,
    // A very small car: the chase camera closer and lower. The driver sits on the left,
    // low and close to the screen: the eyes about 1.11 m off the ground under the 1.32 m
    // roof, 0.44 m behind the screen's top edge and 0.67 m behind its base
    // (`city_cabin`; the model's frame is 0.065 m ahead of the chassis frame and
    // 0.015 m above it).
    camera: || CarCamera {
        chase_back: 5.2,
        chase_up: 1.9,
        chase_look: 0.7,
        chase_ahead: 2.0,
        eye: crate::city_cabin::CHASSIS_EYE,
    },
    // Top speed about 95 km/h; the car's own speedometer reads to 120.
    speedo: (120.0, 20.0),
    // The air-cooled twin, both pistons rising together: one firing each crank
    // revolution, so the note sits an octave under a four's at the same speed, each beat
    // heard on its own at low speed (the pulses), with the fan's and the valve gear's
    // clatter over it (more hiss), soft on load.
    voice: EngineVoice {
        // (Firing evenly: nothing at half the firing frequency.)
        orders: [0.62, 0.34, 0.20, 0.0],
        edge: 2.2,
        hiss: 0.30,
        volume: 0.17,
        pulse: 0.55,
    },
    // From its steering gear: about 2.5 turns lock to lock.
    wheel_turn: super::wheel_turn_from_rack,
    autodrive_full_lock: None,
    setups_subdir: Some("city-car"),
    builtin_setups: &[],
    body: crate::car_view::Body::Vehicle(VehicleKind::CityCar, &crate::city_cabin::CABIN),
    // (Its paint option's.)
    paint: None,
    drawn_tyre: None,
    // (The rear wheels it drives.)
    traction_axle: Axle::Rear,
    // (Its tyre model takes the inflation pressure; its radial rates are the pressures'.)
    tunables: crate::tuning::pressure_tunables::<Pressure>,
    // (Its rear springs sit on its swinging arms: the physics does not settle the car on
    // a moved perch there.)
    hidden_tunables: &["rear.perch_offset"],
    // (Its clutch and brakes are a small car's: their defaults lie under the common
    // ranges.)
    tunable_ranges: &[
        ("driveline.clutch_capacity", 30.0, 200.0),
        ("brakes.max_torque", 500.0, 4000.0),
    ],
    options: &[
        CarOption {
            label: "Gear changes",
            role: Role::ShiftAssist,
            choices: Choices::Fixed(&[
                (
                    "assisted",
                    Some("no synchromesh: the car double-declutches and matches the revs for you (a change takes 1 to 2 s)"),
                ),
                (
                    "by hand",
                    Some("the lever does only what you do: shift once for neutral, bring the engine to the next gear's speed, shift again (see the manual)"),
                ),
            ]),
            hover: None,
            wrap: false,
            // (On unless turned off.)
            default: 0,
            holder: Holder::Sim {
                get: |s| usize::from(!s.shift_assist),
                put: |s, v| s.set_shift_assist(v == 0),
            },
            saved: Some(Saved {
                key: "shift_assist",
                write: |v| serde_json::json!(v == 0),
                read: |v| v.as_bool().map(|on| usize::from(!on)),
            }),
            flag: Some(Flag::Switch {
                name: "--no-shift-assist",
                choice: 1,
                help: FlagHelp {
                    about: "The city car's gearbox by hand this run: the lever does only what you do, you\n\
                            match the revs (docs/manual.md).",
                    default: "the shift assist as last left in the drawer",
                    example: "--car city-car --no-shift-assist",
                },
            }),
        },
        CarOption {
            label: "Tyres",
            role: Role::Tyres,
            choices: Choices::TyreSets,
            hover: Some("fit this set to all four wheels at the present pressures (kept in a saved setup)"),
            wrap: false,
            default: 0,
            // (A setup keeps the set, `car.json` does not.)
            holder: Holder::Fitted,
            saved: None,
            flag: None,
        },
        CarOption {
            label: "Paint",
            role: Role::Paint,
            // (The cabin's dashboard is the body's colour.)
            choices: Choices::Palette(crate::vehicles::CLASSIC_COLOURS),
            hover: None,
            wrap: true,
            default: CITY_CAR_COLOUR,
            holder: Holder::Store,
            saved: Some(Saved {
                key: "city_car_paint",
                write: options::write_palette_name,
                read: |v| v.as_str().and_then(paint_by_name),
            }),
            flag: Some(Flag::Value {
                name: "--paint",
                value: "NAME",
                parse: |a| paint_by_name(&a.replace('-', "_")),
                names: |_| options::palette_names(crate::vehicles::CLASSIC_COLOURS),
                help: FlagHelp {
                    about: "The city car's paint this run.",
                    default: "the paint last chosen in the drawer",
                    example: "--car city-car --paint ivory",
                },
            }),
        },
        CarOption {
            label: "Sunroof",
            role: Role::Roof,
            choices: Choices::Fixed(&[
                (
                    "closed",
                    Some("the fabric roof drawn forward and clipped to the screen's top"),
                ),
                (
                    "open",
                    Some("the fabric roof folded back over the rear seats (the sunroof key does the same)"),
                ),
            ]),
            hover: None,
            wrap: false,
            // (Closed unless opened.)
            default: 0,
            holder: Holder::Store,
            saved: Some(Saved {
                key: "sunroof",
                write: |v| serde_json::json!(if v == 1 { "open" } else { "closed" }),
                read: |v| v.as_str().and_then(sunroof_by_name).map(usize::from),
            }),
            flag: Some(Flag::Value {
                name: "--sunroof",
                value: "STATE",
                parse: |a| sunroof_by_name(a).map(usize::from),
                names: |_| vec!["open".into(), "closed".into()],
                help: FlagHelp {
                    about: "The city car's fabric roof this run.",
                    default: "as it was last left",
                    example: "--car city-car --sunroof open",
                },
            }),
        },
    ],
    selftest: Some(selftest::cases),
};

/// The city car's paint unless another is chosen: red.
const CITY_CAR_COLOUR: usize = 2;

/// The fabric roof's state by name: `open` or `closed`.
pub fn sunroof_by_name(name: &str) -> Option<bool> {
    match name.trim() {
        "open" => Some(true),
        "closed" => Some(false),
        _ => None,
    }
}

/// One of the city car's period paints by name.
pub fn paint_by_name(name: &str) -> Option<usize> {
    crate::vehicles::PALETTE[..crate::vehicles::CLASSIC_COLOURS]
        .iter()
        .position(|(n, _)| *n == name.trim())
}

// Its tyres: two sets (`m7_physics::cars::city_car::TyreSet`) on one pressure law.

/// The pressure of a tyre [bar], from its radial rate (proportional to it).
fn pressure(t: &TyreParams) -> f64 {
    t.k_radial / cc::k_radial(1.0)
}

/// Which set a tyre is of (the carcass' fore-aft rate tells them apart; no tunable
/// changes it).
fn set_of(t: &TyreParams) -> TyreSet {
    let cross = TyreSet::CrossPly.tyres().0.carcass_kx;
    if (t.carcass_kx - cross).abs() < 1e-6 * cross {
        TyreSet::CrossPly
    } else {
        TyreSet::Radial
    }
}

/// Fit set `i`: every tyre setting of both axles goes to that set's own values at the
/// present pressures.
fn fit_tyres(p: &mut CarParams, i: usize) {
    let (f, r) = TyreSet::ALL[i].tyres_at(pressure(&p.tyre_front), pressure(&p.tyre_rear));
    p.tyre_front = f;
    p.tyre_rear = r;
}

/// Its tyres' pressure law (`tuning::pressure_tunables`).
struct Pressure;

impl crate::tuning::PressureLaw for Pressure {
    fn pressure(t: &TyreParams) -> f64 {
        pressure(t)
    }

    /// Everything the pressure sets in the tyre's model (radial rate, cornering stiffness
    /// and the carcass' side rate, rolling resistance) follows by its own law.
    fn inflate(t: &mut TyreParams, bar: f64) {
        let old = pressure(t);
        if old <= 0.0 || bar <= 0.0 {
            return;
        }
        let exponent = match set_of(t) {
            TyreSet::Radial => 0.4,
            TyreSet::CrossPly => 0.5,
        };
        let k = cc::cornering_pressure_factor(bar, exponent)
            / cc::cornering_pressure_factor(old, exponent);
        t.k_radial = cc::k_radial(bar);
        t.ky1 *= k;
        t.carcass_ky *= k;
        t.rolling_resistance *=
            cc::rolling_resistance_at(1.0, bar) / cc::rolling_resistance_at(1.0, old);
    }
}

/// Its contact outline (`contact`; chassis frame: origin mid-wheelbase, the wheelbase 1.84 m, tracks 1.121 /
/// 1.135 m, 125-section tyres of 0.255 m radius): the body is the whole box from bumper to
/// bumper (2.97 m, overhangs 0.50 / 0.63 m), the body's width (1.32 m), from the sills
/// (0.19 m off the ground) to the roof (1.32 m); the wheels sit inside it, so the wheel
/// corners are only the tyres below the sills. Ahead of the front wheels the body's lower
/// edge is its front apron's, 0.225 m off the ground (the drawn body's lowest point
/// there, measured: `cones::tests`), the tyres' the ground.
const SHAPE: CarShape = CarShape {
    pieces: [
        (-1.55, 1.42, -0.66, 0.66, 0.225),
        (0.665, 1.175, -0.625, -0.498, 0.0),
        (0.665, 1.175, 0.498, 0.625, 0.0),
        (-1.175, -0.665, -0.63, -0.505, 0.0),
        (-1.175, -0.665, 0.505, 0.63, 0.0),
    ],
    piece_y: [
        (0.19, 1.28),
        (0.0, 0.19),
        (0.0, 0.19),
        (0.0, 0.19),
        (0.0, 0.19),
    ],
};

//! The cup hatchback: the five-door front-drive supermini of about 2000 prepared for club
//! circuit racing (`assets/cars/peperina/car.ron`), drawn from its file
//! (`car_view::Body::File`), its bare cabin with it (a race seat, a cage, a rev counter with
//! shift lights). Its options: its tyres and engine, which it keeps from one choice of it to
//! the next (`Holder::Kept`), and its livery.

use super::options::{self, CarOption, Choices, Flag, FlagHelp, Holder, Role, Saved};
use super::{Axle, CarCamera, CarDef, CarKind, EngineVoice, LookBack};
use crate::vehicles::VehicleKind;
use m7_physics::CarParams;

mod selftest;

pub static DEF: CarDef = CarDef {
    kind: CarKind::Peperina,
    key: "peperina",
    label: "la Peperina",
    engines: &[("1.6c", "1.6 cup / 130 bhp"), ("1.6f", "1.6 free intake / 168 bhp")],
    tyres: &["slick", "road"],
    engine_hint: "\"1.6c\" (cup, 130 bhp) or \"1.6f\" (free intake, 168 bhp)",
    // A low car: the chase camera a little lower than the hatchback's. The driver sits on
    // the left in a race seat, low and back: the eyes about 1.05 m off the ground under
    // the 1.34 m roof (helmet clear of the cage's roof bars), about 0.5 m behind the
    // steering wheel's centre: the file's `camera_forward`, [-0.21, 1.08, -0.36] in the
    // model's frame, on the car at rest on its slicks (the file's `m7_chassis_origin`).
    camera: || CarCamera {
        chase_back: 6.3,
        chase_up: 2.1,
        chase_look: 0.8,
        chase_ahead: 2.0,
        eye: [-0.131043, 1.073646, -0.36],
        // (The seated driver's figures, more than a harnessed driver in a bucket seat
        // could turn: a liberty, so that the view back is of use; an assumption.)
        look_back: LookBack::SEATED,
    },
    // Top speed about 213 km/h on the cup engine (power-limited; fifth reaches about 226
    // at the limiter).
    speedo: (240.0, 40.0),
    // The race four on a free tubular exhaust: the roadster's open-pipe hardness and more
    // (a rasp on load), louder, more induction noise through the single throttle; firing
    // evenly (no half order).
    voice: EngineVoice {
        orders: [0.55, 0.36, 0.24, 0.0],
        edge: 3.6,
        hiss: 0.30,
        volume: 0.21,
        pulse: 0.0,
    },
    wheel_turn: super::wheel_turn_from_rack,
    autodrive_full_lock: None,
    setups_subdir: Some("peperina"),
    builtin_setups: &[],
    body: crate::car_view::Body::File(Some(VehicleKind::Peperina)),
    // (Its livery option's.)
    paint: None,
    drawn_tyre: Some(drawn_tyre),
    // (The front wheels it drives.)
    traction_axle: Axle::Front,
    tunables,
    // (Its radial rates are its pressures', `tuning::pressure_tunables`.)
    hidden_tunables: &[],
    // (The race car's rear-line valve puts over 90 % of the braking in front:
    // its file's `rear_valve`.)
    tunable_ranges: &[("brakes.bias", 0.70, 0.98)],
    options: &[
        CarOption {
            label: "Tyres",
            role: Role::Tyres,
            choices: Choices::TyreSets,
            hover: Some("fit this set to all four wheels at its usual pressures (saved for the next run, kept in a saved setup)"),
            wrap: false,
            default: 0,
            holder: Holder::Kept,
            saved: Some(Saved {
                key: "peperina_tyres",
                write: |v| serde_json::json!(tyre_key(v)),
                read: |v| v.as_str().and_then(tyres_by_key),
            }),
            flag: Some(Flag::Value {
                name: "--tyres",
                value: "SET",
                parse: tyres_by_key,
                names: options::tyre_set_keys,
                help: FlagHelp {
                    about: "La Peperina's tyres this run.",
                    default: "as last fitted (slick)",
                    example: "--car peperina --tyres road",
                },
            }),
        },
        CarOption {
            label: "Engine",
            role: Role::Engine,
            choices: Choices::Engines,
            hover: Some("swap the engine (the engine key does the same; saved for the next run)"),
            wrap: false,
            default: 0,
            holder: Holder::Kept,
            saved: Some(Saved {
                key: "peperina_engine",
                write: |v| serde_json::json!(DEF.engines[v % DEF.engines.len()].0),
                read: |v| v.as_str().and_then(engine_index),
            }),
            flag: Some(Flag::Value {
                name: "--engine",
                value: "CODE",
                parse: engine_index,
                names: options::engine_codes,
                help: FlagHelp {
                    about: "La Peperina's engine this run: the cup engine or the free intake.",
                    default: "as last fitted (1.6c)",
                    example: "--car peperina --engine 1.6f",
                },
            }),
        },
        CarOption {
            label: "Livery",
            role: Role::Paint,
            choices: Choices::Palette(crate::vehicles::PALETTE.len()),
            hover: None,
            wrap: true,
            default: PEPERINA_LIVERY,
            holder: Holder::Store,
            saved: Some(Saved {
                key: "peperina_livery",
                write: options::write_palette_name,
                read: |v| {
                    v.as_str()
                        .and_then(|n| crate::vehicles::PALETTE.iter().position(|(p, _)| *p == n))
                },
            }),
            flag: Some(Flag::Value {
                name: "--livery",
                value: "COLOUR",
                parse: livery_by_name,
                names: |_| options::palette_names(crate::vehicles::PALETTE.len()),
                help: FlagHelp {
                    about: "La Peperina's livery this run: a palette colour by name or number\n\
                            (0 to 15; a larger number goes round again), the colour of the body.",
                    default: "the livery last chosen in the drawer (red)",
                    example: "--car peperina --livery sea-blue",
                },
            }),
        },
    ],
    selftest: Some(selftest::cases),
};

/// The cup hatchback's livery unless another is chosen: red and white.
const PEPERINA_LIVERY: usize = 2;

/// One of its tyre sets by key, by index.
fn tyres_by_key(key: &str) -> Option<usize> {
    crate::tuning::tyres_by_key(CarKind::Peperina, key).map(|s| s.index)
}

/// One of its engines by code (`1.6c`, `1.6f`), by index.
fn engine_index(code: &str) -> Option<usize> {
    DEF.engines.iter().position(|(c, _)| *c == code.trim())
}

/// A livery by palette index or name (`vehicles::palette_index`; `-` reads as `_`).
pub fn livery_by_name(name: &str) -> Option<usize> {
    crate::vehicles::palette_index(&name.trim().replace('-', "_"))
}

/// The key of its tyre set `i` (round again past the last).
fn tyre_key(i: usize) -> &'static str {
    let sets = crate::tuning::tyre_choices(CarKind::Peperina);
    sets[i % sets.len()].key()
}

/// Which of its tyre sets is on: a place in its file's list.
fn fitted(p: &CarParams) -> usize {
    CarKind::Peperina.file().fitted_tyres(p)
}

/// The section widths of its tyre sets [m], in its file's order: the slick 20.0x8.0-13 and the
/// road 175/65 R14.
const SECTIONS: [f64; 2] = [0.203, 0.175];

/// The tyre its wheels are drawn as: (radius, section width) [m] of the set on its front
/// axle (slick or road).
fn drawn_tyre(p: &CarParams) -> (f64, f64) {
    (p.tyre_front.radius, SECTIONS[fitted(p)])
}

/// Its own tunables: its tyre pressures and the bar inside its twist beam.
fn tunables() -> Vec<crate::tuning::Tunable> {
    use crate::tuning::{Group, Tunable};
    let mut v = crate::tuning::pressure_tunables();
    v.push(Tunable {
        name: "rear.beam_bar_mm",
        label: "Rear bar in the beam",
        group: Group::RollAlignment,
        rebuild: true,
        unit: "mm",
        min: 0.0,
        max: 32.0,
        desc: "Diameter of the solid anti-roll bar welded inside the rear twist beam (0: the plain beam). The beam's own torsion is already a rear anti-roll bar; the bar adds to it as the fourth power of its diameter (the default bar about quadruples it). More: less rear grip, more turn-in and lift-off rotation, the inside rear wheel goes light sooner. Geometry change: brief hitch.",
        get: bar_mm,
        set: set_bar_mm,
    });
    v
}

/// The diameter [mm] of the bar welded into the twist beam, read back from the beam's
/// torsion rate (`m7_physics::axle::InnerBar`; 0: none, the plain beam).
fn bar_mm(p: &CarParams) -> f64 {
    let beam = p.rear.twist_beam();
    1000.0 * beam.and_then(|t| t.bar_diameter()).unwrap_or(0.0)
}

fn set_bar_mm(p: &mut CarParams, mm: f64) {
    if let m7_physics::params::Suspension::TwistBeam(t) = &mut p.rear.suspension {
        t.set_bar_diameter(mm / 1000.0);
    }
}

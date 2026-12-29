//! The bus: the forward-control, rear-engined bus of the early 1960s with a row of side
//! windows (`assets/cars/bus/car.ron`), an air-cooled 1.5 litre flat four behind the rear
//! axle, four speeds, swing half-axles with reduction gears in the hubs. Drawn from its
//! file (`car_view::Body::File`) on the physics' wheels, cabin and all. One engine, one set
//! of tyres; its one option is its paint.
//!
//! The drawn body is 4.28 m long, 1.75 m wide over the bumpers and 1.925 m high, as the
//! physics.

use super::options::{self, CarOption, Choices, Flag, FlagHelp, Holder, Role, Saved};
use super::{Axle, CarCamera, CarDef, CarKind, EngineVoice, LookBack};
use crate::vehicles::VehicleKind;
use m7_physics::params::Suspension;

mod selftest;

pub static DEF: CarDef = CarDef {
    kind: CarKind::Bus,
    key: "bus",
    label: "il Bus",
    engines: &[("1.5", "1.5 flat four / 44 PS")],
    tyres: &["cross-ply"],
    engine_hint: "\"1.5\", 1.5 flat four / 44 PS",
    // A tall box, 1.94 m to the roof: the chase camera further back and higher than the
    // other cars', looking at the waist, so the road ahead shows over the roof. The
    // driver sits on the left over the front axle, the eyes 1.62 m over the model's
    // ground, 0.8 m behind the screen: the file's `camera_forward`, [1.02, 1.62, -0.40] in
    // the model's frame, on the bus at rest (the file's `m7_chassis_origin`).
    camera: || CarCamera {
        chase_back: 8.4,
        chase_up: 3.5,
        chase_look: 1.3,
        chase_ahead: 2.0,
        eye: [1.079961, 1.606147, -0.40],
        look_back: LookBack::SEATED,
    },
    // Top speed about 113 km/h in the model (the maker's figure 105).
    speedo: (120.0, 20.0),
    // An air-cooled flat four firing evenly every 180 degrees: a four's firing frequency
    // (two firings a revolution, from the engine's own cylinders and angles). The pipes
    // from the two banks to the one silencer are of unequal length, which gives the note
    // a share at half the firing frequency and a soft beat; the cooling fan and the
    // valve gear behind thin sheet metal are heard over it (more hiss than the
    // water-cooled fours). The weights are chosen by analogy with the other cars' (between
    // the hatchback's four and the city car's air-cooled twin); assumed: no recording
    // was used and nobody has listened to it yet.
    voice: EngineVoice {
        orders: [0.54, 0.30, 0.16, 0.16],
        edge: 1.9,
        hiss: 0.26,
        volume: 0.16,
        pulse: 0.22,
    },
    // From its steering gear: 2.8 turns lock to lock (the maker's figure, in the physics).
    wheel_turn: super::wheel_turn_from_rack,
    autodrive_full_lock: None,
    setups_subdir: Some("bus"),
    builtin_setups: &[],
    body: crate::car_view::Body::File(Some(VehicleKind::Berta)),
    // (Its paint option's.)
    paint: None,
    // (The body's wheels are drawn at the physics' 7.00-14: 8 mm more diameter and 28 mm
    // more section than the parked van's.)
    drawn_tyre: Some(|p| (p.tyre_front.radius, TYRE_WIDTH)),
    // (The rear wheels it drives.)
    traction_axle: Axle::Rear,
    tunables,
    // Its springs are torsion bars inside the axles (`front.torsion_rate`,
    // `rear.torsion_rate` below): the common coil spring rates are zero on it. The common
    // perch offset's text speaks of a spring perch; on a torsion bar the same figure
    // would be an arc at the arm's end set by turning the bar in its splines, which no
    // test has tried on these two axles: left out.
    hidden_tunables: &[
        "front.spring_rate",
        "rear.spring_rate",
        "front.perch_offset",
        "rear.perch_offset",
    ],
    // (Its final drive as the game has it is the ring and pinion times the reduction
    // gears in the hubs, 5.51 together: past the common range's 5.5.)
    tunable_ranges: &[("driveline.final_drive", 3.5, 7.0)],
    options: &[CarOption {
        label: "Paint",
        role: Role::Paint,
        // (The period colours the parked vans wear, under the white upper half.)
        choices: Choices::Palette(crate::vehicles::CLASSIC_COLOURS),
        hover: Some("the lower body's colour; the upper half, the roof and the V on the front are white"),
        wrap: true,
        default: BUS_COLOUR,
        holder: Holder::Store,
        saved: Some(Saved {
            key: "bus_paint",
            write: options::write_palette_name,
            read: |v| v.as_str().and_then(paint_by_name),
        }),
        flag: Some(Flag::Value {
            name: "--paint",
            value: "NAME",
            parse: paint_by_name,
            names: |_| options::palette_names(crate::vehicles::CLASSIC_COLOURS),
            help: FlagHelp {
                about: "The bus's paint this run, when the bus is the car driven (--car bus, or the car\n\
                        last chosen): the lower body's colour under the white upper half.",
                default: "the paint last chosen in the drawer",
                example: "--car bus --paint mint",
            },
        }),
    }],
    selftest: Some(selftest::cases),
};

/// The bus's paint unless another is chosen: sea blue under white.
const BUS_COLOUR: usize = 5;

/// One of the bus's paints by name (`-` reads as `_`).
pub fn paint_by_name(name: &str) -> Option<usize> {
    let name = name.trim().replace('-', "_");
    crate::vehicles::PALETTE[..crate::vehicles::CLASSIC_COLOURS]
        .iter()
        .position(|(n, _)| *n == name)
}

/// The torsion rate of an axle's springs [Nm/rad per wheel] (0 for another suspension).
fn torsion_rate(s: &Suspension) -> f64 {
    match s {
        Suspension::TwinTrailingArm(t) => t.torsion_rate,
        Suspension::SwingAxle(a) => a.torsion_rate,
        _ => 0.0,
    }
}

fn set_torsion_rate(s: &mut Suspension, v: f64) {
    match s {
        Suspension::TwinTrailingArm(t) => t.torsion_rate = v,
        Suspension::SwingAxle(a) => a.torsion_rate = v,
        _ => {}
    }
}

/// Its own tunables: its tyre pressures (which set the tyres' radial rates and, in this
/// car's model, nothing else) and its torsion springs by their rates at the bars.
fn tunables() -> Vec<crate::tuning::Tunable> {
    use crate::tuning::{pressure_of, Group, Tunable};
    let pressure_desc = "Inflation pressure (the maker's 2.0 front / 2.3 rear in the old gauge unit, 1.96 / 2.26 bar, up to three quarters of the payload; 2.75 bar at the rear fully laden). In this car's tyre model the pressure sets the tyre's radial rate only: lower is a softer tyre, the bus sits lower on it and rides softer. Cornering stiffness, grip and rolling resistance are taken at the maker's pressures and do not follow it.";
    vec![
        Tunable {
            name: "tyre.front.pressure",
            label: "Pressure",
            group: Group::TyresFront,
            rebuild: false,
            unit: "bar",
            min: 1.4,
            max: 3.0,
            desc: pressure_desc,
            get: |p| pressure_of(&p.tyre_front),
            set: |p, v| p.tyre_front.inflate(v),
        },
        Tunable {
            name: "tyre.rear.pressure",
            label: "Pressure",
            group: Group::TyresRear,
            rebuild: false,
            unit: "bar",
            min: 1.4,
            max: 3.0,
            desc: pressure_desc,
            get: |p| pressure_of(&p.tyre_rear),
            set: |p, v| p.tyre_rear.inflate(v),
        },
        Tunable {
            name: "front.torsion_rate",
            label: "Front torsion leaves",
            group: Group::Springs,
            rebuild: true,
            unit: "Nm/rad",
            // The ends as front ride frequencies unladen (the frequency goes with the
            // square root of the rate; 1539 Nm/rad is 1.49 Hz): 500 Nm/rad is 0.85 Hz,
            // just under the first estimate of these leaves (an assumed leaf section,
            // 538 Nm/rad, 0.88 Hz), so that setup can still be tried; 3000 Nm/rad is
            // 2.08 Hz, the front riding 1.2 times the rear's 1.71 Hz, the flat-ride
            // guideline's far end turned round.
            min: 500.0,
            max: 3000.0,
            desc: "Torsion rate of the two packs of leaves working one front wheel (1539 Nm/rad as fitted: no figure for the leaves was found, so it is set from a ride guideline, the front riding at the rear's frequency over 1.15). The arms are 0.28 m long, so at the wheel this is its rate over 0.078: 19.6 kN/m as fitted. Stiffer: less roll and dive, more load transfer at the front (more understeer). Geometry change: brief hitch.",
            get: |p| torsion_rate(&p.front.suspension),
            set: |p, v| set_torsion_rate(&mut p.front.suspension, v),
        },
        Tunable {
            name: "rear.torsion_rate",
            label: "Rear torsion bar",
            group: Group::Springs,
            rebuild: true,
            unit: "Nm/rad",
            min: 5000.0,
            max: 20000.0,
            desc: "Torsion rate of one rear bar (about 10.2 kNm/rad as fitted: 29 mm, 0.54 m working length). The spring plate is 0.45 m long and the wheel moves 1.28 times as far as the plate's end, so at the wheel this comes to 30 kN/m as fitted. Stiffer: less squat, more load transfer at the rear (the tail lets go sooner), and the swing axles jack the tail up less far. Geometry change: brief hitch.",
            get: |p| torsion_rate(&p.rear.suspension),
            set: |p, v| set_torsion_rate(&mut p.rear.suspension, v),
        },
    ]
}

/// Its tyres' section (7.00-14) [m].
const TYRE_WIDTH: f64 = 7.00 * 0.0254;

//! The saloon: the mid-size three-box family saloon of the mid 1970s
//! (`m7_physics::cars::saloon`), a 2.3 litre V6 in front, four speeds, rear drive, a rigid
//! rear axle on four links. Drawn from its vehicle model as a four-door on the physics'
//! wheels (`vehicles::build_driven_saloon`), with its own cabin (`cabin`). One engine,
//! one set of tyres; its one option is its paint.
//!
//! The drawn body has the parked saloon's length: 4.27 m, where the physics uses the
//! published 4.34 m. The 70 mm are in the overhangs (the model's wheelbase is 2.58 m and
//! its tracks 1.42 m, the physics' 2.579 m and 1.422 m: within 2 mm), so the contact
//! outline below, which follows what is drawn, is 70 mm shorter than the published car.

use super::options::{self, CarOption, Choices, Flag, FlagHelp, Holder, Role, Saved};
use super::{Axle, CarCamera, CarDef, CarKind, EngineVoice};
use crate::contact::CarShape;
use crate::vehicles::VehicleKind;
use m7_physics::cars::saloon as sa;
use m7_physics::CarParams;

pub mod cabin;
mod selftest;

pub static DEF: CarDef = CarDef {
    kind: CarKind::Saloon,
    key: "saloon",
    label: "saloon",
    params: CarParams::saloon,
    engines: &[("2.3v6", "2.3 V6 / 108 PS")],
    engine: |code| (code == "2.3v6").then(sa::engine),
    engine_hint: "\"2.3v6\", 2.3 V6 / 108 PS",
    tyre_sets: None,
    shape: |_| shape(),
    // A long, low three-box car: the chase camera a little further back than the
    // hatchback's. The driver sits on the left, the eyes 1.11 m over the model's ground
    // (seat base and seated eye height, `cabin::EYE_MODEL`), 0.41 m behind the screen's
    // top edge.
    camera: || CarCamera {
        chase_back: 7.0,
        chase_up: 2.3,
        chase_look: 0.85,
        chase_ahead: 2.0,
        eye: cabin::eye(),
    },
    // Top speed about 176 km/h in the model (the maker's figure 173).
    speedo: (200.0, 20.0),
    // A pushrod V6 firing evenly every 120 degrees on a silenced exhaust: three firings a
    // revolution, so the note sits half as high again as a four's at the same speed;
    // smooth (no half order, no separate pulses), soft on load, quiet. The weights are
    // chosen by analogy with the other cars' (a smooth six: no half order, no pulse, less
    // edge than the fours); assumed: no recording was used and nobody has listened to it
    // yet.
    voice: EngineVoice {
        orders: [0.58, 0.30, 0.16, 0.0],
        edge: 1.5,
        hiss: 0.12,
        volume: 0.15,
        pulse: 0.0,
    },
    // From its steering gear: 4.0 turns lock to lock (the physics' assumption).
    wheel_turn: super::wheel_turn_from_rack,
    autodrive_full_lock: None,
    setups_subdir: Some("saloon"),
    // (Only its default: the car has nothing fitted to change that would make a second
    // setup more than a few numbers moved.)
    builtin_setups: &[],
    body: crate::car_view::Body::Vehicle(VehicleKind::Saloon, &cabin::CABIN),
    // (Its paint option's.)
    paint: None,
    // (The body's wheels are drawn at the physics' 185/70 R13.)
    drawn_tyre: Some(|p| (p.tyre_front.radius as f32, sa::TYRE_WIDTH as f32)),
    // (The rear wheels it drives.)
    traction_axle: Axle::Rear,
    tunables,
    // Its springs sit on the lower arms, so the common "spring rate (at the unit)" would
    // name a figure that is neither the spring's nor the wheel's: its own two give the
    // rate at the spring. A rigid axle has no camber or toe to set.
    hidden_tunables: &[
        "front.spring_rate",
        "rear.spring_rate",
        "rear.camber_deg",
        "rear.toe_in_deg",
    ],
    tunable_ranges: &[],
    options: &[CarOption {
        label: "Paint",
        role: Role::Paint,
        // (Any colour of the palette, as the parked saloons wear them; the odd ones come
        // with the black roof covering, `vehicles::vinyl_roof`.)
        choices: Choices::Palette(crate::vehicles::PALETTE.len()),
        hover: Some(
            "the body's colour; every second one comes with a black vinyl roof, as on the parked saloons",
        ),
        wrap: true,
        default: SALOON_COLOUR,
        holder: Holder::Store,
        saved: Some(Saved {
            key: "saloon_paint",
            write: options::write_palette_name,
            read: |v| v.as_str().and_then(paint_by_name),
        }),
        flag: Some(Flag::Value {
            name: "--paint",
            value: "NAME",
            parse: paint_by_name,
            names: |_| options::palette_names(crate::vehicles::PALETTE.len()),
            help: FlagHelp {
                about: "The saloon's paint this run, when the saloon is the car driven (--car saloon, or\n\
                        the car last chosen): every second colour comes with a black vinyl roof.",
                default: "the paint last chosen in the drawer",
                example: "--car saloon --paint bronze",
            },
        }),
    }],
    selftest: Some(selftest::cases),
};

/// The saloon's paint unless another is chosen: mustard, the roof in the body's colour.
const SALOON_COLOUR: usize = 6;

/// One of the saloon's paints by name (`-` reads as `_`).
pub fn paint_by_name(name: &str) -> Option<usize> {
    let name = name.trim().replace('-', "_");
    crate::vehicles::PALETTE
        .iter()
        .position(|(n, _)| *n == name)
}

/// The pressure of one of its tyres [bar], from its radial rate (proportional to it:
/// `m7_physics::cars::saloon::k_radial`).
fn pressure(t: &m7_physics::tyre::TyreParams) -> f64 {
    t.k_radial / sa::k_radial(1.0)
}

/// The lever ratios of its springs along their arms (spring travel per travel of the
/// arm's outer end, where the physics has the unit): the rate at the spring is the
/// unit's over the ratio squared.
fn front_lever() -> f64 {
    sa::FRONT_SPRING_LEVER
}

fn rear_lever() -> f64 {
    sa::rear_spring_lever()
}

/// Its own tunables: its tyre pressures (which set the tyres' radial rates and, in this
/// car's model, nothing else) and its two pairs of coil springs by their rates at the
/// spring.
fn tunables() -> Vec<crate::tuning::Tunable> {
    use crate::tuning::{Group, Tunable};
    let pressure_desc = "Inflation pressure (1.8 front / 2.0 rear assumed as the usual figures for the size). In this car's tyre model the pressure sets the tyre's radial rate only: lower is a softer tyre, the car sits lower on it and rides softer. Cornering stiffness, grip and rolling resistance are taken at the usual pressures and do not follow it.";
    vec![
        Tunable {
            name: "tyre.front.pressure",
            label: "Pressure",
            group: Group::TyresFront,
            rebuild: false,
            unit: "bar",
            min: 1.2,
            max: 2.6,
            desc: pressure_desc,
            get: |p| pressure(&p.tyre_front),
            set: |p, v| p.tyre_front.k_radial = sa::k_radial(v),
        },
        Tunable {
            name: "tyre.rear.pressure",
            label: "Pressure",
            group: Group::TyresRear,
            rebuild: false,
            unit: "bar",
            min: 1.2,
            max: 2.6,
            desc: pressure_desc,
            get: |p| pressure(&p.tyre_rear),
            set: |p, v| p.tyre_rear.k_radial = sa::k_radial(v),
        },
        Tunable {
            name: "front.coil_spring_rate",
            label: "Front spring (at the spring)",
            group: Group::Springs,
            rebuild: true,
            unit: "N/m",
            min: 30e3,
            max: 80e3,
            desc: "Rate of the front coil spring itself (48.2 kN/m as fitted). It sits on the lower arm at 0.61 of the arm's length, so at the ball joint it acts as 0.38 of this (about 18 kN/m). Stiffer: less roll and dive, more load transfer at the front (more understeer). Geometry change: brief hitch.",
            get: |p| p.front_coilover.rate / front_lever().powi(2),
            set: |p, v| p.front_coilover.rate = v * front_lever().powi(2),
        },
        Tunable {
            name: "rear.coil_spring_rate",
            label: "Rear spring (at the spring)",
            group: Group::Springs,
            rebuild: true,
            unit: "N/m",
            min: 15e3,
            max: 45e3,
            desc: "Rate of the rear coil spring itself (25 kN/m: an assumed figure, no rate was found for this car). It sits on the lower trailing arm at 0.77 of the arm's length, so at the arm's axle end it acts as 0.59 of this (about 14.7 kN/m). Stiffer: less squat, more load transfer at the rear (the tail lets go sooner). Geometry change: brief hitch.",
            get: |p| p.rear_coilover.rate / rear_lever().powi(2),
            set: |p, v| p.rear_coilover.rate = v * rear_lever().powi(2),
        },
    ]
}

/// The drawn body in the chassis frame [m]: its overhangs from the axles (0.76 m in front,
/// 0.93 m behind, the parked saloon's shell: `vehicles::spec`), its sills (the driven
/// shell's own figure, `vehicles::SALOON_SILL`, which gives its basis: 0.144 m off the
/// road on the physics' wheels, where the physics has its sill contact points), the
/// front lower edge (the front valance's lowest point across the middle of the width,
/// measured on the driven mesh: `cones::tests`) and roof over the model's ground, and
/// the model's wheel-centre height.
const OVERHANG: (f64, f64) = (0.76, 0.93);
const SILL: f64 = crate::vehicles::SALOON_SILL as f64;
const FRONT: f64 = 0.42;
const ROOF: f64 = 1.36;
const MODEL_AXLE: f64 = 0.295;

/// Its contact outline (`contact`; chassis frame: origin mid-wheelbase), from its physics
/// (`m7_physics::cars::saloon`: wheelbase, tracks, width, the tyre's radius and section,
/// the loaded wheel centres' heights) and its drawn body: the body is the whole box from
/// bumper to bumper as drawn (4.27 m, 70 mm shorter than the published 4.34 m), the
/// published width, from the sills to the roof, moved by how much the physics' wheel
/// centres sit below the model's (as the driven body is); the wheels sit inside it, so
/// the wheel corners are only the tyres below the sills. Ahead of the front wheels the
/// body's lower edge is its front valance's (`FRONT`), the tyres' the ground. (Against walls, rails and other cars
/// nothing is missing under the tail: the body's box spans the whole footprint from the
/// sills up, below the rear axle's height. Against the ground the rigid axle has no
/// contact point of its own, as the hatchback 4x4's has none: the physics' underbody
/// points are a few on the body, so a rock or a kerb's edge between the wheels that
/// would catch the differential housing, about 0.17 m off the road, is not felt.)
fn shape() -> &'static CarShape {
    static SHAPE: std::sync::OnceLock<CarShape> = std::sync::OnceLock::new();
    SHAPE.get_or_init(|| {
        let (r, hw) = (sa::TYRE_RADIUS, 0.5 * sa::TYRE_WIDTH);
        let xa = 0.5 * sa::WHEELBASE;
        let (tf, tr) = (0.5 * sa::TRACK_FRONT, 0.5 * sa::TRACK_REAR);
        let lift = 0.5 * (sa::wheel_centre_front() + sa::wheel_centre_rear()) - MODEL_AXLE;
        let (sill, roof) = (SILL + lift, ROOF + lift);
        CarShape {
            pieces: [
                (
                    -xa - OVERHANG.1,
                    xa + OVERHANG.0,
                    -0.5 * sa::WIDTH,
                    0.5 * sa::WIDTH,
                    FRONT + lift,
                ),
                (xa - r, xa + r, -tf - hw, -tf + hw, 0.0),
                (xa - r, xa + r, tf - hw, tf + hw, 0.0),
                (-xa - r, -xa + r, -tr - hw, -tr + hw, 0.0),
                (-xa - r, -xa + r, tr - hw, tr + hw, 0.0),
            ],
            piece_y: [
                (sill, roof),
                (0.0, sill),
                (0.0, sill),
                (0.0, sill),
                (0.0, sill),
            ],
        }
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The sills are at one height in the drawn shell, the contact outline and the
    /// physics: the outline takes the shell's figure, and the physics' sill contact
    /// points (the undersides under its sill nodes) stand within 3 mm of the drawn sills
    /// on the settled car.
    #[test]
    fn one_sill_height() {
        assert_eq!(SILL as f32, crate::vehicles::SALOON_SILL);
        let car = m7_physics::Car::new(CarParams::saloon());
        let pose = car.chassis_pose();
        // (The model's ground in the world: the chassis origin and the model's offset
        // from it, as `car_view` places the body.)
        let drawn = pose.translation.vector.y + cabin::model_offset()[1] as f64 + SILL;
        let def = &car.frame_model().def;
        let mut seen = 0;
        for (name, dy) in &car.params().body.contact.points {
            if !["BB", "SB", "SR"].contains(&name.as_str()) {
                continue;
            }
            for side in ["_l", "_r"] {
                let node = car.frame_nodes()[def.index(&format!("{name}{side}"))];
                let y = (pose * node).y + dy;
                println!(
                    "{name}{side}: {:.1} mm over the road; the drawn sill {:.1} mm",
                    y * 1e3,
                    drawn * 1e3
                );
                assert!(
                    (y - drawn).abs() < 0.003,
                    "{name}{side}: {y} against {drawn}"
                );
                seen += 1;
            }
        }
        assert_eq!(seen, 6);
    }
}

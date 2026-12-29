//! The saloon: the mid-size three-box family saloon of the mid 1970s
//! (`assets/cars/paciosa/car.ron`), a 2.3 litre V6 in front, four speeds, rear drive, a rigid
//! rear axle on four links. Drawn from its file (`car_view::Body::File`), a four-door on
//! the physics' wheels, cabin and all. One engine, one set of tyres; its one option is its
//! paint.
//!
//! The drawn body is 4.28 m long, where the physics uses the published 4.34 m. The 60 mm
//! are in the overhangs (the model's wheelbase and tracks are the physics'). The contact
//! outline below is the parked saloon's box as it was built in code, 4.27 m long;
//! `tests` holds how far the drawn body is off it.

use super::options::{self, CarOption, Choices, Flag, FlagHelp, Holder, Role, Saved};
use super::{Axle, CarCamera, CarDef, CarKind, EngineVoice, LookBack};
use crate::contact::CarShape;
use crate::vehicles::VehicleKind;

mod selftest;

pub static DEF: CarDef = CarDef {
    kind: CarKind::Paciosa,
    key: "paciosa",
    label: "la Paciosa",
    engines: &[("2.3v6", "2.3 V6 / 108 PS")],
    tyres: &["radial"],
    engine_hint: "\"2.3v6\", 2.3 V6 / 108 PS",
    shape: |_| shape(),
    // A long, low three-box car: the chase camera a little further back than the
    // hatchback's. The driver sits on the left, the eyes 1.11 m over the model's ground:
    // the file's `camera_forward`, [-0.08, 1.11, -0.37] in the model's frame, on the car at
    // rest (the file's `m7_chassis_origin`).
    camera: || CarCamera {
        chase_back: 7.0,
        chase_up: 2.3,
        chase_look: 0.85,
        chase_ahead: 2.0,
        eye: [-0.164874, 1.089188, -0.37],
        look_back: LookBack::SEATED,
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
    setups_subdir: Some("paciosa"),
    // (Only its default: the car has nothing fitted to change that would make a second
    // setup more than a few numbers moved.)
    builtin_setups: &[],
    body: crate::car_view::Body::File(Some(VehicleKind::Paciosa)),
    // (Its paint option's.)
    paint: None,
    // (The body's wheels are drawn at the physics' 185/70 R13.)
    drawn_tyre: Some(|p| (p.tyre_front.radius as f32, TYRE_WIDTH as f32)),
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
        // (Any colour of the palette, as the parked saloons wear them.)
        choices: Choices::Palette(crate::vehicles::PALETTE.len()),
        hover: Some(
            "the body's colour, any of the parked saloons'",
        ),
        wrap: true,
        default: PACIOSA_COLOUR,
        holder: Holder::Store,
        saved: Some(Saved {
            key: "paciosa_paint",
            write: options::write_palette_name,
            read: |v| v.as_str().and_then(paint_by_name),
        }),
        flag: Some(Flag::Value {
            name: "--paint",
            value: "NAME",
            parse: paint_by_name,
            names: |_| options::palette_names(crate::vehicles::PALETTE.len()),
            help: FlagHelp {
                about: "La Paciosa's paint this run, when la Paciosa is the car driven (--car paciosa, or\n\
                        the car last chosen).",
                default: "the paint last chosen in the drawer",
                example: "--car paciosa --paint bronze",
            },
        }),
    }],
    selftest: Some(selftest::cases),
};

/// The saloon's paint unless another is chosen: mustard, the roof in the body's colour.
const PACIOSA_COLOUR: usize = 6;

/// One of the saloon's paints by name (`-` reads as `_`).
pub fn paint_by_name(name: &str) -> Option<usize> {
    let name = name.trim().replace('-', "_");
    crate::vehicles::PALETTE
        .iter()
        .position(|(n, _)| *n == name)
}

/// Its own tunables: its tyre pressures (which set the tyres' radial rates and, in this
/// car's model, nothing else) and its two pairs of coil springs by their rates at the
/// spring (the file's `lever`).
fn tunables() -> Vec<crate::tuning::Tunable> {
    use crate::tuning::{pressure_of, Group, Tunable};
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
            get: |p| pressure_of(&p.tyre_front),
            set: |p, v| p.tyre_front.inflate(v),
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
            get: |p| pressure_of(&p.tyre_rear),
            set: |p, v| p.tyre_rear.inflate(v),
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
            get: |p| p.front_coilover.spring_rate(),
            set: |p, v| p.front_coilover.set_spring_rate(v),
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
            get: |p| p.rear_coilover.spring_rate(),
            set: |p, v| p.rear_coilover.set_spring_rate(v),
        },
    ]
}

/// The outline's box in the chassis frame [m]: its overhangs from the axles (0.76 m in front,
/// 0.93 m behind, the parked saloon's shell: `vehicles::spec`), its sills
/// (`vehicles::PACIOSA_SILL`, which gives its basis: 0.144 m off the road on the physics'
/// wheels, where the physics has its sill contact points; the drawn body's are higher:
/// `tests::one_sill_height`), the front lower edge (the front valance's lowest point across
/// the middle of the width, measured on the body built in code; the drawn body's is lower:
/// `cones::tests`) and roof over the model's ground, and the model's wheel-centre height.
const OVERHANG: (f64, f64) = (0.76, 0.93);
const SILL: f64 = crate::vehicles::PACIOSA_SILL as f64;
const FRONT: f64 = 0.42;
const ROOF: f64 = 1.36;
const MODEL_AXLE: f64 = 0.295;

/// Its published length and width, and its tyres' section (185/70 R13) [m].
#[cfg(test)]
pub(super) const LENGTH: f64 = 4.340;
pub(super) const WIDTH: f64 = 1.700;
const TYRE_WIDTH: f64 = 0.185;

/// Its contact outline (`contact`; chassis frame: origin mid-wheelbase), from its physics
/// (its file: wheelbase, tracks, width, the tyre's radius and section,
/// the loaded wheel centres' heights) and the box above, held against the drawn body
/// (`tests::outline_is_the_drawn_body`): the body is the whole box from bumper to bumper
/// (4.27 m, 70 mm shorter than the published 4.34 m), the published width, from the sills to
/// the roof, moved by how much the physics' wheel centres sit below the model's (as the
/// driven body is); the wheels sit inside it, so the wheel corners are only the tyres below
/// the sills. Ahead of the front wheels the body's lower edge is its front valance's
/// (`FRONT`), the tyres' the ground. (Against walls, rails and other cars nothing is missing
/// under the tail: the body's box spans the whole footprint from the sills up, below the
/// rear axle's height. Against the ground the rigid axle has no
/// contact point of its own, as the hatchback 4x4's has none: the physics' underbody
/// points are a few on the body, so a rock or a kerb's edge between the wheels that
/// would catch the differential housing, about 0.17 m off the road, is not felt.)
fn shape() -> &'static CarShape {
    static SHAPE: std::sync::OnceLock<CarShape> = std::sync::OnceLock::new();
    SHAPE.get_or_init(|| {
        let p = CarKind::Paciosa.params();
        let (r, hw) = (p.tyre_front.radius, 0.5 * TYRE_WIDTH);
        let xa = 0.5 * p.wheelbase;
        let (tf, tr) = (0.5 * p.track_front, 0.5 * p.track_rear);
        let lift = super::wheel_centres(&p) - MODEL_AXLE;
        let (sill, roof) = (SILL + lift, ROOF + lift);
        CarShape {
            pieces: [
                (
                    -xa - OVERHANG.1,
                    xa + OVERHANG.0,
                    -0.5 * WIDTH,
                    0.5 * WIDTH,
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

    /// The corners of the drawn body, its file's, in the model's frame.
    fn drawn() -> Vec<bevy::math::Vec3> {
        let s = crate::glb::read(crate::model_files::car(CarKind::Paciosa));
        let body = crate::glb::faces(&s, &|n| n == "body");
        body.into_iter().flat_map(|(_, t)| t).collect()
    }

    /// The contact outline's box against the drawn body's extents, the one door mirror apart.
    /// Two known misses, held here so that they do not grow: the front bumper ends 15 mm
    /// inside the outline, and the rear one stands 27 mm out of it.
    #[test]
    fn outline_is_the_drawn_body() {
        let frame = crate::models::own_car(CarKind::Paciosa).own_frame;
        let all: Vec<_> = drawn().into_iter().map(|p| p + frame).collect();
        let (rear, front, left, right, _) = shape().pieces[0];
        let over =
            |of: &dyn Fn(&bevy::math::Vec3) -> f32| all.iter().map(of).fold(f32::MIN, f32::max);
        // (The mirror stands on the left door, above the waist.)
        let mirror = |p: &bevy::math::Vec3| p.y > 0.80 && p.z.abs() > 0.80;
        let side = |s: f32| over(&|p| if mirror(p) { 0.0 } else { s * p.z });
        let is = [
            over(&|p| p.x),
            over(&|p| -p.x),
            side(1.0),
            side(-1.0),
            over(&|p| p.y),
        ];
        let outline = [
            front - 0.015,
            -rear + 0.027,
            right,
            -left,
            shape().piece_y[0].1,
        ];
        println!("la Paciosa: ahead, behind, right, left, up: drawn {is:.3?}, with the misses {outline:.3?}");
        for (is, want) in is.into_iter().zip(outline) {
            assert!((is as f64 - want).abs() < 0.005, "{is} against {want}");
        }
    }

    /// The sills are at one height in the contact outline and the physics: the physics' sill
    /// contact points (the undersides under its sill nodes) stand within 3 mm of the
    /// outline's sills on the settled car. A known miss, held here so that it does not grow:
    /// the drawn body's sills are 55 mm higher.
    #[test]
    fn one_sill_height() {
        assert_eq!(SILL as f32, crate::vehicles::PACIOSA_SILL);
        let low = (drawn().into_iter())
            .filter(|p| p.x.abs() < 0.9 && p.z.abs() > 0.5)
            .fold(f32::MAX, |a, p| a.min(p.y));
        assert!((low as f64 - (SILL + 0.055)).abs() < 0.002, "{low}");
        let car = m7_physics::Car::new(CarKind::Paciosa.params());
        let pose = car.chassis_pose();
        // (The model's ground in the world: the chassis origin and the model's offset
        // from it, as `car_view` places the body.)
        let offset = crate::models::own_car(CarKind::Paciosa).own_frame.y as f64;
        let drawn = pose.translation.vector.y + offset + SILL;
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
                    "{name}{side}: {:.1} mm over the road; the outline's sill {:.1} mm",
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

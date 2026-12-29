//! The city car: the small rear-engined city car of the 1960s (`assets/cars/piera/car.ron`),
//! drawn from its file (`car_view::Body::File`) with a fabric roof that opens
//! (`cloth_roof`). Its options: who changes gear on its gearbox without synchromesh, its
//! tyres, its paint (one of the period colours) and its roof.

use super::options::{self, CarOption, Choices, Flag, FlagHelp, Holder, Role, Saved};
use super::{Axle, CarCamera, CarDef, CarKind, EngineVoice, LookBack};
use crate::contact::CarShape;
use crate::vehicles::VehicleKind;

mod selftest;

pub static DEF: CarDef = CarDef {
    kind: CarKind::Piera,
    key: "piera",
    label: "la Piera",
    engines: &[("0.5", "499.5 cc twin / 18 CV")],
    tyres: &["radial", "cross-ply"],
    engine_hint: "\"0.5\", 499.5 cc twin / 18 CV",
    shape: |_| &SHAPE,
    // A very small car: the chase camera closer and lower. The driver sits on the left,
    // low and close to the screen: the eyes about 1.11 m off the ground under the 1.32 m
    // roof, 0.44 m behind the screen's top edge and 0.67 m behind its base (the file's
    // `camera_forward` on the car at rest; the model's frame is 0.065 m behind the
    // chassis frame and 0.015 m under it).
    camera: || CarCamera {
        chase_back: 5.2,
        chase_up: 1.9,
        chase_look: 0.7,
        chase_ahead: 2.0,
        eye: [-0.235, 1.106, -0.29],
        look_back: LookBack::SEATED,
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
    setups_subdir: Some("piera"),
    builtin_setups: &[],
    body: crate::car_view::Body::File(Some(VehicleKind::Piera)),
    // (Its paint option's.)
    paint: None,
    drawn_tyre: None,
    // (The rear wheels it drives.)
    traction_axle: Axle::Rear,
    // (Its tyre model takes the inflation pressure; its radial rates are the pressures'.)
    tunables: crate::tuning::pressure_tunables,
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
                    about: "La Piera's gearbox by hand this run: the lever does only what you do, you\n\
                            match the revs (docs/manual.md).",
                    default: "the shift assist as last left in the drawer",
                    example: "--car piera --no-shift-assist",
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
            default: PIERA_COLOUR,
            holder: Holder::Store,
            saved: Some(Saved {
                key: "piera_paint",
                write: options::write_palette_name,
                read: |v| v.as_str().and_then(paint_by_name),
            }),
            flag: Some(Flag::Value {
                name: "--paint",
                value: "NAME",
                parse: |a| paint_by_name(&a.replace('-', "_")),
                names: |_| options::palette_names(crate::vehicles::CLASSIC_COLOURS),
                help: FlagHelp {
                    about: "La Piera's paint this run.",
                    default: "the paint last chosen in the drawer",
                    example: "--car piera --paint ivory",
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
                    about: "La Piera's fabric roof this run.",
                    default: "as it was last left",
                    example: "--car piera --sunroof open",
                },
            }),
        },
    ],
    selftest: Some(selftest::cases),
};

/// The city car's paint unless another is chosen: red.
const PIERA_COLOUR: usize = 2;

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

/// Its contact outline (`contact`; chassis frame: origin mid-wheelbase, the wheelbase 1.84 m, tracks 1.121 /
/// 1.135 m, 125-section tyres of 0.255 m radius): the body is the whole box from bumper to
/// bumper (2.97 m, overhangs 0.50 / 0.63 m), the body's width (1.32 m), from the sills
/// (0.19 m off the ground) to the roof (1.32 m); the wheels sit inside it, so the wheel
/// corners are only the tyres below the sills. Ahead of the front wheels the body's lower
/// edge is a front apron's, 0.225 m off the ground, the tyres' the ground. (The outline was
/// measured on a body built in code; where the drawn body's edges are elsewhere is held in
/// this file's tests and in `cones::tests`.)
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

#[cfg(test)]
mod tests {
    use super::*;
    use bevy::math::Vec3;

    /// The contact outline's box against the drawn body's extents, its file's, the one door
    /// mirror apart: bumper to bumper, side to side and the roof, within 5 mm. Two known misses
    /// under it, held here so that they do not grow: the drawn sills are 40 mm higher than the
    /// outline's, and the floor under the engine is 20 mm lower.
    #[test]
    fn outline_is_the_drawn_body() {
        let frame = crate::models::own_car(CarKind::Piera).own_frame;
        let s = crate::glb::read(crate::model_files::car(CarKind::Piera));
        let body = crate::glb::faces(&s, &|n| n == "body");
        let all = body.into_iter().flat_map(|(_, t)| t).map(|p| p + frame);
        let all: Vec<Vec3> = all.collect();
        let (rear, front, left, right, _) = SHAPE.pieces[0];
        let (sill, roof) = SHAPE.piece_y[0];
        let over = |of: &dyn Fn(&Vec3) -> f32| all.iter().map(of).fold(f32::MIN, f32::max);
        // (The mirror stands on the left door.)
        let mirror = |p: &Vec3| p.z.abs() > 0.66 && (0.40..0.47).contains(&p.x);
        let side = |s: f32| over(&|p| if mirror(p) { 0.0 } else { s * p.z });
        let under = |of: &dyn Fn(&Vec3) -> bool| {
            (all.iter().filter(|p| of(p))).fold(f32::MAX, |a, p| a.min(p.y))
        };
        let is = [
            over(&|p| p.x),
            over(&|p| -p.x),
            side(1.0),
            side(-1.0),
            over(&|p| p.y),
            under(&|p| p.x.abs() < 0.55 && p.z.abs() > 0.5),
            under(&|_| true),
        ];
        let outline = [front, -rear, right, -left, roof, sill + 0.040, sill - 0.020];
        println!(
            "la Piera: ahead, behind, right, left, up, the sills, the floor: drawn {is:.3?}, with \
             the misses {outline:.3?}"
        );
        for (is, want) in is.into_iter().zip(outline) {
            assert!((is as f64 - want).abs() < 0.005, "{is} against {want}");
        }
    }
}

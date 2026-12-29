//! The bus: the forward-control, rear-engined bus of the early 1960s with a row of side
//! windows (`assets/cars/bus/car.ron`), an air-cooled 1.5 litre flat four behind the rear
//! axle, four speeds, swing half-axles with reduction gears in the hubs. Drawn from its
//! file (`car_view::Body::File`) on the physics' wheels, cabin and all. One engine, one set
//! of tyres; its one option is its paint.
//!
//! The drawn body is 4.28 m long, 1.75 m wide over the bumpers and 1.925 m high, as the
//! physics. The contact outline below is the parked van's box: as long, 3 cm narrower and
//! 1.5 cm higher (`tests::outline_is_the_drawn_body`).

use super::options::{self, CarOption, Choices, Flag, FlagHelp, Holder, Role, Saved};
use super::{Axle, CarCamera, CarDef, CarKind, EngineVoice, LookBack};
use crate::contact::CarShape;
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
    shape: |_| shape(),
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
    drawn_tyre: Some(|p| (p.tyre_front.radius as f32, TYRE_WIDTH as f32)),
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

/// The outline's box in the chassis frame [m]: its overhangs from the axles (1.00 m in
/// front, 0.88 m behind: the parked van's shell, `vehicles::spec`, and the physics'), its
/// half width over the parked van's bumpers' ends, its sills (`vehicles::BUS_SILL`: 0.300 m
/// off the road on the physics' wheels, where the physics has its sill contact points), the
/// front lower edge (the parked van's front bumper's; the drawn body's floor is lower:
/// `cones::tests`) and the parked van's roof over the model's ground, and the model's
/// wheel-centre height.
const OVERHANG: (f64, f64) = (1.00, 0.88);
const HALF_WIDTH: f64 = 0.86;
const SILL: f64 = crate::vehicles::BUS_SILL as f64;
const FRONT: f64 = 0.40;
const ROOF: f64 = 1.94;
const MODEL_AXLE: f64 = 0.335;

/// Its published length and width, and its tyres' section (7.00-14: 7.00 in) [m].
#[cfg(test)]
const LENGTH: f64 = 4.280;
#[cfg(test)]
const WIDTH: f64 = 1.750;
const TYRE_WIDTH: f64 = 7.00 * 0.0254;

/// Its contact outline (`contact`; chassis frame: origin mid-wheelbase), from its physics
/// (its file: wheelbase, tracks, the tyre's radius and section, the loaded
/// wheel centres' heights) and the box above, held against the drawn body
/// (`tests::outline_is_the_drawn_body`): the body is the whole box from bumper to bumper
/// (4.28 m), 1.72 m wide, from the sills to the roof, moved by how much the physics' wheel
/// centres sit below the model's (as the driven body is); the wheels sit inside it, so
/// the wheel corners are only the tyres below the sills. Ahead of the front wheels the
/// body's lower edge is its front bumper's (`FRONT`), the tyres' the ground. (The door
/// mirrors stand 0.18 m out past the box on each side and are not in it, as on the other
/// cars. Under the tail the engine hangs below the sills' height between the wheels:
/// against walls, rails and other cars the box covers it; against the ground the physics
/// has its own points there.)
fn shape() -> &'static CarShape {
    static SHAPE: std::sync::OnceLock<CarShape> = std::sync::OnceLock::new();
    SHAPE.get_or_init(|| {
        let p = CarKind::Bus.params();
        let (r, hw) = (p.tyre_front.radius, 0.5 * TYRE_WIDTH);
        let xa = 0.5 * p.wheelbase;
        let (tf, tr) = (0.5 * p.track_front, 0.5 * p.track_rear);
        let lift = lift();
        let (sill, roof) = (SILL + lift, ROOF + lift);
        CarShape {
            pieces: [
                (
                    -xa - OVERHANG.1,
                    xa + OVERHANG.0,
                    -HALF_WIDTH,
                    HALF_WIDTH,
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

/// How far the physics' wheel centres at rest sit over the model's [m] (negative: the
/// driven body stands lower than a parked one, by the tyres' deflection).
fn lift() -> f64 {
    super::wheel_centres(&CarKind::Bus.params()) - MODEL_AXLE
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The contact outline against the drawn body, its file's: its box against the body's own
    /// extents (the mirrors apart), and the sills at one height in the drawn body, the
    /// outline and the physics (the physics' sill points within 3 mm of the drawn sills
    /// on the settled bus). Two known misses, held here so that they do not grow: the outline
    /// is 15 mm narrower than the body on each side and its roof is 15 mm higher.
    #[test]
    fn outline_is_the_drawn_body() {
        let s = crate::glb::read(crate::model_files::car(CarKind::Bus));
        let body = crate::glb::faces(&s, &|n| n == "body");
        let drawn: Vec<[f32; 3]> = (body.iter())
            .flat_map(|(_, t)| t.map(|p| p.to_array()))
            .collect();
        let sp = crate::vehicles::spec(VehicleKind::Berta);
        let ext = |k: usize, keep: &dyn Fn(&[f32; 3]) -> bool| {
            drawn
                .iter()
                .filter(|p| keep(p))
                .fold((f32::MAX, f32::MIN), |a, p| (a.0.min(p[k]), a.1.max(p[k])))
        };
        let (x, y) = (ext(0, &|_| true), ext(1, &|_| true));
        // (The mirrors stand on the cab doors, above the waist.)
        let z = ext(2, &|p| !(p[1] > 1.15 && p[0] > 1.4));
        let mirrors = ext(2, &|_| true);
        println!("driven bus: x {x:?}, y {y:?}, z {z:?} (with the mirrors {mirrors:?})");
        let body = shape().pieces[0];
        // The model's frame in the chassis frame: its axles on the physics'.
        let dx = 0.5 * CarKind::Bus.params().wheelbase - sp.axle_x()[0] as f64;
        assert!((body.1 - (x.1 as f64 + dx)).abs() < 0.012, "{body:?}");
        assert!((body.0 - (x.0 as f64 + dx)).abs() < 0.012, "{body:?}");
        let (wider, lower) = (0.015, 0.015);
        assert!((body.3 + wider - z.1 as f64).abs() < 0.005, "{z:?}");
        assert!((body.2 - wider - z.0 as f64).abs() < 0.005, "{z:?}");
        assert!((ROOF - lower - y.1 as f64).abs() < 0.005, "{y:?}");
        assert!((body.1 - body.0 - LENGTH).abs() < 0.001);
        assert!((WIDTH - (body.3 - body.2) - 0.03).abs() < 0.001);
        for w in &shape().pieces[1..] {
            assert!(
                w.0 > body.0 && w.1 < body.1 && w.2 > body.2 && w.3 < body.3,
                "{w:?}"
            );
        }
        // The sills.
        let sill = ext(1, &|p| p[0].abs() < 0.9 && p[2].abs() > 0.5).0;
        assert!((SILL - sill as f64).abs() < 1e-3, "{sill}");
        assert!((SILL + lift() - 0.300).abs() < 0.002, "{}", SILL + lift());
        let car = m7_physics::Car::new(CarKind::Bus.params());
        let pose = car.chassis_pose();
        let offset = crate::models::own_car(CarKind::Bus).own_frame.y as f64;
        let drawn = pose.translation.vector.y + offset + SILL;
        let def = &car.frame_model().def;
        let mut seen = 0;
        for (name, dy) in &car.params().body.contact.points {
            if !["B0", "C0", "D0"].contains(&name.as_str()) {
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

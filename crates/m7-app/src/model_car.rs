//! A driven car drawn from its GLB file (`models` reads it, `car_view` asks for it when the
//! car is spawned): the file's nodes as entities with the marker components of `car_view`,
//! whose systems move them.
//!
//! From the file: every mesh, its colours and roughness, where the moving parts pivot, where
//! the driver's eye is, and what its nodes say beside their shapes (`model_extras`: the dials'
//! scales, the lever's gate, how far under the limiter the shift lamps light, how clear the
//! glass is, whether the roof's shadow falls into the cabin, the rods tied to the axle, the
//! springs that do not show). From code: what turns what, the body modes, and what `STAYS_CODE`
//! says.
//!
//! The file is in the model's frame, on the ground and in the middle of the wheels, and says
//! where the physics' chassis origin is in it (`m7_chassis_origin`): that is where the car sits
//! on its chassis. Its wheels must then stand where the physics' do, which is how a wrong origin,
//! or a model that has moved from under it, is found. The contact outline is measured from the
//! same file (`model_outline`) and kept with the car (`DrivenCar::outline`).
//!
//! The file also says where figures sit, rest their feet and hold the wheel (`Marker`): read
//! and checked here. `DrivenCar::seat` puts a figure (`figure`) in each seat that is occupied
//! (`OCCUPIED`), and `spawn` draws it as parts of the body, the arms with what moves them on
//! the steering wheel (`car_view::ArmVis`).

use crate::car_view::{
    self, iso_to_transform, ArmVis, BodyPart, CarRoot, CarVisual, CycleWing, DialNeedle, DialScale,
    DrawnBody, DriversEye, DriversHead, FrameVis, Gate, GearLeverVis, Look, RoofCloth,
    ShiftLamp, SkyLit, SteeringWheelVis, Sunroof, WheelVis,
};
use crate::cars::{CarCamera, CarKind, DialSource};
use crate::contact::CarShape;
use crate::figure::{Figure, Posed};
use crate::figure_contract::{self as figures, Mark, Side, CONTRACT, DRIVER};
use crate::meshes::MeshBuilder;
use crate::model_contract::{self as contract, MaterialIs, WHEELS};
use crate::model_extras::{self as extras, Glass};
use crate::model_outline::{self, Tyre};
use crate::model_read::{srgb, ModelError, ModelFile, Pieces, Triangles};
use crate::models::{Painted, WHEEL_OFF};
use crate::opening_roof::{between, eased, Opens, When};
use crate::sim_car::SimCar;
use crate::tyre_bend::TyreShape;
use bevy::light::NotShadowReceiver;
use bevy::prelude::*;
use m7_physics::CarParams;

/// Printed when a driven car comes from a file.
pub const STAYS_CODE: &str = "driven cars from files: code draws the suspension \
    links, the strain-coloured frame and the contact shadow";

// ---- The parts of a file ---------------------------------------------------------------------

/// What a node is, by its name (`model_contract::driven`). What stands on the body
/// (`model_names::ATTACHMENTS`) is of the body.
#[derive(Clone, Copy, PartialEq, Debug)]
enum Is {
    Body,
    Glass,
    Cabin,
    /// A part of a roof that opens (`contract::roof_part`): the roof's state shows it, and the
    /// cloth, which has shape keys, moves.
    Roof,
    SteeringWheel,
    Needle(DialSource),
    Lever,
    /// The 4x4 lever.
    TransferLever,
    Lamp(usize),
    Wheel(usize),
    Wing(usize),
    /// A rigid axle: the front one or the rear one.
    Axle(usize),
    /// A camera: the driver's eye ahead, and the one looking back, which is compared with the
    /// game's own.
    View,
    /// A place for a figure (`Marker`): nothing is drawn of the node.
    Marker,
    /// Where a rod tied to the axle meets the body (`extras::rod`): the same.
    Rod,
    /// A lamp's place (`lamp_file::light`): the same.
    Light,
}

fn what_is(name: &str) -> Option<Is> {
    let exact = match name {
        "steering_wheel" => Some(Is::SteeringWheel),
        "needle_speed" => Some(Is::Needle(DialSource::Speed)),
        "needle_revs" => Some(Is::Needle(DialSource::Revs)),
        "gear_lever" => Some(Is::Lever),
        "transfer_lever" => Some(Is::TransferLever),
        "axle_front" => Some(Is::Axle(0)),
        "axle_rear" => Some(Is::Axle(1)),
        "wing_fl" => Some(Is::Wing(0)),
        "wing_fr" => Some(Is::Wing(1)),
        // (The rear wings are fixed: they stand still on the body.)
        "wing_rl" | "wing_rr" => Some(Is::Body),
        "camera_forward" | "camera_back" => Some(Is::View),
        _ => None,
    };
    let lamp = || {
        let n: usize = name.strip_prefix("shift_lamp_")?.parse().ok()?;
        Some(Is::Lamp(n.checked_sub(1)?))
    };
    let wheel = || Some(Is::Wheel(WHEELS.iter().position(|w| *w == name)?));
    let still = || match contract::without_count(name) {
        "body" => Some(Is::Body),
        _ if contract::attachment(name) => Some(Is::Body),
        "glass" => Some(Is::Glass),
        "cabin" | "cabin_trim" => Some(Is::Cabin),
        _ if contract::roof_part(name) => Some(Is::Roof),
        _ => None,
    };
    let marker = || figures::is_mark(name).then_some(Is::Marker);
    let rod = || extras::is_rod(name).then_some(Is::Rod);
    let light = || crate::lamp_file::light(name).map(|_| Is::Light);
    (exact.or_else(lamp).or_else(wheel))
        .or_else(still)
        .or_else(marker)
        .or_else(rod)
        .or_else(light)
}

/// One node to draw.
struct Part {
    is: Is,
    /// In the model's frame; a wheel's, a wing's and an axle's comes from the physics.
    at: Transform,
    mesh: Painted,
    roughness: f32,
    /// Of the roof: when it is there, and whether it is lit without the roof's shadow.
    roof: (When, bool),
}

/// The moving parts a file may leave out, and what then stands still if its cabin shows it
/// (the game cannot tell whether it does).
const STILL: [(&str, &str); 4] = [
    ("steering_wheel", "a steering wheel"),
    ("gear_lever", "a gear lever"),
    ("needle_speed", "a speedometer's needle"),
    ("needle_revs", "a rev counter's needle"),
];

/// Where a figure goes in the car: a node without faces, by its name (`figures::Mark`).
#[derive(Clone, Debug, PartialEq)]
pub struct Marker {
    pub name: String,
    /// In the model's frame, the steering wheel straight.
    pub at: Transform,
    /// The part whose turning it follows (`figures::Limb::holds`), if it does.
    pub on: Option<&'static str>,
    /// In that part's own frame; in the model's for one that follows none.
    pub own: Transform,
    /// A seat's: which figure sits there and what it wears, where the file says.
    pub figure: Option<String>,
    pub outfit: Option<String>,
}

/// The seats with a figure in them, where the car has their markers: the driver's alone, until
/// the player can choose a passenger (step 7 of
/// `docs/superpowers/specs/2026-12-23-car-figures-design.md`).
const OCCUPIED: [&str; 1] = [DRIVER];

/// A piece of a figure in its seat.
struct Sitting {
    /// In the model's frame.
    at: Transform,
    mesh: Painted,
    roughness: f32,
    /// The driver's head, or on it.
    drivers_head: bool,
    /// Of an arm whose hand holds the steering wheel. (Its places in the model's frame.)
    arm: Option<ArmVis>,
}

/// A driven car from its file, checked, for any paint.
pub struct DrivenCar {
    pub kind: CarKind,
    /// Its file's name, for messages.
    file: String,
    parts: Vec<Part>,
    /// The driver's eye looking ahead (`camera_forward`), in the model's frame.
    eye: Vec3,
    /// Its needles' scales.
    dials: Vec<(DialSource, DialScale)>,
    /// Its lever's gate, where the file has a lever.
    gate: Option<Gate>,
    /// Its 4x4 lever's, the same.
    transfer_gate: Option<Gate>,
    /// Its shift lamps (`Is::Lamp`), and how far below the limiter each lights [rpm].
    lamps: Vec<(usize, f32)>,
    /// The lamps on its body, in the model's frame.
    pub(crate) lamps_lit: crate::lamps::CarLamps,
    glass: Glass,
    /// Its paint (sRGB), for a car that has no colour of the palette (`CarKind::palette_paint`):
    /// its material `paint`'s.
    paint: Option<[f32; 4]>,
    /// Its cabin is lit as if the roof cast no shadow into it, and has materials of its own.
    unshadowed: bool,
    /// The rods tied to the rigid axles: from the body (the
    /// model's frame) to the axle (its own), the radius, and which axle.
    rods: Vec<(Vec3, Vec3, f32, usize)>,
    /// The wheels whose springs are not drawn.
    springs_hidden: Vec<usize>,
    /// How its links look, where they are not all alike.
    links: Vec<extras::LinkLook>,
    /// How its roof opens, for a car whose roof does.
    pub(crate) opens: Option<Opens>,
    /// Where figures go in it, in the file's order.
    pub markers: Vec<Marker>,
    /// What is drawn of the figures in it (`seat`).
    sitting: Vec<Sitting>,
    /// The file's frame in the chassis', from its `m7_chassis_origin`.
    pub(crate) own_frame: Vec3,
    /// Its contact outline for each of its tyre sets, or the one (`outlines`).
    outlines: Vec<CarShape>,
    /// Where its wheels stand in the file's frame, from the physics.
    pub wheels: [Vec3; 4],
    /// The tyre the file's wheels are drawn as (`CarKind::tyre_drawn`): the one the car has
    /// in a tool run.
    tyre: Option<(f32, f32)>,
    /// Its wheels' tyres, by the corners of the material `tyre` (`tyre_rings`).
    tyres: [Option<TyreShape>; 4],
}

/// How far from the axle (Z) the corners of a wheel in its own frame are, the tyre's (the material
/// `tyre`) and the others'.
fn wheel_radii(wheel: &Painted, n: &crate::model_read::Node, materials: &[crate::model_read::Material]) -> [Vec<f32>; 2] {
    let mut all = [Vec::new(), Vec::new()];
    for (i, p) in wheel.corners().iter().enumerate() {
        let tyre = materials[n.mesh.material[i / 3]].name == "tyre";
        all[usize::from(!tyre)].push(p[0].hypot(p[1]));
    }
    all
}

/// Where a wheel's tyre begins and ends, outwards from the axle: its inner ring of corners, or the
/// rim's edge where that reaches further out (a wheel drawn half a degree off the physics' axle),
/// and the tread. None: a wheel without a tyre of its own.
fn tyre_rings([tyre, rim]: &[Vec<f32>; 2]) -> Option<TyreShape> {
    let inner = tyre.iter().copied().fold(f32::MAX, f32::min);
    let tread = tyre.iter().copied().fold(0.0, f32::max);
    let bead = rim.iter().copied().fold(inner, f32::max);
    (bead < tread).then_some(TyreShape { bead, tread })
}

/// Wheel `i` in the chassis' frame as it stands.
pub fn wheel_at_rest(car: &m7_physics::Car, i: usize) -> Transform {
    let at = car.chassis_pose().inverse() * car.wheel_pose(i);
    let (t, q) = (at.translation.vector, at.rotation.quaternion());
    Transform {
        translation: Vec3::new(t.x as f32, t.y as f32, t.z as f32),
        rotation: Quat::from_xyzw(q.i as f32, q.j as f32, q.k as f32, q.w as f32).normalize(),
        scale: Vec3::ONE,
    }
}

/// The car just put down, as it comes when chosen (which is what a tool run has): where the parts
/// that the physics moves stand, in the chassis' frame.
struct Rest {
    wheels: [Transform; 4],
    /// The rigid axles' (front, rear) and the wings', as `car_view::update_car` places them.
    axles: [Transform; 2],
    wings: [Transform; 2],
    tyre: Option<(f32, f32)>,
    /// How many links its suspension has.
    links: usize,
}

fn rest(kind: CarKind) -> Rest {
    // (The car alone, without a sim round it: it settles as it is built.)
    let car = crate::sim_car::built(kind.params());
    let wheels: [Transform; 4] = std::array::from_fn(|i| wheel_at_rest(&car, i));
    let turned = |x: Vec3, y: Vec3, z: Vec3| Quat::from_mat3(&Mat3::from_cols(x, y, z));
    let axles = [0, 2].map(|i| {
        let (a, b) = (wheels[i].translation, wheels[i + 1].translation);
        let across = (b - a).normalize_or(Vec3::Z);
        let ahead = (Vec3::X - across * across.x).normalize_or(Vec3::X);
        Transform::from_translation(0.5 * (a + b)).with_rotation(turned(ahead, across.cross(ahead), across))
    });
    let wings = [0, 1].map(|i| {
        let axle = (wheels[i].rotation * Vec3::Z).normalize();
        let ahead = Vec3::Y.cross(axle).normalize();
        let up = axle.cross(ahead).normalize();
        Transform::from_translation(wheels[i].translation).with_rotation(turned(ahead, up, axle))
    });
    let mut links = Vec::new();
    car.links(&mut links);
    Rest {
        wheels,
        axles,
        wings,
        links: links.len(),
        tyre: kind.tyre_drawn(car.params()).map(|(r, w)| (r as f32, w as f32)),
    }
}

/// Where a car's wheels stand at rest in the frame of its file `f`, and that frame in the
/// chassis', from where the file says the chassis' origin is. None: it does not say.
fn places(f: &ModelFile, rest: &Rest) -> Option<([Vec3; 4], Vec3)> {
    let offset = -Vec3::from(model_outline::origin(f)?.map(|x| x as f32));
    Some((rest.wheels.map(|w| w.translation - offset), offset))
}

/// Where a car's wheels stand at rest in the frame of its file. (Builds the car: 0.1 s or
/// more.)
pub fn wheel_places(kind: CarKind, f: &ModelFile) -> Result<[Vec3; 4], ModelError> {
    let at = places(f, &rest(kind)).ok_or_else(|| ModelError {
        file: f.file.clone(),
        problems: vec![model_outline::no_origin()],
    })?;
    Ok(at.0)
}

/// The contact outlines of a car from its file (`model_outline`): one, or one for each of its
/// tyre sets where its wheels are drawn at the size of the tyres fitted
/// (`CarKind::tyre_drawn`, whose width is the section's).
fn outlines(kind: CarKind, f: &ModelFile) -> Result<Vec<CarShape>, ModelError> {
    let sets = &kind.file().physics.tyres;
    if sets.len() < 2 || sets.iter().any(|s| s.section.is_none()) {
        return Ok(vec![model_outline::outline(f, None)?]);
    }
    let fitted = |set: usize| {
        let mut p = kind.params();
        kind.file().fit_tyres(&mut p, set);
        let (radius, width) = kind.tyre_drawn(&p).expect("each set has a section");
        [p.track_front, p.track_rear].map(|track| Tyre {
            radius,
            width,
            track,
        })
    };
    (0..sets.len())
        .map(|set| model_outline::outline(f, Some(fitted(set))))
        .collect()
}

/// Below these a node that the physics moves stands where the export put it, and its mesh is
/// taken as it is; a node turned or moved further takes its mesh with it. Assumptions: ten
/// times what the way through the file and Blender loses (`tools/blender-roundtrip.py` allows
/// 1e-5), and nothing an eye can see on a car.
const MOVED: f32 = 1e-4;

/// A node of glass as the game draws it: once for each pane. The game's own panes are single
/// sheets facing out, clear from inside; a file's may be a closed solid, whose inner face would
/// be a second tint, before the driver's eyes and on the far side of the car. Of a closed piece
/// only the faces that the driver's eye (`eye`, in the model's frame) is behind are kept: the
/// eye is inside of every window. (So `glass` holds windows only: `model_contract`.) A sheet is
/// taken as it is. And how many were left out.
fn panes(n: &crate::model_read::Node, eye: Vec3) -> (Triangles, usize) {
    let place = |i: usize| n.at.transform_point(n.mesh.pos[i].into());
    let closed = Pieces::of(&n.mesh.pos).closed();
    let inner = |t: usize| {
        let [a, b, c] = [0, 1, 2].map(|k| place(3 * t + k));
        closed[t] && (b - a).cross(c - a).dot(a - eye) < 0.0
    };
    let kept = n.mesh.only(|t| !inner(t));
    let out = closed.len() - kept.material.len();
    (kept, out)
}

/// A node's own frame in the frame `rest` that the physics moves.
fn own_frame(n: &crate::model_read::Node, rest: Transform, offset: Vec3) -> Transform {
    let back = rest.rotation.inverse();
    let mut own = Transform {
        translation: back * (n.at.translation + offset - rest.translation),
        rotation: (back * n.at.rotation).normalize(),
        scale: Vec3::ONE,
    };
    // (A small turn's angle is twice the length of the quaternion's vector part.)
    if own.translation.length() < MOVED && 2.0 * own.rotation.xyz().length() < MOVED {
        own = Transform::IDENTITY;
    }
    own
}

/// A node's mesh in the frame `rest` that the physics moves.
fn carried(f: &ModelFile, n: &crate::model_read::Node, rest: Transform, offset: Vec3) -> Painted {
    Painted::new(&n.mesh, &f.materials, own_frame(n, rest, offset))
}

/// What is wrong with a node's faces: only the glass is glass, and only it is see-through
/// (anything else is drawn opaque).
pub(crate) fn faces_off(
    n: &crate::model_read::Node,
    materials: &[crate::model_read::Material],
) -> Vec<String> {
    let name = &n.name;
    let glass = what_is(name) == Some(Is::Glass);
    let mut used = n
        .mesh
        .material
        .iter()
        .map(|&m| materials[m].is == MaterialIs::Glass);
    let mut bad = Vec::new();
    if !glass && n.mesh.col.iter().any(|c| c[3] < 0.999) {
        bad.push(format!(
            "node \"{name}\" has see-through faces: only the glass is drawn see-through"
        ));
    }
    if glass && !used.all(|is| is) {
        bad.push(format!("node \"{name}\" has faces that are not glass"));
    } else if !glass && used.any(|is| is) {
        bad.push(format!(
            "node \"{name}\" has faces of glass: they belong in the node \"glass\""
        ));
    }
    bad
}

/// A text among a node's extras. None: it has none of that name, or it is no text, which is
/// noted.
fn text(n: &crate::model_read::Node, key: &str, bad: &mut Vec<String>) -> Option<String> {
    let v = n.extras.as_ref()?.get(key)?;
    let text = v.as_str().map(String::from);
    if text.is_none() {
        bad.push(format!("node \"{}\": {key} is {v}, not a name", n.name));
    }
    text
}

/// `at`, given in the frame that `part` stands in, in `part`'s own.
fn within(part: Transform, at: Transform) -> Transform {
    let back = part.rotation.inverse();
    Transform {
        translation: back * (at.translation - part.translation),
        rotation: (back * at.rotation).normalize(),
        scale: Vec3::ONE,
    }
}

/// The file's markers; what is wrong with them goes to `bad`, and what to print to `said`.
///
/// A marker stands on the root. That of a limb that holds a part may hang on that part
/// instead, or stand on the root and name it (`m7_parent`): it then goes round with it, and
/// the driver's must.
fn markers(f: &ModelFile, bad: &mut Vec<String>, said: &mut Vec<String>) -> Vec<Marker> {
    let mut out = Vec::new();
    let marks = || (f.nodes.iter()).filter_map(|n| Some((n, figures::mark(&n.name)?)));
    for (n, mark) in marks() {
        let name = &n.name;
        if !n.mesh.pos.is_empty() {
            bad.push(format!(
                "node \"{name}\" has faces: a figure's marker is a place only, and nothing on it \
                 is drawn"
            ));
        }
        let (holds, who) = match mark {
            Mark::Seat(who) => (None, who),
            Mark::Target { limb, who, .. } => (CONTRACT.limbs[limb].holds, who),
        };
        let named = text(n, figures::PARENT, bad);
        let hangs = n.parent.as_deref().or(named.as_deref());
        let on = holds.filter(|h| hangs == Some(*h));
        if let (Some(hangs), None) = (hangs, on) {
            let part = holds.map_or(String::new(), |h| format!(" or \"{h}\""));
            bad.push(format!(
                "node \"{name}\" hangs on \"{hangs}\": a figure's marker like it hangs on the \
                 root{part}"
            ));
            continue;
        }
        if let (Some(holds), None, DRIVER) = (holds, on, who) {
            bad.push(format!(
                "node \"{name}\" does not hang on \"{holds}\", which the driver holds"
            ));
            continue;
        }
        let own = match on.map(|part| (part, f.node(part))) {
            None => n.at,
            Some((_, Some(part))) => within(part.at, n.at),
            Some((part, None)) => {
                bad.push(format!(
                    "node \"{name}\" belongs to \"{part}\", which is not in the file"
                ));
                continue;
            }
        };
        let seat = matches!(mark, Mark::Seat(_));
        // (The figure's left is the car's: the game's Y is up, its Z to the right.)
        let faces = [
            (Vec3::Y, "up points down"),
            (Vec3::Z, "left is on the car's right"),
        ];
        for (way, wrong) in faces.into_iter().filter(|_| seat) {
            if (n.at.rotation * way).dot(way) <= 0.0 {
                bad.push(format!(
                    "node \"{name}\" is turned the wrong way: its {wrong}"
                ));
            }
        }
        let mut of_seat = |key| if seat { text(n, key, bad) } else { None };
        out.push(Marker {
            name: name.clone(),
            at: n.at,
            on,
            own,
            figure: of_seat(figures::SEAT_FIGURE),
            outfit: of_seat(figures::SEAT_OUTFIT),
        });
    }

    // Who sits in it, each with the markers of the limbs that have nowhere else to go.
    let mut seats = Vec::new();
    for (_, mark) in marks() {
        let Mark::Seat(who) = mark else { continue };
        seats.push(who);
        for limb in CONTRACT.limbs.iter().filter(|l| l.idle.is_none()) {
            for side in Side::BOTH {
                let want = figures::target(limb, side, who);
                if f.node(&want).is_none() {
                    bad.push(format!(
                        "no node \"{want}\", for \"{}\"",
                        figures::seat(who)
                    ));
                }
            }
        }
    }
    if !seats.is_empty() {
        said.push(format!("seats: {}", seats.join(", ")));
    }
    for (n, mark) in marks() {
        let Mark::Target { who, .. } = mark else {
            continue;
        };
        if !seats.contains(&who) {
            said.push(format!(
                "WARNING: \"{}\" is for nobody: there is no \"{}\"",
                n.name,
                figures::seat(who)
            ));
        }
    }
    out
}

/// How far two roughnesses of one node may be apart: a hundredth of the smallest step between
/// the game's own (an assumption; Blender keeps them to 1e-5).
const ROUGHNESS: f32 = 1e-3;

impl DrivenCar {
    /// The car in a file, against the physics and what the game can draw; and what to print
    /// of it.
    pub fn new(kind: CarKind, f: &ModelFile) -> Result<(DrivenCar, String), ModelError> {
        let mut bad = Vec::new();
        let rest = rest(kind);
        let at = places(f, &rest);
        if let Some((wheels, _)) = at {
            bad.extend(wheels_off(f, wheels));
        }
        // (A file that does not say where the origin is: `outlines` says so.)
        let (wheels, offset) = at.unwrap_or_default();
        let outlines = outlines(kind, f).unwrap_or_else(|e| {
            bad.extend(e.problems);
            Vec::new()
        });

        let mut parts: Vec<Part> = Vec::new();
        let mut tyres = [None; 4];
        let mut attached: Vec<(&crate::model_read::Node, f32)> = Vec::new();
        let mut said = Vec::new();
        let mut triangles = 0;
        let mut inner = 0;
        let (mut gate, mut transfer_gate) = (None, None);
        let mut lamps = Vec::new();
        let (mut dials, mut rods) = (Vec::new(), Vec::new());
        // (`contract::driven` asks for the node.)
        let ahead = f.node("camera_forward");
        let eye = ahead.map_or(Vec3::ZERO, |n| n.at.translation);
        for n in &f.nodes {
            let name = &n.name;
            let Some(is) = what_is(name) else {
                bad.push(format!("node \"{name}\" is nothing this game draws"));
                continue;
            };
            if is == Is::Marker {
                continue; // (`markers`)
            }
            if matches!(is, Is::View | Is::Rod | Is::Light) && !n.mesh.pos.is_empty() {
                let what = match is {
                    Is::View => "a camera",
                    Is::Light => "a lamp's place",
                    _ => "a rod's end",
                };
                bad.push(format!(
                    "node \"{name}\" has faces: {what} is a place only, and nothing on it is drawn"
                ));
            }
            if is == Is::View {
                if name == "camera_back" {
                    let seat = CarCamera {
                        eye: (eye + offset).to_array(),
                        ..kind.camera()
                    };
                    let (back, _) = crate::camera::cockpit_seat(&seat, 1.0);
                    let off = (n.at.translation + offset).distance(back);
                    said.push(format!(
                        "{name} {:.1} mm from the driver's eye looking back, which the game \
                         works out",
                        off * 1e3
                    ));
                } else {
                    said.push(format!("the driver's eye at {eye:.3}"));
                }
                continue;
            }
            if is == Is::Light {
                continue; // (`lamps::CarLamps::of`)
            }
            if is == Is::Rod {
                match extras::rod(f, n) {
                    // (`extras::rod` has refused one whose axle is not there.)
                    Ok(rod) => {
                        if let Some(axle) = f.node(extras::TIES[rod.to]) {
                            let axle = own_frame(axle, rest.axles[rod.to], offset);
                            rods.push((rod.body, axle.transform_point(rod.end), rod.r, rod.to));
                        }
                    }
                    Err(e) => bad.push(e),
                }
                continue;
            }
            if n.mesh.pos.is_empty() {
                bad.push(format!("node \"{name}\" has no triangles"));
                continue;
            }
            bad.extend(faces_off(n, &f.materials));
            match is {
                Is::Lever => match extras::gate(kind, n) {
                    Ok(leans) => gate = Some(Gate(leans)),
                    Err(e) => bad.push(e),
                },
                Is::TransferLever => match extras::transfer_gate(kind, n) {
                    Ok(leans) => transfer_gate = Some(Gate(leans)),
                    Err(e) => bad.push(e),
                },
                Is::Needle(source) => match extras::dial(n) {
                    Ok(scale) => dials.push((source, scale)),
                    Err(e) => bad.push(e),
                },
                Is::Lamp(k) => match extras::lamp(n) {
                    Ok(below) => lamps.push((k, below)),
                    Err(e) => bad.push(e),
                },
                _ => {}
            }
            triangles += n.mesh.pos.len() / 3;
            let used = || n.mesh.material.iter().map(|&m| &f.materials[m]);
            let mut rough: Vec<f32> = Vec::new();
            for m in used() {
                if rough.iter().all(|r| (r - m.roughness).abs() > ROUGHNESS) {
                    rough.push(m.roughness);
                }
            }
            if rough.len() > 1 {
                let list: Vec<String> = rough.iter().map(|r| format!("{r:.2}")).collect();
                bad.push(format!(
                    "node \"{name}\" has materials of {} roughnesses ({}): the game draws a node \
                     with one",
                    rough.len(),
                    list.join(", ")
                ));
            }
            // (All of the body but `body` itself, and its `_2`: joined to it below.)
            if is == Is::Body && contract::without_count(name) != "body" {
                attached.push((n, rough[0]));
                continue;
            }
            let roof = match is {
                Is::Roof => extras::roof_part(n).unwrap_or_else(|e| {
                    bad.push(e);
                    Default::default()
                }),
                _ => Default::default(),
            };
            let mesh = match is {
                // (Its centre is the physics': only how it is turned counts.)
                Is::Wheel(i) => carried(
                    f,
                    n,
                    Transform {
                        translation: n.at.translation + offset,
                        ..rest.wheels[i]
                    },
                    offset,
                ),
                Is::Wing(i) => carried(f, n, rest.wings[i], offset),
                Is::Axle(i) => carried(f, n, rest.axles[i], offset),
                Is::Glass => {
                    let (mesh, out) = panes(n, eye);
                    inner += out;
                    Painted::new(&mesh, &f.materials, Transform::IDENTITY)
                }
                // (In the model's frame, where the daylight falls on it.)
                Is::Roof | Is::Cabin => Painted::new(&n.mesh, &f.materials, n.at),
                _ => Painted::new(&n.mesh, &f.materials, Transform::IDENTITY),
            };
            if let Is::Wheel(i) = is {
                tyres[i] = tyre_rings(&wheel_radii(&mesh, n, &f.materials));
            }
            parts.push(Part {
                is,
                at: match is {
                    Is::Roof | Is::Cabin => Transform::IDENTITY,
                    _ => n.at,
                },
                mesh,
                roughness: rough[0],
                roof,
            });
        }
        // What stands on the body, in one mesh with it: one draw for the car, not six. (With
        // another roughness it needs a material of its own, and is drawn after it.)
        for (n, roughness) in attached {
            let same =
                |p: &&mut Part| p.is == Is::Body && (p.roughness - roughness).abs() <= ROUGHNESS;
            if let Some(body) = parts.iter_mut().find(same) {
                let back = body.at.rotation.inverse();
                let own = match n.at == body.at {
                    true => Transform::IDENTITY,
                    false => Transform {
                        translation: back * (n.at.translation - body.at.translation),
                        rotation: (back * n.at.rotation).normalize(),
                        scale: Vec3::ONE,
                    },
                };
                body.mesh.join(Painted::new(&n.mesh, &f.materials, own));
            } else {
                parts.push(Part {
                    is: Is::Body,
                    at: n.at,
                    mesh: Painted::new(&n.mesh, &f.materials, Transform::IDENTITY),
                    roughness,
                    roof: Default::default(),
                });
            }
        }
        // (One material for all of the glass: the body modes change its tint.)
        let glass = |p: &&Part| p.is == Is::Glass;
        let panes = || parts.iter().filter(glass).map(|p| p.roughness);
        let (lo, hi) = (panes().fold(1.0, f32::min), panes().fold(0.0, f32::max));
        if hi - lo > ROUGHNESS {
            bad.push(format!(
                "the glass nodes have roughnesses from {lo:.2} to {hi:.2}: the game draws all the \
                 glass with one"
            ));
        }
        if inner > 0 {
            said.push(format!(
                "{inner} triangles of closed panes that face the driver are not drawn"
            ));
        }
        said.extend(hidden_said(f));
        // (None when the file gives none: it is refused below.)
        said.extend(outlines.iter().take(1).flat_map(|s| contact_said(f, s)));
        // (A part the car must have is refused above when it is missing.)
        let needed = contract::driven(kind).parts;
        for (name, what) in STILL {
            if f.node(name).is_none() && !needed.contains(&name) {
                said.push(format!(
                    "no node \"{name}\": if the cabin shows {what}, it stands still"
                ));
            }
        }
        let markers = markers(f, &mut bad, &mut said);
        let mut note = |e: String| bad.push(e);
        let unshadowed = extras::unshadowed(f).map_err(&mut note);
        let springs_hidden = extras::springs_hidden(f).map_err(&mut note);
        let glass = extras::glass(f).map_err(&mut note);
        let some_hidden = springs_hidden.as_ref().is_ok_and(|w| !w.is_empty());
        let links = extras::links(f).map_err(&mut note);
        if some_hidden && links.as_ref().is_ok_and(|l| !l.is_empty()) {
            note(format!(
                "the root's `{}`: `{}` says how this car's springs look",
                extras::SPRINGS_HIDDEN,
                extras::LINKS
            ));
        }
        let count = rest.links;
        if let Some(l) = links.iter().flatten().flat_map(|g| &g.links).find(|l| **l >= count) {
            note(format!("the root's `{}`: link {l}, and the car has {count}", extras::LINKS));
        }
        let opens = match f.node("roof_fabric") {
            Some(n) => {
                if !parts.iter().any(|p| p.is == Is::Roof && p.roof.0.at(1.0)) {
                    note(format!("no part of the roof is there when it is open (`{}`)", extras::SHOWN));
                }
                extras::opens(n).map(Some).map_err(&mut note)
            }
            None => Ok(None),
        };
        let paint = match kind.palette_paint() {
            Some(_) => None,
            None => {
                let own = f.materials.iter().find(|m| m.is == MaterialIs::Paint(1.0));
                if own.is_none() {
                    note("no material `paint`: this car's paint is its file's".into());
                }
                own.map(|m| srgb(m.colour))
            }
        };
        let body = |n: &crate::model_read::Node| what_is(&n.name) == Some(Is::Body);
        let lamps_lit = crate::lamps::CarLamps::of(f, body).map_err(|e| bad.extend(e));
        let (Ok(unshadowed), Ok(springs_hidden), Ok(links), Ok(opens), Ok(glass), Ok(lamps_lit), true) =
            (unshadowed, springs_hidden, links, opens, glass, lamps_lit, bad.is_empty())
        else {
            return Err(ModelError {
                file: f.file.clone(),
                problems: bad,
            });
        };
        said.insert(0, format!("{} nodes, {triangles} triangles", f.nodes.len()));
        let made = DrivenCar {
            lamps_lit,
            kind,
            file: f.file.clone(),
            parts,
            eye,
            dials,
            gate,
            transfer_gate,
            lamps,
            glass,
            paint,
            unshadowed,
            rods,
            springs_hidden,
            links,
            opens,
            markers,
            sitting: Vec::new(),
            own_frame: offset,
            outlines,
            wheels,
            tyre: rest.tyre,
            tyres,
        };
        Ok((made, said.join("; ")))
    }

    /// Its contact outline in the chassis' frame with the parameters `p` fitted.
    pub fn outline(&self, p: &CarParams) -> &CarShape {
        // (Asked every tick: which set is fitted only matters to a car with an outline for each.)
        let set = if self.outlines.len() > 1 { self.kind.file().fitted_tyres(p) } else { 0 };
        self.outlines.get(set).unwrap_or(&self.outlines[0])
    }

    /// The scale of the dial that shows `source`, where the car has one.
    pub(crate) fn dial(&self, source: DialSource) -> Option<DialScale> {
        let dial = self.dials.iter().find(|(of, _)| *of == source);
        dial.map(|(_, scale)| *scale)
    }

    fn marker(&self, name: &str) -> Option<&Marker> {
        self.markers.iter().find(|m| m.name == name)
    }

    /// How a figure sits on `seat`, `who`'s, in the model's frame, the steering wheel straight.
    fn pose(&self, figure: &Figure, seat: &Marker, who: &str) -> Posed {
        figure.posed(seat.at, |limb, side| {
            let name = figures::target(&CONTRACT.limbs[limb], side, who);
            Some(self.marker(&name)?.at.translation)
        })
    }

    /// Put a figure of `people` in each seat that is occupied: the one its marker names, else the
    /// one every car shares (`figures::SHARED`), in the outfit it names, else the figure's first.
    /// What to print of it. A name that is not there is refused, as is a seat with no figure
    /// for it.
    pub fn seat(&mut self, people: &[Figure]) -> Result<Vec<String>, ModelError> {
        let refused = |problem: String| ModelError {
            file: self.file.clone(),
            problems: vec![problem],
        };
        let mut said = Vec::new();
        let mut sitting = Vec::new();
        for who in OCCUPIED {
            let Some(seat) = self.marker(&figures::seat(who)) else {
                continue;
            };
            let name = &seat.name;
            let named = seat.figure.as_deref().unwrap_or(figures::SHARED);
            let Some(figure) = people.iter().find(|f| f.name == named) else {
                let names: Vec<&str> = people.iter().map(|f| f.name.as_str()).collect();
                return Err(refused(format!(
                    "node \"{name}\": there is no figure \"{named}\" (the figures: {})",
                    names.join(", ")
                )));
            };
            let outfit = figure.outfit(seat.outfit.as_deref());
            if let (Some(n), None) = (&seat.outfit, outfit) {
                let names: Vec<&str> = figure.outfits.iter().map(|o| o.name.as_str()).collect();
                return Err(refused(format!(
                    "node \"{name}\": the figure \"{}\" has no outfit \"{n}\" (its outfits: {})",
                    figure.name,
                    names.join(", ")
                )));
            }
            said.push(format!(
                "\"{name}\": {} ({}), {} triangles",
                figure.name,
                outfit.map_or("no outfit", |o| o.name.as_str()),
                figure.triangles(outfit)
            ));
            let posed = self.pose(figure, seat, who);
            said.extend(posed.off.iter().map(|line| format!("\"{name}\": {line}")));
            let arms = self.arms(figure, &posed, who);
            for d in figure.dressed(outfit) {
                let head = figure.parts[d.part].piece.name == CONTRACT.head;
                sitting.push(Sitting {
                    at: posed.at[d.part],
                    mesh: d.mesh,
                    roughness: d.roughness,
                    drivers_head: head && who == DRIVER,
                    arm: (arms.iter().find(|(part, _)| *part == d.part)).map(|(_, arm)| *arm),
                });
            }
        }
        self.sitting = sitting;
        Ok(said)
    }

    /// What moves the arms of `who` whose hands hold a part that turns: for each part of such
    /// an arm, its place in the figure's.
    fn arms(&self, figure: &Figure, posed: &Posed, who: &str) -> Vec<(usize, ArmVis)> {
        let mut out = Vec::new();
        for (i, l) in CONTRACT.limbs.iter().enumerate() {
            for side in Side::BOTH {
                let hand = self.marker(&figures::target(l, side, who));
                let Some(hand) = hand.filter(|m| m.on.is_some()) else {
                    continue;
                };
                let Some((parts, rule)) = figure.limb(i, side) else {
                    continue;
                };
                for (which, part) in parts.into_iter().enumerate() {
                    let arm = ArmVis {
                        rule,
                        part: which,
                        shoulder: posed.at[parts[0]].translation,
                        hand: hand.own.translation,
                        fixed_deg: figure.hands_fixed_deg,
                    };
                    out.push((part, arm));
                }
            }
        }
        out
    }
}

/// The middle of four wheels.
pub fn middle(wheels: [Vec3; 4]) -> Vec3 {
    wheels.into_iter().sum::<Vec3>() / 4.0
}

/// What is wrong with where a file's wheels stand, against where the physics has them in the
/// file's frame (`wheel_places`).
pub fn wheels_off(f: &ModelFile, want: [Vec3; 4]) -> Vec<String> {
    let at = WHEELS.map(|w| f.node(w).map_or(Vec3::ZERO, |n| n.at.translation));
    // (Written so that a figure that is no number is off too.)
    let near = |d: Vec3| d.abs().to_array().iter().all(|x| *x <= WHEEL_OFF);
    let shift = middle(at) - middle(want);
    if !near(shift) && (0..4).all(|i| near(at[i] - want[i] - shift)) {
        // All four alike: the origin is a wrong one, or the model has moved from under it.
        let (a, w) = (middle(at), middle(want));
        return vec![format!(
            "the middle of the wheels at x {:.3}, y {:.3}, z {:.3}, the physics' at x {:.3}, \
             y {:.3}, z {:.3} by the file's `{}` (all four are off alike)",
            a.x,
            a.y,
            a.z,
            w.x,
            w.y,
            w.z,
            model_outline::ORIGIN
        )];
    }
    let mut bad = Vec::new();
    for (i, name) in WHEELS.iter().enumerate() {
        for (k, axis) in ["x", "y", "z"].iter().enumerate() {
            let near = (at[i][k] - want[i][k]).abs() <= WHEEL_OFF;
            if !near {
                bad.push(format!(
                    "{name} at {axis} {:.3}, the physics' is {:.3}",
                    at[i][k], want[i][k]
                ));
            }
        }
    }
    bad
}

/// What a car's file makes of its contact outline, for the start line: the body's box, in which a
/// mirror or a plate counts when it is of the `body`, and the wings that count nowhere.
fn contact_said(f: &ModelFile, s: &CarShape) -> Vec<String> {
    let (b, y) = (s.pieces[0], s.piece_y[0]);
    let mut said = vec![format!(
        "its body touches things as a box {:.2} m long, {:.2} m wide, {:.2} to {:.2} m high",
        b.1 - b.0,
        b.3 - b.2,
        y.0,
        y.1
    )];
    if let Some(c) = &s.cut {
        said.push(format!(
            "it is cut at {:.2} m: above that the box is {:.2} m long and {:.2} m wide",
            c.y,
            c.high.1 - c.high.0,
            c.high.3 - c.high.2
        ));
    }
    for n in f.nodes.iter().filter(|n| n.name.starts_with("wing_")) {
        let mark = n
            .extras
            .as_ref()
            .and_then(|e| e.get(model_outline::CONTACT));
        if mark.is_none() {
            said.push(format!(
                "node \"{}\" has no `{}`: it touches nothing (\"corner\" puts it with its wheel)",
                n.name,
                model_outline::CONTACT
            ));
        }
    }
    said
}

/// Where the file marks as hidden (`m7_hidden`) another part than the game hides when the car is
/// put down. (Blender may drop the marks, and nothing here needs them.)
fn hidden_said(f: &ModelFile) -> Vec<String> {
    let mut said = Vec::new();
    let hidden = |n: &crate::model_read::Node| {
        let e = n.extras.as_ref()?;
        e.get("m7_hidden")?.as_bool()
    };
    // (Written on the hidden parts only.)
    if f.nodes.iter().any(|n| hidden(n).is_some()) {
        for n in &f.nodes {
            let want = match what_is(&n.name) {
                Some(Is::Lamp(_)) => true,
                Some(Is::Roof) => extras::roof_part(n).is_ok_and(|(shown, _)| !shown.at(0.0)),
                _ => false,
            };
            if hidden(n).unwrap_or(false) != want {
                said.push(format!(
                    "m7_hidden on \"{}\" is not what the game does: it is {} when the car is put \
                     down",
                    n.name,
                    if want { "hidden" } else { "shown" }
                ));
            }
        }
    }
    said
}

// ---- Drawing it ------------------------------------------------------------------------------

impl DrivenCar {
    /// Spawn the car on `root` with this look.
    pub fn spawn(
        &self,
        commands: &mut Commands,
        root: Entity,
        sim_car: &SimCar,
        look: Look,
        meshes: &mut Assets<Mesh>,
        materials: &mut Assets<StandardMaterial>,
    ) {
        let kind = self.kind;
        let (car, colour) = (&sim_car.car, look.paint);
        let pose = car.chassis_pose();
        let offset = self.own_frame;

        let paint = self.paint.unwrap_or_else(|| kind.paint_of(colour));
        let glass_tint = self.glass.tint;
        let build = |p: &Part| {
            let mut b = MeshBuilder::new();
            p.mesh.append_to(&mut b, paint);
            b
        };

        let first = |is: Is| self.parts.iter().find(|p| p.is == is);
        let body_rough = first(Is::Body).map_or(0.5, |p| p.roughness);
        let plain = |perceptual_roughness: f32| StandardMaterial {
            base_color: Color::WHITE,
            perceptual_roughness,
            ..default()
        };
        let body_mat = materials.add(plain(body_rough));
        let glass = StandardMaterial {
            base_color: glass_tint.colour(car_view::BodyMode::Solid),
            alpha_mode: AlphaMode::Blend,
            perceptual_roughness: first(Is::Glass).map_or(0.1, |p| p.roughness),
            ..default()
        };
        // (Windows are one-sided, clear from inside; an open car's screen is a single sheet, seen
        // from both.)
        let glass_mat = materials.add(if self.glass.two_sided {
            StandardMaterial {
                double_sided: true,
                cull_mode: None,
                ..glass
            }
        } else {
            StandardMaterial {
                reflectance: 0.7,
                ..glass
            }
        });
        // The other parts' materials, one for each roughness, the cabin's first and the glossy
        // ones before the dull; the body modes see through them all (`CarAssets::cabin_mat`).
        // What has the body's roughness shares the body's, but for a cabin drawn with
        // materials of its own.
        let inside = |p: &Part| match p.is {
            Is::Cabin | Is::SteeringWheel | Is::Needle(_) | Is::Lever | Is::TransferLever => self.unshadowed,
            _ => p.roof.1,
        };
        let mut other_mats: Vec<(bool, f32, Handle<StandardMaterial>)> = Vec::new();
        for p in &self.parts {
            // (Those with a material of their own that no body mode changes.)
            let apart = matches!(p.is, Is::Glass | Is::Lamp(_) | Is::Wheel(_) | Is::Axle(_));
            let key = (inside(p), p.roughness);
            if !apart
                && key != (false, body_rough)
                && other_mats.iter().all(|(i, r, _)| (*i, *r) != key)
            {
                other_mats.push((key.0, key.1, materials.add(plain(p.roughness))));
            }
        }
        other_mats.sort_by(|a, b| b.0.cmp(&a.0).then(a.1.total_cmp(&b.1)));
        let mat_of = |p: &Part| {
            let key = (inside(p), p.roughness);
            let own = other_mats.iter().find(|(i, r, _)| (*i, *r) == key);
            own.map_or(&body_mat, |(_, _, h)| h).clone()
        };
        let frame_mat = materials.add(plain(0.6));
        // A roof that opens: how far it is, and a part of the cabin with the daylight through it.
        let open = match crate::cars::options::roof_open(kind) {
            Some(true) => 1.0,
            _ => 0.0,
        };
        let sky_lit = |meshes: &mut Assets<Mesh>, opens: &Opens, mut b: MeshBuilder| {
            let closed = meshes.add(b.clone().build());
            opens.daylight(&mut b);
            let lit = SkyLit { closed, open: meshes.add(b.build()) };
            (Mesh3d(lit.at(open).clone()), lit)
        };

        let limiter = car.params().engine.limiter_rpm as f32;
        commands.entity(root).insert((
            CarRoot,
            CarVisual(root),
            iso_to_transform(&pose),
            Visibility::default(),
            DriversEye {
                car: kind,
                at: self.eye + offset,
            },
            self.lamps_lit.placed(offset),
        ));
        for p in &self.parts {
            let at = Transform {
                translation: p.at.translation + offset,
                ..p.at
            };
            let (centre, base) = (at.translation, at.rotation);
            let axis = base * Vec3::X;
            let mat = match p.is {
                Is::Roof | Is::Wheel(_) | Is::Wing(_) | Is::Axle(_) => continue,
                Is::View | Is::Marker | Is::Rod | Is::Light => continue,
                Is::Glass => glass_mat.clone(),
                // (Lit: glowing over the dark lamps in the cabin.)
                Is::Lamp(_) => materials.add(StandardMaterial {
                    unlit: true,
                    ..plain(p.roughness)
                }),
                Is::Body | Is::Cabin | Is::SteeringWheel | Is::Needle(_) | Is::Lever | Is::TransferLever => {
                    mat_of(p)
                }
            };
            let mut b = build(p);
            if p.is == Is::Glass {
                // (How clear it is comes from the material alone, body mode by body mode.)
                for c in &mut b.col {
                    c[3] = 1.0;
                }
            }
            let mut e = commands.spawn((BodyPart, MeshMaterial3d(mat), at, ChildOf(root)));
            match &self.opens {
                Some(opens) if p.is == Is::Cabin => e.insert(sky_lit(meshes, opens, b)),
                _ => e.insert(Mesh3d(meshes.add(b.build()))),
            };
            if self.unshadowed && !matches!(p.is, Is::Body | Is::Glass | Is::Lamp(_)) {
                e.insert(NotShadowReceiver);
            }
            match p.is {
                Is::SteeringWheel => {
                    e.insert(SteeringWheelVis { centre, axis, base });
                }
                Is::Needle(source) => {
                    // (`new` refuses a needle without a scale.)
                    let Some(scale) = self.dial(source) else {
                        continue;
                    };
                    e.insert(DialNeedle {
                        centre,
                        axis,
                        base,
                        scale,
                        source,
                    });
                }
                Is::Lever | Is::TransferLever => {
                    let transfer = p.is == Is::TransferLever;
                    // (`new` refuses a lever without a gate.)
                    let gate = if transfer { &self.transfer_gate } else { &self.gate };
                    let Some(gate) = gate.clone() else { continue };
                    e.insert(GearLeverVis {
                        pivot: centre,
                        base,
                        lean: Vec2::ZERO,
                        gate,
                        transfer,
                    });
                }
                Is::Lamp(k) => {
                    // (`new` refuses a lamp that does not say it.)
                    let Some(&(_, below)) = self.lamps.iter().find(|(of, _)| *of == k) else {
                        continue;
                    };
                    let rpm = limiter - below;
                    e.insert((ShiftLamp { rpm }, Visibility::Hidden));
                }
                _ => {}
            }
        }
        // The figures in it: parts of the body, with materials of their own that the body modes
        // see through as through the cabin's.
        let mut figure_mats: Vec<(f32, Handle<StandardMaterial>)> = Vec::new();
        for s in &self.sitting {
            let known = figure_mats.iter().find(|(r, _)| *r == s.roughness);
            let known = known.map(|(_, h)| h.clone());
            let mat = known.unwrap_or_else(|| {
                let new = materials.add(plain(s.roughness));
                figure_mats.push((s.roughness, new.clone()));
                new
            });
            let mut b = MeshBuilder::new();
            s.mesh.append_to(&mut b, paint);
            let mut e = commands.spawn((
                BodyPart,
                Mesh3d(meshes.add(b.build())),
                MeshMaterial3d(mat),
                Transform {
                    translation: s.at.translation + offset,
                    ..s.at
                },
                ChildOf(root),
            ));
            // (Lit as the cabin round it.)
            if self.unshadowed {
                e.insert(NotShadowReceiver);
            }
            if s.drivers_head {
                e.insert((DriversHead, crate::views::world_layers()));
            }
            if let Some(arm) = s.arm {
                e.insert(ArmVis {
                    shoulder: arm.shoulder + offset,
                    ..arm
                });
            }
        }
        commands.spawn((
            FrameVis,
            Mesh3d(meshes.add(MeshBuilder::placeholder())),
            MeshMaterial3d(frame_mat),
            Visibility::Hidden,
            ChildOf(root),
        ));

        // What the roof's state shows and hides, and its cloth, which moves.
        if let Some(opens) = &self.opens {
            let roof = Sunroof { car: kind, seconds: opens.seconds, open };
            let mut parent = commands.spawn((
                BodyPart,
                roof,
                Transform::from_translation(offset),
                Visibility::default(),
                ChildOf(root),
            ));
            parent.with_children(|r| {
                for p in self.parts.iter().filter(|p| p.is == Is::Roof) {
                    let (shown, unshadowed) = p.roof;
                    let mut b = build(p);
                    let mut e = r.spawn((
                        shown,
                        shown.visibility(open),
                        MeshMaterial3d(mat_of(p)),
                        Transform::IDENTITY,
                    ));
                    if unshadowed {
                        e.insert(NotShadowReceiver);
                    }
                    let shapes = p.mesh.shapes();
                    if !shapes.is_empty() {
                        let now = between(&shapes, eased(open));
                        (b.pos, b.nor) = (now.pos, now.nor);
                        e.insert((Mesh3d(meshes.add(b.build())), RoofCloth(shapes)));
                    } else if unshadowed {
                        e.insert(sky_lit(meshes, opens, b));
                    } else {
                        e.insert(Mesh3d(meshes.add(b.build())));
                    }
                }
            });
        }

        // What stands on its own, placed by the physics each frame.
        for p in &self.parts {
            match p.is {
                Is::Wheel(i) => {
                    let mut b = build(p);
                    let mut shape = self.tyres[i];
                    if let (Some((r, w)), Some((r0, w0))) = (look.tyre, self.tyre) {
                        // (Drawn at the size of the tyre the car has, from the file's.)
                        let k = Vec3::new(r / r0, r / r0, w / w0);
                        if k != Vec3::ONE {
                            for p in &mut b.pos {
                                *p = (Vec3::from(*p) * k).to_array();
                            }
                            for n in &mut b.nor {
                                *n = (Vec3::from(*n) / k).normalize_or_zero().to_array();
                            }
                            shape = shape.map(|s| TyreShape { bead: s.bead * k.x, tread: s.tread * k.x });
                        }
                    }
                    let mut wheel = commands.spawn((
                        CarVisual(root),
                        WheelVis(i),
                        Mesh3d(meshes.add(b.build())),
                        MeshMaterial3d(materials.add(plain(p.roughness))),
                        iso_to_transform(&car.wheel_pose(i)),
                    ));
                    if let Some(shape) = shape {
                        wheel.insert(shape);
                    }
                }
                Is::Axle(i) => {
                    commands.spawn((
                        CarVisual(root),
                        car_view::AxleVis(i),
                        Mesh3d(meshes.add(build(p).build())),
                        MeshMaterial3d(materials.add(plain(p.roughness))),
                        Transform::default(),
                    ));
                }
                Is::Wing(i) => {
                    // (The body modes see through them as through the body.)
                    commands.spawn((
                        CarVisual(root),
                        BodyPart,
                        CycleWing(i),
                        Mesh3d(meshes.add(build(p).build())),
                        MeshMaterial3d(mat_of(p)),
                        Transform::default(),
                    ));
                }
                _ => {}
            }
        }
        let others = other_mats.into_iter().map(|(_, _, h)| h);
        let cabin_mats = others
            .chain(figure_mats.into_iter().map(|(_, h)| h))
            .collect();
        let hidden: Vec<usize> = (self.springs_hidden.iter())
            .map(|&wheel| car.spring_link(wheel))
            .collect();
        let body = DrawnBody {
            offset,
            glass_tint,
            tied: &self.rods,
            hidden_links: &hidden,
            looks: &self.links,
            body_mat,
            glass_mat,
            cabin_mats,
        };
        car_view::spawn_links(commands, root, sim_car, meshes, materials, body);
        #[cfg(test)]
        commands.entity(root).insert(car_view::OwnFrame(offset));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::camera::{CamMode, CamState, MainCamera};
    use crate::car_view::{
        windowless_as, AxleVis, BodyMode, DrawnAs, LinkRod, Shown, TiedRod, WheelTube,
    };
    use crate::controls::shaping::RawInput;
    use crate::figure::tests as figure_tests;
    use crate::figure::{self, Dressed};
    use crate::figure_contract::End;
    use crate::glb::{self, axes};
    use crate::model_files::driven_scene;
    use crate::model_extras::{DIAL_DEG, DIAL_VALUES, GATE, SEE_THROUGH};
    use crate::model_read::{linear, read};
    use crate::models::{tests::a_box, tests::same, Parked, Registry};
    use crate::rewind::ch;
    use crate::sim::Sim;
    use crate::vehicle_kinds::VehicleKind;
    use crate::views::{Follows, ViewId};
    use crate::SimRes;
    use bevy::camera::visibility::RenderLayers;
    use bevy::mesh::VertexAttributeValues;
    use std::collections::BTreeMap;

    /// For a test that only puts cars down as they come: beside the others that do.
    fn lock() -> std::sync::RwLockReadGuard<'static, ()> {
        crate::cars::SUNROOF_TEST_LOCK
            .share()
            .unwrap_or_else(|e| e.into_inner())
    }

    /// For a test that changes the run's state (`cars::SUNROOF_TEST_LOCK`): opens the roof,
    /// fits other tyres, or puts another car in the car's place.
    fn alone() -> std::sync::RwLockWriteGuard<'static, ()> {
        crate::cars::SUNROOF_TEST_LOCK
            .lock()
            .unwrap_or_else(|e| e.into_inner())
    }

    fn made(kind: CarKind, s: &glb::Scene) -> Result<(DrivenCar, String), ModelError> {
        let f = read("test.glb", &glb::write(s), &contract::driven(kind))?;
        DrivenCar::new(kind, &f)
    }

    /// A car's file without its markers (`Marker`), for the tests that put their own in.
    fn unseated(kind: CarKind) -> glb::Scene {
        let mut s = driven_scene(kind);
        glb::take_out(&mut s, &figures::is_mark);
        s
    }

    /// The car drawn from `s`, in palette colour `paint` (None: its own option's).
    fn from_file(kind: CarKind, s: &glb::Scene, paint: Option<usize>) -> App {
        drawn_from(made(kind, s).unwrap_or_else(|e| panic!("{e}")).0, paint)
    }

    fn drawn_from(car: DrivenCar, paint: Option<usize>) -> App {
        let kind = car.kind;
        let files: &'static Registry = Box::leak(Box::new(Registry::of(car)));
        windowless_as(
            kind,
            DrawnAs {
                files: Some(files),
                paint,
            },
        )
    }

    /// One drawn entity.
    struct Drawn {
        at: Transform,
        /// The marker's places, axes and turns.
        fields: Vec<f32>,
        mesh: Option<MeshBuilder>,
    }

    fn mesh_of(m: &Mesh) -> MeshBuilder {
        let three = |a| match m.attribute(a) {
            Some(VertexAttributeValues::Float32x3(v)) => v.clone(),
            _ => Vec::new(),
        };
        let mut b = MeshBuilder::new();
        b.pos = three(Mesh::ATTRIBUTE_POSITION);
        b.nor = three(Mesh::ATTRIBUTE_NORMAL);
        b.col = match m.attribute(Mesh::ATTRIBUTE_COLOR) {
            Some(VertexAttributeValues::Float32x4(v)) => v.iter().map(|c| srgb(*c)).collect(),
            _ => vec![[1.0; 4]; b.pos.len()],
        };
        b
    }

    /// Every entity of the drawn car by what it is: its markers with what they hold that is
    /// not a place, its parent, whether it is shown, its mesh's size and its material; and
    /// the types of all its components, so that one that only one of two cars gives a part
    /// is found without being named here. (What a new one *holds* is compared only
    /// once it is read below.) The driver's eye is left out. The glass is told as it is seen:
    /// the material's colour on the faces'.
    fn drawn(app: &mut App, meshes: bool) -> BTreeMap<String, Vec<Drawn>> {
        let w = app.world_mut();
        let mut q = w.query_filtered::<Entity, Or<(
            With<CarVisual>,
            With<BodyPart>,
            With<When>,
            With<FrameVis>,
        )>>();
        let all: Vec<Entity> = q.iter(w).collect();
        let glass = car_view::assets_of(w).glass_mat.clone();
        let mut out = BTreeMap::<String, Vec<Drawn>>::new();
        for e in all {
            let e = w.entity(e);
            let mut key = Vec::<String>::new();
            let mut fields = Vec::new();
            let mut types: Vec<_> = (e.archetype().components().iter())
                .filter_map(|c| w.components().get_info(*c)?.type_id())
                .filter(|t| *t != std::any::TypeId::of::<DriversEye>())
                .collect();
            types.sort_unstable();
            macro_rules! has {
                ($($t:ty),*) => { $(if e.contains::<$t>() { key.push(stringify!($t).into()); })* };
            }
            has!(
                CarRoot,
                CarVisual,
                BodyPart,
                FrameVis,
                AxleVis,
                WheelTube,
                NotShadowReceiver
            );
            let mut put = |v: &[Vec3], q: Quat| {
                fields.extend(v.iter().flat_map(|v| v.to_array()));
                fields.extend(q.to_array());
            };
            if let Some(x) = e.get::<WheelVis>() {
                key.push(format!("wheel {}", x.0));
            }
            if let Some(x) = e.get::<CycleWing>() {
                key.push(format!("wing {}", x.0));
            }
            if let Some(x) = e.get::<LinkRod>() {
                key.push(format!("link {}", x.0));
            }
            if let Some(x) = e.get::<TiedRod>() {
                key.push(format!("tied, {}", x.r));
                put(&[x.body, x.axle], Quat::IDENTITY);
            }
            if let Some(x) = e.get::<SteeringWheelVis>() {
                key.push("steering wheel".into());
                put(&[x.centre, x.axis], x.base);
            }
            if let Some(x) = e.get::<DialNeedle>() {
                key.push(format!("dial {:?} {:?}", x.source, x.scale));
                put(&[x.centre, x.axis], x.base);
            }
            if let Some(x) = e.get::<GearLeverVis>() {
                key.push("lever".into());
                put(&[x.pivot, x.lean.extend(0.0)], x.base);
                for g in -1..6 {
                    put(&[Vec2::from(x.gate.at(g)).extend(0.0)], Quat::IDENTITY);
                }
            }
            if let Some(x) = e.get::<ShiftLamp>() {
                key.push(format!("lamp at {}", x.rpm));
            }
            if let Some(x) = e.get::<Sunroof>() {
                key.push(format!("roof of {:?} open {}", x.car, x.open));
            }
            if let Some(x) = e.get::<When>() {
                key.push(format!("{x:?}"));
            }
            key.push(match e.get::<ChildOf>() {
                Some(p) if w.entity(p.parent()).contains::<CarRoot>() => "in the car".into(),
                Some(_) => "in the roof".into(),
                None => "alone".into(),
            });
            key.push(format!("{:?}", e.get::<Visibility>()));
            let mesh = e.get::<Mesh3d>().map(|m| {
                let m = w.resource::<Assets<Mesh>>().get(&m.0).unwrap();
                key.push(format!("{} corners", m.count_vertices()));
                m
            });
            // (A cabin with nothing dull in it: the code spawns that part all the same.)
            if mesh.is_some_and(|m| m.count_vertices() == 0) && !e.contains::<FrameVis>() {
                continue;
            }
            let mut mesh = mesh.filter(|_| meshes).map(mesh_of);
            if let Some(h) = e.get::<MeshMaterial3d<StandardMaterial>>() {
                let m = w.resource::<Assets<StandardMaterial>>().get(&h.0).unwrap();
                let colour = if h.0 == glass {
                    let base = m.base_color.to_linear().to_f32_array();
                    for c in mesh.iter_mut().flat_map(|b| &mut b.col) {
                        let own = linear(*c);
                        *c = srgb([own[0] * base[0], own[1] * base[1], own[2] * base[2], own[3]]);
                    }
                    format!("glass {:.4}", m.base_color.alpha())
                } else {
                    format!("{:?}", m.base_color)
                };
                key.push(format!(
                    "{colour} {:?} rough {} reflect {} unlit {} sides {} {:?}",
                    m.alpha_mode,
                    m.perceptual_roughness,
                    m.reflectance,
                    m.unlit,
                    m.double_sided,
                    m.cull_mode
                ));
            }
            key.push(format!("{} components {types:?}", types.len()));
            out.entry(key.join(", ")).or_default().push(Drawn {
                at: *e.get::<Transform>().unwrap(),
                fields,
                mesh,
            });
        }
        out
    }

    /// How far a place [m], a turn or an axis may be from the code's: the frames are put
    /// together from the wheels' places by the same f32 sums in another order, and a turn in
    /// the file is a quaternion made again from its own numbers. What stands in the world
    /// may be two steps of its own f32 further off.
    const PLACE: f32 = 2e-6;

    /// The same car, entity by entity. The largest difference of a place or an axis, and of a
    /// colour.
    fn same_car(code: &mut App, file: &mut App, meshes: bool, what: &str) -> (f32, f32) {
        let (a, b) = (drawn(code, meshes), drawn(file, meshes));
        for (x, y, who) in [(&a, &b, "the file's"), (&b, &a, "the code's")] {
            for (k, v) in x {
                let n = y.get(k).map_or(0, Vec::len);
                assert!(
                    n == v.len(),
                    "{what}: {} of [{k}], {who} car has {n}",
                    v.len()
                );
            }
        }
        let (mut off, mut colour) = (0.0f32, 0.0f32);
        for (k, v) in &a {
            for (x, y) in v.iter().zip(&b[k]) {
                let numbers = |d: &Drawn| {
                    let mut n = d.fields.clone();
                    n.extend(d.at.translation.to_array());
                    n.extend(d.at.rotation.to_array());
                    n.extend(d.at.scale.to_array());
                    n
                };
                for (p, q) in numbers(x).iter().zip(&numbers(y)) {
                    // (Written so that no number at all fails.)
                    let near = (p - q).abs() <= PLACE + 2.0 * f32::EPSILON * p.abs();
                    assert!(near, "{what}: [{k}] {:?} / {:?}", numbers(x), numbers(y));
                    off = off.max((p - q).abs());
                }
                if let (Some(m), Some(n)) = (&x.mesh, &y.mesh) {
                    colour = colour.max(same(m, n, &format!("{what}: [{k}]")));
                }
            }
        }
        (off, colour)
    }

    /// How many corners of `a` have none in `b` with the same place [m] and normal, to `off`.
    fn corners_apart(a: &MeshBuilder, b: &MeshBuilder, off: f32) -> usize {
        assert_eq!(a.pos.len(), b.pos.len());
        let near = |p: &[f32; 3], q: &[f32; 3]| p.iter().zip(q).all(|(x, y)| (x - y).abs() <= off);
        let has = |p: &[f32; 3], n: &[f32; 3]| {
            let mut all = b.pos.iter().zip(&b.nor);
            all.any(|(q, m)| near(p, q) && near(n, m))
        };
        let all = a.pos.iter().zip(&a.nor);
        all.filter(|(p, n)| !has(p, n)).count()
    }

    fn see_through(app: &mut App, mode: BodyMode) {
        app.world_mut()
            .resource_mut::<car_view::ViewSettings>()
            .body_mode = mode;
        app.update();
    }

    /// Every car is drawn as its file says, by a reader of its own (`glb::read`), in its own paint
    /// and in another of the palette: every face of the body, what stands on it, the cabin, the
    /// shift lamps and the glass is drawn once, where the file has it on the chassis and in its
    /// material's colour, and nothing else stands still in it. (Of a closed pane the inner faces
    /// are left out, `panes`. A material of the paint is its share of the palette's, or the
    /// file's own where the car has none of the palette. The roof's parts are there whether they are
    /// shown or not, the cloth as it is closed; the daylight in the cabin is looked at in
    /// `opening_roof`. What moves is looked at in `car_view::tests::*_drawn_where_physics_says`.)
    #[test]
    fn a_files_faces_are_what_is_drawn() {
        let _lock = lock();
        let own = CarKind::ALL.into_iter().map(|k| (k, None));
        let painted = (CarKind::ALL.into_iter())
            .filter_map(|k| Some((k, Some((k.palette_paint()? + 1) % k.colours().len()))));
        for (kind, paint) in own.chain(painted) {
            let n = kind.key();
            let s = driven_scene(kind);
            let mut app = from_file(kind, &s, paint);
            let offset = car_view::own_frame_of(app.world());
            let w = app.world_mut();
            type Face = ([Vec3; 3], [f32; 4]);
            let faces = |m: &Mesh, place: &dyn Fn([f32; 3]) -> Vec3| -> Vec<Face> {
                let m = mesh_of(m);
                let three = m.pos.chunks(3).map(|t| [t[0], t[1], t[2]].map(place));
                three.zip(m.col.chunks(3).map(|c| c[0])).collect()
            };
            type Still = (
                With<BodyPart>,
                With<ChildOf>,
                Without<SteeringWheelVis>,
                Without<DialNeedle>,
                Without<GearLeverVis>,
            );
            let mut q = w.query_filtered::<(&Mesh3d, &Transform), Still>();
            // (On the roof's own entity, which stands in the model's frame.)
            let mut under = w.query_filtered::<(&Mesh3d, &Transform), With<When>>();
            let meshes = w.resource::<Assets<Mesh>>();
            let mut got: Vec<Face> = Vec::new();
            for (m, at) in q.iter(w) {
                let place = |p: [f32; 3]| at.transform_point(p.into()) - offset;
                got.extend(faces(meshes.get(&m.0).unwrap(), &place));
            }
            for (m, at) in under.iter(w) {
                let place = |p: [f32; 3]| at.transform_point(p.into());
                got.extend(faces(meshes.get(&m.0).unwrap(), &place));
            }
            let still = |n: &str| {
                let starts = |with: &str| n == with || n.starts_with(&format!("{with}_"));
                let parts = ["body", "glass", "cabin", "shift_lamp"];
                parts.into_iter().any(starts) || matches!(what_is(n), Some(Is::Body | Is::Roof))
            };
            // The colour of a material as drawn: the paint's share of the paint.
            let colour_of = |m: &glb::Material| match contract::material(&m.name) {
                Ok(MaterialIs::Paint(k)) if kind.palette_paint().is_some() => {
                    let paint = kind.paint_of(paint.unwrap_or(kind.paint()));
                    [0, 1, 2].map(|i| paint[i] * k)
                }
                _ => {
                    let own = srgb(m.colour);
                    [own[0], own[1], own[2]]
                }
            };
            let mut inner = 0;
            let mut held = 0;
            let want = glb::faces(&s, &still);
            held += want.len();
            for (m, t) in &want {
                let m = &s.materials[*m];
                let own = colour_of(m);
                // (By its colour too: a cloth's two sides, and its folds while it is closed, lie together.)
                let near = |g: &[Vec3; 3]| (0..3).all(|k| g[k].distance(t[k]) < 1e-5);
                let same = |c: &[f32; 4]| (0..3).all(|k| (c[k] - own[k]).abs() < 2e-3);
                let Some(i) = got.iter().position(|(g, c)| near(g) && same(c)) else {
                    assert!(m.name.starts_with("glass"), "{n} in {paint:?}: {} at {t:?}", m.name);
                    inner += 1;
                    continue;
                };
                got.swap_remove(i);
            }
            assert!(got.is_empty(), "{n}: {} more faces", got.len());
            assert!(held > 1000, "{n}: {held}");
            let said = made(kind, &s).unwrap().1;
            println!("{n} in {paint:?}: {held} faces, {inner} of closed panes");
            assert_eq!(inner > 0, said.contains("closed panes"), "{said}");
        }
    }

    /// The cup hatchback's wheels follow the tyre set, and the car is drawn anew for it, its
    /// driver's eyes where they are in the body.
    #[test]
    fn wheels_are_drawn_at_the_tyres_size() {
        let _lock = alone();
        let kind = CarKind::Peperina;
        let s = driven_scene(kind);
        let own = made(kind, &s).unwrap().0.eye;
        let mut app = from_file(kind, &s, None);
        // How large a wheel is drawn, the physics' tyre, and how far the eyes are from their
        // place in the body.
        let seen = |app: &mut App| {
            let all = drawn(app, true);
            let (_, w) = all.iter().find(|(k, _)| k.contains("wheel 0")).unwrap();
            let pos = &w[0].mesh.as_ref().unwrap().pos;
            let drawn = pos.iter().map(|p| p[0].hypot(p[1])).fold(0.0, f32::max);
            let offset = car_view::own_frame_of(app.world());
            let w = app.world_mut();
            let car = &w.resource::<SimRes>().0.cars[0].car;
            let tyre = car.params().tyre_front.radius as f32;
            let mut q = w.query_filtered::<&DriversEye, With<CarRoot>>();
            let eye = q.single(w).unwrap().at;
            (drawn, tyre, eye.distance(own + offset))
        };
        let before = seen(&mut app);
        crate::loop_tests::on_road_tyres(&mut app.world_mut().resource_mut::<SimRes>().0);
        app.update();
        app.update();
        let after = seen(&mut app);
        println!("wheel, tyre, eye: {before:?} -> {after:?}");
        assert!((before.0 - after.0).abs() > 1e-3);
        let grown = after.0 / before.0 - after.1 / before.1;
        assert!(grown.abs() < 1e-3, "{grown}");
        assert!(before.2 < 1e-5 && after.2 < 1e-5);
    }

    fn node<'a>(s: &'a mut glb::Scene, name: &str) -> &'a mut glb::Node {
        s.nodes.iter_mut().find(|n| n.name == name).unwrap()
    }

    /// An edit of the file is an edit of the car: a steering wheel moved in it turns about its
    /// new place, and a wheel's node turned with its mesh the other way is the same wheel. The
    /// marks of the hidden parts are not needed; the chassis' origin, a needle's scale and the
    /// lever's gate are.
    #[test]
    fn edits_and_missing_extras() {
        let _lock = lock();
        let kind = CarKind::Paciosa;
        let steering = |app: &mut App| {
            let w = app.world_mut();
            let mut q = w.query::<&SteeringWheelVis>();
            q.single(w).unwrap().centre
        };
        let mut whole = from_file(kind, &driven_scene(kind), None);
        let mut s = driven_scene(kind);
        for says in s.nodes.iter_mut().filter_map(|n| n.extras.as_mut()) {
            let says = says.as_object_mut().unwrap();
            says.retain(|k, _| k != "m7_hidden");
        }
        let mut file = from_file(kind, &s, None);
        same_car(&mut whole, &mut file, true, "fewer extras");
        for (name, key) in [
            ("needle_speed", DIAL_VALUES),
            ("needle_revs", DIAL_VALUES),
            ("gear_lever", GATE),
        ] {
            let mut s = s.clone();
            node(&mut s, name).extras = None;
            let said = made(kind, &s).err().expect("taken").to_string();
            assert!(said.contains(name) && said.contains(key), "{said}");
        }
        let mut nowhere = s.clone();
        nowhere.nodes[0].extras = None;
        let said = made(kind, &nowhere).err().expect("taken").to_string();
        assert!(said.contains(&model_outline::no_origin()), "{said}");

        let up = axes::vector([0.0, 0.05, 0.0]);
        let at = &mut node(&mut s, "steering_wheel").translation;
        *at = std::array::from_fn(|k| at[k] + up[k]);
        let moved = steering(&mut from_file(kind, &s, None)) - steering(&mut whole);
        assert!((moved - 0.05 * Vec3::Y).length() < 1e-5, "{moved}");

        // The node turned about all three axes (no symmetry of the wheel's), its mesh back.
        let mut s = driven_scene(kind);
        let q = Quat::from_euler(EulerRot::XYZ, 0.5, 0.3, -0.2);
        let n = node(&mut s, "wheel_rl");
        n.rotation = (Quat::from_array(n.rotation) * q).to_array();
        let mesh = n.mesh.unwrap();
        for p in &mut s.meshes[mesh].primitives {
            for v in p.pos.iter_mut().chain(&mut p.nor) {
                *v = (q.inverse() * Vec3::from(*v)).to_array();
            }
        }
        let mut file = from_file(kind, &s, None);
        let wheel = |app: &mut App| {
            let all = drawn(app, true);
            let (_, v) = all
                .into_iter()
                .find(|(k, _)| k.contains("wheel 2"))
                .unwrap();
            v.into_iter().next().unwrap().mesh.unwrap()
        };
        let (a, b) = (wheel(&mut whole), wheel(&mut file));
        assert_eq!(corners_apart(&a, &b, 1e-5), 0);
        // (And the check can tell: the same wheel turned the wrong way.)
        let mut wrong = b;
        for v in wrong.pos.iter_mut().chain(&mut wrong.nor) {
            *v = (q * q * Vec3::from(*v)).to_array();
        }
        assert!(corners_apart(&a, &wrong, 1e-5) > a.pos.len() / 2);
    }

    /// Needles and a lever put into a file that has none: the needles turn on the scales their
    /// nodes give, the steering wheel by the car's steering gear, and the lever leans by the gate
    /// its node gives (`GATE`); a needle without its scale and a lever without its gate are
    /// refused. What a file leaves out is said when it is read. (La Scheggia's, with its own
    /// needles and lever taken out: a car that needs none of them.)
    #[test]
    fn needles_and_a_lever_put_into_a_file() {
        let _lock = lock();
        // A part of one triangle, straight up its node, which faces the driver (the file's Z is
        // the nose) and leans back as a dial does.
        let lean = Quat::from_rotation_y(std::f32::consts::PI) * Quat::from_rotation_x(-0.2);
        let add = |s: &mut glb::Scene, name: &str| {
            let mut n = glb::Node::new(name, Some(0));
            (n.translation, n.rotation) = ([0.3, 0.9, 0.4], lean.to_array());
            n.mesh = Some(s.meshes.len());
            s.nodes.push(n);
            let m = s.nodes.iter().find(|n| n.name == "body").unwrap().mesh;
            s.meshes.push(glb::Mesh {
                name: name.into(),
                primitives: vec![glb::Primitive {
                    material: s.meshes[m.unwrap()].primitives[0].material,
                    pos: vec![[-0.002, 0.0, 0.0], [0.002, 0.0, 0.0], [0.0, 0.05, 0.0]],
                    nor: vec![[0.0, 0.0, 1.0]; 3],
                    col: None,
                }],
            });
        };
        for kind in [CarKind::Scheggia] {
            let mut bare = driven_scene(kind);
            let needles = ["needle_speed", "needle_revs"];
            glb::take_out(&mut bare, &|n| n == "gear_lever" || needles.contains(&n));
            let mut s = bare.clone();
            needles.iter().for_each(|n| add(&mut s, n));
            let said = made(kind, &s).err().expect("taken").to_string();
            assert!(needles.iter().all(|n| said.contains(n)), "{said}");
            assert!(said.contains(DIAL_VALUES), "{said}");
            let dials = kind.dials();
            for (name, max) in needles.into_iter().zip([dials.speedo_max, dials.tacho_max]) {
                let scale = serde_json::json!({
                    DIAL_VALUES: [0.0, max],
                    DIAL_DEG: [-135, 135],
                });
                node(&mut s, name).extras = Some(scale);
            }
            let mut file = from_file(kind, &s, None);
            let mut without = from_file(kind, &bare, None);
            let count = |app: &mut App| drawn(app, false).values().map(Vec::len).sum::<usize>();
            assert_eq!(count(&mut file), count(&mut without) + 2);

            let raw = RawInput {
                throttle: 0.7,
                steer: 0.3,
                direct_steer: true,
                direct_pedals: true,
                ..Default::default()
            };
            let mut most = 0.0f32;
            for _ in 0..180 {
                let sim = &mut file.world_mut().resource_mut::<SimRes>().0;
                for _ in 0..17 {
                    sim.tick(&raw);
                }
                let tl = sim.cars[0].car.telemetry();
                // (A car at rest creeps a little back: the dial has no sign.)
                let (kmh, rpm) = ((tl.speed * 3.6).abs() as f32, tl.rpm as f32);
                most = most.max(kmh);
                file.update();
                let w = file.world_mut();
                let mut q = w.query::<(&DialNeedle, &Transform)>();
                assert_eq!(q.iter(w).count(), 2);
                for (n, t) in q.iter(w) {
                    let (v, max) = match n.source {
                        DialSource::Speed => (kmh, dials.speedo_max),
                        DialSource::Revs => (rpm, dials.tacho_max),
                    };
                    assert_eq!(n.scale, DialScale::to(max), "{kind:?}");
                    // Clockwise as the driver sees it, from the upright of the dial's face:
                    // up is the needle's own Y, and the dial's right is the car's.
                    let a = (270.0 * (v / max - 0.5)).to_radians();
                    let (up, right) = (n.base * Vec3::Y, Vec3::Z);
                    let want = up * a.cos() + right * a.sin();
                    let got = t.rotation * Vec3::Y;
                    assert!((got - want).length() < 1e-4, "{kind:?} {v}: {got} {want}");
                }
            }
            assert!(most > 10.0, "{kind:?} {most}");
            let w = file.world_mut();
            let mut q = w.query::<(&SteeringWheelVis, &Transform)>();
            let (v, t) = q.single(w).unwrap();
            assert!((v.base.inverse() * t.rotation).xyz().length() > 0.1);

            // What the file leaves out is said, each by its node's name.
            let said = made(kind, &bare).unwrap().1;
            for name in ["gear_lever", "needle_speed", "needle_revs"] {
                let line = format!("no node \"{name}\": ");
                assert!(said.contains(&line), "{kind:?}: no '{line}' in: {said}");
            }
            let said = made(kind, &s).unwrap().1;
            assert!(said.contains("no node \"gear_lever\"") && !said.contains("\"needle_"), "{said}");

            // A lever: refused without its gate, and with one that is not the car's gears.
            add(&mut s, "gear_lever");
            let said = made(kind, &s).err().expect("taken").to_string();
            println!("{said}");
            assert!(said.contains("has no `m7_gate_deg`"), "{said}");
            let gears = dials.gears as usize;
            let gate: Vec<f32> =
                (0..=gears).flat_map(|g| [5.0 + g as f32, 2.0 - 3.0 * g as f32]).collect();
            for wrong in [
                serde_json::json!(gate[2..]),
                serde_json::json!([gate.as_slice(), &[0.0]].concat()),
                serde_json::json!(vec![90.0; gate.len()]),
                // (radians)
                serde_json::json!(gate.iter().map(|d| d.to_radians()).collect::<Vec<_>>()),
                serde_json::json!("9 7"),
            ] {
                node(&mut s, "gear_lever").extras = Some(serde_json::json!({ GATE: wrong }));
                let said = made(kind, &s).err().expect("taken").to_string();
                assert!(said.contains(&format!("is to be {} numbers", gate.len())), "{said}");
            }
            // With its gate: the table has a place for every gear, and neutral is upright.
            node(&mut s, "gear_lever").extras = Some(serde_json::json!({ GATE: gate }));
            let said = made(kind, &s).unwrap().1;
            assert!(!said.contains("gear_lever"), "{said}");
            let mut file = from_file(kind, &s, None);
            let w = file.world_mut();
            let mut q = w.query::<&GearLeverVis>();
            let lever = q.single(w).unwrap();
            assert_eq!(lever.gate.at(0), (0.0, 0.0));
            assert_eq!(lever.gate.at(gears as i32 + 1), (0.0, 0.0));
            for g in 0..=gears {
                let gear = if g == 0 { -1 } else { g as i32 };
                let want = (gate[2 * g].to_radians(), gate[2 * g + 1].to_radians());
                assert_eq!(lever.gate.at(gear), want, "{kind:?} gear {gear}");
            }
            // And the drawn lever leans so: its top towards the nose (X) by the first number,
            // to the right (Z) by the second. Looked at where a gear has been in for a second
            // (the lever moves there over a moment).
            let (mut last, mut frames, mut seen) = (0, 0, false);
            for _ in 0..600 {
                let sim = &mut file.world_mut().resource_mut::<SimRes>().0;
                for _ in 0..17 {
                    sim.tick(&raw);
                }
                let gear = sim.cars[0].car.telemetry().gear;
                frames = if gear == last { frames + 1 } else { 0 };
                last = gear;
                file.update();
                if frames < 60 || gear < 1 {
                    continue;
                }
                let w = file.world_mut();
                let mut q = w.query::<(&GearLeverVis, &Transform)>();
                let (l, t) = q.single(w).unwrap();
                let up = t.rotation * l.base.inverse() * Vec3::Y;
                let g = 2 * gear as usize;
                let (fore, side) = (gate[g].to_radians(), gate[g + 1].to_radians());
                let want = Vec3::new(fore.sin(), fore.cos() * side.cos(), fore.cos() * side.sin());
                assert!((up - want).length() < 1e-3, "{kind:?} gear {gear}: {up} {want}");
                seen = true;
                break;
            }
            assert!(seen, "{kind:?}: no gear was in for a second");
        }
    }

    /// A cabin that only stands there is taken on every car, whole or in pieces, seen through
    /// with the body; and no car needs one, nor its dull part.
    #[test]
    fn a_cabin_on_every_car() {
        let _lock = lock();
        for kind in CarKind::ALL {
            let mut s = driven_scene(kind);
            glb::take_out(&mut s, &|n| {
                n.ends_with("_trim")
                    || n.starts_with("cabin_trim")
                    || ["cabin", "cabin_2"].contains(&n)
            });
            let count = |app: &mut App| drawn(app, false).values().map(Vec::len).sum::<usize>();
            let bare = count(&mut from_file(kind, &s, None));
            // (The body's mesh again, in roughnesses of their own.)
            let mesh = node(&mut s, "body").mesh.unwrap();
            for (name, roughness) in [
                ("cabin", 0.61),
                ("cabin_trim", 0.93),
                ("cabin_trim_2", 0.61),
            ] {
                let first = &s.meshes[mesh].primitives[0];
                let (pos, nor) = (first.pos.clone(), first.nor.clone());
                let m = &s.materials[first.material];
                let digits = (roughness * 100.0) as u32;
                let own = glb::Material {
                    name: format!("{}_r{digits}_{}", m.name, s.nodes.len()),
                    roughness,
                    ..m.clone()
                };
                let mut n = glb::Node::new(name, Some(0));
                n.mesh = Some(s.meshes.len());
                s.nodes.push(n);
                s.meshes.push(glb::Mesh {
                    name: name.into(),
                    primitives: vec![glb::Primitive {
                        material: s.materials.len(),
                        pos,
                        nor,
                        col: None,
                    }],
                });
                s.materials.push(own);
            }
            let mut app = from_file(kind, &s, None);
            assert_eq!(count(&mut app), bare + 3, "{kind:?}");
            for (mode, look) in [
                (BodyMode::Solid, "Opaque"),
                (BodyMode::Translucent, "Blend"),
                (BodyMode::Solid, "Opaque"),
            ] {
                see_through(&mut app, mode);
                let all = drawn(&mut app, false);
                let of = |rough: &str| {
                    let is = |k: &&String| k.contains(rough) && k.contains(look);
                    all.iter()
                        .filter(|(k, _)| is(k))
                        .map(|(_, v)| v.len())
                        .sum::<usize>()
                };
                assert_eq!(
                    (of("rough 0.61"), of("rough 0.93")),
                    (2, 1),
                    "{kind:?} {mode:?}"
                );
            }
        }
    }

    /// A pane that is a closed solid is drawn as the sheet that its outer face is, in every
    /// body mode: nothing of it faces the driver.
    #[test]
    fn a_closed_pane_is_drawn_as_a_sheet() {
        let _lock = lock();
        for kind in [CarKind::Paciosa, CarKind::Scheggia] {
            // Panes in the file's axes (left, up, ahead), 6 mm thick; which side is out.
            let eye = axes::vector(kind.camera().eye);
            let (x, y, z) = (eye[0], eye[1], eye[2]);
            let boxes = [
                (
                    [x - 0.4, y - 0.2, z + 0.7],
                    [x + 0.4, y + 0.2, z + 0.706],
                    2,
                    1.0,
                ),
                (
                    [x - 0.4, y - 0.2, z - 1.2],
                    [x + 0.4, y + 0.2, z - 1.194],
                    2,
                    -1.0,
                ),
                (
                    [x + 0.4, y - 0.2, z - 0.9],
                    [x + 0.406, y + 0.2, z + 0.5],
                    0,
                    1.0,
                ),
            ];
            let with = |solid: bool| {
                let mut s = driven_scene(kind);
                let mesh = node(&mut s, "glass").mesh.unwrap();
                let p = &mut s.meshes[mesh].primitives[0];
                (p.pos, p.nor) = Default::default();
                for (lo, hi, axis, out) in boxes {
                    let (pos, nor) = a_box(lo, hi);
                    for (a, n) in pos.iter().zip(&nor) {
                        if solid || n[axis] == out {
                            p.pos.push(*a);
                            p.nor.push(*n);
                        }
                    }
                }
                s
            };
            let (_, said) = made(kind, &with(true)).unwrap();
            println!("{said}");
            assert!(said.contains("closed panes"), "{said}");
            let (mut sheet, mut solid) = (
                from_file(kind, &with(false), None),
                from_file(kind, &with(true), None),
            );
            let eye = Vec3::from_array(kind.camera().eye);
            // The glass' faces, but for the rims of 6 mm, and its material.
            let glass = |app: &mut App| {
                let w = app.world();
                let assets = car_view::assets_of(w);
                let look = w.resource::<Assets<StandardMaterial>>();
                let look = look.get(&assets.glass_mat).unwrap();
                let look = format!("{:?} {:?}", look.base_color, look.alpha_mode);
                let mat = assets.glass_mat.clone();
                let w = app.world_mut();
                let mut q = w.query::<(&Mesh3d, &MeshMaterial3d<StandardMaterial>, &Transform)>();
                let (mesh, _, at) = q.iter(w).find(|(_, m, _)| m.0 == mat).unwrap();
                let (mesh, at) = (mesh.0.clone(), *at);
                let m = mesh_of(w.resource::<Assets<Mesh>>().get(&mesh).unwrap());
                let mut big = Vec::new();
                for t in m.pos.chunks(3) {
                    let [a, b, c] = [0, 1, 2].map(|k| at.transform_point(t[k].into()));
                    let n = (b - a).cross(c - a);
                    assert!(n.dot(a - eye) >= 0.0, "{kind:?}: a face towards the driver");
                    if n.length() > 0.02 {
                        big.push(t.to_vec());
                    }
                }
                (look, big)
            };
            for mode in [BodyMode::Solid, BodyMode::Translucent, BodyMode::FrameOnly] {
                see_through(&mut sheet, mode);
                see_through(&mut solid, mode);
                let (a, b) = (glass(&mut sheet), glass(&mut solid));
                assert_eq!(a.1.len(), 6);
                assert!(a == b, "{kind:?} {mode:?}: {a:?} {b:?}");
            }
        }
    }

    /// How far a wheel of the game's own files may be from the physics' [m]: a tenth of a
    /// millimetre, as la Scheggia's frame was held (our own choice; measured: under 0.005 mm on
    /// all six).
    const OWN_MISS: f32 = 1e-4;

    /// A car sits where its file says the chassis' origin is: the model and its origin moved
    /// together are the same car. (Parked, it stands by the file's own frame: the parked kind is
    /// refused.) An origin that is wrong by itself is found by the wheels.
    #[test]
    fn a_car_sits_where_its_file_says() {
        let _lock = lock();
        let up = 0.1;
        for kind in CarKind::ALL {
            let mut s = driven_scene(kind);
            let (own, _) = made(kind, &s).unwrap_or_else(|e| panic!("{e}"));
            let miss = WHEELS.iter().zip(own.wheels).map(|(name, want)| {
                let at = axes::vector_back(node(&mut s, name).translation);
                (Vec3::from(at) - want).abs().max_element()
            });
            let miss = miss.fold(0.0, f32::max);
            println!(
                "{}: the frame at {:.4} m on the chassis, its wheels within {:.2} mm of the physics'",
                kind.key(),
                own.own_frame,
                miss * 1e3
            );
            // (Closer than the 5 mm that a file is let through with.)
            assert!(miss < OWN_MISS, "{kind:?}: {:.2} mm", miss * 1e3);
            let origin = |s: &mut glb::Scene| {
                let says = s.nodes[0].extras.as_mut().unwrap();
                let y = &mut says[model_outline::ORIGIN][1];
                *y = serde_json::json!(y.as_f64().unwrap() + f64::from(up));
            };
            let mut wrong = s.clone();
            origin(&mut wrong);
            let said = made(kind, &wrong).err().expect("taken").to_string();
            assert!(said.contains("the middle of the wheels at"), "{said}");

            for n in s.nodes.iter_mut().filter(|n| n.parent == Some(0)) {
                n.translation[1] += up;
            }
            origin(&mut s);
            let (moved, _) = made(kind, &s).unwrap_or_else(|e| panic!("{e}"));
            let by = own.own_frame - moved.own_frame;
            assert!((by - up * Vec3::Y).length() < 1e-6, "{kind:?}: {by}");
            let (a, b) = (&own.outlines[0], &moved.outlines[0]);
            // (Each is rounded to the millimetre.)
            let near = |a: f64, b: f64| (a - b).abs() < 0.0015;
            for ((a, b), (ya, yb)) in
                (a.pieces.iter().zip(&b.pieces)).zip(a.piece_y.iter().zip(&b.piece_y))
            {
                let same = near(a.0, b.0) && near(a.1, b.1) && near(a.2, b.2) && near(a.3, b.3);
                assert!(same && near(ya.0, yb.0) && near(ya.1, yb.1), "{kind:?}");
            }
            if let Some(parked) = VehicleKind::ALL.into_iter().find(|k| k.car() == Some(kind)) {
                let f = read("test.glb", &glb::write(&s), &contract::driven(kind)).unwrap();
                let said = Parked::from_car(parked, &f, Some(moved.wheels));
                let said = said.err().expect("taken").to_string();
                assert!(said.contains("in the file's frame"), "{said}");
            }
        }
    }

    /// The physics' sill contact points of the minibus and the four-door (the undersides under their
    /// sill nodes, three a side) against the sills their files draw, on the settled car: within
    /// 3 mm of the minibus's. A known miss, held here so that it does not grow: the four-door's stand
    /// 55 mm under the drawn ones.
    #[test]
    fn the_physics_sills_are_the_drawn_ones() {
        for (kind, points, over) in [
            (CarKind::Berta, ["B0", "C0", "D0"], 0.0),
            (CarKind::Paciosa, ["BB", "SB", "SR"], 0.055),
        ] {
            let s = driven_scene(kind);
            let low = glb::faces(&s, &|n| n == "body")
                .into_iter()
                .flat_map(|(_, t)| t)
                .filter(|p| p.x.abs() < 0.9 && p.z.abs() > 0.5)
                .fold(f32::MAX, |low, p| low.min(p.y));
            let car = crate::sim_car::built(kind.params());
            let pose = car.chassis_pose();
            let own = crate::models::own_car(kind).own_frame.y;
            let drawn = pose.translation.vector.y + f64::from(own + low);
            let def = &car.frame_model().def;
            let mut seen = 0;
            for (name, dy) in &car.params().body.contact.points {
                if !points.contains(&name.as_str()) {
                    continue;
                }
                for side in ["_l", "_r"] {
                    let node = car.frame_nodes()[def.index(&format!("{name}{side}"))];
                    let y = (pose * node).y + dy;
                    let off = drawn - y - over;
                    println!("{kind:?} {name}{side}: {y:.4} m, the drawn sill {drawn:.4} m");
                    assert!(
                        off.abs() < 0.003,
                        "{kind:?} {name}{side}: {y} under {drawn}"
                    );
                    seen += 1;
                }
            }
            assert_eq!(seen, 6, "{kind:?}");
        }
    }

    /// `rest`, without a sim, is the car of a tool run.
    #[test]
    fn the_car_at_rest_is_a_tool_runs() {
        for kind in CarKind::ALL {
            let values = crate::cars::options::all_from_args(&[], true, kind);
            let mut sim = Sim::new();
            crate::cars::options::start(&mut sim, kind, &values);
            let r = rest(kind);
            assert_eq!(r.tyre, Look::of(&sim.cars[0]).tyre, "{kind:?}");
            for i in 0..4 {
                let (a, b) = (r.wheels[i], wheel_at_rest(&sim.cars[0].car, i));
                let off = (a.translation - b.translation).length();
                let turn = (a.rotation.inverse() * b.rotation).xyz().length();
                assert!(off < 1e-6 && turn < 1e-6, "{kind:?} {i}: {off} {turn}");
            }
        }
    }

    /// The whole model moved in the file, or the wheels alone, all four alike: refused, on
    /// every car. And a file, even with its wheels off by what is let through, leaves the
    /// rods to the axle and the cloth roof where they are. The driver's eye is where the file's
    /// `camera_forward` is: the car's own as the file is, half a metre higher when the node is.
    #[test]
    fn a_moved_frame_is_refused_and_the_eye_is_the_files() {
        let _lock = lock();
        let move_wheels = |s: &mut glb::Scene, by: f32| {
            for w in WHEELS {
                node(s, w).translation[1] += by;
            }
        };
        for kind in CarKind::ALL {
            let says = |edit: &dyn Fn(&mut glb::Scene)| {
                let mut s = driven_scene(kind);
                edit(&mut s);
                let said = made(kind, &s).err().expect("taken").to_string();
                println!("{}: {said}", kind.key());
                assert!(said.contains("the middle of the wheels at"), "{said}");
            };
            says(&|s| s.nodes[0].translation[1] += 0.1);
            says(&|s| s.nodes[0].translation[2] -= 0.1);
            says(&|s| {
                for n in s.nodes.iter_mut().filter(|n| n.parent == Some(0)) {
                    n.translation[1] += 0.1;
                }
            });
            says(&|s| move_wheels(s, -0.1));

            let mut whole = from_file(kind, &driven_scene(kind), None);
            let eye = Vec3::from_array(kind.camera().eye);
            for up in [0.0, 0.5] {
                let mut s = driven_scene(kind);
                move_wheels(&mut s, 0.004);
                node(&mut s, "camera_forward").translation[1] += up;
                let mut file = from_file(kind, &s, None);
                let w = file.world_mut();
                let mut q = w.query_filtered::<&DriversEye, With<CarRoot>>();
                let seen = q.single(w).unwrap();
                assert_eq!(seen.car, kind);
                let off = seen.at.distance(eye + up * Vec3::Y);
                assert!(off < 1e-5, "{kind:?}: the eye {off} m off");
                // (With the eye where it is in both: which faces of a closed pane are drawn goes
                // by the eye, `panes`.)
                if up == 0.0 {
                    let what = format!("{kind:?}, wheels 4 mm up");
                    same_car(&mut whole, &mut file, true, &what);
                }
            }
        }
    }

    /// Every mesh keeps its roughness, a part in pieces too, and every material of the body
    /// and the cabin is seen through with it.
    #[test]
    fn pieces_keep_their_roughness() {
        let _lock = lock();
        // `name` in another roughness: the node itself, or a copy of it named `NAME_2`.
        let rough = |s: &mut glb::Scene, name: &str, again: bool| {
            let i = s.nodes.iter().position(|n| n.name == name).unwrap();
            let mesh = s.nodes[i].mesh.unwrap();
            let first = &s.meshes[mesh].primitives[0];
            let m = &s.materials[first.material];
            let more = glb::Material {
                name: format!("{}_r77", m.name),
                roughness: 0.77,
                ..m.clone()
            };
            let made = glb::Primitive {
                material: s.materials.len(),
                pos: first.pos.clone(),
                nor: first.nor.clone(),
                col: None,
            };
            s.materials.push(more);
            if again {
                let mut n = glb::Node::new(&format!("{name}_2"), Some(0));
                (n.translation, n.rotation) = (s.nodes[i].translation, s.nodes[i].rotation);
                n.mesh = Some(s.meshes.len());
                s.nodes.push(n);
                s.meshes.push(glb::Mesh {
                    name: format!("{name}_2"),
                    primitives: vec![made],
                });
            } else {
                s.meshes[mesh].primitives = vec![made];
            }
        };
        for (kind, name, again) in [
            (CarKind::Paciosa, "body", true),
            (CarKind::Camoscio, "cabin", true),
            (CarKind::Scheggia, "wing_fl", false),
        ] {
            let mut s = driven_scene(kind);
            rough(&mut s, name, again);
            let mut app = from_file(kind, &s, None);
            let found = |app: &mut App| {
                let all = drawn(app, false);
                let mut with = all.keys().filter(|k| k.contains("rough 0.77"));
                let k = with.next().expect("a part of that roughness").clone();
                assert!(with.next().is_none());
                k
            };
            assert!(found(&mut app).contains("Opaque"), "{name}");
            see_through(&mut app, BodyMode::Translucent);
            assert!(found(&mut app).contains("Blend"), "{name}");
        }
        let kind = CarKind::Paciosa;
        let mut s = driven_scene(kind);
        rough(&mut s, "glass", true);
        let said = made(kind, &s).err().expect("taken").to_string();
        println!("{said}");
        assert!(said.contains("the glass nodes have roughnesses"), "{said}");
    }

    /// The glass is as clear as the file's material says, and fainter where the body is seen
    /// through: by the share the game has for it, or as the material says that too. Anything else
    /// that is not opaque is refused.
    #[test]
    fn the_glass_is_as_clear_as_the_file_says() {
        let _lock = lock();
        for kind in [CarKind::Paciosa, CarKind::Scheggia] {
            for (says, faint) in [(None, 0.9 * 0.15 / 0.62), (Some(0.3), 0.3)] {
                let mut s = driven_scene(kind);
                let glass = |m: &&mut glb::Material| m.name.starts_with("glass");
                for m in s.materials.iter_mut().filter(glass) {
                    m.colour[3] = 0.9;
                    m.extras = says.map(|a: f32| serde_json::json!({ SEE_THROUGH: a }));
                }
                let mut app = from_file(kind, &s, None);
                for (mode, want) in [
                    (BodyMode::Solid, 0.9),
                    (BodyMode::Translucent, faint),
                    (BodyMode::FrameOnly, faint),
                    (BodyMode::Solid, 0.9),
                ] {
                    see_through(&mut app, mode);
                    let glass = &car_view::assets_of(app.world()).glass_mat;
                    let look = app.world().resource::<Assets<StandardMaterial>>();
                    let alpha = look.get(glass).unwrap().base_color.alpha();
                    assert!((alpha - want).abs() < 1e-5, "{kind:?} {mode:?}: {alpha}");
                }
            }
        }
        let kind = CarKind::Paciosa;
        let mut s = driven_scene(kind);
        let i = node(&mut s, "body").mesh.unwrap();
        let m = s.meshes[i].primitives[0].material;
        (s.materials[m].name, s.materials[m].colour[3]) = ("c_10203080".into(), 0.5);
        let said = made(kind, &s).err().expect("taken").to_string();
        println!("{said}");
        assert!(said.contains("\"body\" has see-through faces"), "{said}");
    }

    /// The car changed while driving, between cars drawn from the game's own files and one from a
    /// file that is given: each time the new car's entities, and no others.
    #[test]
    fn changing_cars_between_the_games_files_and_a_given_one() {
        let _lock = alone();
        let paciosa = made(CarKind::Paciosa, &driven_scene(CarKind::Paciosa));
        let mut paciosa = paciosa.unwrap_or_else(|e| panic!("{e}")).0;
        // (With her driver, as the game's own file is drawn where no other is given.)
        paciosa.seat(&people()).unwrap_or_else(|e| panic!("{e}"));
        let files = Registry::of(paciosa);
        let files = Some(&*Box::leak(Box::new(files)));
        let start = CarKind::Piera;
        let mut own = windowless_as(start, DrawnAs::default());
        let mut file = windowless_as(start, DrawnAs { files, paint: None });
        let count = |app: &mut App| drawn(app, false).values().map(Vec::len).sum::<usize>();
        let first = count(&mut file);
        for kind in [CarKind::Paciosa, CarKind::Scheggia, CarKind::Paciosa, start] {
            for app in [&mut own, &mut file] {
                let sim = &mut app.world_mut().resource_mut::<SimRes>().0;
                sim.change_car_in_place(0, kind);
                app.update();
                app.update();
            }
            same_car(&mut own, &mut file, true, &format!("to {kind:?}"));
            let w = file.world_mut();
            assert_eq!(w.query::<&CarRoot>().iter(w).count(), 1);
            assert_eq!(w.query::<&WheelVis>().iter(w).count(), 4);
        }
        assert_eq!(count(&mut file), first);
    }

    /// Files that would draw a wrong car are refused, each fault named.
    #[test]
    fn refused_with_a_reason() {
        let _lock = lock();
        let kind = CarKind::Paciosa;
        let refused = |edit: &dyn Fn(&mut glb::Scene)| {
            let mut s = driven_scene(kind);
            edit(&mut s);
            let said = made(kind, &s).err().expect("taken").to_string();
            println!("{said}\n");
            said
        };
        let said = refused(&|s| {
            glb::take_out(s, &|n| n == "wheel_rl");
        });
        assert!(said.contains("wheel_rl"), "{said}");

        let said = refused(&|s| node(s, "wheel_fr").translation[0] += 0.03);
        assert!(said.contains("wheel_fr at "), "{said}");
        let said = refused(&|s| node(s, "wheel_fr").translation[0] = f32::MAX);
        assert!(said.contains("wheel_fr"), "{said}");

        let two = |s: &mut glb::Scene| {
            let i = node(s, "body").mesh.unwrap();
            let m = s.meshes[i].primitives[0].material;
            let m = &s.materials[m];
            let more = glb::Material {
                name: format!("{}_r90", m.name),
                roughness: 0.9,
                ..m.clone()
            };
            s.materials.push(more);
            s.meshes[i].primitives[0].material = s.materials.len() - 1;
        };
        let said = refused(&two);
        assert!(
            said.contains("\"body\" has materials of 2 roughnesses"),
            "{said}"
        );
        // Both at once: both said.
        let said = refused(&|s| {
            two(s);
            node(s, "wheel_fr").translation[0] += 0.03;
        });
        assert!(
            said.contains("roughnesses") && said.contains("wheel_fr"),
            "{said}"
        );

        let glass = |s: &mut glb::Scene| {
            let i = node(s, "body").mesh.unwrap();
            let g = s.materials.iter().position(|m| m.name.starts_with("glass"));
            s.meshes[i].primitives[0].material = g.unwrap();
        };
        assert!(refused(&glass).contains("faces of glass"));

        // Faces on a camera would not be drawn: refused.
        let said = refused(&|s| {
            let mesh = node(s, "body").mesh;
            node(s, "camera_forward").mesh = mesh;
        });
        assert!(said.contains("\"camera_forward\" has faces"), "{said}");
        let said = refused(&|s| {
            let mesh = node(s, "body").mesh;
            empty(s, "camera_back", kind.key(), [0.0; 3]);
            node(s, "camera_back").mesh = mesh;
        });
        assert!(said.contains("\"camera_back\" has faces"), "{said}");
    }

    /// A node without faces, on `parent`, at a place in the file's axes.
    fn empty(s: &mut glb::Scene, name: &str, parent: &str, at: [f32; 3]) {
        let parent = s.nodes.iter().position(|n| n.name == parent).unwrap();
        let mut n = glb::Node::new(name, Some(parent));
        n.translation = at;
        s.nodes.push(n);
    }

    /// The markers of `who`: a seat, and a place for each limb, on what the driver holds or on
    /// the root.
    fn seat(s: &mut glb::Scene, who: &str) {
        let root = s.nodes[0].name.clone();
        empty(s, &figures::seat(who), &root, [0.3, 0.6, -0.1]);
        for l in CONTRACT.limbs {
            for (side, x) in Side::BOTH.into_iter().zip([0.17, -0.17]) {
                let on = match l.holds {
                    Some(part) if who == DRIVER => part,
                    _ => root.as_str(),
                };
                empty(s, &figures::target(l, side, who), on, [x, 0.02, 0.01]);
            }
        }
    }

    fn marker<'a>(car: &'a DrivenCar, name: &str) -> &'a Marker {
        car.markers.iter().find(|m| m.name == name).unwrap()
    }

    /// The file's markers are kept, with who sits there and what turns them, and with nobody
    /// seated the car is drawn, driven and parked, as without them.
    #[test]
    fn markers_are_read_and_not_drawn() {
        let _lock = lock();
        let kind = CarKind::Paciosa;
        let plain = unseated(kind);
        let mut s = plain.clone();
        seat(&mut s, DRIVER);
        seat(&mut s, "passenger");
        let data = serde_json::json!({
            (figures::SEAT_FIGURE): "someone",
            (figures::SEAT_OUTFIT): "something",
        });
        node(&mut s, "seat_passenger").extras = Some(data);

        let (bare, bare_said) = made(kind, &plain).unwrap_or_else(|e| panic!("{e}"));
        let (car, said) = made(kind, &s).unwrap_or_else(|e| panic!("{e}"));
        println!("{said}");
        assert!(bare.markers.is_empty() && !bare_said.contains("seats"));
        assert!(said.contains("seats: driver, passenger"), "{said}");
        assert!(!said.contains("is for nobody"), "{said}");
        assert_eq!(car.markers.len(), 2 * (1 + 2 * CONTRACT.limbs.len()));
        // ("N nodes, M triangles; ...")
        let triangles = |said: &str| -> String {
            let first = said.split(';').next().unwrap();
            first.split(", ").nth(1).unwrap().into()
        };
        assert_eq!(triangles(&said), triangles(&bare_said));
        assert_eq!(car.parts.len(), bare.parts.len());

        let driver = marker(&car, "seat_driver");
        assert!(driver.on.is_none() && driver.figure.is_none() && driver.outfit.is_none());
        assert_eq!(driver.own, driver.at);
        let want = Vec3::from(axes::vector_back([0.3, 0.6, -0.1]));
        assert!((driver.at.translation - want).length() < 1e-6);
        let passenger = marker(&car, "seat_passenger");
        assert_eq!(passenger.figure.as_deref(), Some("someone"));
        assert_eq!(passenger.outfit.as_deref(), Some("something"));

        // A hand on the wheel: its place in the wheel's frame, and the same one for a hand
        // that stands on the root and names the wheel.
        let hand = marker(&car, "hand_l");
        assert_eq!(hand.on, Some("steering_wheel"));
        let want = Vec3::from(axes::vector_back([0.17, 0.02, 0.01]));
        assert!((hand.own.translation - want).length() < 1e-6);
        assert!(marker(&car, "hand_l_passenger").on.is_none());
        let n = node(&mut s, "hand_l");
        n.parent = Some(0);
        n.translation = axes::vector(hand.at.translation.into());
        n.rotation = axes::rotation(hand.at.rotation).to_array();
        n.extras = Some(serde_json::json!({ (figures::PARENT): "steering_wheel" }));
        let (named, _) = made(kind, &s).unwrap_or_else(|e| panic!("{e}"));
        let again = marker(&named, "hand_l");
        assert_eq!(again.on, hand.on);
        assert!((again.own.translation - hand.own.translation).length() < 1e-5);
        assert!(again.own.rotation.angle_between(hand.own.rotation) < 1e-3);

        // Drawn as without them.
        let (mut a, mut b) = (from_file(kind, &plain, None), from_file(kind, &s, None));
        same_car(&mut a, &mut b, true, "with markers");
        let parked = |s: &glb::Scene| {
            let f = read("test.glb", &glb::write(s), &contract::driven(kind)).unwrap();
            let kind = VehicleKind::ALL.into_iter().find(|k| k.car() == Some(kind));
            let (p, said) = Parked::from_car(kind.unwrap(), &f, Some(car.wheels)).unwrap();
            (p.vehicle(0, true), said)
        };
        let ((a, a_said), (b, b_said)) = (parked(&plain), parked(&s));
        assert_eq!(a_said, b_said);
        same(&a.body, &b.body, "parked, with markers");
        same(&a.glass, &b.glass, "parked, with markers");
    }

    /// Markers that say no place for a figure are refused by name, and so is any other node
    /// without faces.
    #[test]
    fn wrong_markers_are_refused() {
        let _lock = lock();
        let kind = CarKind::Paciosa;
        let root = kind.key();
        let tried = |edit: &dyn Fn(&mut glb::Scene)| {
            let mut s = unseated(kind);
            seat(&mut s, DRIVER);
            edit(&mut s);
            made(kind, &s)
                .map(|(_, said)| said)
                .map_err(|e| e.to_string())
        };
        let to = |s: &mut glb::Scene, name: &str, parent: &str| {
            let i = s.nodes.iter().position(|n| n.name == parent).unwrap();
            node(s, name).parent = Some(i);
        };
        assert!(tried(&|_| ()).is_ok());
        type Edit<'a> = &'a dyn Fn(&mut glb::Scene);
        // (Half a turn about the file's up, and about its left.)
        let turned = |s: &mut glb::Scene, half: [f32; 4]| node(s, "seat_driver").rotation = half;
        let cases: [(Edit, &str); 11] = [
            (
                &|s| turned(s, [0.0, 1.0, 0.0, 0.0]),
                "node \"seat_driver\" is turned the wrong way: its left is on the car's right",
            ),
            (
                &|s| turned(s, [1.0, 0.0, 0.0, 0.0]),
                "node \"seat_driver\" is turned the wrong way: its up points down",
            ),
            (
                &|s| empty(s, "elbow_l", root, [0.0; 3]),
                "unknown node \"elbow_l\"",
            ),
            (
                &|s| empty(s, "cabin_2", root, [0.0; 3]),
                "node \"cabin_2\" has no triangles",
            ),
            (
                &|s| {
                    let mesh = node(s, "body").mesh;
                    node(s, "seat_driver").mesh = mesh;
                },
                "node \"seat_driver\" has faces",
            ),
            (
                &|s| to(s, "hand_r", root),
                "node \"hand_r\" does not hang on \"steering_wheel\"",
            ),
            (
                &|s| to(s, "hand_r", "body"),
                "node \"hand_r\" hangs on \"body\"",
            ),
            (
                &|s| to(s, "foot_l", "steering_wheel"),
                "node \"foot_l\" hangs on \"steering_wheel\"",
            ),
            (
                &|s| node(s, "foot_l").name = "foot_l_passenger".into(),
                "no node \"foot_l\", for \"seat_driver\"",
            ),
            (
                &|s| {
                    let data = serde_json::json!({ (figures::SEAT_OUTFIT): 1 });
                    node(s, "seat_driver").extras = Some(data);
                },
                "node \"seat_driver\": m7_outfit is 1, not a name",
            ),
            (
                &|s| {
                    let data = serde_json::json!({ (figures::PARENT): "gear_lever" });
                    node(s, "foot_r").extras = Some(data);
                },
                "node \"foot_r\" hangs on \"gear_lever\"",
            ),
        ];
        for (edit, want) in cases {
            let said = tried(edit).expect_err(want);
            println!("{said}\n");
            assert!(said.contains(want), "no '{want}' in: {said}");
        }
        // A place for nobody is said, and the hands may be left to lie idle.
        let said = tried(&|s| empty(s, "foot_l_passenger", root, [0.0; 3])).unwrap();
        assert!(
            said.contains("\"foot_l_passenger\" is for nobody"),
            "{said}"
        );
        let idle = |s: &mut glb::Scene| {
            s.nodes.retain(|n| !n.name.starts_with("hand_"));
        };
        assert!(tried(&idle).is_ok());
    }

    /// The figures in the game, in name order.
    fn people() -> Vec<Figure> {
        let read = |(name, bytes): (String, &'static [u8])| figure::read(&name, bytes);
        let all = figure::in_the_game().map(read);
        all.map(|f| f.unwrap_or_else(|e| panic!("{e}")).0).collect()
    }

    /// The highest point of what follows the head.
    fn head_top(f: &Figure, dressed: &[Dressed], posed: &Posed) -> f32 {
        let mut top = f32::NEG_INFINITY;
        for d in dressed {
            if f.parts[d.part].piece.name != CONTRACT.head {
                continue;
            }
            let mut b = MeshBuilder::new();
            d.mesh.append_to(&mut b, [1.0; 4]);
            for p in &b.pos {
                top = top.max(posed.at[d.part].transform_point(Vec3::from(*p)).y);
            }
        }
        top
    }

    /// A driver as it was worked out apart from this code, when the figure was built: the car's
    /// markers, and what comes of them, left before right, in the game's axes.
    struct Seating {
        car: &'static str,
        hip: Vec3,
        /// Backwards [degrees].
        lean: f32,
        /// None: not worked out for that car.
        head_top: Option<f32>,
        /// For each limb of the contract: its markers, and where its middle joint comes.
        limbs: [[(Vec3, Vec3); 2]; 2],
    }

    /// Reference values of 23 December 2026, kept here as they were worked out in Blender with the
    /// same markers and figure: the head tops measured on the seated figure, the knees and elbows
    /// computed by its own solution of the same rule. (The markers are that day's; a car's file
    /// may have others now.)
    static SEATINGS: [Seating; 4] = [
        Seating {
            car: "scheggia",
            hip: Vec3::new(-0.46, 0.375, 0.24),
            lean: 3.0,
            head_top: Some(1.104),
            limbs: [
                [
                    (
                        Vec3::new(0.34, 0.22, 0.15),
                        Vec3::new(-0.04592, 0.48718, 0.12586),
                    ),
                    (
                        Vec3::new(0.34, 0.22, 0.31),
                        Vec3::new(-0.04528, 0.48706, 0.34376),
                    ),
                ],
                [
                    (
                        Vec3::new(0.1, 0.72, 0.12315),
                        Vec3::new(-0.21246, 0.54492, 0.03032),
                    ),
                    (
                        Vec3::new(0.1, 0.72, 0.35685),
                        Vec3::new(-0.21246, 0.54492, 0.44968),
                    ),
                ],
            ],
        },
        Seating {
            car: "piera",
            hip: Vec3::new(-0.175, 0.55, -0.29),
            lean: 5.0,
            head_top: Some(1.278),
            limbs: [
                [
                    (
                        Vec3::new(0.52, 0.26, -0.38),
                        Vec3::new(0.24402, 0.63907, -0.41226),
                    ),
                    (
                        Vec3::new(0.52, 0.26, -0.22),
                        Vec3::new(0.24494, 0.63898, -0.17983),
                    ),
                ],
                [
                    (
                        Vec3::new(0.33, 0.82, -0.476),
                        Vec3::new(-0.00009, 0.66488, -0.53825),
                    ),
                    (
                        Vec3::new(0.33, 0.82, -0.104),
                        Vec3::new(-0.00009, 0.66488, -0.04175),
                    ),
                ],
            ],
        },
        Seating {
            car: "paciosa",
            hip: Vec3::new(-0.015, 0.57, -0.37),
            lean: 5.0,
            head_top: Some(1.298),
            limbs: [
                [
                    (
                        Vec3::new(0.55, 0.32, -0.46),
                        Vec3::new(0.37128, 0.75248, -0.50386),
                    ),
                    (
                        Vec3::new(0.55, 0.32, -0.3),
                        Vec3::new(0.3728, 0.75242, -0.24985),
                    ),
                ],
                [
                    (
                        Vec3::new(0.38, 0.822, -0.55879),
                        Vec3::new(0.06923, 0.63593, -0.63429),
                    ),
                    (
                        Vec3::new(0.38, 0.822, -0.18121),
                        Vec3::new(0.06923, 0.63593, -0.10571),
                    ),
                ],
            ],
        },
        Seating {
            car: "camoscio",
            hip: Vec3::new(-0.24, 0.63, -0.33),
            lean: 5.0,
            head_top: None,
            limbs: [
                [
                    (
                        Vec3::new(0.4, 0.34, -0.42),
                        Vec3::new(0.1711, 0.74879, -0.45728),
                    ),
                    (
                        Vec3::new(0.4, 0.34, -0.24),
                        Vec3::new(0.1711, 0.74879, -0.20272),
                    ),
                ],
                [
                    (
                        Vec3::new(0.32, 0.84, -0.50205),
                        Vec3::new(-0.03792, 0.76363, -0.55644),
                    ),
                    (
                        Vec3::new(0.32, 0.84, -0.15795),
                        Vec3::new(-0.03792, 0.76363, -0.10356),
                    ),
                ],
            ],
        },
    ];

    impl Seating {
        fn seat(&self) -> Transform {
            // (About +Z, up goes to the back.)
            let turn = Quat::from_rotation_z(self.lean.to_radians());
            Transform::from_translation(self.hip).with_rotation(turn)
        }

        fn marker(&self, limb: usize, side: Side) -> Vec3 {
            self.limbs[limb][usize::from(side == Side::Right)].0
        }

        /// Its markers in a car's file, all on the root; what the hands hold is named there.
        fn put_in(&self, s: &mut glb::Scene) {
            let root = s.nodes[0].name.clone();
            let seat = figures::seat(DRIVER);
            empty(s, &seat, &root, axes::vector(self.hip.to_array()));
            node(s, &seat).rotation = axes::rotation(self.seat().rotation).to_array();
            for (i, l) in CONTRACT.limbs.iter().enumerate() {
                for side in Side::BOTH {
                    let name = figures::target(l, side, DRIVER);
                    let at = self.marker(i, side).to_array();
                    empty(s, &name, &root, axes::vector(at));
                    if let Some(part) = l.holds {
                        let data = serde_json::json!({ (figures::PARENT): part });
                        node(s, &name).extras = Some(data);
                    }
                }
            }
        }
    }

    /// The rule against the reference values (`SEATINGS`): hip point, lean and head top, in every
    /// outfit, and the knees and elbows, all within a millimetre and a hundredth of a degree.
    #[test]
    fn a_driver_sits_as_the_reference_has_one() {
        // (Its figure: the one file there was. Another has other measures.)
        let people = people();
        let f = people.iter().find(|f| f.name == figures::SHARED).unwrap();
        for s in &SEATINGS {
            let car = s.car;
            let p = f.posed(s.seat(), |limb, side| Some(s.marker(limb, side)));
            assert!(p.off.is_empty(), "{car}: {:?}", p.off);
            let trunk = p.at[f.index(CONTRACT.trunk, None).unwrap()];
            assert!(trunk.translation.distance(s.hip) < 1e-3, "{car}");
            let up = trunk.rotation * Vec3::Y;
            let lean = (-up.x).atan2(up.y).to_degrees();
            assert!((lean - s.lean).abs() < 0.01, "{car}: leans {lean}");
            for o in &f.outfits {
                let top = head_top(f, &f.dressed(Some(o)), &p);
                println!("{car}, {}: head top {top:.4}", o.name);
                if let Some(want) = s.head_top {
                    assert!(
                        (top - want).abs() < 1e-3,
                        "{car}, {}: {top}, not {want}",
                        o.name
                    );
                }
            }
            for (i, l) in CONTRACT.limbs.iter().enumerate() {
                for (side, (marker, joint)) in Side::BOTH.into_iter().zip(s.limbs[i]) {
                    let [a, b] = l.parts.map(|n| f.index(n, Some(side)).unwrap());
                    let what = format!("{car}: {}", f.parts[b].name);
                    let at = p.at[b].translation;
                    assert!(at.distance(joint) < 1e-3, "{what} at {at}, not {joint}");
                    for (part, to) in [(a, joint), (b, marker)] {
                        let end = p.at[part].transform_point(f.parts[part].end.unwrap());
                        assert!(end.distance(to) < 1e-3, "{what}: {end}, not {to}");
                        // (Its side axis: the car's right made square to its length.)
                        let turn = p.at[part].rotation;
                        let (up, right) = (turn * Vec3::Y, turn * Vec3::Z);
                        let want = (Vec3::Z - up * up.z).normalize();
                        assert!(right.distance(want) < 1e-3, "{what} is rolled: {right}");
                    }
                }
            }
        }
    }

    /// The smallest figure of the contract and the largest, and every one in the game, sit in a
    /// car's file: each limb ends on its marker, no part changes its length, and what is drawn
    /// is where the rule has it.
    #[test]
    fn every_figure_sits_in_a_cars_file() {
        let _lock = lock();
        let kind = CarKind::Paciosa;
        let mut s = unseated(kind);
        SEATINGS
            .iter()
            .find(|s| s.car == "paciosa")
            .unwrap()
            .put_in(&mut s);
        let mut car = made(kind, &s).unwrap_or_else(|e| panic!("{e}")).0;
        let mut all = people();
        for pick in [figure_tests::LEAST, figure_tests::MOST] {
            let made = figure_tests::figure(&figure_tests::made(pick));
            let mut made = made.unwrap_or_else(|e| panic!("{e}")).0;
            // (Its marker names nobody.)
            made.name = figures::SHARED.into();
            all.push(made);
        }
        for f in &all {
            let seat = marker(&car, &figures::seat(DRIVER)).clone();
            let p = car.pose(f, &seat, DRIVER);
            assert!(p.off.is_empty(), "{}: {:?}", f.name, p.off);
            for l in CONTRACT.limbs {
                for side in Side::BOTH {
                    let [a, b] = l.parts.map(|n| f.index(n, Some(side)).unwrap());
                    assert!(matches!(f.parts[b].piece.end, End::Reference(_)));
                    let end = |i: usize| p.at[i].transform_point(f.parts[i].end.unwrap());
                    let to = marker(&car, &figures::target(l, side, DRIVER))
                        .at
                        .translation;
                    let off = end(b)
                        .distance(to)
                        .max(end(a).distance(p.at[b].translation));
                    assert!(off < 1e-4, "{}: {} by {off}", f.name, f.parts[b].name);
                }
            }
            let said = car
                .seat(std::slice::from_ref(f))
                .unwrap_or_else(|e| panic!("{e}"));
            println!("{said:?}");
            assert!(said.len() == 1 && said[0].contains(&f.name), "{said:?}");
            assert_eq!(car.sitting.len(), f.dressed(f.outfit(None)).len());
            assert!(car.sitting.iter().any(|s| s.drivers_head));
        }
    }

    /// Who sits there: the figure and the outfit the marker names; where it names none the one
    /// every car shares, in its first outfit, whatever other figures there are. A name that is
    /// not there is refused, by the car's file. Only the driver's seat is taken, and a car
    /// without the marker has nobody.
    #[test]
    fn who_sits_in_the_drivers_seat() {
        let _lock = lock();
        let kind = CarKind::Paciosa;
        let place = SEATINGS.iter().find(|s| s.car == "paciosa").unwrap();
        let people = people();
        let with = |data: serde_json::Value| {
            let mut s = unseated(kind);
            place.put_in(&mut s);
            seat(&mut s, "passenger");
            node(&mut s, &figures::seat(DRIVER)).extras = Some(data);
            made(kind, &s).unwrap_or_else(|e| panic!("{e}")).0
        };
        let (key, wear) = (figures::SEAT_FIGURE, figures::SEAT_OUTFIT);
        let first = people.iter().find(|f| f.name == figures::SHARED).unwrap();
        let wears = |o: Option<&figure::Outfit>| {
            let worn = o.map_or("no outfit", |o| o.name.as_str());
            format!("{} ({worn})", first.name)
        };

        let mut car = with(serde_json::json!({}));
        let said = car.seat(&people).unwrap_or_else(|e| panic!("{e}"));
        assert!(
            said.len() == 1 && said[0].contains(&wears(first.outfit(None))),
            "{said:?}"
        );
        let heads = car.sitting.iter().filter(|s| s.drivers_head).count();
        assert!(heads > 0 && heads < car.sitting.len());
        for o in &first.outfits {
            let data = serde_json::json!({ (key): first.name, (wear): o.name });
            let said = with(data).seat(&people).unwrap_or_else(|e| panic!("{e}"));
            assert!(
                said.len() == 1 && said[0].contains(&wears(Some(o))),
                "{said:?}"
            );
        }
        let refused = |data: serde_json::Value, people: &[Figure]| {
            let said = with(data).seat(people).err().expect("taken").to_string();
            println!("{said}");
            assert!(said.starts_with("test.glb: "), "{said}");
            assert!(said.contains("\"seat_driver\""), "{said}");
            said
        };
        let said = refused(serde_json::json!({ (key): "nobody" }), &people);
        assert!(said.contains("there is no figure \"nobody\""), "{said}");
        let said = refused(serde_json::json!({ (wear): "nothing" }), &people);
        assert!(said.contains("has no outfit \"nothing\""), "{said}");
        for o in &first.outfits {
            assert!(said.contains(&o.name), "{said}");
        }
        refused(serde_json::json!({}), &[]);
        let mut bare = made(kind, &unseated(kind)).unwrap().0;
        assert!(bare.seat(&people).unwrap().is_empty() && bare.sitting.is_empty());
    }

    /// A folder's figures sit in its cars, over the game's of the same name or beside them, where a
    /// marker that names nobody has the game's still, whatever the others are called; without one
    /// of its own, the game's. One that breaks the contract is refused, and so is a
    /// driven car's file that does not say where its driver sits.
    #[test]
    fn a_folder_of_figures() {
        let _lock = lock();
        let dir = std::env::temp_dir().join(format!("7m-people-{}", std::process::id()));
        let (cars, folder) = (dir.join("cars"), dir.join(figures::FOLDER));
        std::fs::create_dir_all(&cars).unwrap();
        std::fs::create_dir_all(&folder).unwrap();
        let kind = CarKind::Paciosa;
        let mut s = unseated(kind);
        let file = cars.join("paciosa.glb");
        std::fs::write(&file, glb::write(&s)).unwrap();
        let refused = || crate::models::load(&dir).err().expect("taken");
        let said = refused();
        println!("{said}");
        assert!(said.contains(&file.display().to_string()), "{said}");
        assert!(said.contains("no node \"seat_driver\""), "{said}");

        SEATINGS
            .iter()
            .find(|s| s.car == "paciosa")
            .unwrap()
            .put_in(&mut s);
        std::fs::write(&file, glb::write(&s)).unwrap();
        let sitting = || {
            let all = crate::models::load(&dir).unwrap_or_else(|e| panic!("{e}"));
            all.car(kind).unwrap().sitting.len()
        };
        let drawn = |f: &Figure| f.dressed(f.outfit(None)).len();
        let all = people();
        let game = all.iter().find(|f| f.name == figures::SHARED).unwrap();
        assert_eq!(sitting(), drawn(game), "the game's own");
        let scene = figure_tests::made(figure_tests::LEAST);
        let small = figure_tests::figure(&scene)
            .unwrap_or_else(|e| panic!("{e}"))
            .0;
        assert_ne!(drawn(&small), drawn(game));
        // (Before and after the game's in name order.)
        for name in ["adult", "zz"] {
            let beside = folder.join(format!("{name}.glb"));
            std::fs::write(&beside, glb::write(&scene)).unwrap();
            assert_eq!(sitting(), drawn(game), "{name} beside the game's");
            let mut asks = s.clone();
            let data = serde_json::json!({ (figures::SEAT_FIGURE): name });
            node(&mut asks, &figures::seat(DRIVER)).extras = Some(data);
            std::fs::write(&file, glb::write(&asks)).unwrap();
            assert_eq!(sitting(), drawn(&small), "{name}, asked for");
            std::fs::write(&file, glb::write(&s)).unwrap();
            std::fs::remove_file(&beside).unwrap();
        }
        let over = folder.join(format!("{}.glb", game.name));
        std::fs::write(&over, glb::write(&scene)).unwrap();
        assert_eq!(sitting(), drawn(&small), "over the game's");
        std::fs::write(&over, "not a model").unwrap();
        let said = refused();
        assert!(said.contains(&over.display().to_string()), "{said}");
        std::fs::remove_dir_all(&dir).unwrap();
    }

    /// A car from the game's own file.
    fn from_the_game(kind: CarKind) -> Result<(ModelFile, DrivenCar), ModelError> {
        let name = format!("{}.glb", kind.key());
        let bytes = crate::model_files::car(kind);
        let f = read(&name, bytes, &contract::driven(kind))?;
        let car = DrivenCar::new(kind, &f)?.0;
        Ok((f, car))
    }

    /// The hands go round with the wheel as far as the figure's go, and stop there: every car of
    /// the game's own files is steered to each side, well past that, and on every frame each arm
    /// is where the rule has it for the place its hand holds, the wheel turned no further than
    /// that. An arm that reaches ends in that place. Steered right the left hand is higher than
    /// with the wheel straight and the right hand lower, and steered left the other way round.
    #[test]
    fn the_hands_follow_the_steering_wheel() {
        let _lock = lock();
        let people = people();
        let f = people.iter().find(|f| f.name == figures::SHARED).unwrap();
        let fixed = f.hands_fixed_deg;
        let hands = CONTRACT.limbs.iter().position(|l| l.holds.is_some());
        let limbs = Side::BOTH.map(|side| f.limb(hands.unwrap(), side).unwrap());
        for kind in CarKind::ALL {
            let n = kind.key();
            let mut car = from_the_game(kind).unwrap_or_else(|e| panic!("{e}")).1;
            car.seat(&people).unwrap_or_else(|e| panic!("{e}"));
            // (Two parts of two arms, each drawn in one mesh or more.)
            let count = car.sitting.iter().filter(|s| s.arm.is_some()).count();
            assert!(count >= 4, "{n}: {count}");
            let mut app = drawn_from(car, None);
            let mut most = [0.0f32; 2];
            // (Where each hand stopped, to each side of the wheel's turn.)
            let mut stopped: [[Option<Vec3>; 2]; 2] = Default::default();
            for frame in 0..240 {
                let right = frame >= 120;
                let raw = RawInput {
                    steer: if right { 0.8 } else { -0.8 },
                    direct_steer: true,
                    direct_pedals: true,
                    ..Default::default()
                };
                let sim = &mut app.world_mut().resource_mut::<SimRes>().0;
                for _ in 0..17 {
                    sim.tick(&raw);
                }
                app.update();
                let w = app.world_mut();
                let mut q = w.query::<&Shown>();
                let shown = q.single(w).unwrap();
                let deg = shown.view.ch[ch::STEER] * shown.lock_deg;
                if frame % 120 == 119 {
                    assert_eq!(deg > 0.0, right, "{n}: steered to the other side");
                }
                let side = usize::from(deg > 0.0);
                most[side] = most[side].max(deg.abs());
                let mut q = w.query::<(&SteeringWheelVis, &Transform)>();
                let (vis, wheel) = q.single(w).unwrap();
                // (The wheel itself goes all the way, and the hands' places no further than
                // `fixed`: worked out here from the axis, not by the game's own function.)
                let turned = |deg: f32| {
                    let turn = Quat::from_axis_angle(vis.axis, -deg.to_radians()) * vis.base;
                    Transform::from_translation(vis.centre).with_rotation(turn)
                };
                assert!(wheel.rotation.angle_between(turned(deg).rotation) < 2e-3);
                let straight = turned(0.0);
                let held = turned(deg.signum() * deg.abs().min(fixed));
                let mut q = w.query::<(&ArmVis, &Transform)>();
                for (arm, at) in q.iter(w) {
                    let what = format!("{n} frame {frame}, {deg:.0} degrees");
                    let hand = held.transform_point(arm.hand);
                    let (want, short) = arm.rule.posed(arm.shoulder, hand);
                    let want = want[arm.part];
                    let off = at.translation.distance(want.translation);
                    assert!(off < 1e-4, "{what}: {off}");
                    assert!(
                        at.rotation.angle_between(want.rotation) < 2e-3,
                        "{what}: turned"
                    );
                    let i = limbs
                        .iter()
                        .position(|(_, rule)| *rule == arm.rule)
                        .unwrap();
                    if arm.part == 0 {
                        continue;
                    }
                    let end = f.parts[limbs[i].0[1]].end.unwrap();
                    let end = at.transform_point(end);
                    if short.abs() < 1e-4 {
                        assert!(end.distance(hand) < 5e-4, "{what}: {end}, not {hand}");
                    }
                    if deg.abs() > fixed {
                        let first = *stopped[side][i].get_or_insert(end);
                        assert!(end.distance(first) < 5e-4, "{what}: the hand went on");
                        // (Which way round, by height alone: Y is up in the car's frame.)
                        let rise = end.y - straight.transform_point(arm.hand).y;
                        let up = (Side::BOTH[i] == Side::Left) == (deg > 0.0);
                        assert_eq!(rise > 0.0, up, "{what}: {:?} hand {rise}", Side::BOTH[i]);
                    }
                }
            }
            println!("{n}: the wheel turned {most:.0?} degrees, the hands {fixed}");
            assert!(most.iter().all(|t| *t > 2.0 * fixed), "{n}: {most:?}");
            assert!(stopped.iter().flatten().all(Option::is_some), "{n}");
        }
    }

    /// Every needle's scale in the game's own files is the HUD's: a rev counter's by the limiter's
    /// rule (`CarKind::dials`), a speedometer's the drawn dial's own (`Game::speedometer`).
    #[test]
    fn the_games_files_have_the_huds_scales() {
        let _lock = lock();
        let mut wrong = Vec::new();
        for kind in CarKind::ALL {
            let n = kind.key();
            let file = match from_the_game(kind) {
                Ok((_, car)) => car,
                Err(e) => {
                    wrong.push(e.to_string());
                    continue;
                }
            };
            let dials = kind.dials();
            for (source, scale) in &file.dials {
                let max = match source {
                    DialSource::Speed => dials.speedo_max,
                    DialSource::Revs => dials.tacho_max,
                };
                if *scale != DialScale::to(max) {
                    wrong.push(format!("{n}: {source:?} {scale:?}, the HUD's is to {max}"));
                }
            }
        }
        assert!(wrong.is_empty(), "{}", wrong.join("\n"));
    }

    /// The nearest point to `p` of a triangle.
    fn nearest([a, b, c]: [Vec3; 3], p: Vec3) -> Vec3 {
        let on_edge = |a: Vec3, b: Vec3| {
            let along = b - a;
            let t = (p - a).dot(along) / along.length_squared().max(f32::MIN_POSITIVE);
            a + along * t.clamp(0.0, 1.0)
        };
        let normal = (b - a).cross(c - a);
        let edges = [(a, b), (b, c), (c, a)];
        let inside = normal.length_squared() > 0.0
            && (edges.iter()).all(|(a, b)| (*b - *a).cross(p - *a).dot(normal) >= 0.0);
        if inside {
            let n = normal.normalize();
            return p - n * (p - a).dot(n);
        }
        let all = edges.map(|(a, b)| on_edge(a, b));
        let nearer = |x: Vec3, y: Vec3| if y.distance(p) < x.distance(p) { y } else { x };
        nearer(nearer(all[0], all[1]), all[2])
    }

    /// The corners of a mesh's triangles, moved by `at`.
    fn triangles(mesh: &Triangles, at: Transform) -> Vec<[Vec3; 3]> {
        let corner = |p: &[f32; 3]| at.transform_point(Vec3::from(*p));
        (mesh.pos.chunks_exact(3))
            .map(|t| [corner(&t[0]), corner(&t[1]), corner(&t[2])])
            .collect()
    }

    /// The rim of a steering wheel is what of its mesh lies beyond this share of its largest
    /// radius, about the node's own axis. An assumption: the rims of the six files begin at
    /// 0.81 to 0.92 of it, and their spokes and hubs end inside 0.4.
    const RIM: f32 = 0.75;
    /// How far a hand's place may be from the rim's surface [m]: about a rim's thickness, the
    /// most at which a hand is seen to hold it.
    const HELD: f32 = 0.02;
    /// How far under the hip point the seat's cushion is met [m]. An assumption: 0.034 to
    /// 0.098 in the six files (25 December 2026), with some room above; the floor at the feet is
    /// 0.21 and more under it.
    const SEAT: [f32; 2] = [0.03, 0.12];

    /// How far to a side of the steering wheel's centre the hip point may be [m]: the driver's
    /// seat is behind the driver's wheel. An assumption: a hand's breadth would be another seat's.
    const ASIDE: f32 = 0.02;
    /// How far over the floor or a pedal the lowest point of a posed shoe may be [m]; below nought
    /// it is in it. An assumption: 2 mm in is not seen, and 2 cm over passes for a foot held on a
    /// pedal. (The six files have 0.0035 to 0.0049.)
    const SOLE: [f32; 2] = [-0.002, 0.02];
    /// From how far over that point the floor is looked for [m], so that a shoe in it is found.
    const OVER_SOLE: f32 = 0.15;

    /// The part of a steering wheel that a limb must keep out of: a round plate as wide as the
    /// wheel and as thick as its rim, with no gaps between the spokes.
    struct Plate {
        centre: Vec3,
        /// What the wheel turns about, one long.
        axis: Vec3,
        radius: f32,
        /// Half its thickness.
        half: f32,
    }

    impl Plate {
        /// How far `p` is from it (nought inside).
        fn off(&self, p: Vec3) -> f32 {
            let v = p - self.centre;
            let along = v.dot(self.axis);
            let out = (v - self.axis * along).length() - self.radius;
            (along.abs() - self.half).max(0.0).hypot(out.max(0.0))
        }

        /// How far the line from `a` to `b` is from it. (The distance to a body without hollows
        /// falls and then rises along a line: its least is closed in on from both ends.)
        fn off_line(&self, a: Vec3, b: Vec3) -> f32 {
            let (mut lo, mut hi) = (0.0f32, 1.0f32);
            for _ in 0..40 {
                let (l, h) = (lo + (hi - lo) / 3.0, hi - (hi - lo) / 3.0);
                if self.off(a.lerp(b, l)) <= self.off(a.lerp(b, h)) {
                    hi = h;
                } else {
                    lo = l;
                }
            }
            self.off(a.lerp(b, 0.5 * (lo + hi)))
        }
    }

    /// The faces of a car's body and cabin, in the model's frame: each with its node's name and
    /// whether it looks up, by its normals.
    fn fixed_faces(f: &ModelFile) -> Vec<([Vec3; 3], &str, bool)> {
        let mut out = Vec::new();
        for n in &f.nodes {
            if !(n.name.starts_with("body") || n.name.starts_with("cabin")) {
                continue;
            }
            for (k, t) in triangles(&n.mesh, n.at).into_iter().enumerate() {
                let normal = |i: usize| n.at.rotation * Vec3::from(n.mesh.nor[3 * k + i]);
                let up = (normal(0) + normal(1) + normal(2)).y > 0.0;
                out.push((t, n.name.as_str(), up));
            }
        }
        out
    }

    /// The first of `faces` that looks up straight under `p`: how far down, and its node.
    fn first_under<'a>(faces: &[([Vec3; 3], &'a str, bool)], p: Vec3) -> Option<(f32, &'a str)> {
        let met = |(t, name, up): &([Vec3; 3], &'a str, bool)| {
            let under = depth(*t, p).filter(|_| *up)?;
            Some((under, *name))
        };
        faces
            .iter()
            .filter_map(met)
            .min_by(|a, b| a.0.total_cmp(&b.0))
    }

    /// How far along the line from `p` to `q` it goes through a triangle, of 1. None: it does
    /// not.
    fn through([a, b, c]: [Vec3; 3], p: Vec3, q: Vec3) -> Option<f32> {
        let way = q - p;
        let (u, v) = (b - a, c - a);
        let across = way.cross(v);
        let whole = u.dot(across);
        if whole == 0.0 {
            return None;
        }
        let from = p - a;
        let s = from.dot(across) / whole;
        let t = way.dot(from.cross(u)) / whole;
        let at = v.dot(from.cross(u)) / whole;
        let inside = s >= 0.0 && t >= 0.0 && s + t <= 1.0;
        (inside && (0.0..=1.0).contains(&at)).then_some(at)
    }

    /// What is wrong with the place a car's own file gives its driver, each measure by
    /// calculation from the file and the figure, the wheel straight but for the arms' reach.
    fn sits_wrong(kind: CarKind, people: &[Figure]) -> Vec<String> {
        let (f, car) = match from_the_game(kind) {
            Ok(made) => made,
            Err(e) => return vec![e.to_string()],
        };
        let name = kind.key();
        let mut bad: Vec<String> = Vec::new();
        let Some(wheel) = f.node("steering_wheel") else {
            return vec!["no node \"steering_wheel\"".into()];
        };
        let Some(seat) = car.marker("seat_driver") else {
            return vec!["no node \"seat_driver\"".into()];
        };

        // The hands, in the wheel's own frame, whose first axis is what it turns about.
        let all = triangles(&wheel.mesh, Transform::IDENTITY);
        let radius = |p: &Vec3| p.y.hypot(p.z);
        let most = all.iter().flatten().map(radius).fold(0.0, f32::max);
        let rim = |t: &&[Vec3; 3]| t.iter().all(|p| radius(p) > RIM * most);
        let rim: Vec<&[Vec3; 3]> = all.iter().filter(rim).collect();
        for (hand, side) in [("hand_l", -1.0), ("hand_r", 1.0)] {
            let Some(m) = car.marker(hand) else {
                bad.push(format!("no node \"{hand}\""));
                continue;
            };
            let p = m.own.translation;
            let off = (rim.iter()).map(|t| nearest(**t, p).distance(p));
            let off = off.fold(f32::INFINITY, f32::min);
            println!("{name}: {hand} {:.1} mm from the rim", off * 1e3);
            if off > HELD {
                bad.push(format!(
                    "{hand} is {off:.3} m from the rim, not {HELD} or less"
                ));
            }
            // (The game's Z is to the right.)
            if (m.at.translation.z - wheel.at.translation.z) * side <= 0.0 {
                bad.push(format!("{hand} is on the wheel's other side"));
            }
        }

        // The seat: behind the wheel, and its cushion under the hip point.
        let faces = fixed_faces(&f);
        let hip = seat.at.translation;
        let aside = hip.z - wheel.at.translation.z;
        if aside.abs() > ASIDE {
            bad.push(format!(
                "the hip point is {aside:.3} m to the right of the steering wheel's centre, not \
                 within {ASIDE}"
            ));
        }
        // (From `over` above a point down: how far under it the first face that looks up is.)
        let rests = |what: &str, p: Vec3, over: f32, [least, most]: [f32; 2]| {
            let met = first_under(&faces, p + over * Vec3::Y).map(|(d, of)| (d - over, of));
            println!("{name}: under the {what} {met:.4?}");
            let on = met.is_some_and(|(d, _)| (least..=most).contains(&d));
            (!on).then(|| {
                format!(
                    "under the {what} the first face that looks up is {met:.4?} m down, not \
                     {least} to {most}"
                )
            })
        };
        bad.extend(rests("hip point", hip, 0.0, SEAT));

        // The figure that sits there, with the wheel straight and turned as far as its hands go
        // with it: every limb reaches its place.
        let wanted = seat.figure.as_deref().unwrap_or(figures::SHARED);
        let Some(figure) = people.iter().find(|p| p.name == wanted) else {
            bad.push(format!("no figure \"{wanted}\""));
            return bad;
        };
        let vis = SteeringWheelVis {
            centre: wheel.at.translation,
            axis: wheel.at.rotation * Vec3::X,
            base: wheel.at.rotation,
        };
        let at_turn = |deg: f32| {
            figure.posed(seat.at, |limb, side| {
                let m = car.marker(&figures::target(&CONTRACT.limbs[limb], side, DRIVER))?;
                Some(match m.on {
                    Some(_) => vis.turned(deg).transform_point(m.own.translation),
                    None => m.at.translation,
                })
            })
        };
        let fixed = figure.hands_fixed_deg;
        for deg in [-fixed, 0.0, fixed] {
            let off = at_turn(deg).off;
            bad.extend(
                off.iter()
                    .map(|l| format!("the wheel at {deg} degrees: {l}")),
            );
        }

        // Its legs, the wheel straight: each part a round bar about the line from joint to
        // joint, half as thick as its mesh is wide, clear of the wheel; and that line through no
        // face of the car (the line alone: up to half the limb's width can be in the body
        // unseen). And its shoes, by the lowest point of each as it is posed.
        let x = rim.iter().flat_map(|t| t.iter()).map(|p| p.x);
        let (lo, hi) = x.fold((f32::INFINITY, f32::NEG_INFINITY), |(lo, hi), x| {
            (lo.min(x), hi.max(x))
        });
        let plate = Plate {
            centre: vis.centre + vis.axis * (0.5 * (lo + hi)),
            axis: vis.axis,
            radius: most,
            half: 0.5 * (hi - lo),
        };
        let posed = at_turn(0.0);
        for l in CONTRACT.limbs.iter().filter(|l| l.holds.is_none()) {
            for side in Side::BOTH {
                let shin = figure.index(l.parts[1], Some(side)).unwrap();
                let (at, shin) = (posed.at[shin], &figure.parts[shin]);
                let points = shin.mesh.pos.iter();
                let points = points.map(|p| at.transform_point(Vec3::from(*p)));
                let lowest = points.min_by(|a, b| a.y.total_cmp(&b.y)).unwrap();
                let what = format!("sole of {}", shin.name);
                bad.extend(rests(&what, lowest, OVER_SOLE, SOLE));
                for part in l.parts {
                    let part = figure.index(part, Some(side)).unwrap();
                    let (at, part) = (posed.at[part], &figure.parts[part]);
                    let (a, b) = (at.translation, at.transform_point(part.end.unwrap()));
                    let clear = plate.off_line(a, b) - 0.5 * part.measures.width;
                    println!(
                        "{name}: {} {:.0} mm clear of the wheel",
                        part.name,
                        clear * 1e3
                    );
                    if clear <= 0.0 {
                        bad.push(format!(
                            "{} is in the steering wheel, by {:.3} m",
                            part.name, -clear
                        ));
                    }
                    let mut met: Vec<(f32, &str)> = (faces.iter())
                        .filter_map(|(t, of, _)| Some((through(*t, a, b)?, *of)))
                        .collect();
                    met.sort_by(|x, y| x.0.total_cmp(&y.0));
                    if let Some((far, of)) = met.first() {
                        bad.push(format!(
                            "{} goes through \"{of}\", {:.3} m from its joint",
                            part.name,
                            far * a.distance(b)
                        ));
                    }
                }
            }
        }
        bad
    }

    /// How far straight under `p` a triangle is met. None: not under it.
    fn depth([a, b, c]: [Vec3; 3], p: Vec3) -> Option<f32> {
        let flat = |v: Vec3| Vec2::new(v.x, v.z);
        let (u, v, w) = (flat(b - a), flat(c - a), flat(p - a));
        let whole = u.perp_dot(v);
        if whole == 0.0 {
            return None;
        }
        let (s, t) = (w.perp_dot(v) / whole, u.perp_dot(w) / whole);
        let under = p.y - (a.y + s * (b.y - a.y) + t * (c.y - a.y));
        (s >= 0.0 && t >= 0.0 && s + t <= 1.0 && under >= 0.0).then_some(under)
    }

    /// In the game's own file of every driven car, with the figure that sits there:
    /// - the hands hold the steering wheel's rim (`RIM`, `HELD`), each on its own side;
    /// - the hip point is behind the wheel's centre (`ASIDE`) and over the seat's cushion (`SEAT`);
    /// - each shoe's lowest point is on the floor or a pedal (`SOLE`);
    /// - legs and arms are long enough for their places, the wheel straight and turned as far as
    ///   the hands go with it, each way;
    /// - no thigh and no shin is in the steering wheel (`Plate`), and its middle line, from joint
    ///   to joint, goes through no face of the body or the cabin. (The line alone: up to half the
    ///   limb's width can be in the body unseen.)
    ///
    /// (Not checked here: the head under the roof, the arms against the doors, the trunk and the
    /// legs, and the legs in their full thickness. `models/check-seating.py` measures those.)
    #[test]
    fn every_car_seats_its_driver() {
        let _lock = lock();
        let people = people();
        let mut wrong = Vec::new();
        for kind in CarKind::ALL {
            let bad = sits_wrong(kind, &people);
            wrong.extend(bad.iter().map(|b| format!("{}: {b}", kind.key())));
        }
        assert!(wrong.is_empty(), "{}", wrong.join("\n"));
    }

    /// In every car's wheels all that is not tyre lies inside the tyre's inner ring, within 2 mm,
    /// so the bend (`tyre_bend`), which goes by the distance from the axle, bends the tyre alone.
    #[test]
    fn no_rim_reaches_into_its_tyre() {
        let mut wrong = Vec::new();
        for kind in CarKind::ALL {
            let f = read(kind.key(), crate::model_files::car(kind), &contract::driven(kind)).unwrap();
            let (rest, made) = (rest(kind), crate::models::own_car(kind));
            let mut wheels = 0;
            for n in &f.nodes {
                let Some(Is::Wheel(i)) = what_is(&n.name) else { continue };
                wheels += 1;
                let at = Transform { translation: n.at.translation + made.own_frame, ..rest.wheels[i] };
                let radii = wheel_radii(&carried(&f, n, at, made.own_frame), n, &f.materials);
                let (rim, tyre) = (&radii[1], &radii[0]);
                let (far, inner) = (rim.iter().copied().fold(0.0, f32::max), tyre.iter().copied().fold(f32::MAX, f32::min));
                if made.tyres[i].is_none() || far > inner + 2e-3 {
                    wrong.push(format!("{} {}: rim to {far:.4} m, tyre from {inner:.4}", kind.key(), n.name));
                }
            }
            if wheels != 4 {
                wrong.push(format!("{}: {wheels} wheels", kind.key()));
            }
        }
        assert!(wrong.is_empty(), "{}", wrong.join("\n"));
    }

    /// The measures of `every_car_seats_its_driver` can tell.
    #[test]
    fn the_nearest_point_and_the_depth() {
        let t = [Vec3::ZERO, Vec3::X, Vec3::Z];
        let near = |p: Vec3, want: Vec3| assert!(nearest(t, p).distance(want) < 1e-6, "{p}");
        near(Vec3::new(0.2, 0.5, 0.2), Vec3::new(0.2, 0.0, 0.2));
        near(Vec3::new(-1.0, 0.0, -1.0), Vec3::ZERO);
        near(Vec3::new(1.0, 0.0, 1.0), Vec3::new(0.5, 0.0, 0.5));
        near(Vec3::new(0.5, 0.3, -0.4), Vec3::new(0.5, 0.0, 0.0));
        let under = |p: Vec3| depth(t, p);
        assert!(under(Vec3::new(0.2, 0.5, 0.2)).is_some_and(|d| (d - 0.5).abs() < 1e-6));
        assert!(under(Vec3::new(0.2, -0.5, 0.2)).is_none());
        assert!(under(Vec3::new(0.8, 0.5, 0.8)).is_none());
        let line = |p: Vec3, q: Vec3| through(t, p, q);
        let (over, below) = (Vec3::new(0.2, 0.3, 0.2), Vec3::new(0.2, -0.1, 0.2));
        assert!(line(over, below).is_some_and(|d| (d - 0.75).abs() < 1e-6));
        assert!(
            line(over, Vec3::new(0.2, 0.1, 0.2)).is_none(),
            "it stops short"
        );
        assert!(line(over, Vec3::new(2.0, -0.1, 0.2)).is_none(), "beside it");
        let plate = Plate {
            centre: Vec3::Y,
            axis: Vec3::Y,
            radius: 0.5,
            half: 0.1,
        };
        let far = |a: Vec3, b: Vec3| plate.off_line(a, b);
        // (Under it, beside it, and through the middle, where the spokes leave gaps.)
        assert!((far(Vec3::NEG_X, Vec3::X) - 0.9).abs() < 1e-5);
        let beside = Vec3::new(0.8, 0.0, 0.0);
        assert!((far(beside, beside + 2.0 * Vec3::Y) - 0.3).abs() < 1e-5);
        assert!(far(Vec3::ZERO, 2.0 * Vec3::Y).abs() < 1e-5);
    }

    /// The driver as drawn: parts of the body, each where the rule has it, that the body modes
    /// see through and hide. The head is not drawn in the view from its own eyes, and is in
    /// every other: outside, a fixed camera, another player's, one that follows another car.
    #[test]
    fn a_driver_is_drawn_and_its_head_hidden_from_its_eyes() {
        let _lock = lock();
        let kind = CarKind::Paciosa;
        let plain = unseated(kind);
        let mut s = plain.clone();
        SEATINGS
            .iter()
            .find(|s| s.car == "paciosa")
            .unwrap()
            .put_in(&mut s);
        let mut car = made(kind, &s).unwrap_or_else(|e| panic!("{e}")).0;
        car.seat(&people()).unwrap_or_else(|e| panic!("{e}"));
        let pieces = car.sitting.len();
        let heads = car.sitting.iter().filter(|s| s.drivers_head).count();
        let places: Vec<Vec3> = car.sitting.iter().map(|s| s.at.translation).collect();
        let mut app = drawn_from(car, None);
        let count = |app: &mut App| drawn(app, false).values().map(Vec::len).sum::<usize>();
        assert_eq!(
            count(&mut app),
            count(&mut from_file(kind, &plain, None)) + pieces
        );

        // Each piece where the rule has it, in the model's frame on the chassis.
        let offset = car_view::own_frame_of(app.world());
        let w = app.world_mut();
        let mut q = w.query_filtered::<&Transform, (With<BodyPart>, With<ChildOf>)>();
        let all: Vec<Vec3> = q.iter(w).map(|t| t.translation).collect();
        for p in places {
            let at = p + offset;
            assert!(all.iter().any(|t| t.distance(at) < 1e-4), "nothing at {at}");
        }

        // Drawn again, as after another paint: the old car's parts go with it.
        let before = count(&mut app);
        app.world_mut().resource_mut::<SimRes>().0.cars[0].car_gen += 1;
        app.update();
        app.update();
        assert_eq!(count(&mut app), before);

        // The body modes.
        let look = |app: &mut App| {
            let w = app.world_mut();
            let mut q = w.query_filtered::<(
                &Visibility,
                &MeshMaterial3d<StandardMaterial>,
            ), With<DriversHead>>();
            let all: Vec<_> = q.iter(w).map(|(v, m)| (*v, m.0.clone())).collect();
            assert_eq!(all.len(), heads);
            let mats = w.resource::<Assets<StandardMaterial>>();
            let clear = |h: &Handle<StandardMaterial>| mats.get(h).unwrap().base_color.alpha();
            let shown = all.iter().all(|(v, _)| *v != Visibility::Hidden);
            (shown, all.iter().all(|(_, h)| clear(h) < 1.0))
        };
        assert_eq!(look(&mut app), (true, false));
        see_through(&mut app, BodyMode::Translucent);
        assert_eq!(look(&mut app), (true, true));
        see_through(&mut app, BodyMode::FrameOnly);
        assert!(!look(&mut app).0);
        see_through(&mut app, BodyMode::Solid);
        assert_eq!(look(&mut app), (true, false));

        // Two players' views: whether the head is on a layer of each one's camera.
        let seen = |app: &mut App| -> [bool; 2] {
            app.update();
            let w = app.world_mut();
            let mut q = w.query_filtered::<&RenderLayers, With<DriversHead>>();
            let all: Vec<RenderLayers> = q.iter(w).cloned().collect();
            assert!(all.len() == heads && all.iter().all(|l| *l == all[0]));
            // (The minimap has it always, and so has the sun's shadow map.)
            let sun = w.spawn(crate::views::SceneSun).id();
            let light = w.get::<RenderLayers>(sun).unwrap().clone();
            w.despawn(sun);
            assert!(all[0].intersects(&light));
            assert!(all[0].intersects(&RenderLayers::layer(crate::views::FLAT_LAYER)));
            [0, 1].map(|k| {
                let eye = crate::views::eye_layer(ViewId(k));
                all[0].intersects(&RenderLayers::from_layers(&[0, eye]))
            })
        };
        assert_eq!(seen(&mut app), [true, true], "no view");
        let views = [0, 1].map(|k| {
            let mut st = CamState::default();
            st.mode = CamMode::Chase;
            let view = (MainCamera, ViewId(k), Follows { car: 0 }, st);
            app.world_mut().spawn(view).id()
        });
        let set = |app: &mut App, k: usize, how: &dyn Fn(&mut CamState)| {
            how(&mut app.world_mut().get_mut::<CamState>(views[k]).unwrap());
        };
        assert_eq!(seen(&mut app), [true, true], "both outside");
        set(&mut app, 0, &|st| st.mode = CamMode::Cockpit);
        assert_eq!(seen(&mut app), [false, true], "one in the cockpit");
        set(&mut app, 0, &|st| st.fixed = Some(([0.0; 3], [1.0; 3])));
        assert_eq!(seen(&mut app), [true, true], "a fixed camera in its place");
        set(&mut app, 0, &|st| st.fixed = None);
        set(&mut app, 1, &|st| st.mode = CamMode::Cockpit);
        assert_eq!(seen(&mut app), [false, false], "both in it");
        app.world_mut().get_mut::<Follows>(views[1]).unwrap().car = 1;
        assert_eq!(seen(&mut app), [false, true], "one in another car");
        for k in [0, 1] {
            set(&mut app, k, &|st| st.mode = CamMode::Orbit);
        }
        assert_eq!(seen(&mut app), [true, true], "both outside again");
        // A ghost is a car drawn that is not the simulation's: no view sits in it.
        set(&mut app, 0, &|st| st.mode = CamMode::Cockpit);
        let w = app.world_mut();
        let root = w
            .query_filtered::<Entity, With<CarRoot>>()
            .single(w)
            .unwrap();
        w.entity_mut(root).remove::<car_view::SimCarOf>();
        assert_eq!(seen(&mut app), [true, true], "a ghost's");
    }

    /// What a file says otherwise than the game has it (the view looking back, the hidden parts)
    /// is said, and nothing else.
    #[test]
    fn extras_that_disagree_are_said() {
        let _lock = lock();
        let kind = CarKind::Piera;
        let mut s = driven_scene(kind);
        // (Her file has no view looking back: one where the game has it.)
        let own = made(kind, &s).unwrap().0;
        let seat = CarCamera {
            eye: (own.eye + own.own_frame).to_array(),
            ..kind.camera()
        };
        let back = crate::camera::cockpit_seat(&seat, 1.0).0 - own.own_frame;
        empty(&mut s, "camera_back", kind.key(), axes::vector(back.into()));
        let said = made(kind, &s).unwrap().1;
        println!("{said}");
        assert!(!said.contains("m7_"), "{said}");
        assert!(said.contains("the driver's eye at "), "{said}");
        assert!(said.contains("camera_back 0.0 mm"), "{said}");
        // (The view looking back, moved, is said, and nothing else: the game works it out.)
        let mut moved = s.clone();
        node(&mut moved, "camera_back").translation[1] += 0.05;
        let far = made(kind, &moved).unwrap().1;
        assert!(
            far.contains("camera_back 50.0 mm from the driver's eye looking back"),
            "{far}"
        );
        // (Extras of somebody else's: nothing to say.)
        s.nodes[0].extras.as_mut().unwrap()["other"] = serde_json::json!(1);
        let said = made(kind, &s).unwrap().1;
        assert!(!said.contains("m7_"), "{said}");
        node(&mut s, "roof_lining").extras.as_mut().unwrap().as_object_mut().unwrap().remove("m7_hidden");
        let said = made(kind, &s).unwrap().1;
        println!("{said}");
        assert!(said.contains("m7_hidden on \"roof_lining\""), "{said}");
    }
}

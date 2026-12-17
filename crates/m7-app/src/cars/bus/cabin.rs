//! The bus's cabin, built in code against its shell (`vehicles::BusShell`): what the
//! driver sees from the left-hand seat over the front axle and what shows through the
//! glass from outside. An original design in the manner of forward-control buses of the
//! early 1960s; no lettering, no badges, no figures on the dial.
//!
//! The shell is one-sided, so everything seen from inside is drawn here, facing in: the
//! panels below the windows, the posts between them, the rails and the headlining, the
//! cab's floor over the front axle and the load floor behind it, the deck over the engine
//! at the back, the front panel with its painted metal dashboard, the cab's bench and the
//! two benches behind it. The driver sits upright over the front wheels behind a large,
//! nearly flat steering wheel on a steep column, with a long gear lever standing from the
//! floor beside him.
//!
//! One instrument, as in buses of the period: a round speedometer in a small housing on
//! the dashboard, its needle on the road speed. There is no rev counter in the cabin; the
//! HUD's rev counter is the game's own and stays, as on the city car, whose cabin has a
//! speedometer alone too.
//!
//! The road from the driver's seat: nothing stands ahead of the driver but the dashboard
//! and the screen's foot, 1.0 m ahead of the eyes and 0.4 m under them, so level road
//! shows from about 4.5 m ahead of the eyes (`tests::the_road_shows_over_the_dashboard`);
//! the wheel's rim and the speedometer's housing lie under that line. The speedometer
//! stands in a pod on the dashboard's top edge and is read through the wheel's upper
//! half, clear of the HUD's panels (`tests::the_dial_shows`).
//!
//! The cabin closes itself: every pane has a reveal from the lining out to the skin, the
//! floors and the boxes cover what the body draws under them (the dark wells between the
//! wheels, the gearbox), and from the driver's and a passenger's eyes every direction
//! ends on a face of the cabin or on a pane (`tests::the_cabin_is_closed`). No two faces
//! of different colours share a plane, here or on the body (`tests::nothing_flickers`).
//!
//! All in the model's frame (ground, footprint centre; X forward, Y up, Z right). The
//! moving parts (steering wheel, needle, gear lever) are meshes of their own in their own
//! frames, placed by `car_view`.

use crate::meshes::{ball, cylinder, MeshBuilder};
use crate::vehicles::BusShell;
use bevy::prelude::*;

const BLACK: [f32; 4] = [0.04, 0.04, 0.045, 1.0];
/// The rubber mats on the floors.
const MAT: [f32; 4] = [0.085, 0.085, 0.09, 1.0];
/// The panels below the windows: painted hardboard, a pale grey.
const PANEL: [f32; 4] = [0.66, 0.66, 0.62, 1.0];
/// The posts and the rails: the upper body's paint, seen from inside.
const INNER: [f32; 4] = [0.86, 0.85, 0.80, 1.0];
/// The headlining.
const LINER: [f32; 4] = [0.84, 0.81, 0.73, 1.0];
/// The benches: a grey-brown leathercloth with darker piping.
const SEAT: [f32; 4] = [0.50, 0.44, 0.36, 1.0];
const PIPING: [f32; 4] = [0.30, 0.26, 0.21, 1.0];
/// The steering wheel's button, the knobs: ivory.
const IVORY: [f32; 4] = [0.90, 0.86, 0.72, 1.0];
const BRIGHT: [f32; 4] = [0.86, 0.87, 0.90, 1.0];
const FACE: [f32; 4] = [0.02, 0.02, 0.025, 1.0];
const MARK: [f32; 4] = [0.92, 0.92, 0.88, 1.0];
const NEEDLE: [f32; 4] = [1.0, 0.42, 0.05, 1.0];
const MIRROR: [f32; 4] = [0.55, 0.62, 0.70, 1.0];

/// The driver's seat's centre off the centre line [m] (the left of the cab's bench; the
/// physics has the driver's mass 0.40 m out).
pub const SEAT_Z: f32 = 0.40;

/// The cab's floor over the front axle, the load floor behind the cab, and the deck over
/// the engine with where it begins [m], in the model's frame. Estimates (no drawing was
/// measured): the cab floor a little under the physics' cab floor node (0.62 m in its
/// frame), the load floor over the floor rails (0.32 m) with the ribbed floor and its mat
/// on them, the deck over the engine drawn under the tail (its top at 0.60 m) with the
/// air space and the lid over it.
const CAB_FLOOR: f32 = 0.58;
const FLOOR: f32 = 0.50;
/// The step under the rear bench: the floor rises over the gearbox between the rear
/// wheels (drawn under the body with its top 0.57 m up, under a bay roof at 0.60 m).
const STEP: f32 = 0.62;
const DECK: f32 = 0.98;
const DECK_X: f32 = -1.45;

/// The driver's seat base (the top of the box over the front wheels, under the cushion)
/// in the model's frame [m], and the seated eye height over it, as the saloon's cabin
/// derives it (hip point 0.10 m over the base, eyes 0.65 m over that). The base 0.29 m
/// over the cab's floor: an upright seat, the knees bent square (estimate).
pub const SEAT_BASE_Y: f32 = 0.87;
pub const EYE_OVER_SEAT: f32 = 0.75;

/// The driver's eyes in the model's frame: over the left of the bench, 0.12 m behind the
/// front axle (the driver sits upright over the front wheels; the physics has his mass
/// 0.20 m behind the axle, at the hips), 0.31 m under the roof's skin.
pub const EYE_MODEL: Vec3 = Vec3::new(1.02, SEAT_BASE_Y + EYE_OVER_SEAT, -SEAT_Z);

/// The model's frame (ground, footprint centre) in the chassis frame, forward and up [m]:
/// the body's wheel centres (0.335 m high, 0.06 m behind the footprint's centre) on the
/// physics model's as they stand when the car is drawn (`car_view` works it out at spawn
/// and stores it here). Before the first spawn: the bus at rest on its tyres.
static MODEL_OFFSET: std::sync::Mutex<[f32; 2]> = std::sync::Mutex::new([0.06, -0.014]);

pub fn set_model_offset(o: [f32; 2]) {
    *MODEL_OFFSET.lock().unwrap() = o;
}

pub fn model_offset() -> [f32; 2] {
    *MODEL_OFFSET.lock().unwrap()
}

/// The driver's eyes in the chassis frame (`cars::CarCamera::eye`).
pub fn eye() -> [f32; 3] {
    let o = model_offset();
    [EYE_MODEL.x + o[0], EYE_MODEL.y + o[1], EYE_MODEL.z]
}

/// The column's rise from level [deg] (a steep column: the wheel lies 24 degrees from
/// flat), the rim's outer radius and its half thickness [m]: a thin-rimmed 430 mm wheel
/// (estimates: no figure was found for the wheel or the column's angle; the turns lock to
/// lock are the physics'). The wheel stands where the speedometer is read through its
/// upper half: the rim's top just under the line from the eyes over the screen's foot,
/// the dial under the rim and over the HUD's pedal panel (`tests::the_dial_shows`).
const COLUMN_DEG: f32 = 66.0;
pub const WHEEL_R: f32 = 0.215;
const WHEEL_RIM: f32 = 0.010;

/// A frame for a part turning about `axis` (unit): its X along the axis, its Y the nearest
/// to `up` square to it, its Z to the driver's left when the axis points at the driver.
fn frame(axis: Vec3, up: Vec3) -> Quat {
    let up = (up - axis * up.dot(axis)).normalize();
    Quat::from_mat3(&Mat3::from_cols(axis, up, axis.cross(up)))
}

/// The steering wheel's place: the centre of its rim, the column's axis (towards the
/// driver: up and a little back) and the wheel's frame at rest (X along the axis, +Y up
/// the rim, which here is forwards). 0.56 m ahead of the eyes and 0.37 m under them.
pub fn wheel_place() -> (Vec3, Vec3, Quat) {
    let a = COLUMN_DEG.to_radians();
    let axis = Vec3::new(-a.cos(), a.sin(), 0.0);
    (Vec3::new(1.58, 1.252, -SEAT_Z), axis, frame(axis, Vec3::Y))
}

/// The wheel in its own frame: a thin black rim, two flat spokes drooping towards the
/// driver from a small boss with an ivory button.
pub fn steering_wheel() -> MeshBuilder {
    use std::f32::consts::TAU;
    let mut b = MeshBuilder::new();
    b.colour = BLACK;
    let (n, m) = (28usize, 5usize);
    let rc = WHEEL_R - WHEEL_RIM;
    let ring = |k: usize, j: usize| {
        let a = k as f32 / n as f32 * TAU;
        let t = j as f32 / m as f32 * TAU;
        let radial = Vec3::new(0.0, a.cos(), a.sin());
        radial * (rc + WHEEL_RIM * t.cos()) + Vec3::X * (WHEEL_RIM * t.sin())
    };
    let v0 = b.pos.len();
    for k in 0..n {
        let a = (k as f32 + 0.5) / n as f32 * TAU;
        let mid = Vec3::new(0.0, a.cos(), a.sin()) * rc;
        for j in 0..m {
            b.quad(
                ring(k, j),
                ring(k + 1, j),
                ring(k + 1, j + 1),
                ring(k, j + 1),
                Some(mid),
            );
        }
    }
    let v1 = b.pos.len();
    crate::vehicles::smooth_normals(&mut b, v0..v1, 70.0);
    // Spokes: flat bars from the boss out to the rim, 25 degrees towards the driver from
    // straight across, dished down to the boss.
    let dish = 0.05;
    for s in [-1.0f32, 1.0] {
        let a = 25f32.to_radians();
        let out = Vec3::new(0.0, -a.sin(), s * a.cos());
        let across = Vec3::new(0.0, a.cos(), s * a.sin());
        let (p, q) = (out * 0.04 - Vec3::X * dish, out * (rc - 0.003));
        let (wp, wq, t) = (across * 0.022, across * 0.013, Vec3::X * 0.005);
        let mid = 0.5 * (p + q);
        b.quad(
            p - wp + t,
            p + wp + t,
            q + wq + t,
            q - wq + t,
            Some(mid - Vec3::X),
        );
        b.quad(
            p - wp - t,
            p + wp - t,
            q + wq - t,
            q - wq - t,
            Some(mid + Vec3::X),
        );
        for e in [-1.0f32, 1.0] {
            b.quad(
                p + wp * e - t,
                p + wp * e + t,
                q + wq * e + t,
                q + wq * e - t,
                Some(mid),
            );
        }
    }
    cylinder(&mut b, Vec3::X * -(dish + 0.05), Vec3::X, 0.062, 0.045, 10);
    b.colour = IVORY;
    cylinder(&mut b, Vec3::X * -(dish - 0.012), Vec3::X, 0.008, 0.026, 10);
    b
}

/// The dial's scale: 0 to full scale over 270 degrees clockwise, 0 at the lower left
/// (`car_view::dial_angle`, the law its needle is turned by).
pub fn dial_angle(value: f32, max: f32) -> f32 {
    crate::car_view::dial_angle(value, max)
}

/// The radius of the speedometer's face and the width of the bright ring round it [m]
/// (the housing is as wide as the ring).
const DIAL_R: f32 = 0.052;
const DIAL_RING: f32 = 0.005;

/// The speedometer's plane in its housing, a pod standing out of the dashboard's rolled
/// top edge before the driver: its centre, facing the driver's eyes. High on the
/// dashboard, where it shows through the wheel's upper half over the HUD's panels.
fn panel_frame() -> (Vec3, Quat) {
    let c = Vec3::new(1.862, 1.206, -SEAT_Z);
    let n = (EYE_MODEL - c).normalize();
    (c, frame(n, Vec3::Y))
}

/// A point of the dial's plane: `left` and `up` from its centre [m], `lift` off its face.
fn on_panel(left: f32, up: f32, lift: f32) -> Vec3 {
    let (c, f) = panel_frame();
    c + f * Vec3::new(lift, up, left)
}

/// The speedometer's place: the centre of its face, the face's normal (towards the
/// driver) and the needle's frame pointing straight up the face.
pub fn speedo_place() -> (Vec3, Vec3, Quat) {
    let (_, f) = panel_frame();
    (on_panel(0.0, 0.0, 0.004), f * Vec3::X, f)
}

/// The needle in its own frame: pivoting about X at the origin, pointing up +Y, a little
/// off the face.
pub fn needle() -> MeshBuilder {
    let mut b = MeshBuilder::new();
    b.colour = NEEDLE;
    let x = 0.004;
    let behind = Vec3::new(-1.0, 0.01, 0.0);
    b.quad(
        Vec3::new(x, -0.010, -0.003),
        Vec3::new(x, -0.010, 0.003),
        Vec3::new(x, 0.046, 0.0011),
        Vec3::new(x, 0.046, -0.0011),
        Some(behind),
    );
    b.colour = BLACK;
    cylinder(&mut b, Vec3::X * 0.003, Vec3::X, 0.003, 0.008, 8);
    b
}

/// The speedometer, for a scale to `speedo_max` km/h numbered every `speedo_major`: its
/// round housing standing on the dashboard, a bright ring, the black face with plain
/// marks (a long one at every numbered step, a short one between; no figures).
pub fn instruments(speedo_max: f32, speedo_major: f32, paint: [f32; 4]) -> MeshBuilder {
    use std::f32::consts::TAU;
    let mut b = MeshBuilder::new();
    let (c, f) = panel_frame();
    let n = f * Vec3::X;
    let behind = c - n;
    // The housing: a short drum behind the face, in the dashboard's paint.
    b.colour = paint;
    // (Its rim 2 mm under the ring and the face, which lie side by side; the marks 2 mm
    // over the face, the needle 3 mm over the marks: nothing shares a plane.)
    cylinder(&mut b, c - n * 0.075, n, 0.075, DIAL_R + DIAL_RING, 14);
    let at = |r: f32, ang: f32, lift: f32| on_panel(-r * ang.sin(), r * ang.cos(), lift);
    for k in 0..20 {
        let (a0, a1) = (k as f32 / 20.0 * TAU, (k + 1) as f32 / 20.0 * TAU);
        b.colour = BRIGHT;
        b.quad(
            at(DIAL_R, a0, 0.002),
            at(DIAL_R, a1, 0.002),
            at(DIAL_R + DIAL_RING, a1, 0.002),
            at(DIAL_R + DIAL_RING, a0, 0.002),
            Some(behind),
        );
        b.colour = FACE;
        b.tri(
            on_panel(0.0, 0.0, 0.002),
            at(DIAL_R, a0, 0.002),
            at(DIAL_R, a1, 0.002),
            Some(behind),
        );
    }
    let steps = (2.0 * speedo_max / speedo_major).round() as usize;
    b.colour = MARK;
    for k in 0..=steps {
        let ang = dial_angle(k as f32 * speedo_major / 2.0, speedo_max);
        let (r0, w) = if k % 2 == 0 {
            (0.72, 0.0028)
        } else {
            (0.84, 0.0016)
        };
        let (p, q) = (at(DIAL_R * r0, ang, 0.004), at(DIAL_R * 0.95, ang, 0.004));
        let side = (f * Vec3::new(0.0, ang.sin(), ang.cos())) * w;
        b.quad(p - side, q - side, q + side, p + side, Some(behind));
    }
    b
}

/// How the gear lever leans in `gear`: (forwards, to the right) [rad] from where it stands
/// in neutral. A four-speed H: first and second on the driver's side, third and fourth
/// beside them, the odd gears forwards; reverse out beyond second, back. A long lever:
/// small angles.
pub fn lever_lean(gear: i32) -> (f32, f32) {
    let (fore, side) = (7f32.to_radians(), 4.5f32.to_radians());
    match gear {
        1 => (fore, -side),
        2 => (-fore, -side),
        3 => (fore, side),
        4 => (-fore, side),
        g if g < 0 => (-fore, -2.4 * side),
        _ => (0.0, 0.0),
    }
}

/// The gear lever's pivot on the cab's floor beside the driver and its frame in neutral:
/// +Y up the lever (leaning back towards the driver), X forwards, Z right.
pub fn lever_place() -> (Vec3, Quat) {
    (
        Vec3::new(1.66, CAB_FLOOR, -0.04),
        Quat::from_rotation_z(18f32.to_radians()),
    )
}

/// The lever's length [m] (a long floor lever; estimate).
const LEVER_LEN: f32 = 0.50;

/// The gear lever in its own frame: from the pivot at the origin up +Y, a black gaiter at
/// its foot, a thin dark rod cranked back half-way up and a round black knob.
pub fn gear_lever() -> MeshBuilder {
    let mut b = MeshBuilder::new();
    b.colour = BLACK;
    cylinder(&mut b, Vec3::ZERO, Vec3::Y, 0.03, 0.034, 8);
    cylinder(&mut b, Vec3::Y * 0.03, Vec3::Y, 0.03, 0.020, 8);
    b.colour = [0.16, 0.16, 0.17, 1.0];
    let mid = Vec3::new(0.02, 0.5 * LEVER_LEN, 0.0);
    b.prism(Vec3::ZERO, mid, 0.007);
    b.prism(mid, Vec3::Y * LEVER_LEN, 0.007);
    b.colour = BLACK;
    ball(&mut b, Vec3::Y * LEVER_LEN, 0.022, Vec3::ONE);
    b
}

/// A point of the shell moved in towards the cabin's middle by `d`.
fn inset(p: Vec3, d: f32) -> Vec3 {
    let c = Vec3::new(p.x, 1.15, 0.0);
    p + (c - p).normalize_or_zero() * d
}

/// A bench across the car: its cushion's front edge at `x`, its base at `y`, between
/// `z0` and `z1`, with its back and the tube legs down to `floor`.
fn bench(b: &mut MeshBuilder, x: f32, y: f32, z0: f32, z1: f32, floor: Option<f32>) {
    let (zc, hz) = (0.5 * (z0 + z1), 0.5 * (z1 - z0));
    b.colour = SEAT;
    b.cuboid(
        Vec3::new(x - 0.20, y + 0.045, zc),
        Vec3::new(0.20, 0.05, hz),
        Quat::from_rotation_z(0.05),
    );
    let lean = Quat::from_rotation_z(0.13);
    b.cuboid(
        Vec3::new(x - 0.40, y + 0.34, zc),
        // (A little narrower than the cushion: their ends do not share a plane.)
        Vec3::new(0.042, 0.27, hz - 0.004),
        lean,
    );
    b.colour = PIPING;
    for k in 0..3 {
        let h = y + 0.20 + 0.14 * k as f32;
        let xx = x - 0.40 + 0.045 - (h - y - 0.34) * 0.13;
        b.prism(
            Vec3::new(xx, h, z0 + 0.03),
            Vec3::new(xx, h, z1 - 0.03),
            0.004,
        );
    }
    b.prism(
        Vec3::new(x + 0.003, y + 0.075, z0 + 0.02),
        Vec3::new(x + 0.003, y + 0.075, z1 - 0.02),
        0.005,
    );
    if let Some(floor) = floor {
        b.colour = [0.20, 0.20, 0.21, 1.0];
        for z in [z0 + 0.06, z1 - 0.06] {
            for xx in [x - 0.04, x - 0.36] {
                b.prism(Vec3::new(xx, floor, z), Vec3::new(xx, y, z), 0.012);
            }
        }
    }
}

/// The cabin (see the module's notes) for a body painted `paint`.
pub fn cabin(paint: [f32; 4]) -> MeshBuilder {
    let shell = BusShell::new();
    let mut b = MeshBuilder::new();
    // A facing-in quad, as two triangles that each face the cabin's middle: a quad of the
    // lining is often twisted (the screen's pillars most), and one normal for both halves
    // would turn one of them outwards, where it is not drawn.
    let lined = |b: &mut MeshBuilder, q: [Vec3; 4]| {
        for t in [[q[0], q[1], q[2]], [q[0], q[2], q[3]]] {
            let mid = (t[0] + t[1] + t[2]) / 3.0;
            let out = mid + (mid - Vec3::new(mid.x, 1.15, 0.0)) * 3.0;
            b.tri(t[0], t[1], t[2], Some(out));
        }
    };
    // A reveal: the strip from the lining's edge out to the skin round an opening (a pane's
    // ledge, jambs and lintel), facing the opening's middle `c`. Without them the eye
    // looks past the lining's edge, which stands 12 mm inside the skin, at the back of
    // the skin beside the pane, which is not drawn.
    let reveal = |b: &mut MeshBuilder, q: [Vec3; 4], c: Vec3| {
        for t in [[q[0], q[1], q[2]], [q[0], q[2], q[3]]] {
            let mid = (t[0] + t[1] + t[2]) / 3.0;
            b.tri(t[0], t[1], t[2], Some(mid + (mid - c)));
        }
    };
    let metal = [paint[0] * 0.92, paint[1] * 0.92, paint[2] * 0.92, 1.0];
    let (sc0, sc1) = BusShell::SCREEN;
    let (rw0, rw1) = BusShell::REAR_WINDOW;
    let (py0, py1) = BusShell::PANE;
    let up = Vec3::new(0.0, -5.0, 0.0);
    let (xf, xr) = {
        let sp = crate::vehicles::spec(crate::vehicles::VehicleKind::Van);
        (sp.axle_x()[0], sp.axle_x()[1])
    };
    // The cab's bench stands on a box over the front wheels, from the cab's back wall: the
    // box holds the dark well the body draws between the front wheels (its ends 0.37 m
    // either side of the axle, its top 0.715 m up), which would otherwise stand in the
    // footwell and in the load space.
    let (box0, box1) = (
        xf + 0.95 * BusShell::ARCH + 0.02,
        xf - 0.95 * BusShell::ARCH - 0.02,
    );

    // ---- Floors: the cab's, the box under its bench, the load floor, the deck over the
    // engine; the boxes over the wheels. -------------------------------------------------
    b.colour = MAT;
    // (The cab's floor out to the side panels and forward under the front panel's foot,
    // narrower where the body rounds in.)
    for (x0, z0, x1, z1) in [
        (2.05f32, 0.76f32, 1.95f32, 0.815f32),
        (1.95, 0.815, box0, 0.815),
    ] {
        b.quad(
            Vec3::new(x0, CAB_FLOOR, -z0),
            Vec3::new(x0, CAB_FLOOR, z0),
            Vec3::new(x1, CAB_FLOOR, z1),
            Vec3::new(x1, CAB_FLOOR, -z1),
            Some(up),
        );
    }
    // (The load floor to the step before the rear wheels, the step's top to the deck.)
    let step_x = xr + BusShell::ARCH + 0.05;
    b.quad(
        Vec3::new(box1, FLOOR, -0.82),
        Vec3::new(box1, FLOOR, 0.82),
        Vec3::new(step_x, FLOOR, 0.82),
        Vec3::new(step_x, FLOOR, -0.82),
        Some(up),
    );
    b.quad(
        Vec3::new(step_x, STEP, -0.82),
        Vec3::new(step_x, STEP, 0.82),
        Vec3::new(DECK_X, STEP, 0.82),
        Vec3::new(DECK_X, STEP, -0.82),
        Some(up),
    );
    b.quad(
        Vec3::new(DECK_X, DECK, -0.82),
        Vec3::new(DECK_X, DECK, 0.82),
        Vec3::new(-2.04, DECK, 0.80),
        Vec3::new(-2.04, DECK, -0.80),
        Some(up),
    );
    b.colour = metal;
    let ahead = Vec3::new(9.0, 0.7, 0.0);
    // (The box's front, facing the driver's legs; the cab's back wall under the bench's
    // back, facing the load space; the deck's front.)
    b.quad(
        Vec3::new(box0, CAB_FLOOR, -0.815),
        Vec3::new(box0, CAB_FLOOR, 0.815),
        Vec3::new(box0, SEAT_BASE_Y, 0.815),
        Vec3::new(box0, SEAT_BASE_Y, -0.815),
        Some(-ahead),
    );
    b.quad(
        Vec3::new(box0, SEAT_BASE_Y, -0.815),
        Vec3::new(box0, SEAT_BASE_Y, 0.815),
        Vec3::new(box1, SEAT_BASE_Y, 0.815),
        Vec3::new(box1, SEAT_BASE_Y, -0.815),
        Some(up),
    );
    b.quad(
        Vec3::new(box1, FLOOR, -0.82),
        Vec3::new(box1, FLOOR, 0.82),
        Vec3::new(box1, SEAT_BASE_Y + 0.10, 0.82),
        Vec3::new(box1, SEAT_BASE_Y + 0.10, -0.82),
        Some(ahead),
    );
    b.quad(
        Vec3::new(step_x, FLOOR, -0.82),
        Vec3::new(step_x, FLOOR, 0.82),
        Vec3::new(step_x, STEP, 0.82),
        Vec3::new(step_x, STEP, -0.82),
        Some(-ahead),
    );
    b.quad(
        Vec3::new(DECK_X, STEP, -0.82),
        Vec3::new(DECK_X, STEP, 0.82),
        Vec3::new(DECK_X, DECK, 0.82),
        Vec3::new(DECK_X, DECK, -0.82),
        Some(-ahead),
    );
    // The boxes over the wheels, as faces seen from inside only (their top, their inner
    // side, their front end), kept inside the skin where it leans in to the arches' lips,
    // so that nothing of them shows from outside: the front wheels' running into the
    // bench's box, the rear wheels' under the deck.
    let arch = BusShell::ARCH + 0.03;
    for s in [-1.0f32, 1.0] {
        for (x0, x1, floor, top) in [
            (xf + arch, box0, CAB_FLOOR, 0.76f32),
            (xr + arch, xr - arch, FLOOR, 0.78),
        ] {
            let (zi, zo) = (s * 0.56, s * 0.79);
            let mid = Vec3::new(0.5 * (x0 + x1), 0.5 * (floor + top), 0.5 * (zi + zo));
            let p = |x: f32, y: f32, z: f32| Vec3::new(x, y, z);
            b.quad(
                p(x0, top, zi),
                p(x1, top, zi),
                p(x1, top, zo),
                p(x0, top, zo),
                Some(mid),
            );
            b.quad(
                p(x0, floor, zi),
                p(x1, floor, zi),
                p(x1, top, zi),
                p(x0, top, zi),
                Some(mid),
            );
            b.quad(
                p(x0, floor, zi),
                p(x0, top, zi),
                p(x0, top, zo),
                p(x0, floor, zo),
                Some(mid),
            );
        }
    }

    // ---- The sides below the windows: panels from the floors up to the panes' lower
    // edges, a darker strip along the floor. ---------------------------------------------
    let wall = |x: f32, y: f32, s: f32| {
        let p = shell.side(x, y.min(BusShell::BELT), s);
        Vec3::new(x, y, p.z - s * 0.022)
    };
    for s in [-1.0f32, 1.0] {
        for (xs, floor) in [
            (&[2.06, sc0, sc1, box1][..], CAB_FLOOR),
            (&[box1, -0.50, rw0][..], FLOOR),
        ] {
            for w in xs.windows(2) {
                // (From a little under the floor, whose edge stands off the panel.)
                for (k, h) in [floor - 0.05, floor + 0.12, py0].windows(2).enumerate() {
                    b.colour = if k == 0 {
                        [0.34, 0.34, 0.33, 1.0]
                    } else {
                        PANEL
                    };
                    lined(
                        &mut b,
                        [
                            wall(w[0], h[0], s),
                            wall(w[1], h[0], s),
                            wall(w[1], h[1], s),
                            wall(w[0], h[1], s),
                        ],
                    );
                }
            }
        }
        // A pull on each cab door.
        b.colour = BRIGHT;
        let on = |x: f32, y: f32| wall(x, y, s) - Vec3::Z * s * 0.02;
        b.prism(on(1.50, 1.02), on(1.30, 1.02), 0.007);
    }

    // ---- Above: the posts between the panes, the rails over them and the roof's edge,
    // the headlining; the screen's pillars and the rear quarters. -------------------------
    let glass = |x: f32, y: f32, s: f32| inset(shell.side(x, y, s), 0.012);
    let edge = |x: f32, s: f32| shell.roof_edge(x, s).map(|p| inset(p, 0.012));
    let mut posts = vec![(sc1, BusShell::WINDOWS[0].0)];
    for w in BusShell::WINDOWS.windows(2) {
        posts.push((w[0].1, w[1].0));
    }
    // (The last one in two: the roof's edge comes down over its rear part.)
    posts.push((BusShell::WINDOWS[3].1, -1.88));
    posts.push((-1.88, rw0));
    b.colour = INNER;
    for s in [-1.0f32, 1.0] {
        for &(x0, x1) in &posts {
            let top = |x: f32| py1.min(edge(x, s)[0].y);
            lined(
                &mut b,
                [
                    glass(x0, py0, s),
                    glass(x1, py0, s),
                    glass(x1, top(x1), s),
                    glass(x0, top(x0), s),
                ],
            );
        }
        // The screen's pillar: the corner from the cab door's glass round to the screen,
        // over the roof edge's rounding in the two steps the rails behind it take (one
        // chord across them left a three-cornered hole where the two met).
        let (e0, e1) = (edge(sc0, s), edge(sc1, s));
        let pillar_foot = glass(sc0, py0.min(e0[0].y), s);
        lined(&mut b, [pillar_foot, glass(sc1, py0, s), e1[0], e0[0]]);
        lined(&mut b, [e0[0], e1[0], e1[1], e0[1]]);
        lined(&mut b, [e0[1], e1[1], e1[2], e0[2]]);
        // Each pane's reveal: the ledge from the panel's top out to the skin, the lintel,
        // the two jambs. Under the posts and the pillar, the ledge from the panel's top to
        // the lining's foot.
        // (To 2 mm outside the skin, under the frames' faces: no slit at the pane's edge.)
        let skin = |x: f32, y: f32| inset(shell.side(x, y, s), -0.002);
        for &(x0, x1) in &BusShell::WINDOWS {
            let top = |x: f32| py1.min(edge(x, s)[0].y);
            let c = glass(0.5 * (x0 + x1), 0.5 * (py0 + py1), s);
            reveal(
                &mut b,
                [
                    wall(x0, py0, s),
                    wall(x1, py0, s),
                    skin(x1, py0),
                    skin(x0, py0),
                ],
                c,
            );
            reveal(
                &mut b,
                [
                    glass(x0, top(x0), s),
                    glass(x1, top(x1), s),
                    skin(x1, top(x1)),
                    skin(x0, top(x0)),
                ],
                c,
            );
            for x in [x0, x1] {
                reveal(
                    &mut b,
                    [
                        glass(x, py0, s),
                        glass(x, top(x), s),
                        skin(x, top(x)),
                        skin(x, py0),
                    ],
                    c,
                );
            }
        }
        for &(x0, x1) in &posts {
            let q = [
                wall(x0, py0, s),
                wall(x1, py0, s),
                glass(x1, py0, s),
                glass(x0, py0, s),
            ];
            reveal(&mut b, q, 0.5 * (q[0] + q[2]) + Vec3::Y);
        }
        let q = [
            wall(sc0, py0, s),
            wall(sc1, py0, s),
            glass(sc1, py0, s),
            pillar_foot,
        ];
        reveal(&mut b, q, 0.5 * (q[0] + q[2]) + Vec3::Y);
        // The screen's reveal on this side: along the pillar and along the header.
        let (r0, r1) = (
            shell.roof_edge(sc0, s).map(|p| inset(p, -0.002)),
            shell.roof_edge(sc1, s).map(|p| inset(p, -0.002)),
        );
        let c = shell.top(0.5 * (sc0 + sc1), s * 0.35);
        reveal(&mut b, [e0[2], e1[2], r1[2], r0[2]], c);
        reveal(
            &mut b,
            [
                e1[2],
                inset(shell.top(sc1, 0.0), 0.012),
                inset(shell.top(sc1, 0.0), -0.002),
                r1[2],
            ],
            c,
        );
    }
    // (A station at the cab door's pane, where the first post's top meets the rail.)
    let xs = [
        sc1,
        BusShell::WINDOWS[0].0,
        1.76,
        1.60,
        0.90,
        0.0,
        -0.85,
        -1.70,
        -1.88,
        rw0,
    ];
    let l0 = b.pos.len();
    for w in xs.windows(2) {
        for s in [-1.0f32, 1.0] {
            let (e0, e1) = (edge(w[0], s), edge(w[1], s));
            let rail = |x: f32, e: &[Vec3; 3]| glass(x, py1.min(e[0].y), s);
            b.colour = INNER;
            lined(&mut b, [rail(w[0], &e0), rail(w[1], &e1), e1[0], e0[0]]);
            lined(&mut b, [e0[0], e1[0], e1[1], e0[1]]);
            b.colour = LINER;
            lined(&mut b, [e0[1], e1[1], e1[2], e0[2]]);
            let mid = |x: f32| inset(shell.top(x, 0.0), 0.012);
            lined(&mut b, [e0[2], e1[2], mid(w[1]), mid(w[0])]);
        }
    }
    let l1 = b.pos.len();
    crate::vehicles::smooth_normals(&mut b, l0..l1, 50.0);
    // The split screen's centre pillar, a visor over each pane, the mirror at its top.
    b.colour = INNER;
    let (foot, head) = (shell.top(sc0, 0.0), shell.top(sc1, 0.0));
    let back = Vec3::new(-0.014, -0.004, 0.0);
    b.cuboid(
        0.5 * (foot + head) + back,
        // (A little wider than the body's own pillar outside the glass, which it hides.)
        Vec3::new(
            0.5 * (head - foot).length(),
            0.009,
            BusShell::SCREEN_PILLAR + 0.004,
        ),
        Quat::from_rotation_arc(Vec3::X, (head - foot).normalize()),
    );
    b.colour = LINER;
    for z in [-SEAT_Z, SEAT_Z] {
        b.cuboid(
            Vec3::new(sc1 - 0.075, head.y - 0.012, z),
            Vec3::new(0.055, 0.005, 0.17),
            Quat::from_rotation_z(-0.25),
        );
    }
    b.colour = BLACK;
    let mirror = Vec3::new(sc1 - 0.035, head.y - 0.085, 0.0);
    let lean = Quat::from_rotation_y(-0.25);
    b.cuboid(mirror, Vec3::new(0.008, 0.028, 0.10), lean);
    b.colour = MIRROR;
    let m = |y: f32, z: f32| mirror + lean * Vec3::new(-0.010, y, z);
    b.quad(
        m(-0.023, -0.095),
        m(-0.023, 0.095),
        m(0.023, 0.095),
        m(0.023, -0.095),
        Some(mirror + Vec3::X),
    );

    // ---- The back: the panel under the rear window from the deck up, the window's
    // sides. ----------------------------------------------------------------------------
    b.colour = INNER;
    let behind = Vec3::new(-9.0, 1.2, 0.0);
    let foot_y = shell.top(rw1, 0.0).y - 0.01;
    b.quad(
        Vec3::new(rw1 + 0.015, DECK, -0.80),
        Vec3::new(rw1 + 0.015, DECK, 0.80),
        Vec3::new(rw1 + 0.015, foot_y, 0.74),
        Vec3::new(rw1 + 0.015, foot_y, -0.74),
        Some(behind),
    );
    for s in [-1.0f32, 1.0] {
        let p = |x: f32, z: f32| inset(shell.top(x, s * z), 0.012);
        let (z0, z1) = (BusShell::REAR_PANE, shell.roof_edge(rw0, 1.0)[2].z);
        let z2 = shell.roof_edge(rw1, 1.0)[2].z;
        b.quad(p(rw0, z0), p(rw0, z1), p(rw1, z2), p(rw1, z0), Some(behind));
        // (The rear window's reveal: its side, its top, its foot from the panel's top.)
        let raw = |x: f32, z: f32| inset(shell.top(x, s * z), -0.002);
        let c = shell.top(0.5 * (rw0 + rw1), s * 0.2);
        reveal(
            &mut b,
            [p(rw0, z0), p(rw1, z0), raw(rw1, z0), raw(rw0, z0)],
            c,
        );
        reveal(
            &mut b,
            [p(rw0, 0.0), p(rw0, z0), raw(rw0, z0), raw(rw0, 0.0)],
            c,
        );
        reveal(
            &mut b,
            [
                Vec3::new(rw1 + 0.015, foot_y, 0.0),
                Vec3::new(rw1 + 0.015, foot_y, s * 0.74),
                raw(rw1, z0),
                raw(rw1, 0.0),
            ],
            c,
        );
        // (The rear corners beside it, from the side's last post round to the window.)
        let (e0, e1) = (edge(rw0, s), edge(rw1, s));
        // (Over the roof edge's rounding in its two steps, as at the screen's pillar.)
        lined(&mut b, [e0[0], e1[0], e1[1], e0[1]]);
        lined(&mut b, [e0[1], e1[1], e1[2], e0[2]]);
        lined(
            &mut b,
            [
                glass(rw0, BusShell::BELT, s),
                glass(rw1, BusShell::BELT, s),
                e1[0],
                e0[0],
            ],
        );
    }

    // ---- The front panel and the dashboard: painted metal, a shallow shelf under the
    // screen's foot rolled over to a face; a parcel shelf under it. ------------------------
    b.colour = metal;
    let dash_top = shell.top(sc0, 0.0).y - 0.015;
    // (Its top from the screen's foot, along the skin's own line there, back to the edge
    // it rolls over: no slot under the glass.)
    let mut foot: Vec<Vec3> = Vec::new();
    let on_skin = |s: f32| shell.roof_edge(sc0, s).map(|p| inset(p, -0.001));
    let (el, er) = (on_skin(-1.0), on_skin(1.0));
    foot.extend([el[0], el[1], el[2]]);
    foot.extend([-0.35f32, 0.0, 0.35].map(|z| inset(shell.top(sc0, z), -0.001)));
    foot.extend([er[2], er[1], er[0]]);
    for w in foot.windows(2) {
        let at = |p: Vec3| Vec3::new(1.90, dash_top - 0.010, p.z.clamp(-0.80, 0.80));
        let q = [w[0], w[1], at(w[1]), at(w[0])];
        reveal(&mut b, q, 0.5 * (q[0] + q[2]) + Vec3::new(-0.3, 1.0, 0.0));
    }
    let section = [
        (1.90, dash_top - 0.010),
        (1.874, dash_top - 0.032),
        (1.868, 1.07),
        (1.895, 1.04),
        (2.045, 1.035),
        (2.045, CAB_FLOOR),
    ];
    let d0 = b.pos.len();
    let hz = 0.80;
    for w in section.windows(2) {
        let (p, q) = (w[0], w[1]);
        // (Each strip faces the cabin: to the left of the way the section runs.)
        let mid = Vec3::new(0.5 * (p.0 + q.0), 0.5 * (p.1 + q.1), 0.0);
        let behind = mid - Vec3::new(q.1 - p.1, p.0 - q.0, 0.0).normalize();
        b.quad(
            Vec3::new(p.0, p.1, -hz),
            Vec3::new(p.0, p.1, hz),
            Vec3::new(q.0, q.1, hz),
            Vec3::new(q.0, q.1, -hz),
            Some(behind),
        );
    }
    let d1 = b.pos.len();
    crate::vehicles::smooth_normals(&mut b, d0..d1, 50.0);
    b.colour = [0.10, 0.10, 0.105, 1.0];
    b.quad(
        Vec3::new(1.80, 0.98, -0.78),
        Vec3::new(1.80, 0.98, 0.78),
        Vec3::new(2.045, 0.98, 0.78),
        Vec3::new(2.045, 0.98, -0.78),
        Some(up),
    );
    b.colour = BRIGHT;
    b.prism(
        Vec3::new(1.80, 0.985, -0.78),
        Vec3::new(1.80, 0.985, 0.78),
        0.006,
    );
    // On the face: three ivory knobs beside the speedometer, an ashtray in the middle, a
    // grab handle before the passengers.
    let face =
        |y: f32, z: f32| Vec3::new(1.868 + (1.874 - 1.868) * (y - 1.07) / 0.11 - 0.002, y, z);
    b.colour = IVORY;
    for z in [-0.22f32, -0.15, -0.08] {
        cylinder(&mut b, face(1.10, z), -Vec3::X, 0.016, 0.011, 6);
    }
    b.colour = BRIGHT;
    b.cuboid(
        face(1.12, 0.06) - Vec3::X * 0.002,
        Vec3::new(0.003, 0.022, 0.05),
        Quat::IDENTITY,
    );
    b.prism(
        face(1.14, 0.26) - Vec3::X * 0.035,
        face(1.14, 0.56) - Vec3::X * 0.035,
        0.007,
    );
    for z in [0.26f32, 0.56] {
        b.prism(face(1.14, z), face(1.14, z) - Vec3::X * 0.035, 0.004);
    }

    // ---- The steering column down to the floor, the pedals standing from it, the
    // handbrake's lever. ------------------------------------------------------------------
    let (hub, axis, _) = wheel_place();
    b.colour = BLACK;
    let len = (hub.y - CAB_FLOOR) / axis.y;
    // (It ends inside the wheel's boss, 0.09 m under the rim's plane: its end is not seen,
    // and lies in no plane of the boss or its button.)
    cylinder(&mut b, hub - axis * len, axis, len - 0.09, 0.020, 8);
    for (z, h) in [(-0.56f32, 0.035f32), (-0.44, 0.035), (-0.30, 0.055)] {
        b.cuboid(
            Vec3::new(1.93, 0.72 + h, z),
            Vec3::new(0.008, h, 0.030),
            Quat::from_rotation_z(-0.45),
        );
        b.prism(
            Vec3::new(1.95, CAB_FLOOR, z),
            Vec3::new(1.935, 0.72, z),
            0.006,
        );
    }
    b.colour = [0.16, 0.16, 0.17, 1.0];
    b.prism(
        Vec3::new(1.80, CAB_FLOOR, 0.10),
        Vec3::new(1.72, 0.90, 0.10),
        0.008,
    );
    b.colour = BLACK;
    b.prism(
        Vec3::new(1.72, 0.90, 0.10),
        Vec3::new(1.705, 0.98, 0.10),
        0.013,
    );
    let (pivot, _) = lever_place();
    b.cuboid(
        pivot + Vec3::Y * 0.004,
        Vec3::new(0.06, 0.005, 0.06),
        Quat::IDENTITY,
    );

    // ---- The benches: the cab's on its box, the middle one leaving the way in from the
    // side doors, the rear one ahead of the deck between the wheel boxes. ----------------
    bench(&mut b, 1.26, SEAT_BASE_Y, -0.76, 0.76, None);
    bench(&mut b, 0.10, FLOOR + 0.36, -0.78, 0.30, Some(FLOOR));
    bench(&mut b, -1.02, FLOOR + 0.36, -0.54, 0.54, Some(STEP));
    b
}

// The cabin in the drawn car (`car_view::Body::Vehicle`).

use crate::car_view::{
    BodyPart, Cabin, CabinParts, DialNeedle, DialSource, GearLeverVis, SteeringWheelVis,
};

/// The bus's cabin as drawn (`cars::CarDef::body`): the driven body, the cabin, its
/// speedometer with its needle, the steering wheel and the lever.
pub const CABIN: Cabin = Cabin {
    build: |_, colour, offset| {
        set_model_offset([offset.x, offset.y]);
        let paint = crate::vehicles::PALETTE[colour % crate::vehicles::PALETTE.len()].1;
        (
            crate::vehicles::build_driven_bus(colour),
            Some(cabin(paint)),
        )
    },
    wheel_place,
    own_materials: true,
    spawn,
};

fn spawn(p: &mut ChildSpawnerCommands, parts: CabinParts) {
    let CabinParts {
        sim,
        meshes,
        cabin_mats,
        offset,
        at,
        wheel: (wheel_c, axis, base),
        paint,
        extra,
        ..
    } = parts;
    let (Some(cabin), [glossy, dull, ..]) = (extra, cabin_mats) else {
        return;
    };
    use bevy::light::NotShadowReceiver;
    let mat = || MeshMaterial3d(glossy.clone());
    let dull = || MeshMaterial3d(dull.clone());
    let (painted, trim) = crate::city_cabin::split_trim(cabin);
    p.spawn((
        BodyPart,
        NotShadowReceiver,
        Mesh3d(meshes.add(painted.build())),
        mat(),
        at,
    ));
    p.spawn((
        BodyPart,
        NotShadowReceiver,
        Mesh3d(meshes.add(trim.build())),
        dull(),
        at,
    ));
    let dials = sim.kind.dials();
    let metal = [paint[0] * 0.92, paint[1] * 0.92, paint[2] * 0.92, 1.0];
    p.spawn((
        BodyPart,
        NotShadowReceiver,
        Mesh3d(meshes.add(instruments(dials.speedo_max, dials.speedo_major, metal).build())),
        mat(),
        at,
    ));
    p.spawn((
        BodyPart,
        NotShadowReceiver,
        SteeringWheelVis {
            centre: wheel_c + offset,
            axis,
            base,
        },
        Mesh3d(meshes.add(steering_wheel().build())),
        dull(),
        Transform::from_translation(wheel_c + offset).with_rotation(base),
    ));
    let (centre, axis, base) = speedo_place();
    p.spawn((
        BodyPart,
        NotShadowReceiver,
        DialNeedle {
            centre: centre + offset,
            axis,
            base,
            max: dials.speedo_max,
            source: DialSource::Speed,
        },
        Mesh3d(meshes.add(needle().build())),
        mat(),
        Transform::from_translation(centre + offset).with_rotation(base),
    ));
    let (pivot, base) = lever_place();
    p.spawn((
        BodyPart,
        NotShadowReceiver,
        GearLeverVis {
            pivot: pivot + offset,
            base,
            lean: Vec2::ZERO,
            gate: lever_lean,
        },
        Mesh3d(meshes.add(gear_lever().build())),
        dull(),
        Transform::from_translation(pivot + offset).with_rotation(base),
    ));
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Where the road shows first over what stands before the driver: the steepest line
    /// down from `eye` in the upright plane through it along the car that clears every
    /// part of `parts` ahead of and below the eyes; returns the distance ahead of the
    /// eyes at which that line meets level ground (the model's y = 0) [m] and the point
    /// that limits it.
    fn road_first_seen(eye: Vec3, parts: &[(&MeshBuilder, Vec3, Quat)]) -> (f32, Vec3) {
        let mut best = (f32::NEG_INFINITY, Vec3::ZERO);
        let mut see = |p: Vec3| {
            if p.x > eye.x + 0.15 && p.y < eye.y {
                let slope = (p.y - eye.y) / (p.x - eye.x);
                if slope > best.0 {
                    best = (slope, p);
                }
            }
        };
        for (m, at, rot) in parts {
            for t in m.pos.chunks(3) {
                let v: Vec<Vec3> = t.iter().map(|p| *at + *rot * Vec3::from(*p)).collect();
                for k in 0..3 {
                    let (a, b) = (v[k], v[(k + 1) % 3]);
                    if (a.z - eye.z) * (b.z - eye.z) <= 0.0 && a.z != b.z {
                        see(a + (b - a) * ((eye.z - a.z) / (b.z - a.z)));
                    }
                }
            }
        }
        (eye.y / -best.0, best.1)
    }

    /// The road is well in view from the seat: seen from the driver's eyes, straight
    /// ahead, a level road shows from 4.5 m ahead of the eyes on (3.4 m ahead of the front
    /// bumper), over the wiper lying along the screen's foot; the speedometer's housing
    /// and the steering wheel's rim stay under that line, and nothing of the body stands
    /// ahead of the screen. The saloon, measured the same way: from 7.9 m ahead of its
    /// driver's eyes. The test prints the figures.
    #[test]
    fn the_road_shows_over_the_dashboard() {
        let vm = crate::vehicles::build_driven_bus(0);
        let paint = crate::vehicles::PALETTE[0].1;
        let (cab, dial) = (cabin(paint), instruments(120.0, 20.0, paint));
        let wheel = steering_wheel();
        let (wc, _, wq) = wheel_place();
        let o = (Vec3::ZERO, Quat::IDENTITY);
        let all = [
            (&vm.body, o.0, o.1),
            (&cab, o.0, o.1),
            (&dial, o.0, o.1),
            (&wheel, wc, wq),
        ];
        let (d, p) = road_first_seen(EYE_MODEL, &all);
        let nose = vm.body.pos.iter().fold(f32::MIN, |a, q| a.max(q[0]));
        println!(
            "bus: road first seen {d:.2} m ahead of the eyes ({:.2} m ahead of the front bumper), over {p:?}",
            d - (nose - EYE_MODEL.x)
        );
        assert!((3.8..4.8).contains(&d), "{d}");
        // The limit is at the screen's foot: the wiper lying along it.
        assert!(p.x > 1.9 && (p.y - 1.23).abs() < 0.05, "{p:?}");
        // The dial and the wheel alone would let the road show nearer: the rim's top, the
        // highest of them, is under the line over the wiper.
        let (d_parts, q) = road_first_seen(EYE_MODEL, &all[2..]);
        println!("bus: the dial and the wheel alone {d_parts:.2} m, over {q:?}");
        assert!(d_parts < d - 0.10, "{d_parts} against {d}, at {q:?}");
    }

    /// The driver sits where the physics has him: the eyes over the left of the bench,
    /// within 0.10 m of over the seat node's place along the car, behind the front axle,
    /// under the roof with a head's height to spare; the wheel within reach, large and
    /// near flat, its rim's top under the eyes; the cabin's cost in triangles.
    #[test]
    fn the_driver_fits() {
        let shell = BusShell::new();
        let paint = crate::vehicles::PALETTE[0].1;
        let parts = [
            cabin(paint),
            instruments(120.0, 20.0, paint),
            steering_wheel(),
            needle(),
            gear_lever(),
        ];
        let tris: Vec<usize> = parts.iter().map(|m| m.pos.len() / 3).collect();
        println!(
            "bus cabin: {} triangles (cabin, dial, wheel, needle, lever: {tris:?})",
            tris.iter().sum::<usize>()
        );
        assert!(tris.iter().sum::<usize>() < 2500, "{tris:?}");
        assert!((EYE_MODEL.y - (SEAT_BASE_Y + EYE_OVER_SEAT)).abs() < 1e-6);
        assert!(EYE_MODEL.z < 0.0, "left-hand drive");
        let sp = crate::vehicles::spec(crate::vehicles::VehicleKind::Van);
        let axle = sp.axle_x()[0];
        assert!(
            EYE_MODEL.x < axle && EYE_MODEL.x > axle - 0.25,
            "over the front wheels"
        );
        // (The physics' seat node, 1.000 m ahead of mid-wheelbase, in the model's frame.)
        let seat = 1.000 - model_offset()[0];
        assert!(
            (EYE_MODEL.x - seat).abs() < 0.10,
            "{} against {seat}",
            EYE_MODEL.x
        );
        assert!((SEAT_Z - 0.40).abs() < 1e-6);
        let roof = shell.top(EYE_MODEL.x, EYE_MODEL.z).y;
        assert!(
            (0.20..0.36).contains(&(roof - EYE_MODEL.y)),
            "{}",
            roof - EYE_MODEL.y
        );
        let (c, axis, _) = wheel_place();
        assert!((c.z - EYE_MODEL.z).abs() < 1e-6 && axis.x < 0.0 && axis.y > 0.0);
        // (Near flat: the column within 25 degrees of upright.)
        assert!(axis.y > 25f32.to_radians().cos(), "{axis:?}");
        let reach = (c - EYE_MODEL).length();
        assert!((0.55..0.80).contains(&reach), "{reach}");
        assert!(c.y + WHEEL_R < EYE_MODEL.y - 0.08);
        // The rim clears the cushion by a thigh's thickness (0.15 m).
        let near = c.y - WHEEL_R * (1.0 - axis.y * axis.y).sqrt();
        assert!(near - (SEAT_BASE_Y + 0.095) > 0.12, "{near}");
        let (o, e) = (model_offset(), eye());
        assert!(
            (e[0] - (EYE_MODEL.x + o[0])).abs() < 1e-6
                && (e[1] - (EYE_MODEL.y + o[1])).abs() < 1e-6
        );
    }

    /// The triangles of a mesh, placed, with their colours.
    fn painted(m: &MeshBuilder, at: Vec3, rot: Quat) -> Vec<([Vec3; 3], [f32; 4])> {
        tris(m, at, rot)
            .into_iter()
            .zip(m.col.chunks(3).map(|c| c[0]))
            .collect()
    }

    /// The triangles of a mesh, placed.
    fn tris(m: &MeshBuilder, at: Vec3, rot: Quat) -> Vec<[Vec3; 3]> {
        m.pos
            .chunks(3)
            .map(|t| [0, 1, 2].map(|k| at + rot * Vec3::from(t[k])))
            .collect()
    }

    /// Where the ray from `o` along `d` meets a triangle: the distance along it, and
    /// whether the triangle faces the ray's origin (its front is seen).
    fn ray_hit(o: Vec3, d: Vec3, t: &[Vec3; 3]) -> Option<(f32, bool)> {
        let (e1, e2) = (t[1] - t[0], t[2] - t[0]);
        let p = d.cross(e2);
        let det = e1.dot(p);
        if det.abs() < 1e-12 {
            return None;
        }
        let s = o - t[0];
        let u = s.dot(p) / det;
        let q = s.cross(e1);
        let v = d.dot(q) / det;
        if u < 0.0 || v < 0.0 || u + v > 1.0 {
            return None;
        }
        let dist = e2.dot(q) / det;
        (dist > 1e-4).then_some((dist, e1.cross(e2).dot(d) < 0.0))
    }

    /// The first thing a ray from `o` meets among triangles seen from their front only:
    /// its distance, or None.
    fn first_hit(o: Vec3, d: Vec3, one_sided: &[[Vec3; 3]]) -> Option<f32> {
        one_sided
            .iter()
            .filter_map(|t| ray_hit(o, d, t))
            .filter(|h| h.1)
            .map(|h| h.0)
            .min_by(|a, b| a.total_cmp(b))
    }

    /// The cockpit camera's picture of a point of the model's frame in a 1600 x 900
    /// window [px]: `camera.rs` puts the camera at the eyes, looking along the car pitched
    /// 0.08 rad down, 75 degrees high.
    fn px(p: Vec3) -> Vec2 {
        let d = Quat::from_rotation_z(0.08) * (p - EYE_MODEL);
        let f = 450.0 / 37.5f32.to_radians().tan();
        Vec2::new(800.0 + f * d.z / d.x, 450.0 - f * d.y / d.x)
    }

    /// The HUD's panels along the bottom of a 1600 x 900 window (left, top, right) [px]:
    /// the two dials, the pedals and the steering bar, the g-g box with the wheel loads.
    /// Measured on a picture of the game at that size; they reach the window's foot.
    const HUD: [(f32, f32, f32); 3] = [
        (16.0, 684.0, 406.0),
        (680.0, 736.0, 920.0),
        (1179.0, 716.0, 1585.0),
    ];

    /// The speedometer is read from the seat with the HUD on (the owner's note: the dial
    /// was half behind the wheel's hub and the HUD's pedal panel). Seen from the eyes
    /// through the cockpit camera at 1600 x 900: the whole dial, housing and all, stands
    /// in the picture clear of the HUD's panels; with the wheel straight nothing is
    /// between the eyes and any point of it (the wheel's rim passes over it, the spokes
    /// and the boss under it, the lever beside it); the rim and the boss stay off it at
    /// every angle of the wheel, and a spoke crosses it only with the wheel turned well
    /// away from straight. The test prints the figures.
    #[test]
    fn the_dial_shows() {
        use std::f32::consts::TAU;
        let paint = crate::vehicles::PALETTE[0].1;
        let cab = tris(&cabin(paint), Vec3::ZERO, Quat::IDENTITY);
        let (lp, lq) = lever_place();
        let lever = tris(&gear_lever(), lp, lq);
        let (wc, axis, wq) = wheel_place();
        // Points all over the dial: its centre, rings out to the housing's edge.
        let outer = DIAL_R + DIAL_RING;
        let mut pts = vec![on_panel(0.0, 0.0, 0.002)];
        for r in [0.35, 0.7, 1.0] {
            for k in 0..24 {
                let a = k as f32 / 24.0 * TAU;
                pts.push(on_panel(outer * r * a.sin(), outer * r * a.cos(), 0.002));
            }
        }
        let edge: Vec<Vec2> = pts[pts.len() - 24..].iter().map(|p| px(*p)).collect();
        let (top, foot) = edge
            .iter()
            .fold((f32::MAX, f32::MIN), |a, p| (a.0.min(p.y), a.1.max(p.y)));
        let (left, right) = edge
            .iter()
            .fold((f32::MAX, f32::MIN), |a, p| (a.0.min(p.x), a.1.max(p.x)));
        println!("bus dial in the picture: x {left:.0} to {right:.0}, y {top:.0} to {foot:.0} px");
        assert!(left > 0.0 && right < 1600.0 && top > 0.0 && foot < 900.0);
        for (x0, y0, x1) in HUD {
            let gap = if right < x0 {
                x0 - right
            } else if left > x1 {
                left - x1
            } else {
                y0 - foot
            };
            println!("  off the HUD panel at x {x0:.0} to {x1:.0}: {gap:.0} px");
            assert!(gap >= 8.0, "{gap}");
        }
        // The wheel straight: nothing before any point of the dial.
        let hidden = |parts: &[&[[Vec3; 3]]], p: Vec3| {
            let d = p - EYE_MODEL;
            let (len, d) = (d.length(), d.normalize());
            parts
                .iter()
                .any(|m| first_hit(EYE_MODEL, d, m).is_some_and(|t| t < len - 0.004))
        };
        let wheel_at = |turn: f32| {
            tris(
                &steering_wheel(),
                wc,
                Quat::from_axis_angle(axis, turn) * wq,
            )
        };
        let straight = wheel_at(0.0);
        for p in &pts {
            assert!(
                !hidden(&[&cab, &lever, &straight], *p),
                "{p:?} {:?}",
                px(*p)
            );
        }
        // The rim's inner edge over the dial, in the picture.
        let rim_top = px(wc + wq * Vec3::Y * (WHEEL_R - 2.0 * WHEEL_RIM));
        println!(
            "  the rim's inner edge {:.0} px over the dial's top ({:.0} px)",
            top - rim_top.y,
            rim_top.y
        );
        assert!(top - rim_top.y >= 8.0);
        // Turned: the rim and the boss never, a spoke only well away from straight.
        let (mut first, mut steps) = (f32::MAX, 0);
        for k in -180..=180 {
            let turn = (k as f32 * 3.0).to_radians();
            let w = wheel_at(turn);
            let rim_and_boss: Vec<[Vec3; 3]> = w
                .iter()
                .filter(|t| {
                    let r = t
                        .iter()
                        .map(|p| (*p - wc - axis * (*p - wc).dot(axis)).length())
                        .fold(f32::MAX, f32::min);
                    r > WHEEL_R - 2.5 * WHEEL_RIM
                        || t.iter()
                            .all(|p| (*p - wc - axis * (*p - wc).dot(axis)).length() < 0.05)
                })
                .copied()
                .collect();
            for p in &pts {
                assert!(!hidden(&[&rim_and_boss], *p), "turn {k}: {p:?}");
            }
            if pts.iter().any(|p| hidden(&[&w], *p)) {
                first = first.min(turn.abs().to_degrees());
                steps += 1;
            }
        }
        println!(
            "  a spoke crosses the dial from {first:.0} deg of wheel on ({steps} of 361 positions over 3 turns)"
        );
        assert!(first >= 40.0, "{first}");
    }

    /// The cabin is closed (the owner's note: the outside showed between the screen's
    /// corner pillar and the roof). The shell and the glass are one-sided, so from inside
    /// only this cabin's faces stand between the driver and the outside. From the eyes in
    /// every direction (2 degree steps), the first thing drawn in the way is a face of the
    /// cabin seen from its front, or a pane; never a face of the body's own (its
    /// underside's boxes would stand in the cabin), never nothing. Then the same from a
    /// second point, the head moved 0.10 m towards the middle and 0.05 m forward, for
    /// what only shows off the line, and from a passenger's eyes on the middle bench.
    #[test]
    fn the_cabin_is_closed() {
        let vm = crate::vehicles::build_driven_bus(0);
        let paint = crate::vehicles::PALETTE[0].1;
        let o = (Vec3::ZERO, Quat::IDENTITY);
        let mut cab = tris(&cabin(paint), o.0, o.1);
        cab.extend(tris(&instruments(120.0, 20.0, paint), o.0, o.1));
        let (body, glass) = (tris(&vm.body, o.0, o.1), tris(&vm.glass, o.0, o.1));
        let eyes = [
            EYE_MODEL,
            EYE_MODEL + Vec3::new(0.05, 0.0, 0.10),
            Vec3::new(-0.25, 1.50, 0.0),
        ];
        let mut all = 0;
        for eye in eyes {
            let mut open = Vec::new();
            let mut n = 0;
            for pitch in -44..=44 {
                for yaw in -90..90 {
                    let (p, y) = (
                        (pitch as f32 * 2.0).to_radians(),
                        // (A little off the car's middle plane, where faces meet edge to edge.)
                        (yaw as f32 * 2.0 + 0.37).to_radians(),
                    );
                    let d = Vec3::new(p.cos() * y.cos(), p.sin(), p.cos() * y.sin());
                    n += 1;
                    let near = |m: &[[Vec3; 3]], fronts: bool| {
                        m.iter()
                            .filter_map(|t| ray_hit(eye, d, t))
                            .filter(|h| h.1 || !fronts)
                            .map(|h| h.0)
                            .min_by(|a, b| a.total_cmp(b))
                            .unwrap_or(f32::MAX)
                    };
                    // (What is drawn: the cabin's and the body's faces from their fronts,
                    // the panes from both sides.)
                    let (lined, pane, skin) =
                        (near(&cab, true), near(&glass, false), near(&body, true));
                    if lined.min(pane) > skin || lined.min(pane) == f32::MAX {
                        let back = near(&body, false);
                        open.push((pitch * 2, yaw * 2, eye + d * skin.min(back).min(9.0)));
                    }
                }
            }
            println!(
                "bus cabin from {eye:?}: open in {} of {n} directions",
                open.len()
            );
            for (p, y, at) in open.iter().take(400) {
                println!("  pitch {p} yaw {y}: {:.2} {:.2} {:.2}", at.x, at.y, at.z);
            }
            all += open.len();
        }
        assert_eq!(all, 0);
    }

    /// Nothing flickers (the owner's note: the wheel's boss did, the column's end lying in
    /// the plane of its button). Two faces of different colours that look the same way,
    /// lie over each other and are less than 1.5 mm apart fight for the same pixels:
    /// there is no such pair among the cabin's parts as they stand (cabin, dial, needle,
    /// wheel, lever), and none between the driven body's own faces or its glass. (Faces
    /// of one colour may share a plane, as the strips of a pane's rubber do where they
    /// meet: nothing shows.) The pairs are printed.
    #[test]
    fn nothing_flickers() {
        let vm = crate::vehicles::build_driven_bus(0);
        let paint = crate::vehicles::PALETTE[0].1;
        let o = (Vec3::ZERO, Quat::IDENTITY);
        let (wc, _, wq) = wheel_place();
        let (lp, lq) = lever_place();
        let (dc, _, dq) = speedo_place();
        let mut inside = painted(&cabin(paint), o.0, o.1);
        inside.extend(painted(&instruments(120.0, 20.0, paint), o.0, o.1));
        inside.extend(painted(&needle(), dc, dq));
        inside.extend(painted(&steering_wheel(), wc, wq));
        inside.extend(painted(&gear_lever(), lp, lq));
        let mut outside = painted(&vm.body, o.0, o.1);
        outside.extend(painted(&vm.glass, o.0, o.1));
        for (name, m) in [("cabin", &inside), ("body", &outside)] {
            let found = fighting(m, 0.0015);
            println!("bus {name}: {} pairs of faces fighting", found.len());
            for (a, b, gap) in found.iter().take(40) {
                println!("  {gap:.5} m apart: {a:?} and {b:?}");
            }
            assert!(found.is_empty(), "{name}");
        }
    }

    /// The pairs of triangles of `m` of different colours that face the same way within
    /// 2.5 degrees, lie less
    /// than `gap` apart and overlap by more than 2 mm seen square on: (a corner of each,
    /// how far apart).
    fn fighting(m: &[([Vec3; 3], [f32; 4])], gap: f32) -> Vec<(Vec3, Vec3, f32)> {
        let cols: Vec<[f32; 4]> = m.iter().map(|t| t.1).collect();
        let m: Vec<[Vec3; 3]> = m.iter().map(|t| t.0).collect();
        let info: Vec<(Vec3, Vec3, f32)> = m
            .iter()
            .map(|t| {
                let n = (t[1] - t[0]).cross(t[2] - t[0]);
                let c = (t[0] + t[1] + t[2]) / 3.0;
                let r = t.iter().map(|p| (*p - c).length()).fold(0.0, f32::max);
                (
                    n.normalize_or_zero(),
                    c,
                    if n.length() < 1e-9 { -1.0 } else { r },
                )
            })
            .collect();
        let mut found = Vec::new();
        for i in 0..m.len() {
            let (n, c, r) = info[i];
            if r < 0.0 {
                continue;
            }
            // (An axis pair in the triangle's plane.)
            let u = (m[i][1] - m[i][0]).normalize();
            let v = n.cross(u);
            let flat = |p: Vec3| Vec2::new((p - c).dot(u), (p - c).dot(v));
            let a = m[i].map(flat);
            for j in i + 1..m.len() {
                let (n2, c2, r2) = info[j];
                if r2 < 0.0 || cols[i] == cols[j] || n.dot(n2) < 0.999 || (c - c2).length() > r + r2
                {
                    continue;
                }
                let off = m[j].map(|p| (p - c).dot(n));
                let far = off.iter().fold(0.0f32, |a, d| a.max(d.abs()));
                if far >= gap {
                    continue;
                }
                let b = m[j].map(flat);
                if overlap(&a, &b) > 0.002 {
                    found.push((m[i][0], m[j][0], far));
                }
            }
        }
        found
    }

    /// How deep two triangles in a plane overlap [m]: the least, over the directions
    /// square to their edges, of how far their shadows on that direction overlap
    /// (negative or zero: apart or only touching).
    fn overlap(a: &[Vec2; 3], b: &[Vec2; 3]) -> f32 {
        let mut least = f32::MAX;
        for t in [a, b] {
            for k in 0..3 {
                let e = t[(k + 1) % 3] - t[k];
                let axis = Vec2::new(-e.y, e.x).normalize_or_zero();
                if axis == Vec2::ZERO {
                    continue;
                }
                let span = |t: &[Vec2; 3]| {
                    t.iter().fold((f32::MAX, f32::MIN), |s, p| {
                        (s.0.min(p.dot(axis)), s.1.max(p.dot(axis)))
                    })
                };
                let (sa, sb) = (span(a), span(b));
                least = least.min(sa.1.min(sb.1) - sa.0.max(sb.0));
            }
        }
        least
    }

    /// The dial reads on its scale: 0 at the lower left, full scale at the lower right,
    /// clockwise, its face towards the driver; the lever leans the right way in each of
    /// the four gears and in reverse.
    #[test]
    fn dial_and_lever() {
        assert!((dial_angle(0.0, 120.0) + 135f32.to_radians()).abs() < 1e-5);
        assert!((dial_angle(120.0, 120.0) - 135f32.to_radians()).abs() < 1e-5);
        assert!(dial_angle(60.0, 120.0).abs() < 1e-5);
        let (f1, s1) = lever_lean(1);
        let (f2, s2) = lever_lean(2);
        let (f3, s3) = lever_lean(3);
        let (f4, s4) = lever_lean(4);
        assert!(f1 > 0.0 && f2 < 0.0 && f3 > 0.0 && f4 < 0.0);
        assert!(s1 < 0.0 && s2 < 0.0 && s3 > 0.0 && s4 > 0.0);
        assert_eq!(lever_lean(0), (0.0, 0.0));
        let (fr, sr) = lever_lean(-1);
        assert!(fr < 0.0 && sr < s2);
        let (c, n, _) = speedo_place();
        assert!(n.dot((EYE_MODEL - c).normalize()) > 0.98);
        // The lever's knob within the driver's reach, right of the wheel.
        let (pivot, base) = lever_place();
        let knob = pivot + base * Vec3::Y * LEVER_LEN;
        assert!(
            knob.z > wheel_place().0.z + WHEEL_R && (knob - EYE_MODEL).length() < 0.95,
            "{knob:?}"
        );
    }
}

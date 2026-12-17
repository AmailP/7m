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
//! the wheel's rim and the speedometer's housing lie under that line.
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

/// The column's rise from level [deg] (a steep column: the wheel lies 22 degrees from
/// flat), the rim's outer radius and its half thickness [m]: a thin-rimmed 430 mm wheel
/// (estimates: no figure was found for the wheel or the column's angle; the turns lock to
/// lock are the physics').
const COLUMN_DEG: f32 = 68.0;
pub const WHEEL_R: f32 = 0.215;
const WHEEL_RIM: f32 = 0.011;

/// A frame for a part turning about `axis` (unit): its X along the axis, its Y the nearest
/// to `up` square to it, its Z to the driver's left when the axis points at the driver.
fn frame(axis: Vec3, up: Vec3) -> Quat {
    let up = (up - axis * up.dot(axis)).normalize();
    Quat::from_mat3(&Mat3::from_cols(axis, up, axis.cross(up)))
}

/// The steering wheel's place: the centre of its rim, the column's axis (towards the
/// driver: up and a little back) and the wheel's frame at rest (X along the axis, +Y up
/// the rim, which here is forwards). 0.56 m ahead of the eyes and 0.42 m under them.
pub fn wheel_place() -> (Vec3, Vec3, Quat) {
    let a = COLUMN_DEG.to_radians();
    let axis = Vec3::new(-a.cos(), a.sin(), 0.0);
    (Vec3::new(1.58, 1.20, -SEAT_Z), axis, frame(axis, Vec3::Y))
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

/// The radius of the speedometer's face [m].
const DIAL_R: f32 = 0.056;

/// The speedometer's plane in its housing on the dashboard: its centre, facing the
/// driver's eyes.
fn panel_frame() -> (Vec3, Quat) {
    let c = Vec3::new(1.862, 1.135, -SEAT_Z);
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
    (on_panel(0.0, 0.0, 0.003), f * Vec3::X, f)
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
        Vec3::new(x, 0.049, 0.0011),
        Vec3::new(x, 0.049, -0.0011),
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
    cylinder(&mut b, c - n * 0.075, n, 0.075, DIAL_R + 0.008, 14);
    let at = |r: f32, ang: f32, lift: f32| on_panel(-r * ang.sin(), r * ang.cos(), lift);
    for k in 0..20 {
        let (a0, a1) = (k as f32 / 20.0 * TAU, (k + 1) as f32 / 20.0 * TAU);
        b.colour = BRIGHT;
        b.quad(
            at(DIAL_R, a0, 0.0008),
            at(DIAL_R, a1, 0.0008),
            at(DIAL_R + 0.005, a1, 0.0008),
            at(DIAL_R + 0.005, a0, 0.0008),
            Some(behind),
        );
        b.colour = FACE;
        b.tri(
            on_panel(0.0, 0.0, 0.0012),
            at(DIAL_R, a0, 0.0012),
            at(DIAL_R, a1, 0.0012),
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
        let (p, q) = (at(DIAL_R * r0, ang, 0.002), at(DIAL_R * 0.95, ang, 0.002));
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
        Vec3::new(0.042, 0.27, hz),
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
    // A facing-in quad.
    let lined = |b: &mut MeshBuilder, q: [Vec3; 4]| {
        let mid = 0.25 * (q[0] + q[1] + q[2] + q[3]);
        let out = mid + (mid - Vec3::new(mid.x, 1.15, 0.0)) * 3.0;
        b.quad(q[0], q[1], q[2], q[3], Some(out));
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
    // The cab's bench stands on a box over the front wheels, from the cab's back wall.
    let (box0, box1) = (1.25f32, 0.84f32);

    // ---- Floors: the cab's, the box under its bench, the load floor, the deck over the
    // engine; the boxes over the wheels. -------------------------------------------------
    b.colour = MAT;
    b.quad(
        Vec3::new(2.04, CAB_FLOOR, -0.80),
        Vec3::new(2.04, CAB_FLOOR, 0.80),
        Vec3::new(box0, CAB_FLOOR, 0.80),
        Vec3::new(box0, CAB_FLOOR, -0.80),
        Some(up),
    );
    b.quad(
        Vec3::new(box1, FLOOR, -0.82),
        Vec3::new(box1, FLOOR, 0.82),
        Vec3::new(DECK_X, FLOOR, 0.82),
        Vec3::new(DECK_X, FLOOR, -0.82),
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
        Vec3::new(box0, CAB_FLOOR, -0.80),
        Vec3::new(box0, CAB_FLOOR, 0.80),
        Vec3::new(box0, SEAT_BASE_Y, 0.80),
        Vec3::new(box0, SEAT_BASE_Y, -0.80),
        Some(-ahead),
    );
    b.quad(
        Vec3::new(box1, FLOOR, -0.82),
        Vec3::new(box1, FLOOR, 0.82),
        Vec3::new(box1, SEAT_BASE_Y + 0.10, 0.82),
        Vec3::new(box1, SEAT_BASE_Y + 0.10, -0.82),
        Some(ahead),
    );
    b.quad(
        Vec3::new(DECK_X, FLOOR, -0.82),
        Vec3::new(DECK_X, FLOOR, 0.82),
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
            (&[sc0, sc1, box1][..], CAB_FLOOR),
            (&[box1, -0.50, rw0][..], FLOOR),
        ] {
            for w in xs.windows(2) {
                for (k, h) in [floor, floor + 0.12, py0].windows(2).enumerate() {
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
    posts.push((BusShell::WINDOWS[3].1, rw0));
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
        // The screen's pillar: the corner from the cab door's glass round to the screen.
        let (e0, e1) = (edge(sc0, s), edge(sc1, s));
        lined(
            &mut b,
            [
                glass(sc0, py0.min(e0[0].y), s),
                glass(sc1, py0, s),
                e1[0],
                e0[0],
            ],
        );
        lined(&mut b, [e0[0], e1[0], e1[2], e0[2]]);
    }
    let xs = [sc1, 1.76, 1.60, 0.90, 0.0, -0.85, -1.70, -1.88, rw0];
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
        Vec3::new(0.5 * (head - foot).length(), 0.009, BusShell::SCREEN_PILLAR),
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
    let m = |y: f32, z: f32| mirror + lean * Vec3::new(-0.0095, y, z);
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
        // (The rear corners beside it, from the side's last post round to the window.)
        let (e0, e1) = (edge(rw0, s), edge(rw1, s));
        lined(&mut b, [e0[0], e1[0], e1[2], e0[2]]);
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
    let section = [
        (sc0 + 0.02, dash_top),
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
        b.prism(face(1.14, z), face(1.14, z) - Vec3::X * 0.035, 0.006);
    }

    // ---- The steering column down to the floor, the pedals standing from it, the
    // handbrake's lever. ------------------------------------------------------------------
    let (hub, axis, _) = wheel_place();
    b.colour = BLACK;
    let len = (hub.y - CAB_FLOOR) / axis.y;
    cylinder(&mut b, hub - axis * len, axis, len - 0.03, 0.020, 8);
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
    bench(&mut b, box0 + 0.01, SEAT_BASE_Y, -0.76, 0.76, None);
    bench(&mut b, 0.10, FLOOR + 0.36, -0.78, 0.30, Some(FLOOR));
    bench(&mut b, -1.02, FLOOR + 0.36, -0.54, 0.54, Some(FLOOR));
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
        // The dial and the wheel alone would let the road show nearer.
        let (d_parts, q) = road_first_seen(EYE_MODEL, &all[2..]);
        println!("bus: the dial and the wheel alone {d_parts:.2} m, over {q:?}");
        assert!(d_parts < d - 0.5, "{d_parts} against {d}, at {q:?}");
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

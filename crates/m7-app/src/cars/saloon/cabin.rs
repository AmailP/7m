//! The saloon's cabin, built in code against its shell (`vehicles::SaloonShell`): what the
//! driver sees from the left-hand seat and what shows through the glass from outside. An
//! original design in the manner of family saloons of the mid 1970s; no lettering, no
//! badges, no figures on the dials.
//!
//! The shell is one-sided, so everything seen from inside is drawn here, facing in: the
//! door linings up to their padded tops, the pillars, the screen's header with the visors
//! and the mirror, the headlining, the floor with the propeller shaft's tunnel, the rear
//! bench and the shelf behind it. The dashboard is wide and flat, a black padded top no
//! higher than the screen's foot, a wood-toned strip across its face; in front of the
//! driver a hooded binnacle with four plain dials: the speedometer and the rev counter,
//! whose needles follow the sim, and between them the fuel and temperature gauges, which
//! do not (the sim has no fuel level and no coolant: the first stands at full, as the
//! physics' kerb mass has it, the second at the middle). A thin-rimmed two-spoke steering
//! wheel on a slim column, a floor gear lever on the tunnel, the handbrake between the
//! seats.
//!
//! The road over the dashboard: the binnacle's hood and the wheel's rim lie under the line
//! from the driver's eyes over the bonnet's front edge, and the dashboard's top under the
//! line over the screen's foot, so nothing in the cabin hides road that the bonnet does
//! not (`tests::the_road_shows_over_the_dashboard`).
//!
//! All in the model's frame (ground, footprint centre; X forward, Y up, Z right). The
//! moving parts (steering wheel, the two needles, gear lever) are meshes of their own in
//! their own frames, placed by `car_view`.

use crate::meshes::{ball, cylinder, MeshBuilder};
use crate::vehicles::SaloonShell;
use bevy::prelude::*;

const BLACK: [f32; 4] = [0.04, 0.04, 0.045, 1.0];
const CARPET: [f32; 4] = [0.085, 0.06, 0.045, 1.0];
/// The trim's colour: a saddle-tan vinyl (seats, door linings).
const TAN: [f32; 4] = [0.50, 0.33, 0.19, 1.0];
const TAN_DARK: [f32; 4] = [0.36, 0.23, 0.13, 1.0];
const WOOD: [f32; 4] = [0.34, 0.19, 0.09, 1.0];
const LINER: [f32; 4] = [0.84, 0.81, 0.73, 1.0];
const BRIGHT: [f32; 4] = [0.86, 0.87, 0.90, 1.0];
/// The steering wheel's spokes: brushed metal.
const SPOKE: [f32; 4] = [0.62, 0.63, 0.65, 1.0];
/// The pillars' and the rails' trim: a shade under the headlining's.
const TRIM: [f32; 4] = [0.60, 0.56, 0.47, 1.0];
/// The parcel shelf and the dashboard's lower panel.
const GREY: [f32; 4] = [0.15, 0.15, 0.16, 1.0];
const FACE: [f32; 4] = [0.02, 0.02, 0.025, 1.0];
const MARK: [f32; 4] = [0.92, 0.92, 0.88, 1.0];
const RED: [f32; 4] = [0.85, 0.08, 0.06, 1.0];
const NEEDLE: [f32; 4] = [1.0, 0.42, 0.05, 1.0];
const MIRROR: [f32; 4] = [0.55, 0.62, 0.70, 1.0];

/// The front seats' centres off the centre line [m]; the driver's is the left one.
pub const SEAT_Z: f32 = 0.37;

/// The floor's top [m] in the model's frame (the body's underside is 0.14 m off the
/// ground; the floor pan, its ribs and the carpet over it: estimate).
const FLOOR_Y: f32 = 0.20;

/// The driver's seat base (the cushion's frame on its runners) in the model's frame [m]
/// and the seated eye height over it, as the cup hatchback's cabin derives it: an average
/// man sits with his hip point about 0.10 m over the seat's base and his eyes about 0.65 m
/// over that. A family saloon's seat stands higher off its floor than a race seat: 0.16 m
/// (estimate: no seating drawing was used).
pub const SEAT_BASE_Y: f32 = 0.36;
pub const EYE_OVER_SEAT: f32 = 0.75;

/// The driver's eyes in the model's frame: over the left seat, 0.41 m behind the screen's
/// top edge and 0.22 m under the roof's skin (the head's top, some 0.12 m over the eyes,
/// clears the headlining by about 0.07 m).
pub const EYE_MODEL: Vec3 = Vec3::new(-0.08, SEAT_BASE_Y + EYE_OVER_SEAT, -SEAT_Z);

/// The model's frame (ground, footprint centre) in the chassis frame, forward and up [m]:
/// the body's wheel centres (0.295 m high, 0.085 m ahead of the footprint's centre) on the
/// physics model's as they stand when the car is drawn (`car_view` works it out at spawn
/// from the physics' wheel poses and stores it here: the ride height is the physics').
/// Before the first spawn: the car at rest on its tyres.
static MODEL_OFFSET: std::sync::Mutex<[f32; 2]> = std::sync::Mutex::new([-0.085, -0.021]);

pub fn set_model_offset(o: [f32; 2]) {
    *MODEL_OFFSET.lock().unwrap() = o;
}

pub fn model_offset() -> [f32; 2] {
    *MODEL_OFFSET.lock().unwrap()
}

/// The driver's eyes in the chassis frame (`cars::CarCamera::eye`): they stay where they
/// are in the drawn body, however the body sits on the physics' wheels.
pub fn eye() -> [f32; 3] {
    let o = model_offset();
    [EYE_MODEL.x + o[0], EYE_MODEL.y + o[1], EYE_MODEL.z]
}

/// The column's rise from level [deg], the rim's outer radius and its half thickness [m]:
/// a thin-rimmed 400 mm wheel, the size unassisted steering of four turns lock to lock
/// was given (estimate: no figure was found for the wheel; the turns are the physics').
const COLUMN_DEG: f32 = 24.0;
pub const WHEEL_R: f32 = 0.20;
const WHEEL_RIM: f32 = 0.0105;

/// A frame for a part turning about `axis` (unit): its X along the axis, its Y the nearest
/// to `up` square to it, its Z to the driver's left when the axis points at the driver.
fn frame(axis: Vec3, up: Vec3) -> Quat {
    let up = (up - axis * up.dot(axis)).normalize();
    Quat::from_mat3(&Mat3::from_cols(axis, up, axis.cross(up)))
}

/// The steering wheel's place: the centre of its rim, the column's axis (towards the
/// driver: back and up) and the wheel's frame at rest (X along the axis, +Y up the rim).
/// 0.46 m ahead of the eyes and 0.29 m under them; the rim's top (1.00 m) lies under the
/// sight line over the bonnet's front edge.
pub fn wheel_place() -> (Vec3, Vec3, Quat) {
    let a = COLUMN_DEG.to_radians();
    let axis = Vec3::new(-a.cos(), a.sin(), 0.0);
    (Vec3::new(0.38, 0.822, -SEAT_Z), axis, frame(axis, Vec3::Y))
}

/// The thin two-spoke wheel in its own frame: a black rim, two flat spokes to three and
/// nine o'clock drooping a little, dished forward to a broad padded boss.
pub fn steering_wheel() -> MeshBuilder {
    use std::f32::consts::TAU;
    let mut b = MeshBuilder::new();
    b.colour = BLACK;
    let (n, m) = (32usize, 6usize);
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
    // Spokes: flat bars from the boss out to the rim, 10 degrees under level.
    // (Brushed bright metal: they read against the dark dashboard behind them.)
    let dish = 0.045;
    b.colour = SPOKE;
    for s in [-1.0f32, 1.0] {
        let a = 10f32.to_radians();
        let out = Vec3::new(0.0, -a.sin(), s * a.cos());
        let across = Vec3::new(0.0, a.cos(), s * a.sin());
        let (p, q) = (out * 0.05 - Vec3::X * dish, out * (rc - 0.003));
        let (wp, wq, t) = (across * 0.026, across * 0.015, Vec3::X * 0.005);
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
    // The padded boss, broad and low, and the hub behind it.
    b.colour = BLACK;
    b.cuboid(
        Vec3::new(-dish + 0.012, -0.008, 0.0),
        Vec3::new(0.016, 0.036, 0.075),
        Quat::IDENTITY,
    );
    cylinder(&mut b, Vec3::X * -(dish + 0.05), Vec3::X, 0.05, 0.030, 10);
    b
}

/// The dials' scale: 0 to full scale over 270 degrees clockwise, 0 at the lower left
/// (the law `car_view` turns both needles by, `car_view::dial_angle`).
pub fn dial_angle(value: f32, max: f32) -> f32 {
    crate::car_view::dial_angle(value, max)
}

/// The radius of the two large dials' faces and of the two small gauges' [m].
const DIAL_R: f32 = 0.052;
const GAUGE_R: f32 = 0.020;

/// The instrument panel's plane under the hood: its centre, facing the driver's eyes.
fn panel_frame() -> (Vec3, Quat) {
    let c = Vec3::new(0.515, 0.898, -SEAT_Z);
    let n = (EYE_MODEL - c).normalize();
    (c, frame(n, Vec3::Y))
}

/// A point of the panel: `left` and `up` from its centre [m], `lift` off its face.
fn on_panel(left: f32, up: f32, lift: f32) -> Vec3 {
    let (c, f) = panel_frame();
    c + f * Vec3::new(lift, up, left)
}

/// The speedometer's place (the left dial): the centre of its face, the face's normal
/// (towards the driver) and the needle's frame pointing straight up the face.
pub fn speedo_place() -> (Vec3, Vec3, Quat) {
    let (_, f) = panel_frame();
    (on_panel(0.075, 0.0, 0.003), f * Vec3::X, f)
}

/// The rev counter's place (the right dial), as `speedo_place`.
pub fn rev_place() -> (Vec3, Vec3, Quat) {
    let (_, f) = panel_frame();
    (on_panel(-0.075, 0.0, 0.003), f * Vec3::X, f)
}

/// A dial's needle in its own frame: pivoting about X at the origin, pointing up +Y, a
/// little off the face.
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

/// The instruments under the hood, for a speedometer to `speedo_max` km/h numbered every
/// `speedo_major` and a rev counter to `rev_max` rpm with its red sector from `red`: the
/// black panel, the two large faces with plain marks (a long one at every numbered step,
/// a short one between; no figures), and between them the two small gauges with their
/// fixed needles (fuel above: full; temperature below: the middle).
pub fn instruments(speedo_max: f32, speedo_major: f32, rev_max: f32, red: f32) -> MeshBuilder {
    use std::f32::consts::TAU;
    let mut b = MeshBuilder::new();
    let (c, f) = panel_frame();
    let n = f * Vec3::X;
    let behind = c - n;
    b.colour = BLACK;
    b.quad(
        on_panel(0.150, -0.060, 0.0),
        on_panel(-0.150, -0.060, 0.0),
        on_panel(-0.150, 0.058, 0.0),
        on_panel(0.150, 0.058, 0.0),
        Some(behind),
    );
    // A point of a dial centred `left`, `up` on the panel: `r` out at `ang` clockwise
    // from straight up as the driver sees it.
    let at = |left: f32, up: f32, r: f32, ang: f32, lift: f32| {
        on_panel(left - r * ang.sin(), up + r * ang.cos(), lift)
    };
    let disc = |b: &mut MeshBuilder, left: f32, up: f32, r: f32, ring: f32| {
        for k in 0..20 {
            let (a0, a1) = (k as f32 / 20.0 * TAU, (k + 1) as f32 / 20.0 * TAU);
            b.colour = BRIGHT;
            b.quad(
                at(left, up, r, a0, 0.0008),
                at(left, up, r, a1, 0.0008),
                at(left, up, r + ring, a1, 0.0008),
                at(left, up, r + ring, a0, 0.0008),
                Some(behind),
            );
            b.colour = FACE;
            b.tri(
                on_panel(left, up, 0.0012),
                at(left, up, r, a0, 0.0012),
                at(left, up, r, a1, 0.0012),
                Some(behind),
            );
        }
    };
    let tick = |b: &mut MeshBuilder, left: f32, up: f32, ang: f32, r0: f32, r1: f32, w: f32| {
        let (p, q) = (at(left, up, r0, ang, 0.002), at(left, up, r1, ang, 0.002));
        let side = (f * Vec3::new(0.0, ang.sin(), ang.cos())) * w;
        b.quad(p - side, q - side, q + side, p + side, Some(behind));
    };
    // The two large dials.
    for (left, max, major, red) in [
        (0.075f32, speedo_max, speedo_major, f32::INFINITY),
        (-0.075, rev_max, 1000.0, red),
    ] {
        disc(&mut b, left, 0.0, DIAL_R, 0.003);
        let steps = (2.0 * max / major).round() as usize;
        for k in 0..=steps {
            let v = k as f32 * major / 2.0;
            let long = k % 2 == 0;
            b.colour = if v >= red { RED } else { MARK };
            let (r0, w) = if long { (0.74, 0.0026) } else { (0.84, 0.0015) };
            tick(
                &mut b,
                left,
                0.0,
                dial_angle(v, max),
                DIAL_R * r0,
                DIAL_R * 0.95,
                w,
            );
        }
        if red.is_finite() {
            b.colour = RED;
            let (a0, a1) = (dial_angle(red, max), dial_angle(max, max));
            for k in 0..6 {
                let (u, v) = (
                    a0 + (a1 - a0) * k as f32 / 6.0,
                    a0 + (a1 - a0) * (k + 1) as f32 / 6.0,
                );
                b.quad(
                    at(left, 0.0, DIAL_R * 0.95, u, 0.0022),
                    at(left, 0.0, DIAL_R * 0.95, v, 0.0022),
                    at(left, 0.0, DIAL_R, v, 0.0022),
                    at(left, 0.0, DIAL_R, u, 0.0022),
                    Some(behind),
                );
            }
        }
    }
    // The two small gauges, one over the other between them: a quarter-circle scale
    // across the top with three marks, the needle fixed.
    for (up, value) in [(0.027f32, 1.0f32), (-0.027, 0.5)] {
        disc(&mut b, 0.0, up, GAUGE_R, 0.002);
        let ang = |k: f32| (90.0 * (k - 0.5)).to_radians();
        b.colour = MARK;
        for k in [0.0f32, 0.5, 1.0] {
            tick(
                &mut b,
                0.0,
                up - 0.006,
                ang(k),
                GAUGE_R * 0.80,
                GAUGE_R * 1.15,
                0.0014,
            );
        }
        b.colour = NEEDLE;
        tick(
            &mut b,
            0.0,
            up - 0.006,
            ang(value),
            0.0,
            GAUGE_R * 1.05,
            0.0011,
        );
    }
    b
}

/// How the gear lever leans in `gear`: (forwards, to the right) [rad] from where it stands
/// in neutral. A four-speed H: first and second on the driver's side, third and fourth
/// beside them, the odd gears forwards; reverse out beyond fourth, back.
pub fn lever_lean(gear: i32) -> (f32, f32) {
    let (fore, side) = (9f32.to_radians(), 6f32.to_radians());
    match gear {
        1 => (fore, -side),
        2 => (-fore, -side),
        3 => (fore, side),
        4 => (-fore, side),
        g if g < 0 => (-fore, 2.4 * side),
        _ => (0.0, 0.0),
    }
}

/// The gear lever's pivot on the tunnel and its frame in neutral: +Y up the lever (leaning
/// back towards the driver), X forwards, Z right.
pub fn lever_place() -> (Vec3, Quat) {
    (
        Vec3::new(0.26, 0.335, 0.0),
        Quat::from_rotation_z(14f32.to_radians()),
    )
}

/// The lever's length [m].
const LEVER_LEN: f32 = 0.27;

/// The gear lever in its own frame: from the pivot at the origin up +Y, a black gaiter, a
/// thin bright rod and a round black knob.
pub fn gear_lever() -> MeshBuilder {
    let mut b = MeshBuilder::new();
    b.colour = BLACK;
    cylinder(&mut b, Vec3::ZERO, Vec3::Y, 0.03, 0.036, 8);
    cylinder(&mut b, Vec3::Y * 0.03, Vec3::Y, 0.03, 0.024, 8);
    cylinder(&mut b, Vec3::Y * 0.06, Vec3::Y, 0.025, 0.013, 8);
    b.colour = BRIGHT;
    cylinder(&mut b, Vec3::ZERO, Vec3::Y, LEVER_LEN, 0.006, 6);
    b.colour = BLACK;
    ball(&mut b, Vec3::Y * LEVER_LEN, 0.021, Vec3::ONE);
    b
}

/// A point of the shell moved in towards the cabin's middle by `d`.
fn inset(p: Vec3, d: f32) -> Vec3 {
    let c = Vec3::new(p.x, 0.80, 0.0);
    p + (c - p).normalize_or_zero() * d
}

/// One front seat at lateral `z`: a cushion, a back and a head restraint, pleated in a
/// darker shade.
fn seat(b: &mut MeshBuilder, z: f32) {
    b.colour = TAN;
    b.cuboid(
        Vec3::new(0.03, SEAT_BASE_Y + 0.04, z),
        Vec3::new(0.25, 0.05, 0.24),
        Quat::from_rotation_z(0.10),
    );
    let back = Quat::from_rotation_z(0.33);
    b.cuboid(
        Vec3::new(-0.315, 0.70, z),
        Vec3::new(0.05, 0.30, 0.235),
        back,
    );
    b.cuboid(
        Vec3::new(-0.43, 1.085, z),
        Vec3::new(0.04, 0.085, 0.13),
        back,
    );
    // The seat's frame down to the floor.
    b.colour = BLACK;
    b.cuboid(
        Vec3::new(0.02, 0.5 * (FLOOR_Y + SEAT_BASE_Y), z),
        Vec3::new(0.20, 0.5 * (SEAT_BASE_Y - FLOOR_Y), 0.20),
        Quat::IDENTITY,
    );
    // Pleats across the cushion and the back.
    b.colour = TAN_DARK;
    for k in 0..4 {
        let u = -0.12 + 0.09 * k as f32;
        b.prism(
            Vec3::new(0.03 + u, SEAT_BASE_Y + 0.092 + 0.10 * u, z - 0.20),
            Vec3::new(0.03 + u, SEAT_BASE_Y + 0.092 + 0.10 * u, z + 0.20),
            0.004,
        );
        let h = 0.52 + 0.10 * k as f32;
        let x = -0.315 + 0.052 - (h - 0.70) * 0.33;
        b.prism(Vec3::new(x, h, z - 0.20), Vec3::new(x, h, z + 0.20), 0.004);
    }
}

/// The cabin (see the module's notes).
pub fn cabin() -> MeshBuilder {
    let shell = SaloonShell::new();
    let mut b = MeshBuilder::new();
    // A facing-in quad.
    let lined = |b: &mut MeshBuilder, q: [Vec3; 4]| {
        let mid = 0.25 * (q[0] + q[1] + q[2] + q[3]);
        let out = mid + (mid - Vec3::new(mid.x, 0.80, 0.0)) * 3.0;
        b.quad(q[0], q[1], q[2], q[3], Some(out));
    };
    let sill = SaloonShell::SILL;
    let (bp0, bp1) = SaloonShell::B_PILLAR;
    let (sc0, sc1) = SaloonShell::SCREEN;
    let (rw0, rw1) = SaloonShell::REAR_WINDOW;

    // ---- Floor, the propeller shaft's tunnel, the toe board. -------------------------
    b.colour = CARPET;
    let up = Vec3::new(0.0, -5.0, 0.0);
    b.quad(
        Vec3::new(0.95, FLOOR_Y, -0.78),
        Vec3::new(0.95, FLOOR_Y, 0.78),
        Vec3::new(-0.90, FLOOR_Y, 0.78),
        Vec3::new(-0.90, FLOOR_Y, -0.78),
        Some(up),
    );
    b.cuboid(
        Vec3::new(0.02, FLOOR_Y + 0.06, 0.0),
        Vec3::new(0.93, 0.06, 0.085),
        Quat::IDENTITY,
    );
    let ahead = Vec3::new(4.0, 0.5, 0.0);
    b.quad(
        Vec3::new(0.95, FLOOR_Y, -0.78),
        Vec3::new(0.95, FLOOR_Y, 0.78),
        Vec3::new(0.86, 0.70, 0.78),
        Vec3::new(0.86, 0.70, -0.78),
        Some(ahead),
    );
    // Pedals: clutch, brake, accelerator.
    b.colour = BLACK;
    for (z, h) in [(-0.47f32, 0.024f32), (-0.37, 0.024), (-0.27, 0.045)] {
        b.cuboid(
            Vec3::new(0.80, 0.34 + h, z),
            Vec3::new(0.007, h, 0.028),
            Quat::from_rotation_z(-0.4),
        );
        b.prism(Vec3::new(0.81, 0.36, z), Vec3::new(0.90, 0.50, z), 0.006);
    }

    // ---- The door linings below the sills: tan vinyl, a darker kick strip along the
    // floor, a black padded top under the glass; an armrest, a winder and a pull on each
    // front door. ------------------------------------------------------------------------
    let wall = |x: f32, y: f32, s: f32| {
        let p = shell.side(x, y.min(sill - 0.002), s);
        Vec3::new(x, y, p.z - s * 0.028)
    };
    // (To the rear arch's front edge: nothing of the cabin stands in the arch.)
    let xs = [0.86f32, 0.45, bp0, bp1, -0.50, -0.86];
    let ys = [FLOOR_Y, 0.30, 0.72, 0.835, sill];
    for s in [-1.0f32, 1.0] {
        for w in xs.windows(2) {
            for (k, h) in ys.windows(2).enumerate() {
                b.colour = [TAN_DARK, TAN, TAN, BLACK][k];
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
        let on = |x: f32, y: f32, d: f32| wall(x, y, s) - Vec3::Z * s * d;
        for (x0, x1) in [(0.36f32, bp0 - 0.04), (bp1 - 0.12, -0.60)] {
            b.colour = TAN_DARK;
            b.prism(on(x0, 0.60, 0.022), on(x1, 0.60, 0.022), 0.022);
            b.colour = BRIGHT;
            let boss = on(x0 + 0.12, 0.50, 0.0);
            cylinder(&mut b, boss, -Vec3::Z * s, 0.018, 0.013, 8);
            b.prism(
                boss - Vec3::Z * s * 0.016,
                boss - Vec3::Z * s * 0.016 + Vec3::new(0.05, -0.04, 0.0),
                0.005,
            );
            b.prism(
                on(x0 - 0.02, 0.69, 0.012),
                on(x0 - 0.10, 0.69, 0.012),
                0.006,
            );
        }
    }

    // ---- Above the sills: the screen pillars, the centre pillars, the rear quarters,
    // the rails over the doors, in a trim a shade under the headlining's pale vinyl. ------
    b.colour = TRIM;
    // (Beside the screen and the rear window the glass comes round to the pillar; over
    // the doors the rail runs up to the roof panel.)
    let edge = |x: f32, s: f32| {
        let [a, c, d] = shell.roof_edge(x, s);
        let glazed = x > sc1 + 1e-3 || x < rw0 - 1e-3;
        (inset(a, 0.012), inset(if glazed { c } else { d }, 0.012))
    };
    let glass = |x: f32, y: f32, s: f32| inset(shell.side(x, y, s), 0.012);
    for s in [-1.0f32, 1.0] {
        // Screen pillars and the rails: the strip between the side glass's top and the
        // screen's side or the roof panel.
        for w in [
            sc0, 0.69, 0.58, 0.455, sc1, 0.0, bp0, bp1, -0.50, rw0, -0.95, -1.14, rw1,
        ]
        .windows(2)
        {
            let ((a0, c0), (a1, c1)) = (edge(w[0], s), edge(w[1], s));
            lined(&mut b, [a0, a1, c1, c0]);
        }
        // Centre pillar.
        let (t0, t1) = (edge(bp0, s).0, edge(bp1, s).0);
        lined(&mut b, [glass(bp0, sill, s), glass(bp1, sill, s), t1, t0]);
        // Rear quarter, from the rear door's glass back along the rear window.
        for w in [rw0, -0.95, -1.14, rw1].windows(2) {
            lined(
                &mut b,
                [
                    glass(w[0], sill, s),
                    glass(w[1], sill, s),
                    edge(w[1], s).0,
                    edge(w[0], s).0,
                ],
            );
        }
    }
    // The headlining from the screen's header to the rear window's top.
    b.colour = LINER;
    let l0 = b.pos.len();
    for w in [sc1, 0.0, -0.40, rw0].windows(2) {
        for (z0, z1) in [(-1.0f32, 0.0f32), (0.0, 1.0)] {
            let p = |x: f32, z: f32| {
                let e = shell.roof_edge(x, 1.0)[2];
                inset(shell.top(x, z * e.z), 0.012)
            };
            lined(&mut b, [p(w[0], z0), p(w[0], z1), p(w[1], z1), p(w[1], z0)]);
        }
    }
    let l1 = b.pos.len();
    crate::vehicles::smooth_normals(&mut b, l0..l1, 60.0);
    // The screen's header, two visors folded up against it, the mirror on its stalk.
    // (The header a thin rail right under the roof's edge, in the pillars' trim.)
    let header = shell.top(sc1, 0.0).y - 0.02;
    b.colour = TRIM;
    b.prism(
        Vec3::new(sc1 + 0.01, header + 0.002, -0.60),
        Vec3::new(sc1 + 0.01, header + 0.002, 0.60),
        0.011,
    );
    b.colour = LINER;
    // (In the headlining's pale vinyl: the cockpit view's top band, behind the HUD's
    // status line, stays light.)
    for z in [-SEAT_Z, SEAT_Z] {
        b.cuboid(
            Vec3::new(sc1 - 0.07, header + 0.004, z),
            Vec3::new(0.060, 0.005, 0.16),
            Quat::from_rotation_z(-0.04),
        );
    }
    b.colour = BLACK;
    let mirror = Vec3::new(sc1 + 0.035, header - 0.075, 0.0);
    b.prism(Vec3::new(sc1 + 0.03, header - 0.01, 0.0), mirror, 0.006);
    let lean = Quat::from_rotation_y(-0.30);
    b.cuboid(mirror, Vec3::new(0.008, 0.03, 0.11), lean);
    b.colour = MIRROR;
    let m = |y: f32, z: f32| mirror + lean * Vec3::new(-0.0095, y, z);
    b.quad(
        m(-0.025, -0.105),
        m(-0.025, 0.105),
        m(0.025, 0.105),
        m(0.025, -0.105),
        Some(mirror + Vec3::X),
    );

    // ---- The rear: the bench, its back, the shelf under the rear window. --------------
    // (The cushion ends at the arches' front edge; the back, between the arches, is as
    // wide as the space between the wheel wells, with the trim's panels over the arches
    // beside it.)
    b.colour = TAN;
    b.cuboid(
        Vec3::new(-0.66, SEAT_BASE_Y + 0.03, 0.0),
        Vec3::new(0.20, 0.07, 0.74),
        Quat::from_rotation_z(0.08),
    );
    b.cuboid(
        Vec3::new(-0.935, 0.70, 0.0),
        Vec3::new(0.05, 0.28, 0.59),
        Quat::from_rotation_z(0.30),
    );
    b.colour = TAN_DARK;
    for k in 0..4 {
        let h = 0.52 + 0.10 * k as f32;
        let x = -0.935 + 0.052 - (h - 0.70) * 0.30;
        b.prism(Vec3::new(x, h, -0.55), Vec3::new(x, h, 0.55), 0.004);
    }
    b.colour = TRIM;
    for s in [-1.0f32, 1.0] {
        lined(
            &mut b,
            [
                Vec3::new(-0.86, 0.66, s * 0.60),
                Vec3::new(-0.86, 0.66, s * 0.80),
                Vec3::new(-1.02, 0.93, s * 0.78),
                Vec3::new(-1.02, 0.93, s * 0.60),
            ],
        );
    }
    b.colour = BLACK;
    b.cuboid(
        Vec3::new(-0.66, 0.5 * (FLOOR_Y + SEAT_BASE_Y) - 0.01, 0.0),
        Vec3::new(0.20, 0.5 * (SEAT_BASE_Y - FLOOR_Y), 0.76),
        Quat::IDENTITY,
    );
    b.colour = GREY;
    b.quad(
        Vec3::new(-0.99, 0.935, -0.74),
        Vec3::new(-0.99, 0.935, 0.74),
        Vec3::new(rw1, 0.925, 0.70),
        Vec3::new(rw1, 0.925, -0.70),
        Some(Vec3::new(-1.1, -5.0, 0.0)),
    );

    // ---- The front seats, the handbrake between them, the lever's surround. -----------
    for z in [-SEAT_Z, SEAT_Z] {
        seat(&mut b, z);
    }
    b.colour = BLACK;
    b.prism(
        Vec3::new(-0.20, FLOOR_Y + 0.13, 0.0),
        Vec3::new(0.02, FLOOR_Y + 0.21, 0.0),
        0.012,
    );
    let (pivot, _) = lever_place();
    b.cuboid(
        pivot - Vec3::Y * 0.006,
        Vec3::new(0.06, 0.008, 0.06),
        Quat::IDENTITY,
    );

    // ---- The dashboard: wide and flat, its black padded top level with the screen's
    // foot and rolled over at the back; the face below it with a wood-toned strip; a
    // shelf under it on the passenger's side. -------------------------------------------
    let foot = |z: f32| shell.top(sc0, z).y;
    // The section at lateral z: from the screen's foot back over the top, down the face
    // and under.
    let section = |z: f32| -> [Vec3; 7] {
        let top = foot(z.abs().min(0.62)) - 0.006;
        [
            (sc0 + 0.01, top),
            (0.56, top - 0.006),
            (0.525, top - 0.020),
            (0.515, top - 0.050),
            (0.520, 0.775),
            (0.528, 0.725),
            (0.560, 0.690),
        ]
        .map(|(x, y)| Vec3::new(x, y, z))
    };
    let zs = [-0.775f32, -0.62, -0.37, -0.12, 0.12, 0.37, 0.62, 0.775];
    let secs: Vec<[Vec3; 7]> = zs.iter().map(|&z| section(z)).collect();
    let inside = Vec3::new(0.70, 0.78, 0.0);
    let d0 = b.pos.len();
    for w in secs.windows(2) {
        for i in 0..6 {
            b.colour = if i == 4 { WOOD } else { BLACK };
            let mid = 0.25 * (w[0][i] + w[0][i + 1] + w[1][i] + w[1][i + 1]);
            b.quad(
                w[0][i],
                w[0][i + 1],
                w[1][i + 1],
                w[1][i],
                Some(Vec3::new(inside.x, inside.y, mid.z)),
            );
        }
    }
    let d1 = b.pos.len();
    crate::vehicles::smooth_normals(&mut b, d0..d1, 40.0);
    b.colour = BLACK;
    b.quad(
        Vec3::new(0.560, 0.690, -0.775),
        Vec3::new(0.560, 0.690, 0.775),
        Vec3::new(0.86, 0.70, 0.775),
        Vec3::new(0.86, 0.70, -0.775),
        Some(Vec3::new(0.7, 5.0, 0.0)),
    );
    // On the face: a round vent at each end, heater slides and two knobs in the middle,
    // the glove box's lid (its edge and a bright catch) before the passenger.
    let face =
        |y: f32, z: f32| Vec3::new(0.520 + (0.528 - 0.520) * (0.775 - y) / 0.05 - 0.002, y, z);
    let toward = -Vec3::X;
    for z in [-0.70f32, 0.70] {
        b.colour = [0.10, 0.10, 0.105, 1.0];
        cylinder(
            &mut b,
            face(0.82, z) + Vec3::X * 0.004,
            toward,
            0.008,
            0.032,
            10,
        );
    }
    // (The middle panel they sit on: a plain grey plate with a bright edge, a blank radio
    // plate below it with its two knobs.)
    b.colour = GREY;
    let plate = |b: &mut MeshBuilder, y0: f32, y1: f32, z0: f32, z1: f32, lift: f32| {
        let l = Vec3::X * -lift;
        b.quad(
            face(y0, z0) + l,
            face(y0, z1) + l,
            face(y1, z1) + l,
            face(y1, z0) + l,
            Some(Vec3::new(-1.0, 0.75, 0.0)),
        );
    };
    plate(&mut b, 0.728, 0.778, -0.19, 0.21, 0.0015);
    plate(&mut b, 0.694, 0.722, -0.10, 0.12, 0.0015);
    b.colour = BRIGHT;
    for (y, z0, z1) in [(0.7795f32, -0.19f32, 0.21f32), (0.7265, -0.19, 0.21)] {
        b.prism(face(y, z0), face(y, z1), 0.002);
    }
    for z in [-0.085f32, 0.105] {
        cylinder(&mut b, face(0.708, z), toward, 0.012, 0.008, 6);
    }
    for (y, z0, z1) in [(0.765f32, -0.08f32, 0.10f32), (0.740, -0.08, 0.10)] {
        b.prism(face(y, z0), face(y, z1), 0.003);
    }
    b.colour = BLACK;
    for z in [-0.05f32, 0.05] {
        cylinder(&mut b, face(0.752, z + 0.035), toward, 0.012, 0.007, 6);
    }
    for z in [-0.14f32, 0.16] {
        cylinder(&mut b, face(0.752, z), toward, 0.014, 0.012, 8);
    }
    b.colour = TAN_DARK;
    for (a, c) in [
        ((0.77f32, 0.24f32), (0.77f32, 0.64f32)),
        ((0.730, 0.24), (0.730, 0.64)),
        ((0.77, 0.24), (0.730, 0.24)),
        ((0.77, 0.64), (0.730, 0.64)),
    ] {
        b.prism(face(a.0, a.1), face(c.0, c.1), 0.0025);
    }
    b.colour = BRIGHT;
    cylinder(&mut b, face(0.765, 0.44), toward, 0.006, 0.008, 6);

    // ---- The binnacle: a black hood over the instrument panel, open towards the
    // driver; the panel itself is `instruments`. ------------------------------------------
    b.colour = BLACK;
    let (hl, hu) = (0.158f32, 0.062f32);
    // Its rim (a little behind the panel, towards the driver) and where it meets the
    // dashboard's top ahead.
    let rim = [
        on_panel(hl, -0.060, 0.035),
        on_panel(hl, hu, 0.050),
        on_panel(-hl, hu, 0.050),
        on_panel(-hl, -0.060, 0.035),
    ];
    let base_y = foot(SEAT_Z) - 0.008;
    let fore = [
        Vec3::new(0.56, base_y - 0.03, -SEAT_Z - hl),
        Vec3::new(0.70, base_y, -SEAT_Z - hl + 0.02),
        Vec3::new(0.70, base_y, -SEAT_Z + hl - 0.02),
        Vec3::new(0.56, base_y - 0.03, -SEAT_Z + hl),
    ];
    let core = Vec3::new(0.56, 0.90, -SEAT_Z);
    for k in 0..3 {
        // (Outside and inside: the hood is seen from both.)
        b.quad(rim[k], rim[k + 1], fore[k + 1], fore[k], Some(core));
        b.quad(
            rim[k],
            rim[k + 1],
            fore[k + 1],
            fore[k],
            Some(core + (0.5 * (rim[k] + rim[k + 1]) - core) * 4.0),
        );
    }

    // ---- The steering column with its shroud and two stalks. ---------------------------
    let (hub, axis, wf) = wheel_place();
    b.colour = BLACK;
    cylinder(&mut b, hub - axis * 0.42, axis, 0.36, 0.022, 8);
    cylinder(&mut b, hub - axis * 0.16, axis, 0.10, 0.036, 8);
    b.colour = [0.10, 0.10, 0.105, 1.0];
    let left = wf * Vec3::Z;
    for s in [-1.0f32, 1.0] {
        let root = hub - axis * 0.10;
        b.prism(
            root + left * s * 0.03,
            root + left * s * 0.135 + axis * 0.02,
            0.006,
        );
    }
    b
}

// The cabin in the drawn car (`car_view::Body::Vehicle`).

use crate::car_view::{
    BodyPart, Cabin, CabinParts, DialNeedle, DialSource, GearLeverVis, SteeringWheelVis,
};

/// The saloon's cabin as drawn (`cars::CarDef::body`): the driven four-door body, the
/// cabin, its instruments with the two needles, the steering wheel and the lever.
pub const CABIN: Cabin = Cabin {
    build: |_, colour, offset| {
        set_model_offset([offset.x, offset.y]);
        (crate::vehicles::build_driven_saloon(colour), Some(cabin()))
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
    p.spawn((
        BodyPart,
        NotShadowReceiver,
        Mesh3d(
            meshes.add(
                instruments(
                    dials.speedo_max,
                    dials.speedo_major,
                    dials.tacho_max,
                    dials.redline,
                )
                .build(),
            ),
        ),
        dull(),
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
    let (centre, axis, base) = rev_place();
    p.spawn((
        BodyPart,
        NotShadowReceiver,
        DialNeedle {
            centre: centre + offset,
            axis,
            base,
            max: dials.tacho_max,
            source: DialSource::Revs,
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
        mat(),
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

    /// The road is well in view over the dashboard and the bonnet: seen from the driver's
    /// eyes, straight ahead, it shows from 7.9 m ahead of the eyes on (5.7 m ahead of the
    /// front bumper), and what hides the nearer road is the bonnet's front edge, not the
    /// dashboard, the binnacle or the steering wheel, which all stay under that line (the
    /// cabin alone would show the road from 5.7 m ahead of the eyes, over the wheel's
    /// rim). The cup hatchback for comparison (its accepted cabin, not changed here): from
    /// 5.8 m ahead of its driver's eyes. The test prints the figures.
    #[test]
    fn the_road_shows_over_the_dashboard() {
        let vm = crate::vehicles::build_driven_saloon(0);
        let (cab, dials) = (cabin(), instruments(200.0, 20.0, 7000.0, 5700.0));
        let wheel = steering_wheel();
        let (wc, _, wq) = wheel_place();
        let o = (Vec3::ZERO, Quat::IDENTITY);
        let all = [
            (&vm.body, o.0, o.1),
            (&cab, o.0, o.1),
            (&dials, o.0, o.1),
            (&wheel, wc, wq),
        ];
        let (d, p) = road_first_seen(EYE_MODEL, &all);
        println!("saloon: road first seen {d:.2} m ahead of the eyes, over {p:?}");
        assert!((7.0..9.0).contains(&d), "{d}");
        // The limit is the bonnet's front, 2 m ahead of the eyes, not something in the cabin.
        assert!(p.x > 1.9, "{p:?}");
        // Everything in the cabin stays under that line, with room: alone it would let
        // the road show at least 1.5 m nearer.
        let (d_cabin, q) = road_first_seen(EYE_MODEL, &all[1..]);
        println!("saloon: the cabin alone {d_cabin:.2} m, over {q:?}");
        assert!(d_cabin < d - 1.5, "{d_cabin} against {d}, at {q:?}");
        // The cup hatchback, measured the same way.
        use crate::cup_cabin as cup;
        let off = cup::model_offset();
        let (cvm, ccab) = (cup::CABIN.build)(
            crate::vehicles::VehicleKind::CupHatchback,
            0,
            Vec3::new(off[0], off[1], 0.0),
        );
        let ccab = ccab.unwrap();
        let (pod, cw) = (cup::pod(8000.0, 7000.0), cup::steering_wheel());
        let (cc, _, cq) = cup::wheel_place();
        let call = [
            (&cvm.body, o.0, o.1),
            (&ccab, o.0, o.1),
            (&pod, o.0, o.1),
            (&cw, cc, cq),
        ];
        let (dc, pc) = road_first_seen(cup::EYE_MODEL, &call);
        println!("cup hatchback: road first seen {dc:.2} m ahead of the eyes, over {pc:?}");
        assert!((3.0..9.0).contains(&dc), "{dc}");
    }

    /// The driver sits where the physics' dimensions leave room: the eyes over the left
    /// seat, under the roof with a head's height to spare, behind the screen; the wheel
    /// within reach in front of the chest and its rim's top under the eyes.
    #[test]
    fn the_driver_fits() {
        let shell = SaloonShell::new();
        // (What the cabin costs to draw, beside the body's 1412 triangles.)
        let parts = [
            cabin(),
            instruments(200.0, 20.0, 7000.0, 5700.0),
            steering_wheel(),
            needle(),
            needle(),
            gear_lever(),
        ];
        let tris: Vec<usize> = parts.iter().map(|m| m.pos.len() / 3).collect();
        println!(
            "saloon cabin: {} triangles (cabin, dials, wheel, two needles, lever: {tris:?})",
            tris.iter().sum::<usize>()
        );
        assert!(tris.iter().sum::<usize>() < 4500, "{tris:?}");
        assert!((EYE_MODEL.y - (SEAT_BASE_Y + EYE_OVER_SEAT)).abs() < 1e-6);
        assert!(EYE_MODEL.z < 0.0, "left-hand drive");
        let roof = shell.top(EYE_MODEL.x, EYE_MODEL.z).y;
        assert!(
            (0.17..0.30).contains(&(roof - EYE_MODEL.y)),
            "{}",
            roof - EYE_MODEL.y
        );
        let (c, axis, _) = wheel_place();
        assert!((c.z - EYE_MODEL.z).abs() < 1e-6 && axis.x < 0.0 && axis.y > 0.0);
        let reach = (c - EYE_MODEL).length();
        assert!((0.45..0.65).contains(&reach), "{reach}");
        assert!(c.y + WHEEL_R < EYE_MODEL.y - 0.08);
        // The chassis-frame eye follows the model's offset.
        let (o, e) = (model_offset(), eye());
        assert!(
            (e[0] - (EYE_MODEL.x + o[0])).abs() < 1e-6
                && (e[1] - (EYE_MODEL.y + o[1])).abs() < 1e-6
        );
    }

    /// The dials read on their scales: 0 at the lower left, full scale at the lower
    /// right, clockwise; the lever leans the right way in each of the four gears.
    #[test]
    fn dials_and_lever() {
        assert!((dial_angle(0.0, 200.0) + 135f32.to_radians()).abs() < 1e-5);
        assert!((dial_angle(200.0, 200.0) - 135f32.to_radians()).abs() < 1e-5);
        assert!(dial_angle(100.0, 200.0).abs() < 1e-5);
        assert!(dial_angle(260.0, 200.0) <= 136f32.to_radians());
        let (f1, s1) = lever_lean(1);
        let (f2, s2) = lever_lean(2);
        let (f3, s3) = lever_lean(3);
        let (f4, s4) = lever_lean(4);
        assert!(f1 > 0.0 && f2 < 0.0 && f3 > 0.0 && f4 < 0.0);
        assert!(s1 < 0.0 && s2 < 0.0 && s3 > 0.0 && s4 > 0.0);
        assert_eq!(lever_lean(0), (0.0, 0.0));
        assert!(lever_lean(-1).1 > s4);
        // The two needles sit on their faces, facing the driver.
        for (c, n, _) in [speedo_place(), rev_place()] {
            assert!(n.dot((EYE_MODEL - c).normalize()) > 0.98);
        }
    }
}

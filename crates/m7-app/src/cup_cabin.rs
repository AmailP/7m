//! The cup hatchback's cockpit, the parts the prop's bare cabin (`vehicles::cup_hatchback`)
//! does not have or cannot move: a small deep-dish race wheel that turns with the steering,
//! an instrument pod on the dashboard in front of the driver with one large rev counter
//! whose needle follows the engine and a row of shift lights over it, and a tall gear
//! lever on the tunnel that goes where the gearbox is. The floor, the door inners, the
//! seat, the dashboard and the cage are the prop's (`vehicles::build_driven_cup` takes them
//! out of the body into a cabin part painted in the livery's main colour).
//!
//! All in the model's frame (ground, footprint centre; X forward, Y up, Z right). The
//! moving parts are meshes of their own in their own frames, placed by `car_view`.

use crate::meshes::{ball, cylinder, MeshBuilder};
use bevy::prelude::*;

const SUEDE: [f32; 4] = [0.05, 0.05, 0.055, 1.0];
const ANODISED: [f32; 4] = [0.30, 0.31, 0.33, 1.0];
const MARKER: [f32; 4] = [0.95, 0.75, 0.10, 1.0];
const POD: [f32; 4] = [0.07, 0.07, 0.075, 1.0];
const FACE: [f32; 4] = [0.03, 0.03, 0.035, 1.0];
const MARK: [f32; 4] = [0.92, 0.92, 0.90, 1.0];
const RED: [f32; 4] = [0.85, 0.08, 0.06, 1.0];
const NEEDLE: [f32; 4] = [1.0, 0.45, 0.05, 1.0];
const LAMP_OFF: [f32; 4] = [0.10, 0.10, 0.11, 1.0];

/// The driver's seat off the centre line [m] (the prop's bucket seat, on the left).
pub const SEAT_Z: f32 = 0.36;

/// The model's frame (ground, footprint centre) in the chassis frame, forward and up [m]:
/// the prop's wheel centres (0.25 m high) on the physics model's as they stand when the
/// car is drawn (`car_view` works it out at spawn, from the physics' wheel poses, and
/// stores it here: it follows the tyres fitted and the physics' ride height). Before the
/// first spawn: the slicks' at rest.
static MODEL_OFFSET: std::sync::Mutex<[f32; 2]> = std::sync::Mutex::new([0.079, -0.006]);

pub fn set_model_offset(o: [f32; 2]) {
    *MODEL_OFFSET.lock().unwrap() = o;
}

pub fn model_offset() -> [f32; 2] {
    *MODEL_OFFSET.lock().unwrap()
}

/// The race seat's base (the bottom of the bucket, on its floor mounts) in the model's
/// frame [m] and the seated eye height over it: an average man sits with his eyes about
/// 0.75 m over the seat's base (hip point some 0.10 m up, back reclined about 20 deg).
pub const SEAT_BASE_Y: f32 = 0.33;
pub const EYE_OVER_SEAT: f32 = 0.75;

/// The driver's eyes in the model's frame: over the race seat (`SEAT_BASE_Y` +
/// `EYE_OVER_SEAT`), back between the B pillars; the helmet's top (about 0.14 m over the
/// eyes) clears the roof skin (1.29 m there) by 0.07 m and passes under the cage's roof
/// hoop just behind. 0.5 m behind the steering wheel's centre.
pub const EYE_MODEL: Vec3 = Vec3::new(-0.21, SEAT_BASE_Y + EYE_OVER_SEAT, -SEAT_Z);

/// The same in the chassis frame (`cars::CarCamera::eye`): the eyes stay where they are in
/// the drawn body, however the body sits on the physics' wheels.
pub fn eye() -> [f32; 3] {
    let o = model_offset();
    [EYE_MODEL.x + o[0], EYE_MODEL.y + o[1], EYE_MODEL.z]
}

/// The column's rise from level [deg], the rim's outer radius (a 330 mm wheel, the usual
/// 320-350 mm of a race wheel), its half thickness and how far the spokes dish forward of
/// the rim [m].
const COLUMN_DEG: f32 = 18.0;
pub const WHEEL_R: f32 = 0.165;
const WHEEL_RIM: f32 = 0.014;
const DISH: f32 = 0.075;

/// A frame for a part turning about `axis` (unit): its X along the axis, its Y the nearest
/// to `up` square to it.
fn frame(axis: Vec3, up: Vec3) -> Quat {
    let up = (up - axis * up.dot(axis)).normalize();
    Quat::from_mat3(&Mat3::from_cols(axis, up, axis.cross(up)))
}

/// The steering wheel's place: the centre of its rim, the column's axis (towards the
/// driver: back and up) and the wheel's frame at rest (X along the axis, +Y up the rim).
/// Lower than the prop's fixed wheel (`vehicles::CUP_WHEEL_HUB`) and a little nearer the
/// driver: a race seat's wheel sits low, the rim's top (0.96 m) under the sight line from
/// the eyes over the scuttle to the road (12 deg down), so the road shows over it and the
/// rev counter through its upper half.
pub fn wheel_place() -> (Vec3, Vec3, Quat) {
    let a = COLUMN_DEG.to_radians();
    let axis = Vec3::new(-a.cos(), a.sin(), 0.0);
    (Vec3::new(0.29, 0.80, -SEAT_Z), axis, frame(axis, Vec3::Y))
}

/// The small deep-dish wheel in its own frame: a thick round suede rim, three flat
/// anodised spokes (to three, six and nine o'clock) dished forward to a hub with a
/// quick-release boss, a yellow marker at twelve o'clock.
pub fn steering_wheel() -> MeshBuilder {
    use std::f32::consts::TAU;
    let mut b = MeshBuilder::new();
    b.colour = SUEDE;
    let (n, m) = (24usize, 6usize);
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
            b.quad(ring(k, j), ring(k + 1, j), ring(k + 1, j + 1), ring(k, j + 1), Some(mid));
        }
    }
    let v1 = b.pos.len();
    crate::vehicles::smooth_normals(&mut b, v0..v1, 70.0);
    // The marker: a short yellow band over the rim's top.
    b.colour = MARKER;
    for j in 0..m {
        let (a, c) = (ring(0, j), ring(0, j + 1));
        let lift = |p: Vec3| p * 1.004 + Vec3::Z * 0.012;
        let drop = |p: Vec3| p * 1.004 - Vec3::Z * 0.012;
        b.quad(drop(a), lift(a), lift(c), drop(c), Some(Vec3::ZERO));
    }
    // Spokes: flat bars from the hub, dished forward, out to the rim.
    b.colour = ANODISED;
    for deg in [0.0f32, 180.0, 270.0] {
        // (Z is to the left at rest: 0 is nine o'clock, 270 six o'clock.)
        let a = deg.to_radians();
        let out = Vec3::new(0.0, a.sin(), a.cos());
        let across = Vec3::new(0.0, a.cos(), -a.sin());
        let (p, q) = (out * 0.03 - Vec3::X * DISH, out * (rc - 0.004));
        let (wp, wq, t) = (across * 0.022, across * 0.016, Vec3::X * 0.004);
        let mid = 0.5 * (p + q);
        b.quad(p - wp + t, p + wp + t, q + wq + t, q - wq + t, Some(mid + Vec3::X));
        b.quad(p - wp - t, p + wp - t, q + wq - t, q - wq - t, Some(mid - Vec3::X));
        for e in [-1.0f32, 1.0] {
            b.quad(p + wp * e - t, p + wp * e + t, q + wq * e + t, q + wq * e - t, Some(mid));
        }
    }
    // The hub and the quick-release boss behind it.
    b.colour = ANODISED;
    cylinder(&mut b, Vec3::X * -(DISH + 0.006), Vec3::X, 0.012, 0.038, 12);
    b.colour = SUEDE;
    cylinder(&mut b, Vec3::X * -(DISH + 0.06), Vec3::X, 0.055, 0.026, 10);
    b
}

/// The rev counter's scale: 0 to `max` rpm over 270 degrees clockwise, 0 at the lower
/// left; its face's centre and radius on the pod.
const REV_SWEEP_DEG: f32 = 270.0;
const REV_R: f32 = 0.058;

/// The instrument pod's face: its centre plane faces the driver's eyes (leaning back).
fn pod_frame() -> (Vec3, Quat) {
    // (Low on the dashboard: its top under the sight line over the scuttle, its face
    // seen through the wheel's upper half.)
    let c = Vec3::new(0.505, 0.86, -SEAT_Z);
    let n = (EYE_MODEL - c).normalize();
    (c, frame(n, Vec3::Y))
}

/// Where the needle points at `rpm` on a scale to `max`: the angle clockwise from
/// straight up [rad] (as the driver sees it), held at the scale's ends.
pub fn rev_angle(rpm: f32, max: f32) -> f32 {
    let k = if rpm.is_finite() && max > 0.0 { (rpm / max).clamp(0.0, 1.0) } else { 0.0 };
    (REV_SWEEP_DEG * (k - 0.5)).to_radians()
}

/// The rev counter's place: the centre of its face, the face's normal (towards the driver)
/// and the needle's frame pointing straight up the face.
pub fn rev_place() -> (Vec3, Vec3, Quat) {
    let (c, f) = pod_frame();
    let axis = f * Vec3::X;
    (c + axis * 0.003 - (f * Vec3::Y) * 0.006, axis, f)
}

/// The shift lights: five small lamps in a row over the rev counter, each lit from its
/// own speed (`shift_lamp_rpm`). Centre of each in the model's frame, the face's normal.
pub fn shift_lamps() -> [(Vec3, Vec3); 5] {
    let (c, f) = pod_frame();
    let (up, left, n) = (f * Vec3::Y, f * Vec3::Z, f * Vec3::X);
    std::array::from_fn(|k| (c + up * 0.068 + left * (0.032 * (2.0 - k as f32)) + n * 0.004, n))
}

/// The speed from which shift lamp `k` (0..5, left to right) is lit: the last 1000 rpm
/// before the shift point (400 rpm under the limiter, where the self-test's driver and
/// most drivers change up), all five at the shift point.
pub fn shift_lamp_rpm(k: usize, limiter: f32) -> f32 {
    let shift = limiter - 400.0;
    shift - 1000.0 + 250.0 * k as f32
}

/// The lamps' colours lit: green, green, yellow, yellow, red.
pub fn shift_lamp_colour(k: usize) -> [f32; 3] {
    match k {
        0 | 1 => [0.1, 1.0, 0.2],
        2 | 3 => [1.0, 0.8, 0.05],
        _ => [1.0, 0.1, 0.05],
    }
}

/// One shift lamp as a small disc facing `n` at `c` (`colour`).
pub fn lamp_disc(c: Vec3, n: Vec3, colour: [f32; 4]) -> MeshBuilder {
    let mut b = MeshBuilder::new();
    b.colour = colour;
    let f = frame(n, Vec3::Y);
    let r = 0.0085;
    for k in 0..8 {
        let a = |k: usize| (k as f32 / 8.0) * std::f32::consts::TAU;
        let p = |k: usize| c + f * Vec3::new(0.0, a(k).cos() * r, a(k).sin() * r);
        b.tri(c, p(k), p(k + 1), Some(c - n));
    }
    b
}

/// The pod on the dashboard: a black box leaning back towards the driver with the rev
/// counter's black face, its marks every 1000 rpm to `max` (red from `red`), and the shift
/// lamps unlit.
pub fn pod(max: f32, red: f32) -> MeshBuilder {
    let mut b = MeshBuilder::new();
    let (c, f) = pod_frame();
    let n = f * Vec3::X;
    b.colour = POD;
    b.cuboid(c - n * 0.035 + (f * Vec3::Y) * 0.005, Vec3::new(0.035, 0.080, 0.095), f);
    // The face, a disc of 20 sides.
    let face = c - (f * Vec3::Y) * 0.006;
    let at = |a: f32, r: f32, lift: f32| face + n * lift + f * Vec3::new(0.0, a.cos() * r, -a.sin() * r);
    b.colour = FACE;
    for k in 0..20 {
        let (a0, a1) = (k as f32 / 20.0 * std::f32::consts::TAU, (k + 1) as f32 / 20.0 * std::f32::consts::TAU);
        b.tri(face + n * 0.001, at(a0, REV_R, 0.001), at(a1, REV_R, 0.001), Some(face - n));
    }
    // Marks: a tick every 500 rpm, long at each thousand; the red zone a band.
    let steps = (max / 500.0).round() as usize;
    for k in 0..=steps {
        let rpm = k as f32 * 500.0;
        let a = rev_angle(rpm, max);
        let long = k % 2 == 0;
        let (r0, r1) = (REV_R * if long { 0.74 } else { 0.84 }, REV_R * 0.95);
        b.colour = if rpm >= red { RED } else { MARK };
        let w = if long { 0.0028 } else { 0.0016 };
        let (dir, side) = (Vec3::new(0.0, a.cos(), -a.sin()), Vec3::new(0.0, a.sin(), a.cos()));
        let q = |r: f32, s: f32| face + n * 0.002 + f * (dir * r + side * s);
        b.tri(q(r0, -w), q(r1, -w), q(r1, w), Some(face - n));
        b.tri(q(r0, -w), q(r1, w), q(r0, w), Some(face - n));
    }
    b.colour = RED;
    let (a0, a1) = (rev_angle(red, max), rev_angle(max, max));
    for k in 0..6 {
        let (u, v) = (a0 + (a1 - a0) * k as f32 / 6.0, a0 + (a1 - a0) * (k + 1) as f32 / 6.0);
        b.quad(at(u, REV_R * 0.95, 0.0025), at(v, REV_R * 0.95, 0.0025), at(v, REV_R, 0.0025), at(u, REV_R, 0.0025), Some(face - n));
    }
    for (p, n) in shift_lamps() {
        let d = lamp_disc(p - n * 0.001, n, LAMP_OFF);
        b.pos.extend(d.pos);
        b.nor.extend(d.nor);
        b.col.extend(d.col);
    }
    b
}

/// The rev counter's needle in its own frame: pivoting about X at the origin, pointing up
/// +Y, a little off the face.
pub fn rev_needle() -> MeshBuilder {
    let mut b = MeshBuilder::new();
    b.colour = NEEDLE;
    let x = 0.004;
    let behind = Vec3::new(-1.0, 0.01, 0.0);
    b.quad(
        Vec3::new(x, -0.012, -0.0032),
        Vec3::new(x, -0.012, 0.0032),
        Vec3::new(x, 0.052, 0.0012),
        Vec3::new(x, 0.052, -0.0012),
        Some(behind),
    );
    b.colour = POD;
    cylinder(&mut b, Vec3::X * 0.003, Vec3::X, 0.003, 0.009, 8);
    b
}

/// How the gear lever leans in `gear`: (forwards, to the right) [rad] from where it stands
/// in neutral. A five-speed H with reverse beyond fifth: first and second on the driver's
/// side, third and fourth in the middle, fifth and reverse on the right, the odd gears
/// forwards.
pub fn lever_lean(gear: i32) -> (f32, f32) {
    let (fore, side) = (8f32.to_radians(), 6f32.to_radians());
    match gear {
        1 => (fore, -side),
        2 => (-fore, -side),
        3 => (fore, 0.0),
        4 => (-fore, 0.0),
        5 => (fore, side),
        g if g < 0 => (-fore, side),
        _ => (0.0, 0.0),
    }
}

/// The gear lever's pivot on the tunnel and its frame in neutral: +Y up the lever (leaning
/// back towards the driver), X forwards, Z right.
pub fn lever_place() -> (Vec3, Quat) {
    (Vec3::new(0.30, 0.29, -0.06), Quat::from_rotation_z(12f32.to_radians()))
}

/// The tall lever's length [m]: its knob close under the wheel's rim, a short reach.
const LEVER_LEN: f32 = 0.44;

/// The gear lever in its own frame: from the pivot at the origin up +Y, a black rubber
/// gaiter, a thin rod and a round black knob.
pub fn gear_lever() -> MeshBuilder {
    let mut b = MeshBuilder::new();
    b.colour = SUEDE;
    cylinder(&mut b, Vec3::ZERO, Vec3::Y, 0.07, 0.04, 8);
    b.colour = ANODISED;
    cylinder(&mut b, Vec3::ZERO, Vec3::Y, LEVER_LEN, 0.008, 6);
    b.colour = SUEDE;
    ball(&mut b, Vec3::Y * LEVER_LEN, 0.024, Vec3::ONE);
    b
}

// The cabin in the drawn car (`car_view::Body::Vehicle`).

use crate::car_view::{
    BodyPart, Cabin, CabinParts, GearLeverVis, RevNeedle, ShiftLamp, SteeringWheelVis,
};

/// The cup hatchback's cabin as drawn (`cars::CarDef::body`): the bare race cabin, its rev counter with shift lights,
/// steering wheel and lever.
pub const CABIN: Cabin = Cabin {
    build: |_, colour, offset| {
        set_model_offset([offset.x, offset.y]);
        let (vm, cabin) = crate::vehicles::build_driven_cup(colour);
        (vm, Some(cabin))
    },
    wheel_place,
    own_materials: true,
    spawn,
};

fn spawn(p: &mut ChildSpawnerCommands, parts: CabinParts) {
    let CabinParts {
        sim,
        meshes,
        materials,
        cabin_mats,
        offset,
        at,
        wheel: (wheel_c, axis, base),
        extra,
        ..
    } = parts;
    let (Some(cabin), Some(cabin_mat)) = (extra, cabin_mats.first()) else {
        return;
    };
    let car = &sim.car;
    use bevy::light::NotShadowReceiver;
    let mat = || MeshMaterial3d(cabin_mat.clone());
    let dull = || MeshMaterial3d(cabin_mats[1].clone());
    let (painted, trim) = crate::city_cabin::split_trim(cabin);
    p.spawn((BodyPart, NotShadowReceiver, Mesh3d(meshes.add(painted.build())), mat(), at));
    p.spawn((BodyPart, NotShadowReceiver, Mesh3d(meshes.add(trim.build())), dull(), at));
    let dials = sim.kind.dials();
    p.spawn((
        BodyPart,
        NotShadowReceiver,
        Mesh3d(meshes.add(pod(dials.tacho_max, dials.redline).build())),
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
    let (centre, axis, base) = rev_place();
    p.spawn((
        BodyPart,
        NotShadowReceiver,
        RevNeedle {
            centre: centre + offset,
            axis,
            base,
            max: dials.tacho_max,
        },
        Mesh3d(meshes.add(rev_needle().build())),
        mat(),
        Transform::from_translation(centre + offset).with_rotation(base),
    ));
    // Lit shift lamps: glowing (unlit) over the dark ones in the pod.
    let lit = materials.add(StandardMaterial {
        base_color: Color::WHITE,
        unlit: true,
        ..default()
    });
    let limiter = car.params().engine.limiter_rpm as f32;
    for (k, (c, n)) in shift_lamps().into_iter().enumerate() {
        let [r, g, b] = shift_lamp_colour(k);
        p.spawn((
            BodyPart,
            ShiftLamp { rpm: shift_lamp_rpm(k, limiter) },
            Mesh3d(meshes.add(lamp_disc(c, n, [r, g, b, 1.0]).build())),
            MeshMaterial3d(lit.clone()),
            at,
            Visibility::Hidden,
        ));
    }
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

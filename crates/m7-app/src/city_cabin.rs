//! The city car's cabin, built in code against its shell (`vehicles::CityShell`): what the
//! driver sees from the left-hand seat and what shows through the glass from outside.
//!
//! The shell is one-sided, so everything seen from inside is drawn here, facing in: the
//! lining of the doors and sides, the pillars, the roof, the floor. The dashboard is
//! painted metal in the body's colour with a black padded rail along its lower edge and an
//! open shelf under it; a row of small round switches either side of the one instrument, a
//! round speedometer in an ivory pod that stands on the steering column and rises just
//! above the dashboard's edge; a thin ivory steering wheel with two spokes in a shallow V;
//! two low black seats with red piping; a long thin gear lever and the handbrake on the
//! floor between them.
//!
//! The fabric roof opens (`cars::options::roof_open`, drawn by `car_view`): `cabin_open` is
//! the cabin without the lining over the roof's opening, `roof_frame` the opening's painted
//! edge, `fabric_lining` the cloth's underside while it moves, and `sky_lit` the daylight
//! that an open roof lets in (the cabin is drawn unshadowed, so the sun is there already;
//! the open roof adds the sky's share on what faces it).
//!
//! All in the model's frame (ground, footprint centre; X forward, Y up, Z right). The
//! moving parts (steering wheel, speedometer needle, gear lever) are meshes of their own in
//! their own frames, placed by `car_view`.

use crate::meshes::{ball, cylinder, MeshBuilder};
use crate::vehicles::CityShell;
use bevy::prelude::*;

const IVORY: [f32; 4] = [0.93, 0.90, 0.78, 1.0];
const VINYL: [f32; 4] = [0.036, 0.036, 0.04, 1.0];
const CARPET: [f32; 4] = [0.05, 0.05, 0.055, 1.0];
const PIPING: [f32; 4] = [0.74, 0.09, 0.07, 1.0];
const BRIGHT: [f32; 4] = [0.88, 0.89, 0.92, 1.0];
const LINER: [f32; 4] = [0.86, 0.83, 0.74, 1.0];
const DIAL: [f32; 4] = [0.95, 0.93, 0.84, 1.0];
const MARK: [f32; 4] = [0.06, 0.06, 0.07, 1.0];
const NEEDLE: [f32; 4] = [0.80, 0.10, 0.05, 1.0];

/// The seats' centres off the centre line [m]; the driver's is the left one.
const SEAT_Z: f32 = 0.29;

/// The driver's eyes in the model's frame: low (0.67 m over the cushion, the head just
/// under the roof) and just ahead of the door's rear pillar.
pub const EYE: Vec3 = Vec3::new(-0.17, 1.12, -SEAT_Z);

/// The steering column's rise from level [deg], the rim's outer radius (a 400 mm wheel)
/// and the half thickness of its thin rim [m].
const COLUMN_DEG: f32 = 27.0;
pub const WHEEL_R: f32 = 0.20;
const WHEEL_RIM: f32 = 0.0092;

/// The speedometer's scale: 0 to 120 km/h over 270 degrees, clockwise, 0 at the lower
/// left (20 km/h every 45 degrees, 60 straight up); its face's radius [m].
pub const SPEEDO_MAX: f32 = 120.0;
const SPEEDO_SWEEP_DEG: f32 = 270.0;
const SPEEDO_R: f32 = 0.041;

/// Where the needle points at `kmh`: the angle clockwise from straight up [rad] (as the
/// driver sees it), held at the scale's ends.
pub fn speedo_angle(kmh: f32) -> f32 {
    let k = if kmh.is_finite() { (kmh.abs() / SPEEDO_MAX).clamp(0.0, 1.0) } else { 0.0 };
    (SPEEDO_SWEEP_DEG * (k - 0.5)).to_radians()
}

/// How the gear lever leans in `gear`: (forwards, to the right) [rad] from where it
/// stands in neutral. The gate is an H: first and second on the driver's side, third and
/// fourth beside them, the odd gears forwards; reverse outside first, back.
pub fn lever_lean(gear: i32) -> (f32, f32) {
    let (fore, side) = (9f32.to_radians(), 7f32.to_radians());
    match gear {
        1 => (fore, -side),
        2 => (-fore, -side),
        3 => (fore, side),
        4 => (-fore, side),
        g if g < 0 => (-fore, -2.0 * side),
        _ => (0.0, 0.0),
    }
}

/// A frame for a part turning about `axis` (unit): its X along the axis, its Y the nearest
/// to `up` square to it.
fn frame(axis: Vec3, up: Vec3) -> Quat {
    let up = (up - axis * up.dot(axis)).normalize();
    Quat::from_mat3(&Mat3::from_cols(axis, up, axis.cross(up)))
}

/// The steering wheel's place: the centre of its rim, the column's axis (towards the
/// driver: back and up) and the wheel's frame at rest (X along the axis, +Y up the rim, Z
/// to the left).
pub fn wheel_place() -> (Vec3, Vec3, Quat) {
    let a = COLUMN_DEG.to_radians();
    let axis = Vec3::new(-a.cos(), a.sin(), 0.0);
    (Vec3::new(0.33, 0.82, -SEAT_Z), axis, frame(axis, Vec3::Y))
}

/// A point by the column: `d` along its axis from the wheel's centre (towards the driver),
/// `h` up square to it, `z` to the right.
fn by_column(d: f32, h: f32, z: f32) -> Vec3 {
    let (c, axis, base) = wheel_place();
    c + axis * d + (base * Vec3::Y) * h + Vec3::Z * z
}

/// The speedometer's place: the centre of its face, the face's normal (towards the driver)
/// and the needle's frame pointing straight up the face.
pub fn speedo_place() -> (Vec3, Vec3, Quat) {
    let (_, axis, base) = wheel_place();
    (by_column(-0.108, 0.115, 0.0), axis, base)
}

/// The gear lever's pivot on the floor tunnel and its frame in neutral: +Y up the lever
/// (leaning back towards the seats), X forwards, Z right.
pub fn lever_place() -> (Vec3, Quat) {
    (Vec3::new(0.56, 0.275, 0.0), Quat::from_rotation_z(36f32.to_radians()))
}

/// The gear lever's length [m]: long, its knob up beside the steering wheel.
const LEVER_LEN: f32 = 0.42;

/// The thin two-spoke steering wheel in its own frame (see `wheel_place`): an ivory rim, two
/// ivory spokes in a shallow V (to nine o'clock and to four o'clock with the wheels
/// straight) dished to a hub set forward of the rim, a black horn button in a bright ring.
pub fn steering_wheel() -> MeshBuilder {
    use std::f32::consts::TAU;
    let mut b = MeshBuilder::new();
    b.colour = IVORY;
    let (n, m) = (36usize, 6usize);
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
    // The hub sits forward of the rim's plane (a dished wheel).
    let dish = 0.035;
    for deg in [5.0f32, 180.0 + 18.5] {
        // (Z is to the left: 0 degrees is nine o'clock, angles turn towards twelve.) Flat
        // spokes, broad at the hub and narrowing to the rim.
        let a = deg.to_radians();
        let out = Vec3::new(0.0, a.sin(), a.cos());
        let across = Vec3::new(0.0, a.cos(), -a.sin());
        let (p, q) = (out * 0.02 - Vec3::X * dish, out * (rc - 0.002));
        let (wp, wq, t) = (across * 0.019, across * 0.012, Vec3::X * 0.0045);
        let mid = 0.5 * (p + q);
        for (u, v) in [(t, 1.0f32), (-t, 1.0), (Vec3::ZERO, 0.0)] {
            if v > 0.0 {
                b.quad(p - wp + u, p + wp + u, q + wq + u, q - wq + u, Some(mid));
            } else {
                for e in [-1.0f32, 1.0] {
                    b.quad(p + wp * e - t, p + wp * e + t, q + wq * e + t, q + wq * e - t, Some(mid));
                }
            }
        }
    }
    // Hub boss, bright ring, black horn button.
    cylinder(&mut b, Vec3::X * -(dish + 0.03), Vec3::X, 0.034, 0.037, 14);
    b.colour = BRIGHT;
    cylinder(&mut b, Vec3::X * -(dish - 0.004), Vec3::X, 0.005, 0.029, 14);
    b.colour = MARK;
    cylinder(&mut b, Vec3::X * -(dish - 0.009), Vec3::X, 0.005, 0.0235, 14);
    b
}

/// The speedometer's needle in its own frame: pivoting about X at the origin, pointing up
/// +Y, a little off the face.
pub fn needle() -> MeshBuilder {
    let mut b = MeshBuilder::new();
    b.colour = NEEDLE;
    let x = 0.004;
    let behind = Vec3::new(-1.0, 0.01, 0.0);
    b.quad(
        Vec3::new(x, -0.010, -0.0028),
        Vec3::new(x, -0.010, 0.0028),
        Vec3::new(x, 0.036, 0.0010),
        Vec3::new(x, 0.036, -0.0010),
        Some(behind),
    );
    b.colour = MARK;
    cylinder(&mut b, Vec3::X * 0.003, Vec3::X, 0.003, 0.007, 8);
    b
}

/// The gear lever in its own frame: from the pivot at the origin up +Y, a thin bright rod
/// with a black ball.
pub fn gear_lever() -> MeshBuilder {
    let mut b = MeshBuilder::new();
    b.colour = BRIGHT;
    cylinder(&mut b, Vec3::ZERO, Vec3::Y, LEVER_LEN, 0.0055, 6);
    b.colour = MARK;
    ball(&mut b, Vec3::Y * LEVER_LEN, 0.017, Vec3::ONE);
    b
}

/// A box's corners (centre, half extents, rotation): [x][y][z] by sign.
fn corners(c: Vec3, h: Vec3, rot: Quat) -> [[[Vec3; 2]; 2]; 2] {
    let p = |x: usize, y: usize, z: usize| {
        let s = |i: usize| if i == 0 { -1.0 } else { 1.0 };
        c + rot * Vec3::new(s(x) * h.x, s(y) * h.y, s(z) * h.z)
    };
    std::array::from_fn(|x| std::array::from_fn(|y| std::array::from_fn(|z| p(x, y, z))))
}

/// A closed line of piping through `pts`.
fn piping(b: &mut MeshBuilder, pts: &[Vec3]) {
    b.colour = PIPING;
    for k in 0..pts.len() {
        b.prism(pts[k], pts[(k + 1) % pts.len()], 0.0042);
    }
}

/// One low seat at lateral `z`: a cushion and a short back in black, red piping round the
/// cushion's top and the back's face.
fn seat(b: &mut MeshBuilder, z: f32) {
    let (cc, ch, cr) = (
        Vec3::new(-0.10, 0.375, z),
        Vec3::new(0.235, 0.085, 0.225),
        Quat::from_rotation_z(0.07),
    );
    let (bc, bh, br) = (
        Vec3::new(-0.405, 0.71, z),
        Vec3::new(0.048, 0.27, 0.225),
        Quat::from_rotation_z(0.30),
    );
    b.colour = VINYL;
    b.cuboid(cc, ch, cr);
    b.cuboid(bc, bh, br);
    let c = corners(cc, ch - Vec3::splat(0.004), cr);
    piping(b, &[c[0][1][0], c[1][1][0], c[1][1][1], c[0][1][1]]);
    let c = corners(bc, bh - Vec3::splat(0.004), br);
    piping(b, &[c[1][0][0], c[1][1][0], c[1][1][1], c[1][0][1]]);
}

/// A cabin mesh in two: the painted, ivory and bright parts, and the black trim (carpet,
/// vinyl, rubber: every triangle that is dark at all three corners), which is drawn dull.
pub fn split_trim(b: MeshBuilder) -> (MeshBuilder, MeshBuilder) {
    let (mut painted, mut trim) = (MeshBuilder::new(), MeshBuilder::new());
    let dark = |c: &[f32; 4]| c[0].max(c[1]).max(c[2]) < 0.12;
    for t in (0..b.pos.len()).step_by(3) {
        let to = if b.col[t..t + 3].iter().all(dark) { &mut trim } else { &mut painted };
        to.pos.extend_from_slice(&b.pos[t..t + 3]);
        to.nor.extend_from_slice(&b.nor[t..t + 3]);
        to.col.extend_from_slice(&b.col[t..t + 3]);
    }
    (painted, trim)
}

/// The cabin (see the module's notes) for a body painted `paint`, the fabric roof closed.
pub fn cabin(paint: [f32; 4]) -> MeshBuilder {
    cabin_with(paint, false)
}

/// The cabin with the fabric roof open: no lining over the roof's opening (the cloth was
/// the lining there; `roof_frame` edges the hole), the rest as `cabin`.
pub fn cabin_open(paint: [f32; 4]) -> MeshBuilder {
    cabin_with(paint, true)
}

/// Whether the roof strip between stations `x0` and `x1` (front, back), segment `i` of
/// `CityShell::roof`'s points, lies in the roof's opening.
fn in_opening(x0: f32, x1: f32, i: usize) -> bool {
    let (front, rear) = crate::vehicles::CITY_ROOF_OPENING;
    x0 <= front + 1e-4 && x1 >= rear - 1e-4 && OPENING_SEGS.contains(&i)
}

/// The segments of `CityShell::roof`'s points that the opening spans (between the roof's
/// corners).
const OPENING_SEGS: std::ops::Range<usize> = 2..6;

/// The lining's depth under the shell's surface, and the opening's edge's [m].
const LINING: f32 = 0.008;
const FRAME: f32 = 0.026;

/// A point of the shell moved in towards the cabin's middle.
fn inset(p: Vec3, d: f32) -> Vec3 {
    p + (Vec3::new(p.x, 0.75, 0.0) - p).normalize() * d
}

/// The edge of the roof's opening, seen with the roof open: the painted metal turned down
/// all round the hole, from the roof's surface to a lip below the lining, facing the hole.
pub fn roof_frame(paint: [f32; 4]) -> MeshBuilder {
    let shell = CityShell::new();
    let mut b = MeshBuilder::new();
    b.colour = [paint[0] * 0.9, paint[1] * 0.9, paint[2] * 0.9, 1.0];
    let (front, rear) = crate::vehicles::CITY_ROOF_OPENING;
    let centre = Vec3::new(0.5 * (front + rear), shell.top(0.5 * (front + rear), 0.0).y - 0.01, 0.0);
    let xs = crate::vehicles::city_roof_stations(front);
    let (lo, hi) = (OPENING_SEGS.start, OPENING_SEGS.end);
    // Round the hole: along the right edge going back, across the back, forward along the
    // left edge, across the front.
    let mut round: Vec<Vec3> = xs.iter().map(|&x| shell.roof(x)[lo]).collect();
    round.extend(shell.roof(rear)[lo + 1..hi].iter().copied());
    round.extend(xs.iter().rev().map(|&x| shell.roof(x)[hi]));
    round.extend(shell.roof(front)[lo + 1..hi].iter().rev().copied());
    for k in 0..round.len() {
        let (p, q) = (round[k], round[(k + 1) % round.len()]);
        let mid = 0.5 * (p + q);
        b.quad(p, q, inset(q, FRAME), inset(p, FRAME), Some(mid + (mid - centre)));
    }
    b
}

/// The underside of the fabric while it moves (`open` above 0, below 1): the lining in the
/// opening from the cloth's front edge back, facing down into the cabin.
pub fn fabric_lining(open: f32) -> MeshBuilder {
    let shell = CityShell::new();
    let mut b = MeshBuilder::new();
    b.colour = LINER;
    let roof = |x: f32| -> Vec<Vec3> { shell.roof(x).into_iter().map(|p| inset(p, LINING)).collect() };
    let xs = crate::vehicles::city_roof_stations(crate::vehicles::city_fabric_front(open));
    for w in xs.windows(2) {
        let (r0, r1) = (roof(w[0]), roof(w[1]));
        for i in OPENING_SEGS {
            let mid = 0.25 * (r0[i] + r0[i + 1] + r1[i + 1] + r1[i]);
            b.quad(r0[i], r0[i + 1], r1[i + 1], r1[i], Some(mid + Vec3::Y));
        }
    }
    let n = b.pos.len();
    crate::vehicles::smooth_normals(&mut b, 0..n, 60.0);
    b
}

/// Daylight through the open roof, on a cabin mesh: each point is lifted by the share of
/// the sky it sees through the opening (the opening's form factor at the point, facing as
/// the surface does; nothing in the cabin shades anything else). The seats' tops, the
/// floor and the top of the dashboard gain most; what faces down or away gains nothing.
/// Black stays black (the trim keeps its place in `split_trim`).
pub fn sky_lit(b: &mut MeshBuilder) {
    let shell = CityShell::new();
    let (front, rear) = crate::vehicles::CITY_ROOF_OPENING;
    // (The folded cloth stands over the opening's last tenth.)
    let rear = rear + 0.1 * (front - rear);
    let (nx, nz) = (6usize, 5usize);
    let half = shell.roof(0.0)[OPENING_SEGS.start].z;
    let area = (front - rear) * 2.0 * half / (nx * nz) as f32;
    let samples: Vec<Vec3> = (0..nx * nz)
        .map(|k| {
            let x = front + (rear - front) * ((k / nz) as f32 + 0.5) / nx as f32;
            let z = half * (2.0 * ((k % nz) as f32 + 0.5) / nz as f32 - 1.0);
            shell.top(x, z)
        })
        .collect();
    for v in 0..b.pos.len() {
        let (p, n) = (Vec3::from(b.pos[v]), Vec3::from(b.nor[v]));
        let mut sky = 0.0f32;
        for s in &samples {
            let d = *s - p;
            // (Not what lies in the roof itself, at the opening's edge.)
            if d.y < 0.05 {
                continue;
            }
            let r2 = d.length_squared().max(0.04);
            let d = d.normalize_or_zero();
            sky += n.dot(d).max(0.0) * d.y.max(0.0) * area / (std::f32::consts::PI * r2);
        }
        let c = &mut b.col[v];
        let top = c[0].max(c[1]).max(c[2]).max(1e-3);
        // (No brighter than white; and what `split_trim` takes for black trim stays so.)
        let limit = if top < 0.12 { 0.119 } else { 1.0 };
        let k = (1.0 + SKY_GAIN * sky.min(0.5)).min((limit / top).max(1.0));
        for x in &mut c[..3] {
            *x *= k;
        }
    }
}

/// How much a full sky brightens a colour (see `sky_lit`; colours are sRGB).
const SKY_GAIN: f32 = 3.0;

fn cabin_with(paint: [f32; 4], roof_open: bool) -> MeshBuilder {
    let shell = CityShell::new();
    let mut b = MeshBuilder::new();
    let shade = |c: [f32; 4], k: f32| [c[0] * k, c[1] * k, c[2] * k, 1.0];
    // (`inset`: the lining lies on the inside of the metal.)
    // A facing-in quad on points of the lining.
    let lined = |b: &mut MeshBuilder, q: [Vec3; 4]| {
        let mid = 0.25 * (q[0] + q[1] + q[2] + q[3]);
        let out = mid + (mid - Vec3::new(mid.x, 0.75, 0.0)) * 2.0;
        b.quad(q[0], q[1], q[2], q[3], Some(out));
    };

    // ---- Lining of the sides below the window sills: kick panels in the body's colour,
    // the door cards and the rear side panels in black.
    let xs = [0.80f32, 0.66, 0.535, 0.35, 0.165, -0.02, -0.205, -0.40, -0.62, -0.85, -1.05];
    let ys = [0.20f32, 0.40, 0.60, 0.775, 0.847];
    let wall = |x: f32, y: f32, s: f32| {
        let y = y.min(shell.sill(x).0 - 0.002);
        let p = shell.side(x, y, s);
        Vec3::new(x, y, p.z - s * 0.016)
    };
    for s in [-1.0f32, 1.0] {
        for w in xs.windows(2) {
            for h in ys.windows(2) {
                // (The doors' metal shows above their cards.)
                let metal = w[1] >= 0.535 || (h[0] > 0.77 && w[1] >= -0.205);
                b.colour = if metal { shade(paint, 0.92) } else { VINYL };
                lined(
                    &mut b,
                    [wall(w[0], h[0], s), wall(w[1], h[0], s), wall(w[1], h[1], s), wall(w[0], h[1], s)],
                );
            }
        }
        // Door card: red piping in a frame, an ivory window winder and door handle.
        let on = |x: f32, y: f32| wall(x, y, s) - Vec3::Z * s * 0.005;
        piping(
            &mut b,
            &[on(0.49, 0.27), on(0.49, 0.60), on(0.49, 0.75), on(-0.16, 0.75), on(-0.16, 0.60), on(-0.16, 0.27)],
        );
        b.colour = IVORY;
        let inward = -Vec3::Z * s;
        let boss = on(0.16, 0.64);
        cylinder(&mut b, boss, inward, 0.022, 0.013, 8);
        let knob = boss + inward * 0.024 + Vec3::new(0.055, -0.045, 0.0);
        b.prism(boss + inward * 0.018, knob, 0.005);
        ball(&mut b, knob + inward * 0.008, 0.013, Vec3::ONE);
        let pull = on(0.36, 0.70);
        cylinder(&mut b, pull, inward, 0.02, 0.011, 8);
        b.prism(pull + inward * 0.018, pull + inward * 0.018 + Vec3::new(-0.085, 0.004, 0.0), 0.006);
    }

    // ---- Pillars and window frames above the sills, in the body's colour: the inside of
    // the painted shell between the glass.
    b.colour = shade(paint, 0.95);
    let poly = |pts: &[(f32, f32)], y: f32| -> f32 {
        // x on a polyline of (x, y) with y ascending.
        for w in pts.windows(2) {
            if y <= w[1].1 {
                let t = ((y - w[0].1) / (w[1].1 - w[0].1)).clamp(0.0, 1.0);
                return w[0].0 + (w[1].0 - w[0].0) * t;
            }
        }
        pts[pts.len() - 1].0
    };
    // Where the roof edge (the screen's side, the top of the side glass) is at height y,
    // ahead of the door.
    let edge_x = |y: f32| -> f32 {
        let (mut lo, mut hi) = (0.33f32, CityShell::SCREEN.0);
        for _ in 0..24 {
            let mid = 0.5 * (lo + hi);
            if shell.roof_edge(mid).0 > y {
                lo = mid;
            } else {
                hi = mid;
            }
        }
        0.5 * (lo + hi)
    };
    let upper = |x: f32, y: f32, s: f32| {
        let y = y.min(shell.roof_edge(x).0 - 0.001).max(shell.sill(x).0);
        inset(shell.side(x, y, s), 0.008)
    };
    let door_front = &CityShell::DOOR_GLASS[..4];
    for s in [-1.0f32, 1.0] {
        // Screen pillars: from the door glass' leading edge to the screen's side.
        let levels = [0.848f32, 0.864, 0.94, 1.015, 1.09, 1.165, 1.19];
        for h in levels.windows(2) {
            let (g0, g1) = (poly(door_front, h[0]), poly(door_front, h[1]));
            let (e0, e1) = (edge_x(h[0]), edge_x(h[1]));
            lined(&mut b, [upper(g0, h[0], s), upper(e0, h[0], s), upper(e1, h[1], s), upper(g1, h[1], s)]);
        }
        // Door pillars.
        for (x0, x1) in [(-0.205f32, -0.27f32)] {
            lined(&mut b, [upper(x0, 0.848, s), upper(x1, 0.848, s), upper(x1, 1.195, s), upper(x0, 1.195, s)]);
        }
        // Behind the rear side glass, down to the sill at the back.
        let top: Vec<(f32, f32)> = CityShell::REAR_GLASS[2..8].to_vec();
        for w in top.windows(2) {
            lined(
                &mut b,
                [upper(w[0].0, w[0].1, s), upper(w[1].0, w[1].1, s), upper(w[1].0, 2.0, s), upper(w[0].0, 2.0, s)],
            );
        }
        for w in [-0.82f32, -0.90, -0.98, -1.06].windows(2) {
            lined(
                &mut b,
                [upper(w[0], 0.0, s), upper(w[1], 0.0, s), upper(w[1], 2.0, s), upper(w[0], 2.0, s)],
            );
        }
    }
    // The roof rails beside the screen (painted), then the roof's lining back to the rear
    // window, and the metal round the rear window.
    let roof = |x: f32| -> Vec<Vec3> { shell.roof(x).into_iter().map(|p| inset(p, 0.008)).collect() };
    for w in [CityShell::SCREEN.0, 0.695, 0.59, CityShell::SCREEN.1].windows(2) {
        let (r0, r1) = (roof(w[0]), roof(w[1]));
        let n = r0.len();
        for i in [0, n - 2] {
            lined(&mut b, [r0[i], r0[i + 1], r1[i + 1], r1[i]]);
        }
    }
    b.colour = LINER;
    let l0 = b.pos.len();
    for w in [CityShell::SCREEN.1, 0.34, 0.2, 0.03, -0.14, -0.3, -0.42, -0.575, -0.70, -0.805].windows(2) {
        let (r0, r1) = (roof(w[0]), roof(w[1]));
        for i in 0..r0.len() - 1 {
            if !(roof_open && in_opening(w[0], w[1], i)) {
                lined(&mut b, [r0[i], r0[i + 1], r1[i + 1], r1[i]]);
            }
        }
    }
    let l1 = b.pos.len();
    crate::vehicles::smooth_normals(&mut b, l0..l1, 60.0);
    b.colour = shade(paint, 0.95);
    for w in [-0.805f32, -0.90, -0.985, -1.05].windows(2) {
        let (r0, r1) = (roof(w[0]), roof(w[1]));
        let n = r0.len();
        // (The rear window is 0.67 m wide between the third points in from each side.)
        let open = w[0] > -0.98;
        for i in 0..n - 1 {
            if !open || !(2..n - 3).contains(&i) {
                lined(&mut b, [r0[i], r0[i + 1], r1[i + 1], r1[i]]);
            }
        }
    }

    // ---- Floor, tunnel, and the footwells: they run forward between the front wheels'
    // housings to the bulkhead (the pedals sit beside the left wheel).
    b.colour = CARPET;
    b.cuboid(Vec3::new(0.15, 0.195, 0.0), Vec3::new(0.78, 0.008, 0.635), Quat::IDENTITY);
    b.cuboid(Vec3::new(0.12, 0.235, 0.0), Vec3::new(0.71, 0.035, 0.07), Quat::IDENTITY);
    let ahead = Vec3::new(3.0, 0.4, 0.0);
    b.quad(
        Vec3::new(0.93, 0.20, -0.375),
        Vec3::new(0.93, 0.20, 0.375),
        Vec3::new(0.90, 0.72, 0.375),
        Vec3::new(0.90, 0.72, -0.375),
        Some(ahead),
    );
    for s in [-1.0f32, 1.0] {
        let (zi, zo) = (s * 0.37, s * 0.64);
        // Housing: its face to the footwell, its back, its top; the bulkhead above it.
        b.colour = CARPET;
        b.quad(
            Vec3::new(0.93, 0.20, zi),
            Vec3::new(0.66, 0.20, zi),
            Vec3::new(0.66, 0.54, zi),
            Vec3::new(0.93, 0.60, zi),
            Some(Vec3::new(0.75, 0.4, s * 3.0)),
        );
        b.quad(
            Vec3::new(0.66, 0.20, zi),
            Vec3::new(0.66, 0.20, zo),
            Vec3::new(0.66, 0.54, zo),
            Vec3::new(0.66, 0.54, zi),
            Some(ahead),
        );
        b.quad(
            Vec3::new(0.66, 0.54, zi),
            Vec3::new(0.66, 0.54, zo),
            Vec3::new(0.93, 0.60, zo),
            Vec3::new(0.93, 0.60, zi),
            Some(Vec3::new(0.75, -3.0, 0.0)),
        );
        b.quad(
            Vec3::new(0.93, 0.60, zi),
            Vec3::new(0.93, 0.60, zo),
            Vec3::new(0.90, 0.72, zo),
            Vec3::new(0.90, 0.72, zi),
            Some(ahead),
        );
        // The carpets' red edging: each footwell's, and behind the seats'.
        let y = 0.209;
        piping(
            &mut b,
            &[
                Vec3::new(0.64, y, s * 0.10),
                Vec3::new(0.64, y, s * 0.36),
                Vec3::new(0.50, y, s * 0.56),
                Vec3::new(-0.40, y, s * 0.56),
                Vec3::new(-0.40, y, s * 0.10),
            ],
        );
    }
    // A rubber heel mat under the driver's feet; the pedals.
    b.colour = MARK;
    b.cuboid(Vec3::new(0.62, 0.206, -SEAT_Z + 0.02), Vec3::new(0.10, 0.003, 0.11), Quat::IDENTITY);
    for (z, h) in [(-0.335f32, 0.022f32), (-0.255, 0.022), (-0.165, 0.04)] {
        b.cuboid(Vec3::new(0.845, 0.33 + h, z), Vec3::new(0.007, h, 0.02), Quat::from_rotation_z(-0.35));
        b.prism(Vec3::new(0.85, 0.33, z), Vec3::new(0.92, 0.26, z), 0.006);
    }

    // ---- The rear: a small bench, the housings of the rear wheels beside it, the panel
    // up to the shelf under the rear window.
    b.colour = VINYL;
    b.cuboid(Vec3::new(-0.62, 0.36, 0.0), Vec3::new(0.17, 0.10, 0.60), Quat::IDENTITY);
    for s in [-1.0f32, 1.0] {
        b.cuboid(Vec3::new(-0.68, 0.50, s * 0.545), Vec3::new(0.13, 0.11, 0.10), Quat::IDENTITY);
    }
    let behind = Vec3::new(-3.0, 0.6, 0.0);
    b.quad(
        Vec3::new(-0.76, 0.44, -0.62),
        Vec3::new(-0.76, 0.44, 0.62),
        Vec3::new(-0.88, 0.855, 0.58),
        Vec3::new(-0.88, 0.855, -0.58),
        Some(behind),
    );
    b.quad(
        Vec3::new(-0.88, 0.855, -0.58),
        Vec3::new(-0.88, 0.855, 0.58),
        Vec3::new(-1.05, 0.845, 0.57),
        Vec3::new(-1.05, 0.845, -0.57),
        Some(Vec3::new(-0.95, -3.0, 0.0)),
    );
    piping(
        &mut b,
        &[
            Vec3::new(-0.452, 0.462, -0.56),
            Vec3::new(-0.452, 0.462, 0.56),
            Vec3::new(-0.765, 0.462, 0.56),
            Vec3::new(-0.765, 0.462, -0.56),
        ],
    );

    // ---- Seats, handbrake, the gear lever's gaiter.
    for z in [-SEAT_Z, SEAT_Z] {
        seat(&mut b, z);
    }
    b.colour = BRIGHT;
    b.prism(Vec3::new(-0.16, 0.275, 0.0), Vec3::new(-0.02, 0.345, 0.0), 0.007);
    b.colour = MARK;
    b.prism(Vec3::new(-0.02, 0.345, 0.0), Vec3::new(0.08, 0.395, 0.0), 0.012);
    let (pivot, _) = lever_place();
    b.cuboid(pivot + Vec3::Y * 0.006, Vec3::new(0.05, 0.016, 0.05), Quat::IDENTITY);
    b.cuboid(pivot + Vec3::Y * 0.032, Vec3::new(0.026, 0.014, 0.026), Quat::from_rotation_z(0.5));
    let y = pivot.y - 0.002;
    piping(
        &mut b,
        &[
            Vec3::new(pivot.x - 0.056, y, -0.056),
            Vec3::new(pivot.x + 0.056, y, -0.056),
            Vec3::new(pivot.x + 0.056, y, 0.056),
            Vec3::new(pivot.x - 0.056, y, 0.056),
        ],
    );

    // ---- The dashboard: across the car under the screen, its face to the cabin in the
    // body's colour, gently rounded over into the shelf under the glass; a black padded
    // rail along its lower edge; an open shelf below.
    let base_y = |z: f32| shell.top(CityShell::SCREEN.0, z).y;
    // The section at lateral share t (-1 left wall .. 1 right wall): (x, y) points from
    // the rail's underside up the face and forward to the screen's base.
    let section = |t: f32| -> [Vec3; 9] {
        let zw = |x: f32, y: f32| (shell.side(x, y.min(shell.sill(x).0 - 0.002), 1.0).z - 0.014) * t;
        let top = base_y(0.55 * t.abs().min(0.97)) - 0.006;
        let pts = [
            (0.640f32, 0.708f32),
            (0.572, 0.716),
            (0.560, 0.750),
            (0.572, 0.782),
            (0.580, 0.786),
            (0.588, 0.872),
            (0.612, top - 0.012),
            (0.665, top - 0.002),
            (CityShell::SCREEN.0 - 0.004, top + 0.002),
        ];
        pts.map(|(x, y)| Vec3::new(x, y, zw(x, y)))
    };
    let cols = 16usize;
    let secs: Vec<[Vec3; 9]> = (0..=cols).map(|k| section(-1.0 + 2.0 * k as f32 / cols as f32)).collect();
    let inside_dash = Vec3::new(0.72, 0.80, 0.0);
    let d0 = b.pos.len();
    for w in secs.windows(2) {
        for i in 0..8 {
            b.colour = if i < 4 { VINYL } else { paint };
            let mid = 0.25 * (w[0][i] + w[0][i + 1] + w[1][i] + w[1][i + 1]);
            b.quad(w[0][i], w[0][i + 1], w[1][i + 1], w[1][i], Some(Vec3::new(inside_dash.x, inside_dash.y, mid.z)));
        }
    }
    let d1 = b.pos.len();
    crate::vehicles::smooth_normals(&mut b, d0..d1, 40.0);
    // Its underside back to the bulkhead, and the shelf with a lip.
    b.colour = MARK;
    b.quad(
        Vec3::new(0.640, 0.708, -0.60),
        Vec3::new(0.640, 0.708, 0.60),
        Vec3::new(0.90, 0.72, 0.60),
        Vec3::new(0.90, 0.72, -0.60),
        Some(Vec3::new(0.7, 3.0, 0.0)),
    );
    b.colour = VINYL;
    b.quad(
        Vec3::new(0.615, 0.625, -0.61),
        Vec3::new(0.615, 0.625, 0.61),
        Vec3::new(0.80, 0.635, 0.61),
        Vec3::new(0.80, 0.635, -0.61),
        Some(Vec3::new(0.7, -3.0, 0.0)),
    );
    // (The shelf's back wall: nothing shows past it.)
    b.quad(
        Vec3::new(0.80, 0.635, -0.61),
        Vec3::new(0.80, 0.635, 0.61),
        Vec3::new(0.80, 0.715, 0.61),
        Vec3::new(0.80, 0.715, -0.61),
        Some(ahead),
    );
    b.quad(
        Vec3::new(0.615, 0.625, -0.61),
        Vec3::new(0.615, 0.625, 0.61),
        Vec3::new(0.607, 0.680, 0.61),
        Vec3::new(0.607, 0.680, -0.61),
        Some(Vec3::new(3.0, 0.64, 0.0)),
    );
    b.quad(
        Vec3::new(0.615, 0.625, -0.61),
        Vec3::new(0.615, 0.625, 0.61),
        Vec3::new(0.66, 0.60, 0.61),
        Vec3::new(0.66, 0.60, -0.61),
        Some(Vec3::new(0.7, 3.0, 0.0)),
    );
    // The shelf's lip is edged in red.
    b.colour = PIPING;
    b.prism(Vec3::new(0.605, 0.682, -0.60), Vec3::new(0.605, 0.682, 0.60), 0.006);
    // Switches in a row on the face either side of the column: small bright knobs, a
    // larger black one; a bright-framed panel right of the middle.
    let face_x = |y: f32| 0.580 + (0.588 - 0.580) * (y - 0.786) / 0.086;
    let toward = Vec3::new(-1.0, 0.0, 0.0);
    let row_y = 0.826;
    for (dz, r, len, colour) in [
        (-0.076f32, 0.009f32, 0.008f32, BRIGHT),
        (0.084, 0.008, 0.008, BRIGHT),
        (0.136, 0.008, 0.012, BRIGHT),
        (0.186, 0.008, 0.012, BRIGHT),
        (0.245, 0.013, 0.016, MARK),
        (0.310, 0.009, 0.010, BRIGHT),
    ] {
        b.colour = colour;
        cylinder(&mut b, Vec3::new(face_x(row_y), row_y, -SEAT_Z + dz), toward, len, r, 8);
    }
    let (pc, ph) = (Vec3::new(face_x(0.870) - 0.001, 0.870, -0.038), (0.052f32, 0.022f32));
    b.colour = BRIGHT;
    b.cuboid(pc, Vec3::new(0.004, ph.1, ph.0), Quat::IDENTITY);
    b.colour = MARK;
    b.cuboid(pc - Vec3::X * 0.002, Vec3::new(0.004, ph.1 - 0.005, ph.0 - 0.005), Quat::IDENTITY);

    // ---- The steering column and, standing on it, the speedometer's teardrop pod.
    let (hub, axis, wheel_frame) = wheel_place();
    b.colour = IVORY;
    cylinder(&mut b, hub - axis * 0.47, axis, 0.42, 0.019, 10);
    // The pod's outline as the driver sees it (z to the right, h up the face): round
    // over the dial, narrowing to the column.
    let (pod_c, pod_r) = (0.126f32, 0.053f32);
    let mut outline: Vec<(f32, f32)> = (0..=14)
        .map(|k| {
            let a = (-38.0 + 256.0 * k as f32 / 14.0f32).to_radians();
            (pod_r * a.cos(), pod_c + pod_r * a.sin())
        })
        .collect();
    outline.extend([(-0.029, 0.0), (-0.020, -0.020), (0.0, -0.028), (0.020, -0.020), (0.029, 0.0)]);
    let (face_d, back_d) = (-0.108f32, -0.30f32);
    let (front, back): (Vec<Vec3>, Vec<Vec3>) = outline
        .iter()
        .map(|&(z, h)| (by_column(face_d, h, z), by_column(back_d, h * 0.9, z * 0.9)))
        .unzip();
    let core = by_column(0.5 * (face_d + back_d), 0.06, 0.0);
    let p0 = b.pos.len();
    for k in 0..outline.len() {
        let j = (k + 1) % outline.len();
        b.quad(front[k], front[j], back[j], back[k], Some(core));
    }
    let p1 = b.pos.len();
    crate::vehicles::smooth_normals(&mut b, p0..p1, 50.0);
    let face_c = by_column(face_d, pod_c, 0.0);
    for k in 0..outline.len() {
        b.tri(face_c, front[k], front[(k + 1) % outline.len()], Some(core));
    }
    // The dial: a pale face in a slim bright ring, plain marks every 10 km/h (longer every
    // 20), no figures.
    let (dial_c, normal, _) = speedo_place();
    let up = wheel_frame * Vec3::Y;
    let at = |r: f32, ang: f32, lift: f32| {
        // (Clockwise from straight up as the driver sees it: towards the car's right.)
        dial_c + normal * lift + (up * ang.cos() + Vec3::Z * ang.sin()) * r
    };
    let n = 20usize;
    for k in 0..n {
        let (a0, a1) = (
            k as f32 / n as f32 * std::f32::consts::TAU,
            (k + 1) as f32 / n as f32 * std::f32::consts::TAU,
        );
        // A slim bright ring; inside it a dark band for the scale round a pale middle.
        for (r0, r1, lift, colour) in [
            (SPEEDO_R, SPEEDO_R + 0.004, 0.0012f32, BRIGHT),
            (0.026, SPEEDO_R, 0.0016, MARK),
            (0.0, 0.026, 0.0016, DIAL),
        ] {
            b.colour = colour;
            b.quad(at(r0, a0, lift), at(r0, a1, lift), at(r1, a1, lift), at(r1, a0, lift), Some(core));
        }
    }
    // Plain marks every 10 km/h (longer every 20), no figures.
    b.colour = DIAL;
    for k in 0..=12 {
        let a = speedo_angle(10.0 * k as f32);
        let (r0, w) = if k % 2 == 0 { (0.029f32, 0.0030f32) } else { (0.033, 0.0018) };
        let r1 = SPEEDO_R - 0.002;
        b.quad(
            at(r0, a - 0.5 * w / r0, 0.0022),
            at(r0, a + 0.5 * w / r0, 0.0022),
            at(r1, a + 0.5 * w / r1, 0.0022),
            at(r1, a - 0.5 * w / r1, 0.0022),
            Some(core),
        );
    }

    // ---- At the screen: the mirror at its top, the two wipers parked at its base (seen
    // through the glass).
    let head = shell.top(CityShell::SCREEN.1, 0.0);
    let mirror = head + Vec3::new(-0.03, -0.055, 0.0);
    b.colour = MARK;
    b.cuboid(mirror, Vec3::new(0.006, 0.024, 0.07), Quat::from_rotation_z(0.15));
    b.prism(mirror + Vec3::Y * 0.02, head + Vec3::new(0.0, -0.014, 0.0), 0.006);
    b.colour = [0.62, 0.68, 0.74, 1.0];
    let m = corners(mirror - Vec3::X * 0.0075, Vec3::new(0.0, 0.019, 0.065), Quat::from_rotation_z(0.15));
    b.quad(m[0][0][0], m[0][0][1], m[0][1][1], m[0][1][0], Some(mirror + Vec3::X));
    // The screen's rubber seal along the dashboard's far edge.
    b.colour = MARK;
    for w in secs.windows(2) {
        b.prism(w[0][8] + Vec3::new(0.0, 0.004, 0.0), w[1][8] + Vec3::new(0.0, 0.004, 0.0), 0.007);
    }
    for (a, c) in shell.wipers() {
        b.prism(a, c, 0.005);
    }
    b
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The needle: 0 at the lower left, straight up at 60, 120 at the lower right, evenly
    /// between; held at the ends; the same reversing.
    #[test]
    fn speedometer_needle_angle() {
        assert!((speedo_angle(0.0).to_degrees() + 135.0).abs() < 1e-4);
        assert!(speedo_angle(60.0).abs() < 1e-6);
        assert!((speedo_angle(120.0).to_degrees() - 135.0).abs() < 1e-4);
        assert!((speedo_angle(80.0).to_degrees() - 45.0).abs() < 1e-4);
        assert_eq!(speedo_angle(200.0), speedo_angle(120.0));
        assert_eq!(speedo_angle(-30.0), speedo_angle(30.0));
        assert_eq!(speedo_angle(f32::NAN), speedo_angle(0.0));
        for k in 0..120 {
            assert!(speedo_angle(k as f32 + 1.0) > speedo_angle(k as f32));
        }
    }

    /// The cabin sits inside the shell and where the driver looks: the wheel 400 mm across
    /// on a column rising to the driver, the dial behind and above its hub, the pod's top
    /// just above the dashboard's edge and below the wheel rim's top as the driver sees it.
    #[test]
    fn cabin_is_where_the_driver_looks() {
        let (hub, axis, base) = wheel_place();
        assert!((axis.length() - 1.0).abs() < 1e-6 && axis.x < 0.0 && axis.y > 0.0);
        assert!(((base * Vec3::Z) + Vec3::Z).length() < 1e-5, "the wheel's Z is to the left");
        let w = steering_wheel();
        let r = w.pos.iter().map(|p| p[1].hypot(p[2])).fold(0.0f32, f32::max);
        assert!((r - WHEEL_R).abs() < 1e-3, "rim radius {r}");
        let (dial, normal, _) = speedo_place();
        assert!((normal - axis).length() < 1e-6);
        assert!(dial.x > hub.x && dial.y > hub.y);
        // Elevations from the driver's eyes.
        let elev = |p: Vec3| ((p.y - EYE.y) / (p.x - EYE.x)).atan().to_degrees();
        let rim_top = hub + (base * Vec3::Y) * WHEEL_R;
        let pod_top = by_column(-0.108, 0.126 + 0.053, 0.0);
        let shell = CityShell::new();
        let screen_base = shell.top(CityShell::SCREEN.0, -SEAT_Z);
        assert!(elev(pod_top) < elev(rim_top), "the dial is read through the wheel");
        assert!(pod_top.y > screen_base.y && pod_top.y < screen_base.y + 0.05);
        // Every part within the body's box.
        let c = cabin([0.7, 0.1, 0.1, 1.0]);
        for p in &c.pos {
            assert!(p[0] < 0.94 && p[0] > -1.07 && p[1] > 0.18 && p[1] < 1.33 && p[2].abs() < 0.66, "{p:?}");
        }
        assert!(c.pos.len() / 3 < 6000, "{} triangles", c.pos.len() / 3);
        // (The open roof's cabin and the opening's edge too.)
        for p in cabin_open([0.7, 0.1, 0.1, 1.0]).pos.iter().chain(&roof_frame([0.7, 0.1, 0.1, 1.0]).pos) {
            assert!(p[0] < 0.94 && p[0] > -1.07 && p[1] > 0.18 && p[1] < 1.33 && p[2].abs() < 0.66, "{p:?}");
        }
        // The lever: neutral upright in its gate, each gear its own place.
        let mut seen = vec![lever_lean(0)];
        for g in [-1, 1, 2, 3, 4] {
            let l = lever_lean(g);
            assert!(!seen.contains(&l));
            seen.push(l);
        }
    }

    /// The cabin under the open roof is the closed roof's less the lining over the
    /// opening: 20 quads fewer, every other triangle as it was but for the lining's
    /// shading round the hole; nothing is left under the opening above head height, and the
    /// opening's edge runs round it. The cloth's underside while it moves covers what is
    /// left of the opening. Daylight through the opening: the seats' tops gain, what faces
    /// down gains nothing, nothing gets darker, and the black trim stays trim.
    #[test]
    fn cabin_under_the_open_roof() {
        let paint = [0.7, 0.1, 0.1, 1.0];
        let (closed, open) = (cabin(paint), cabin_open(paint));
        assert_eq!(closed.pos.len() - open.pos.len(), 20 * 6);
        let (front, rear) = crate::vehicles::CITY_ROOF_OPENING;
        let shell = CityShell::new();
        let half = shell.roof(0.0)[OPENING_SEGS.start].z;
        let centre = |m: &MeshBuilder, t: usize| (0..3).map(|k| Vec3::from(m.pos[t + k])).sum::<Vec3>() / 3.0;
        let overhead = |c: Vec3| c.x < front && c.x > rear && c.z.abs() < half && c.y > 1.2;
        let key = |m: &MeshBuilder, t: usize| [0, 1, 2].map(|k| (m.pos[t + k].map(f32::to_bits), m.col[t + k].map(f32::to_bits)));
        let mut at = 0;
        let mut gone = 0;
        for t in (0..closed.pos.len()).step_by(3) {
            if at < open.pos.len() && key(&closed, t) == key(&open, at) {
                assert!(!overhead(centre(&open, at)));
                // (Shaded as before, but for the lining next to the hole.)
                let same = (0..3).all(|k| closed.nor[t + k] == open.nor[at + k]);
                assert!(same || closed.col[t] == LINER, "triangle {t}");
                at += 3;
            } else {
                assert!(overhead(centre(&closed, t)) && closed.col[t] == LINER, "triangle {t} at {:?}", centre(&closed, t));
                gone += 1;
            }
        }
        assert_eq!((at, gone), (open.pos.len(), 40));
        // The opening's edge: a closed band round the hole, from the roof's surface down
        // past the lining, facing the hole's middle.
        let frame = roof_frame(paint);
        assert_eq!(frame.pos.len(), 2 * (5 + 4) * 6);
        let mid = Vec3::new(0.5 * (front + rear), 1.28, 0.0);
        for t in (0..frame.pos.len()).step_by(3) {
            let c = centre(&frame, t);
            assert!(Vec3::from(frame.nor[t]).dot(mid - c) > 0.0, "the edge at {c:?} faces away from the hole");
            assert!(c.x <= front + 1e-3 && c.x >= rear - 1e-3 && c.z.abs() <= half + 1e-3);
        }
        let depth = frame.pos.iter().map(|p| shell.top(p[0], p[2]).y - p[1]).fold(0.0f32, f32::max);
        assert!(depth > LINING + 0.01 && depth < 0.04, "the edge is {depth} m deep");
        // The cloth's underside, half way: from its front edge to the opening's rear edge.
        let under = fabric_lining(0.5);
        let x0 = under.pos.iter().map(|p| p[0]).fold(f32::MIN, f32::max);
        let x1 = under.pos.iter().map(|p| p[0]).fold(f32::MAX, f32::min);
        assert!((x0 - 0.5 * (front + rear)).abs() < 1e-3 && (x1 - rear).abs() < 1e-3);
        assert!(under.nor.iter().all(|n| n[1] < -0.7), "it faces down");
        assert!(fabric_lining(1.0).pos.is_empty());
        // Daylight.
        let (mut painted, mut trim) = split_trim(cabin_open(paint));
        let (painted_was, trim_was) = (painted.col.clone(), trim.col.clone());
        sky_lit(&mut painted);
        sky_lit(&mut trim);
        let gain = |m: &MeshBuilder, was: &[[f32; 4]], v: usize| m.col[v][0].max(m.col[v][1]).max(m.col[v][2]) / was[v][0].max(was[v][1]).max(was[v][2]);
        let (mut most, mut seat_top) = (1.0f32, 1.0f32);
        for (m, was) in [(&painted, &painted_was), (&trim, &trim_was)] {
            for v in 0..m.pos.len() {
                let g = gain(m, was, v);
                assert!(g >= 1.0 - 1e-6 && g <= 1.0 + SKY_GAIN * 0.5 + 1e-4 && m.col[v].iter().all(|c| *c <= 1.0 + 1e-6), "{:?}", m.col[v]);
                if m.nor[v][1] < -0.9 {
                    assert!(g < 1.05, "a point facing down gains {g}");
                }
                most = most.max(g);
                let p = m.pos[v];
                if m.nor[v][1] > 0.9 && (p[1] - 0.46).abs() < 0.02 && p[0] > -0.4 && p[0] < 0.2 && p[2].abs() < 0.55 {
                    seat_top = seat_top.max(g);
                }
            }
        }
        assert!(seat_top > 1.2 && most < 2.6, "seat cushions x{seat_top}, most x{most}");
        let (again, trim_again) = split_trim({
            let mut all = MeshBuilder::new();
            for m in [&painted, &trim] {
                all.pos.extend_from_slice(&m.pos);
                all.nor.extend_from_slice(&m.nor);
                all.col.extend_from_slice(&m.col);
            }
            all
        });
        assert_eq!((again.pos.len(), trim_again.pos.len()), (painted.pos.len(), trim.pos.len()), "the trim is still the trim");
    }
}

// The cabin in the drawn car (`car_view::Body::Vehicle`).

use crate::car_view::{
    BodyPart, Cabin, CabinParts, GearLeverVis, RoofPart, SpeedoNeedle, SteeringWheelVis, Sunroof,
};

/// The model's frame (ground, footprint centre) in its chassis frame: the
/// driven car's wheel centres on the physics model's at rest (`spawn_prop_car` works the
/// same out for any car; the test `city_car_drawn_where_physics_says` holds this to it).
pub const MODEL_OFFSET: [f32; 2] = [-0.065, -0.014];

/// The driver's eyes in the chassis frame (`EYE` in the model's).
pub const CHASSIS_EYE: [f32; 3] = [
    EYE.x + MODEL_OFFSET[0],
    EYE.y + MODEL_OFFSET[1],
    EYE.z,
];

/// The city car's cabin as drawn (`cars::CarDef::body`): its dashboard, instruments and lever, and the fabric roof that
/// opens (`cars::options::Role::Roof`).
pub const CABIN: Cabin = Cabin {
    build: |_, colour, _| {
        let (vm, fabric) = crate::vehicles::build_driven_city(colour);
        (vm, Some(fabric))
    },
    wheel_place,
    own_materials: true,
    spawn,
};

fn spawn(p: &mut ChildSpawnerCommands, parts: CabinParts) {
    use crate::vehicles;
    let CabinParts {
        sim,
        meshes,
        body_mat,
        cabin_mats,
        offset,
        at,
        wheel: (wheel_c, axis, base),
        paint,
        extra,
        ..
    } = parts;
    let Some(cabin_mat) = cabin_mats.first() else {
        return;
    };
    use bevy::light::NotShadowReceiver;
    let mat = || MeshMaterial3d(cabin_mat.clone());
    // The roof as it stands (no folding when the car is put down), and what
    // follows it: the cloth, and the cabin under a closed roof or an open one.
    let open = if crate::cars::options::roof_open(sim.kind).unwrap_or(false) {
        1.0
    } else {
        0.0
    };
    let closed = meshes.add(extra.unwrap_or_default().build());
    let moving = meshes.add(vehicles::city_fabric(1.0).build());
    let lining = meshes.add(fabric_lining(0.5).build());
    let cloth = if open > 0.0 { moving.clone() } else { closed.clone() };
    let (painted, trim) = split_trim(cabin(paint));
    let (mut painted_open, mut trim_open) = split_trim(cabin_open(paint));
    sky_lit(&mut painted_open);
    sky_lit(&mut trim_open);
    let mut frame = roof_frame(paint);
    sky_lit(&mut frame);
    p.spawn((BodyPart, Sunroof { car: sim.kind, open, closed, moving, lining: lining.clone() }, at, Visibility::default()))
        .with_children(|r| {
            let part = |part: RoofPart| (part, part.visibility(open), Transform::IDENTITY);
            r.spawn((part(RoofPart::Fabric), Mesh3d(cloth), MeshMaterial3d(body_mat.clone())));
            r.spawn((part(RoofPart::Lining), NotShadowReceiver, Mesh3d(lining), mat()));
            r.spawn((part(RoofPart::CabinClosed), NotShadowReceiver, Mesh3d(meshes.add(painted.build())), mat()));
            r.spawn((
                part(RoofPart::CabinClosed),
                NotShadowReceiver,
                Mesh3d(meshes.add(trim.build())),
                MeshMaterial3d(cabin_mats[1].clone()),
            ));
            for m in [painted_open, frame] {
                r.spawn((part(RoofPart::CabinOpen), NotShadowReceiver, Mesh3d(meshes.add(m.build())), mat()));
            }
            r.spawn((
                part(RoofPart::CabinOpen),
                NotShadowReceiver,
                Mesh3d(meshes.add(trim_open.build())),
                MeshMaterial3d(cabin_mats[1].clone()),
            ));
        });
    p.spawn((
        BodyPart,
        NotShadowReceiver,
        SteeringWheelVis {
            centre: wheel_c + offset,
            axis,
            base,
        },
        Mesh3d(meshes.add(steering_wheel().build())),
        mat(),
        Transform::from_translation(wheel_c + offset).with_rotation(base),
    ));
    let (centre, axis, base) = speedo_place();
    p.spawn((
        BodyPart,
        NotShadowReceiver,
        SpeedoNeedle {
            centre: centre + offset,
            axis,
            base,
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

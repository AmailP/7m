//! The yard on screen (`test_yard`): the asphalt between its pieces (the pieces'
//! rectangles cut out, as the training area's yard), the wet pad and the ramp drawn as
//! the physics' own triangles (`training_view::piece`), the painted lines and labels,
//! and a sign on the lot's asphalt before the gate. The cones and the parked cars are
//! the lot's (`world`).

use crate::ground_look::{self, lines, FlatMesh, Grid};
use crate::meshes::{cylinder, MeshBuilder};
use crate::blend::mix;
use crate::road_view::shade;
use crate::scenery_view::{glyph, text_cols};
use crate::test_yard::{Check, TestYard, BOUNDS, GATE_X};
use crate::training::Look;
use crate::training_view::{ground_arrow, ground_text, piece};
use bevy::prelude::*;
use m7_physics::Terrain;
use std::f32::consts::TAU;

const PAINT: [f32; 4] = [0.97, 0.97, 0.93, 1.0];

/// The asphalt: the place less the pieces' rectangles, as a grid of the lot's asphalt
/// tones (`ground_look`; nodes every metre and on every piece edge, every 2 m on the `low`
/// preset's lighter geometry), and the gate's floor.
fn asphalt(out: &mut FlatMesh, y: &TestYard, coarse: bool) {
    let step = if coarse { 2.0 } else { 1.0 };
    let (mut xe, mut ze) = (Vec::new(), Vec::new());
    for p in &y.area.pieces {
        let r = p.rect();
        xe.extend([r[0] as f32, r[1] as f32]);
        ze.extend([r[2] as f32, r[3] as f32]);
    }
    let tone = |x: f32, z: f32| ground_look::flat_colour(Look::Asphalt, x, z);
    let b = BOUNDS.map(|v| v as f32);
    let g = Grid::new(
        lines(b[0], b[1], step, &xe),
        lines(b[2], b[3], step, &ze),
        tone,
    );
    g.emit(out, 0.0, |xm, zm| {
        !y.area.pieces.iter().any(|p| {
            let r = p.rect();
            (xm as f64) > r[0] && (xm as f64) < r[1] && (zm as f64) > r[2] && (zm as f64) < r[3]
        })
    });
    // The gate's floor in the wall line.
    let (x0, x1) = (GATE_X[0] as f32, GATE_X[1] as f32);
    let gate = Grid::new(lines(x0, x1, step, &[]), lines(60.0, b[2], 0.3, &[]), tone);
    gate.emit(out, 0.0, |_, _| true);
}

/// All of the yard's ground and marks: the pieces, lines and labels into `b`, the flat
/// asphalt returned as its own indexed mesh. `coarse`: the `low` preset's lighter
/// geometry.
pub fn build(b: &mut MeshBuilder, y: &TestYard, t: &dyn Terrain, coarse: bool) -> FlatMesh {
    let mut flat = FlatMesh::default();
    asphalt(&mut flat, y, coarse);
    for p in &y.area.pieces {
        piece(b, p, coarse);
    }
    let (x0, x1) = (GATE_X[0] as f32, GATE_X[1] as f32);
    b.colour = PAINT;
    // (The start box's sides, its exit line and its START word are the challenge's start,
    // drawn by `world::spawn_start` on every ground.)
    for &(a, c) in y.lines.iter().filter(|&&l| !on_start_box(y, l)) {
        let (va, vc) = (
            Vec2::new(a[0] as f32, a[1] as f32),
            Vec2::new(c[0] as f32, c[1] as f32),
        );
        let d = (vc - va).normalize_or_zero();
        let n = Vec2::new(-d.y, d.x) * 0.075;
        // Extended by half the width at either end, so the corners close.
        let (va, vc) = (va - d * 0.075, vc + d * 0.075);
        let p = |v: Vec2| Vec3::new(v.x, t.height(v.x as f64, v.y as f64) as f32 + 0.004, v.y);
        b.quad(
            p(va + n),
            p(vc + n),
            p(vc - n),
            p(va - n),
            Some(p(va) - Vec3::Y),
        );
    }
    // The finish line, chequered.
    crate::circuit_view::chequer(b, t, y.finish_line[0], y.finish_line[1]);
    for &(c, yaw, s) in y.labels.iter().filter(|l| l.2 != START_WORD) {
        let fwd = Vec3::new(yaw.cos() as f32, 0.0, -yaw.sin() as f32);
        let px = (5.5 / crate::scenery_view::text_cols(s) as f32).min(0.2);
        ground_text(b, Vec3::new(c[0] as f32, 0.004, c[1] as f32), fwd, s, px);
    }
    // Numbers of the challenges, on the ground before each start point (the start box's
    // in it); the drift exit's
    // (whose start point is the pad's middle) by its gate, on the way out to it.
    for (n, at, fwd) in number_spots(y, t) {
        ground_text(b, at + Vec3::Y * 0.004, fwd, &format!("{n}"), 0.25);
    }
    entrance_board(b, y);
    // On the lot's asphalt before the gate: where it leads.
    let xm = 0.5 * (x0 + x1);
    let south = Vec3::Z;
    ground_text(b, Vec3::new(xm, 0.004, 50.0), south, "TEST YARD", 0.14);
    ground_arrow(b, Vec3::new(xm, 0.004, 56.0), south, 4.0);
    flat
}

/// The start box's mark among the yard's labels (`TestYard::labels`), drawn with the start.
const START_WORD: &str = "START";

/// Whether a painted line runs along one of the start box's sides (`TestYard::start_box`):
/// both its ends on the box's edge, and on the same side.
fn on_start_box(y: &TestYard, (a, c): ([f64; 2], [f64; 2])) -> bool {
    let b = y.start_box;
    let near = |u: f64, v: f64| (u - v).abs() < 1e-6;
    let inside = |p: [f64; 2]| {
        p[0] > b[0] - 1e-6 && p[0] < b[1] + 1e-6 && p[1] > b[2] - 1e-6 && p[1] < b[3] + 1e-6
    };
    inside(a)
        && inside(c)
        && ([b[0], b[1]].iter().any(|&x| near(a[0], x) && near(c[0], x))
            || [b[2], b[3]].iter().any(|&z| near(a[1], z) && near(c[1], z)))
}

// ---- The intended way round ----------------------------------------------------------

/// Half the distance between a car's two wheel lines [m]: about the yard cars' track
/// (1.4 to 1.5 m; ESTIMATE, a drawing choice).
const GUIDE_HALF_TRACK: f32 = 0.72;
/// Width of one wheel line [m] (about a tyre's tread; a drawing choice).
const GUIDE_W: f32 = 0.2;
/// The marks' height over the asphalt [m]: under the paint's 4 mm.
const GUIDE_OVER: f32 = 0.0026;

/// One wheel line along `path`, `off` metres to its right, as an indexed strip; `alpha`
/// of the arc length gives each node's opacity (0: a gap).
fn wheel_line(
    out: &mut FlatMesh,
    t: &dyn Terrain,
    path: &[[f64; 2]],
    off: f32,
    rgb: [f32; 3],
    alpha: &dyn Fn(f32, f32, f32) -> f32,
) {
    let v2 = |p: [f64; 2]| Vec2::new(p[0] as f32, p[1] as f32);
    let mut s = 0.0f32;
    let mut prev: Option<u32> = None;
    for i in 0..path.len() {
        let a = v2(path[i.saturating_sub(1)]);
        let c = v2(path[(i + 1).min(path.len() - 1)]);
        let d = (c - a).normalize_or_zero();
        if i > 0 {
            s += (v2(path[i]) - v2(path[i - 1])).length();
        }
        let n = Vec2::new(-d.y, d.x);
        let m = v2(path[i]) + n * off;
        let al = alpha(s, m.x, m.y);
        if al <= 0.0 {
            prev = None;
            continue;
        }
        let base = out.pos.len() as u32;
        for e in [-0.5 * GUIDE_W, 0.5 * GUIDE_W] {
            let q = m + n * e;
            let y = t.height(q.x as f64, q.y as f64) as f32 + GUIDE_OVER;
            out.pos.push([q.x, y, q.y]);
            out.col.push([rgb[0], rgb[1], rgb[2], al]);
        }
        if let Some(p) = prev {
            // (Wound to face up.)
            out.idx.extend([p, p + 1, base, p + 1, base + 1, base]);
        }
        prev = Some(base);
    }
}

/// Faint worn-rubber marks of the intended way round (`TestYard::guide`): two wheel
/// lines forward, darker for 7 m before each stop; the reverse into the gap lighter and
/// dashed. One indexed mesh for a blended material, no shadow; drawing only.
pub fn guide_marks(y: &TestYard, t: &dyn Terrain) -> FlatMesh {
    let g = y.guide();
    let mut out = FlatMesh::default();
    // Arc length of each stop on the forward line.
    let mut s = vec![0.0f32];
    for w in g.fwd.windows(2) {
        let d = ((w[1][0] - w[0][0]).hypot(w[1][1] - w[0][1])) as f32;
        s.push(s.last().unwrap() + d);
    }
    let total = *s.last().unwrap();
    let stops: Vec<f32> = g
        .stops
        .iter()
        .map(|(st, _)| {
            let i = (0..g.fwd.len())
                .min_by(|&a, &b| {
                    let da = (g.fwd[a][0] - st[0]).hypot(g.fwd[a][1] - st[1]);
                    let db = (g.fwd[b][0] - st[0]).hypot(g.fwd[b][1] - st[1]);
                    da.total_cmp(&db)
                })
                .unwrap_or(0);
            s[i]
        })
        .collect();
    // (Opacities chosen by eye: faint against the asphalt, the paint above them.)
    let fwd = |s: f32, x: f32, z: f32| {
        let wear = 0.7 + 0.6 * ground_look::noise(x, z, 4.0, 901);
        let ends = (s / 4.0).min((total - s) / 4.0).clamp(0.0, 1.0);
        let brake = stops
            .iter()
            .map(|&st| {
                let k = st - s;
                if (0.0..7.0).contains(&k) {
                    (1.0 - k / 7.0).sqrt()
                } else {
                    0.0
                }
            })
            .fold(0.0f32, f32::max);
        ends * (0.13 * wear + 0.30 * brake)
    };
    for off in [-GUIDE_HALF_TRACK, GUIDE_HALF_TRACK] {
        wheel_line(&mut out, t, &g.fwd, off, [0.05, 0.05, 0.05], &fwd);
    }
    // Reversing: lighter, in dashes 1 m long every 1.7 m.
    let rev = |s: f32, _x: f32, _z: f32| if s % 1.7 < 1.0 { 0.26 } else { 0.0 };
    for off in [-GUIDE_HALF_TRACK, GUIDE_HALF_TRACK] {
        wheel_line(&mut out, t, &g.rev, off, [0.10, 0.10, 0.10], &rev);
    }
    out
}

// ---- The board beside the start box ----------------------------------------------------

/// Where the challenges' numbers are painted (as `build` paints them): their spot and
/// the reader's way, for every challenge on flat ground (the start box's "1" in it).
fn number_spots(y: &TestYard, t: &dyn Terrain) -> Vec<(usize, Vec3, Vec3)> {
    let mut v = Vec::new();
    for (k, ch) in y.challenges.iter().enumerate() {
        let fwd = Vec3::new(ch.yaw.cos() as f32, 0.0, -ch.yaw.sin() as f32);
        let at = match (ch.key, ch.checks.first()) {
            ("drift-gate", Some(Check::Gate { a, b })) => {
                Vec3::new(0.5 * (a[0] + b[0]) as f32, 0.0, 0.5 * (a[1] + b[1]) as f32) - fwd * 3.0
            }
            // The start box's in it.
            ("start", _) => Vec3::new(ch.start[0] as f32, 0.0, ch.start[1] as f32),
            _ => Vec3::new(ch.start[0] as f32, 0.0, ch.start[1] as f32) - fwd * 2.5,
        };
        if t.height(at.x as f64, at.z as f64) == 0.0 {
            v.push((k + 1, at, fwd));
        }
    }
    v
}

/// The board's place, where the owner asked for it (note of 2026-12-17, which pinned
/// x 92.8, z 67.1, just inside the start box's west line): level with a car waiting in
/// the box (z 67), facing a car arriving through the gate (north), and as close to that
/// spot as the gate allows. Its centre is at x 90.3; its east edge, with the board's
/// lean, reaches 0.98 m east of that (half its 1.9 m width and 1.1 m of half-height on
/// the 1.5° roll), to x 91.28: 0.22 m west of the gate's west post (x 91.5), so a car
/// hugging that post passes clear, and 0.9 m from the start box's west line's paint
/// (its west edge at x 92.175).
pub const BOARD_AT: [f32; 2] = [(GATE_X[0] - 0.2 - 1.0) as f32, 67.0];

/// Where the "you are here" mark is drawn: where the reader stands, about 1.5 m in
/// front of the board (north of it) and a little west, so the mark leaves the start
/// box's line on the plan clear (a drawing choice).
const READER_AT: [f32; 2] = [BOARD_AT[0] - 0.5, BOARD_AT[1] - 1.5];

/// A weathered board beside the start box with a plan of the yard: its outline, the wet
/// pad, the ramp, the painted lines (the parking gap's bays among them), the parked cars,
/// the cones, the challenges' numbers, the way round as a dashed line (`TestYard::guide`,
/// as the marks on the ground) and a "you are here" mark; faded, with patches where the
/// paint has gone and streaks of grime, on two slightly leaning posts. Drawing only, as
/// the Scrub Loop's boards. All colours and sizes chosen by eye.
pub fn entrance_board(b: &mut MeshBuilder, y: &TestYard) {
    let ground = Vec3::new(BOARD_AT[0], 0.0, BOARD_AT[1]);
    let f = Vec3::NEG_Z;
    // The board leans a little (1.5° about its face's normal, 2° back).
    let roll = Quat::from_axis_angle(f, 1.5f32.to_radians());
    let back = Quat::from_axis_angle(Vec3::X, -2f32.to_radians());
    let r = roll * Vec3::Y.cross(f).normalize();
    let up = back * (roll * Vec3::Y);
    let f = r.cross(up).normalize();
    let (hw, hh, cy) = (0.95f32, 1.1f32, 1.75f32);
    let centre = ground + Vec3::Y * cy;
    let at = |u: f32, v: f32, d: f32| centre + r * u + up * v + f * d;
    // Weathering over the board's face: how much paint is gone (0..1) and grime.
    let gone = |u: f32, v: f32| {
        let n = ground_look::noise(10.0 * u, 10.0 * v, 2.2, 931);
        let edge = 1.0 - (hw - u.abs()).min(hh - v.abs()).clamp(0.0, 0.12) / 0.12;
        ((n - 0.56) / 0.12).clamp(0.0, 1.0).max(0.6 * edge * n)
    };
    let grime = |u: f32, v: f32| {
        let streak = ground_look::noise(30.0 * u, 0.0, 1.0, 932);
        let from_top = ((hh - v) / (2.0 * hh)).clamp(0.0, 1.0);
        0.45 * ((streak - 0.45) / 0.3).clamp(0.0, 1.0) * (1.0 - from_top).powf(0.6)
    };
    let bare = [0.50, 0.47, 0.42, 1.0];
    let paint = [0.85, 0.82, 0.70, 1.0];
    let weather = |c: [f32; 4], u: f32, v: f32, fade: f32| {
        let c = mix(c, paint, fade);
        let c = mix(c, bare, gone(u, v));
        shade(c, 1.0 - grime(u, v))
    };
    // A face of four (u, v) corners at depth d, coloured per corner.
    let mut face = |b: &mut MeshBuilder, q: [[f32; 2]; 4], d: f32, c: [f32; 4], fade: f32| {
        let k0 = b.pos.len();
        let p = q.map(|v| at(v[0], v[1], d));
        b.quad(p[0], p[1], p[2], p[3], Some(centre - f * 5.0));
        for k in k0..b.pos.len() {
            let w = Vec3::from(b.pos[k]) - centre;
            let (u, v) = (w.dot(r), w.dot(up));
            b.col[k] = weather(c, u, v, fade);
        }
    };
    let rect = |u0: f32, v0: f32, u1: f32, v1: f32| [[u0, v0], [u1, v0], [u1, v1], [u0, v1]];
    // Posts (leaning a little more than the board), the board's back and its face in
    // cells, so the weathering varies across it.
    b.colour = [0.34, 0.32, 0.30, 1.0];
    for (s, lean) in [(-0.8f32, 0.03f32), (0.8, -0.02)] {
        let foot = ground + r * s - f * 0.06;
        let axis = (Vec3::Y + r * lean - f * 0.025).normalize();
        cylinder(b, foot, axis, cy + hh + 0.05, 0.045, 6);
    }
    b.colour = [0.30, 0.29, 0.27, 1.0];
    b.cuboid(
        centre - f * 0.025,
        Vec3::new(hw, hh, 0.02),
        Quat::from_mat3(&Mat3::from_cols(r, up, f)),
    );
    let (nu, nv) = (16, 18);
    for i in 0..nu {
        for k in 0..nv {
            let (u0, u1) = (
                -hw + 2.0 * hw * i as f32 / nu as f32,
                -hw + 2.0 * hw * (i + 1) as f32 / nu as f32,
            );
            let (v0, v1) = (
                -hh + 2.0 * hh * k as f32 / nv as f32,
                -hh + 2.0 * hh * (k + 1) as f32 / nv as f32,
            );
            face(b, rect(u0, v0, u1, v1), 0.0, paint, 0.0);
        }
    }
    // The plan: north at the bottom (the way the reader looks, south, is up).
    let bx = BOUNDS.map(|v| v as f32);
    let (xc, zc) = (0.5 * (bx[0] + bx[1]), 0.5 * (bx[2] + bx[3]));
    let sc = 0.0088;
    let vm = -0.12;
    let uv = |x: f32, z: f32| [-(x - xc) * sc, vm + (z - zc) * sc];
    let fade = 0.35;
    let asphalt = [0.55, 0.55, 0.53, 1.0];
    let (a0, a1) = (uv(bx[0], bx[2]), uv(bx[1], bx[3]));
    face(b, rect(a1[0], a0[1], a0[0], a1[1]), 0.003, asphalt, fade);
    let world_rect = |b: &mut MeshBuilder,
                      face: &mut dyn FnMut(&mut MeshBuilder, [[f32; 2]; 4], f32, [f32; 4], f32),
                      r: [f64; 4],
                      d: f32,
                      c: [f32; 4]| {
        let (p, q) = (uv(r[0] as f32, r[2] as f32), uv(r[1] as f32, r[3] as f32));
        face(b, rect(q[0], p[1], p[0], q[1]), d, c, fade);
    };
    for p in &y.area.pieces {
        let c = if p.look == Look::WetAsphalt {
            [0.36, 0.48, 0.62, 1.0]
        } else {
            [0.62, 0.50, 0.38, 1.0]
        };
        world_rect(b, &mut face, p.rect(), 0.005, c);
    }
    // A line on the plan, `w` board metres wide.
    let line = |b: &mut MeshBuilder,
                face: &mut dyn FnMut(&mut MeshBuilder, [[f32; 2]; 4], f32, [f32; 4], f32),
                a: [f32; 2],
                c: [f32; 2],
                w: f32,
                d: f32,
                col: [f32; 4]| {
        let (va, vc) = (Vec2::from(a), Vec2::from(c));
        let dir = (vc - va).normalize_or_zero();
        let n = Vec2::new(-dir.y, dir.x) * 0.5 * w;
        let (va, vc) = (va - dir * 0.5 * w, vc + dir * 0.5 * w);
        face(
            b,
            [
                (va - n).into(),
                (vc - n).into(),
                (vc + n).into(),
                (va + n).into(),
            ],
            d,
            col,
            fade,
        );
    };
    // The yard's edge.
    let edge = [0.22, 0.24, 0.26, 1.0];
    let corners = [
        uv(bx[0], bx[2]),
        uv(bx[1], bx[2]),
        uv(bx[1], bx[3]),
        uv(bx[0], bx[3]),
    ];
    for k in 0..4 {
        line(
            b,
            &mut face,
            corners[k],
            corners[(k + 1) % 4],
            0.014,
            0.006,
            edge,
        );
    }
    let white = [0.96, 0.96, 0.92, 1.0];
    for &(a, c) in &y.lines {
        line(
            b,
            &mut face,
            uv(a[0] as f32, a[1] as f32),
            uv(c[0] as f32, c[1] as f32),
            0.007,
            0.007,
            white,
        );
    }
    for &(c, _) in &y.parked {
        let p = uv(c[0] as f32, c[1] as f32);
        face(
            b,
            rect(p[0] - 0.008, p[1] - 0.018, p[0] + 0.008, p[1] + 0.018),
            0.008,
            [0.25, 0.30, 0.40, 1.0],
            fade,
        );
    }
    for &c in &y.cones {
        let p = uv(c[0] as f32, c[1] as f32);
        face(
            b,
            rect(p[0] - 0.006, p[1] - 0.006, p[0] + 0.006, p[1] + 0.006),
            0.009,
            [0.95, 0.45, 0.10, 1.0],
            fade,
        );
    }
    // The way round, dashed (3 cm on, 2 cm off on the board).
    let g = y.guide();
    let red = [0.78, 0.18, 0.14, 1.0];
    // Where the way comes back over itself (the wet pad's and the full turn's last part
    // of a lap, the eight's crossing), the second pass is left out: the lap reads as one
    // circle and the way out leaves it.
    for path in [&g.fwd, &g.rev] {
        let pts: Vec<Vec2> = path
            .iter()
            .map(|w| Vec2::from(uv(w[0] as f32, w[1] as f32)))
            .collect();
        let mut s = 0.0f32;
        for i in 1..pts.len() {
            let (p, q) = (pts[i - 1], pts[i]);
            let again = (0..i.saturating_sub(40)).any(|j| pts[j].distance(q) < 0.03);
            if s % 0.05 < 0.03 && !again {
                line(b, &mut face, p.into(), q.into(), 0.011, 0.010, red);
            }
            s += q.distance(p);
        }
    }
    // Arrows where the way is not plain (`Guide::arrows`): filled forward, hollow and
    // paler reversing.
    for ar in &g.arrows {
        let c = Vec2::from(uv(ar.at[0] as f32, ar.at[1] as f32));
        let d = Vec2::new(-ar.dir[0] as f32, ar.dir[1] as f32).normalize_or_zero();
        let n = Vec2::new(-d.y, d.x);
        let (tip, l, r) = (
            c + d * 0.02,
            c - d * 0.012 + n * 0.014,
            c - d * 0.012 - n * 0.014,
        );
        if ar.reverse {
            let pale = [0.86, 0.50, 0.44, 1.0];
            for (p, q) in [(tip, l), (l, r), (r, tip)] {
                line(b, &mut face, p.into(), q.into(), 0.006, 0.012, pale);
            }
        } else {
            face(
                b,
                [l.into(), tip.into(), r.into(), r.into()],
                0.012,
                red,
                fade,
            );
        }
    }
    // The challenges' numbers, beside the way.
    let ink = [0.12, 0.13, 0.15, 1.0];
    let digits = |b: &mut MeshBuilder,
                  face: &mut dyn FnMut(&mut MeshBuilder, [[f32; 2]; 4], f32, [f32; 4], f32),
                  c: [f32; 2],
                  s: &str,
                  px: f32,
                  col: [f32; 4]| {
        let cols = text_cols(s) as f32;
        let (u0, v0) = (c[0] - 0.5 * cols * px, c[1] - 3.5 * px);
        for (ci, ch) in s.chars().enumerate() {
            let Some(gl) = glyph(ch) else { continue };
            for (row, bits) in gl.iter().enumerate() {
                for col_ in 0..5 {
                    if bits & (0x10 >> col_) == 0 {
                        continue;
                    }
                    let u = u0 + (ci * 6 + col_) as f32 * px;
                    let v = v0 + (6 - row) as f32 * px;
                    face(b, rect(u, v, u + px, v + px), 0.012, col, 0.2);
                }
            }
        }
    };
    // Each number a little to the left of its way, then pushed apart where two would
    // touch (the drift exit's and the gates' are 5 m apart), with a thin leader line to
    // its spot when it has moved off it.
    let flat = crate::layout::Layout::parking_lot().terrain();
    let spots: Vec<(usize, Vec2, Vec2)> = number_spots(y, &flat)
        .into_iter()
        .map(|(n, p, f)| {
            let d = Vec2::new(-f.x, f.z).normalize_or_zero();
            let q = Vec2::from(uv(p.x, p.z));
            (n, q, q + Vec2::new(-d.y, d.x) * 0.045)
        })
        .collect();
    let mut at: Vec<Vec2> = spots.iter().map(|s| s.2).collect();
    for _ in 0..20 {
        for i in 0..at.len() {
            for j in 0..at.len() {
                let d = at[i] - at[j];
                if i != j && d.length() < 0.1 {
                    at[i] += d.normalize_or(Vec2::X) * 0.5 * (0.1 - d.length());
                }
            }
        }
    }
    for ((n, spot, _), q) in spots.iter().zip(&at) {
        if q.distance(*spot) > 0.04 {
            line(
                b,
                &mut face,
                (*spot).into(),
                (*q - (*q - *spot).normalize() * 0.025).into(),
                0.003,
                0.011,
                ink,
            );
        }
        digits(b, &mut face, (*q).into(), &format!("{n}"), 0.011, ink);
    }
    digits(
        b,
        &mut face,
        [0.0, hh - 0.14],
        "TEST YARD",
        0.026,
        [0.16, 0.30, 0.22, 1.0],
    );
    // You are here: a red disc with a white ring, 2.4 cm across on the board (2.7 m of
    // the yard), so the start box's line beside it stays clear.
    let me = uv(READER_AT[0], READER_AT[1]);
    for (rad, d, c) in [
        (0.012f32, 0.012f32, white),
        (0.008, 0.014, [0.85, 0.12, 0.10, 1.0]),
    ] {
        for k in 0..12 {
            let (a, a2) = (k as f32 / 12.0 * TAU, (k + 1) as f32 / 12.0 * TAU);
            let p = |a: f32| [me[0] + rad * a.cos(), me[1] + rad * a.sin()];
            face(b, [me, p(a), p(a2), me], d, c, 0.15);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::layout::Layout;

    /// The asphalt is drawn at the ground the physics feels, everywhere in the yard.
    #[test]
    fn the_drawn_ground_is_never_above_the_physics_ground() {
        let y = TestYard::new();
        let mut f = FlatMesh::default();
        asphalt(&mut f, &y, false);
        let pos: Vec<[f32; 3]> = f.idx.iter().map(|&i| f.pos[i as usize]).collect();
        let (n, worst, at) = crate::circuit_view::drawn_above(&pos, |x, z| y.area.height(x, z));
        assert_eq!(n, 0, "{n} points above, worst {:.3} m at {at:?}", worst);
    }

    /// The board (drawing only) stands out of the way of a car coming through the gate
    /// along its west post, and of the start box's paint (`world::spawn_start`).
    #[test]
    fn the_board_is_clear_of_the_gate_and_the_box() {
        let y = TestYard::new();
        let mut b = MeshBuilder::new();
        entrance_board(&mut b, &y);
        let east = b.pos.iter().map(|p| p[0]).fold(f32::MIN, f32::max);
        println!("board's east edge: x {east:.3}");
        assert!(east <= (GATE_X[0] - 0.2) as f32, "{east}");
        // (The box's paint is the start's, `BOX_LINE` wide, half outside its edge.)
        let paint = 0.5 * crate::course_view::BOX_LINE;
        assert!(east < (y.start_box[0] - paint) as f32 - 0.5, "{east}");
    }

    #[test]
    fn yard_mesh_size() {
        let mut b = MeshBuilder::new();
        let flat = build(
            &mut b,
            &TestYard::new(),
            &Layout::parking_lot().terrain(),
            false,
        );
        let tris = b.pos.len() / 3;
        println!(
            "test yard mesh: {tris} triangles, flat asphalt {}",
            flat.triangles()
        );
        // (About 1.5 times the 11 000 (the entrance board 3 300 of them) and 59 000
        // measured.)
        assert!(tris > 500 && tris < 17_000, "{tris}");
        assert!(flat.triangles() < 89_000, "{}", flat.triangles());
    }
}

//! The circuit on screen (`circuit`): every piece drawn as exactly the triangles the
//! physics uses (`training_view::piece`), the land between them, the start/finish gate,
//! a board at each station, the painted lines, and a sign on the lot's asphalt before
//! the gate.
//!
//! The land is drawn as 2 m cells of a lattice over the place: a cell no piece reaches
//! at the land's level (0), a cell a piece covers whole not at all, and a cell a piece's
//! edge crosses whole, under the piece, with its corners touching such a cell 2 cm down
//! (so the piece's edge, at 0, always shows above it; the land there is drawn up to 2 cm
//! below the physics' level, as the grass outside the lot's walls). No piece dips below
//! 0 within 3 m of its edge, so the land never shows through a dip.

use crate::circuit::{Circuit, BOUNDS, GATE_Z, START, START_BOX, WIDE};
use crate::ground_look::{self, lines, FlatMesh, Grid, LoopMask};
use crate::meshes::{cylinder, MeshBuilder};
use crate::scenery_view::{glyph, text_cols};
use crate::training::Area;
use crate::training_view::{ground_arrow, ground_text};
use bevy::prelude::*;
use m7_physics::Terrain;

const PAINT: [f32; 4] = [0.97, 0.97, 0.93, 1.0];
/// The scrub's colour on the `low` preset's lighter land (the lot's grass outside the
/// walls, as `ground_look`'s scrub on average).
const SCRUB: [f32; 4] = [0.36, 0.66, 0.25, 1.0];
const CELL: f64 = 2.0;
/// Land cells under a piece's edge: their corners this far down [m].
const UNDER: f32 = 0.02;

/// Whether the cell [x0, x0 + CELL] × [z0, z0 + CELL] is free of pieces (0), partly
/// covered (1) or covered whole (2): sampled every 0.25 m, edges included.
fn cover(area: &Area, x0: f64, z0: f64) -> u8 {
    let (x1, z1) = (x0 + CELL, z0 + CELL);
    let near = area.pieces.iter().any(|p| {
        let r = p.rect();
        r[0] < x1 && r[1] > x0 && r[2] < z1 && r[3] > z0
    });
    if !near {
        return 0;
    }
    let n = 8;
    let mut inside = 0;
    for i in 0..=n {
        for k in 0..=n {
            let (x, z) = (
                x0 + CELL * i as f64 / n as f64,
                z0 + CELL * k as f64 / n as f64,
            );
            if area.piece_at(x, z).is_some() {
                inside += 1;
            }
        }
    }
    match inside {
        0 => 0,
        i if i == (n + 1) * (n + 1) => 2,
        _ => 1,
    }
}

/// The land between the pieces, with the scrub's grain (`ground_look`): the cells at
/// the land's level as one indexed grid into `flat`, the cells under a piece's edge into
/// `b`. `coarse` (the `low` preset's lighter geometry): the flat cells in runs, one quad
/// each, in the scrub's mean colour.
pub fn land(b: &mut MeshBuilder, flat: &mut FlatMesh, area: &Area, mask: &LoopMask, coarse: bool) {
    let nx = ((BOUNDS[1] - BOUNDS[0]) / CELL).ceil() as usize;
    let nz = ((BOUNDS[3] - BOUNDS[2]) / CELL).ceil() as usize;
    let mut cov = vec![0u8; nx * nz];
    for i in 0..nx {
        for k in 0..nz {
            cov[i * nz + k] = cover(
                area,
                BOUNDS[0] + CELL * i as f64,
                BOUNDS[2] + CELL * k as f64,
            );
        }
    }
    let c = |i: isize, k: isize| -> u8 {
        if i < 0 || k < 0 || i >= nx as isize || k >= nz as isize {
            0
        } else {
            cov[i as usize * nz + k as usize]
        }
    };
    // A corner is down when a cell round it is partly covered.
    let down = |i: usize, k: usize| {
        let (i, k) = (i as isize, k as isize);
        [(i - 1, k - 1), (i, k - 1), (i - 1, k), (i, k)]
            .iter()
            .any(|&(a, d)| c(a, d) == 1)
    };
    let x = |i: usize| (BOUNDS[0] + CELL * i as f64).min(BOUNDS[1]) as f32;
    let z = |k: usize| (BOUNDS[2] + CELL * k as f64).min(BOUNDS[3]) as f32;
    let y = |i: usize, k: usize| if down(i, k) { -UNDER } else { 0.0 };
    let tone = |x: f32, z: f32| ground_look::loop_land(x, z, mask.dist(x, z));
    let is_flat = |i: usize, k: usize| {
        c(i as isize, k as isize) == 0
            && !down(i, k)
            && !down(i + 1, k)
            && !down(i, k + 1)
            && !down(i + 1, k + 1)
    };
    let cell = |v: f32, lo: f64| ((v as f64 - lo) / CELL).floor() as usize;
    if coarse {
        b.colour = SCRUB;
        for k in 0..nz {
            let mut run: Option<usize> = None;
            for i in 0..=nx {
                match (i < nx && is_flat(i, k), run) {
                    (true, None) => run = Some(i),
                    (false, Some(i0)) => {
                        b.quad(
                            Vec3::new(x(i0), 0.0, z(k)),
                            Vec3::new(x(i), 0.0, z(k)),
                            Vec3::new(x(i), 0.0, z(k + 1)),
                            Vec3::new(x(i0), 0.0, z(k + 1)),
                            Some(Vec3::new(x(i0), -1.0, z(k))),
                        );
                        run = None;
                    }
                    _ => {}
                }
            }
        }
    } else {
        let g = Grid::new((0..=nx).map(x).collect(), (0..=nz).map(z).collect(), tone);
        g.emit(flat, 0.0, |xm, zm| {
            is_flat(cell(xm, BOUNDS[0]), cell(zm, BOUNDS[2]))
        });
    }
    for k in 0..nz {
        for i in 0..nx {
            if is_flat(i, k) || c(i as isize, k as isize) == 2 {
                continue;
            }
            let v = |a: usize, d: usize| Vec3::new(x(a), y(a, d), z(d));
            let o = Vec3::new(x(i), -1.0, z(k));
            for t in [
                [v(i, k), v(i + 1, k), v(i + 1, k + 1)],
                [v(i, k), v(i + 1, k + 1), v(i, k + 1)],
            ] {
                // (As wound by `tri`; then a colour per vertex.)
                let k0 = b.pos.len();
                b.tri(t[0], t[1], t[2], Some(o));
                for k in k0..b.pos.len() {
                    b.col[k] = tone(b.pos[k][0], b.pos[k][2]);
                }
            }
        }
    }
}

/// Lettering on an upright board facing `fwd` (the reader looks along −fwd), centred at
/// `c`, pixels `px` m.
pub fn board_text(b: &mut MeshBuilder, c: Vec3, fwd: Vec3, s: &str, px: f32) {
    let right = Vec3::Y.cross(fwd).normalize();
    let cols = text_cols(s) as f32;
    let origin = c - right * (0.5 * cols * px) - Vec3::Y * (3.5 * px) + fwd * 0.03;
    for (ci, ch) in s.chars().enumerate() {
        let Some(g) = glyph(ch) else { continue };
        for (row, bits) in g.iter().enumerate() {
            for col in 0..5 {
                if bits & (0x10 >> col) == 0 {
                    continue;
                }
                let p = origin
                    + right * ((ci * 6 + col) as f32 * px)
                    + Vec3::Y * ((6 - row) as f32 * px);
                b.quad(
                    p,
                    p + right * px,
                    p + right * px + Vec3::Y * px,
                    p + Vec3::Y * px,
                    Some(p - fwd),
                );
            }
        }
    }
}

/// A station board on two posts beside the track at `p` (ground `y`), facing `fwd`.
fn station_board(b: &mut MeshBuilder, p: Vec3, fwd: Vec3, label: &str) {
    let right = Vec3::Y.cross(fwd).normalize();
    let px = 0.09;
    let w = text_cols(label) as f32 * px + 0.4;
    b.colour = [0.30, 0.30, 0.30, 1.0];
    for s in [-0.5f32, 0.5] {
        cylinder(b, p + right * (s * (w - 0.2)), Vec3::Y, 1.9, 0.04, 6);
    }
    b.colour = [0.95, 0.85, 0.15, 1.0];
    b.cuboid(
        p + Vec3::Y * 1.6,
        Vec3::new(0.5 * w, 0.35, 0.02),
        Quat::from_rotation_arc(Vec3::Z, fwd),
    );
    b.colour = [0.08, 0.08, 0.08, 1.0];
    board_text(b, p + Vec3::Y * 1.6 + fwd * 0.02, fwd, label, px);
}

/// A painted line on the ground from `a` to `c` (heights from the terrain).
fn paint(b: &mut MeshBuilder, t: &dyn Terrain, a: [f64; 2], c: [f64; 2], w: f32) {
    let (va, vc) = (
        Vec2::new(a[0] as f32, a[1] as f32),
        Vec2::new(c[0] as f32, c[1] as f32),
    );
    let d = (vc - va).normalize_or_zero();
    let n = Vec2::new(-d.y, d.x) * (0.5 * w);
    let p = |v: Vec2| Vec3::new(v.x, t.height(v.x as f64, v.y as f64) as f32 + 0.006, v.y);
    b.quad(
        p(va + n),
        p(vc + n),
        p(vc - n),
        p(va - n),
        Some(p(va) - Vec3::Y),
    );
}

/// Side of a chequered line's squares [m] (a drawing choice: read as squares from the
/// driver's seat a few car lengths away).
pub const CHEQUER: f64 = 0.5;
/// A chequered line's black (the white is the paint's).
const CHEQUER_BLACK: [f32; 4] = [0.04, 0.04, 0.05, 1.0];
/// A chequered line over the ground [m]: over the plain paint (4 to 6 mm), whose ends
/// it meets at a box's corners.
const CHEQUER_OVER: f32 = 0.008;

/// The squares of a chequered line from `a` to `c`: two rows, one either side of the
/// line, as many squares along it as fit its length (of `CHEQUER` when the length is a
/// multiple of it); each its four corners (x, z) and whether it is black. In order
/// along the line, the row on the left of a → c first; black and white in turn.
pub fn chequer_cells(a: [f64; 2], c: [f64; 2]) -> Vec<([[f64; 2]; 4], bool)> {
    let (dx, dz) = (c[0] - a[0], c[1] - a[1]);
    let len = dx.hypot(dz);
    let n = (len / CHEQUER).round().max(1.0) as usize;
    let (d, w) = ([dx / len, dz / len], len / n as f64);
    let left = [d[1], -d[0]];
    let at = |s: f64, o: f64| [a[0] + d[0] * s + left[0] * o, a[1] + d[1] * s + left[1] * o];
    let mut cells = Vec::with_capacity(2 * n);
    for col in 0..n {
        for row in 0..2 {
            let (s0, s1) = (col as f64 * w, (col + 1) as f64 * w);
            let (o0, o1) = (CHEQUER * (1 - row) as f64, CHEQUER * -(row as f64));
            cells.push((
                [at(s0, o0), at(s1, o0), at(s1, o1), at(s0, o1)],
                (col + row) % 2 == 0,
            ));
        }
    }
    cells
}

/// A chequered line painted on the ground from `a` to `c` (`chequer_cells`; heights
/// from the terrain). Leaves the builder's colour as the paint's.
pub fn chequer(b: &mut MeshBuilder, t: &dyn Terrain, a: [f64; 2], c: [f64; 2]) {
    for (q, black) in chequer_cells(a, c) {
        b.colour = if black { CHEQUER_BLACK } else { PAINT };
        let p = |v: [f64; 2]| {
            Vec3::new(
                v[0] as f32,
                t.height(v[0], v[1]) as f32 + CHEQUER_OVER,
                v[1] as f32,
            )
        };
        b.quad(p(q[0]), p(q[1]), p(q[2]), p(q[3]), Some(p(q[0]) - Vec3::Y));
    }
    b.colour = PAINT;
}

/// All of the circuit's ground, its gate, boards and marks: into `b`, and the flat land
/// and the gate's floor returned as their own indexed mesh. `coarse`: the `low`
/// preset's lighter geometry.
pub fn build(b: &mut MeshBuilder, c: &Circuit, t: &dyn Terrain, coarse: bool) -> FlatMesh {
    let mut flat = FlatMesh::default();
    let mask = LoopMask::new(&c.area, BOUNDS);
    land(b, &mut flat, &c.area, &mask, coarse);
    for p in &c.area.pieces {
        ground_look::loop_piece(b, p, coarse, &mask);
    }
    // The gate's floor in the wall line.
    let (z0, z1) = (GATE_Z[0] as f32, GATE_Z[1] as f32);
    let gate = Grid::new(
        lines(100.0, BOUNDS[0] as f32, 0.3, &[]),
        lines(z0, z1, 1.0, &[]),
        |x, z| ground_look::loop_land(x, z, 0.0),
    );
    gate.emit(&mut flat, 0.0, |_, _| true);
    // Painted lines.
    b.colour = PAINT;
    for &(a, e) in &c.lines {
        paint(b, t, a, e, 0.3);
    }
    // The start/finish line between the posts, chequered.
    chequer(b, t, c.start_line[0], c.start_line[1]);
    // The start box's mark: 2 m before it, read by a car coming down the straight (as
    // the yard's).
    let sb = START_BOX;
    let (xm, zm) = (0.5 * (sb[0] + sb[1]), sb[2] - 2.0);
    let ym = t.height(xm, zm) as f32 + 0.004;
    let px = (5.5 / text_cols("START") as f32).min(0.2);
    ground_text(b, Vec3::new(xm as f32, ym, zm as f32), Vec3::Z, "START", px);
    // Start/finish gate: two posts and a chequered banner across the track.
    let (pa, pb) = (c.posts[0], c.posts[1]);
    b.colour = [0.85, 0.85, 0.85, 1.0];
    for p in [pa, pb] {
        cylinder(
            b,
            Vec3::new(p[0] as f32, 0.0, p[1] as f32),
            Vec3::Y,
            4.6,
            crate::circuit::POST_R as f32,
            8,
        );
    }
    let n = 24;
    let (x0, x1) = (pa[0] as f32, pb[0] as f32);
    for k in 0..n {
        for row in 0..2 {
            b.colour = if (k + row) % 2 == 0 {
                [0.05, 0.05, 0.05, 1.0]
            } else {
                [0.97, 0.97, 0.97, 1.0]
            };
            let xa = x0 + (x1 - x0) * k as f32 / n as f32;
            let xb = x0 + (x1 - x0) * (k + 1) as f32 / n as f32;
            let ya = 3.8 + 0.3 * row as f32;
            b.cuboid(
                Vec3::new(0.5 * (xa + xb), ya + 0.15, START[1] as f32),
                Vec3::new(0.5 * (xb - xa), 0.15, 0.03),
                Quat::IDENTITY,
            );
        }
    }
    // A board before each station, on the left of the track 3 m out, facing the
    // driver coming.
    for s in c.stations.iter().skip(1) {
        let dir = Vec3::new(
            s.b[0] as f32 - s.a[0] as f32,
            0.0,
            s.b[1] as f32 - s.a[1] as f32,
        )
        .normalize();
        // `a` is on the left of the way round; the way round is `dir` turned left.
        let fwd = Vec3::new(dir.z, 0.0, -dir.x);
        let at = Vec3::new(s.a[0] as f32, 0.0, s.a[1] as f32) - dir * 2.0 - fwd * 4.0;
        let y = t.height(at.x as f64, at.z as f64) as f32;
        station_board(b, at + Vec3::Y * y, -fwd, s.label);
    }
    // On the lot's asphalt before the gate: where it leads.
    b.colour = PAINT;
    let east = Vec3::X;
    let zm = 0.5 * (z0 + z1);
    ground_text(b, Vec3::new(92.0, 0.004, zm), east, "SCRUB LOOP", 0.2);
    ground_arrow(b, Vec3::new(97.0, 0.004, zm), east, 4.0);
    ground_text(
        b,
        Vec3::new((START[0] - WIDE) as f32 - 4.0, 0.004, zm),
        -east,
        "PARKING",
        0.2,
    );
    flat
}

/// Points of the drawn triangles `pos` (a barycentric grid of 8 per side on each) above
/// the ground `h` by more than 0.1 mm: how many, the worst height above [m] and where.
#[cfg(test)]
pub(crate) fn drawn_above(pos: &[[f32; 3]], h: impl Fn(f64, f64) -> f64) -> (usize, f64, [f64; 2]) {
    let n = 8;
    let (mut count, mut worst, mut at) = (0, 0.0, [0.0; 2]);
    for t in pos.chunks_exact(3) {
        let v: [[f64; 3]; 3] = std::array::from_fn(|k| t[k].map(f64::from));
        for i in 0..=n {
            for j in 0..=n - i {
                let (a, b) = (i as f64 / n as f64, j as f64 / n as f64);
                let c = 1.0 - a - b;
                let p: [f64; 3] = std::array::from_fn(|k| a * v[0][k] + b * v[1][k] + c * v[2][k]);
                let above = p[1] - h(p[0], p[2]);
                if above > 1e-4 {
                    count += 1;
                    if above > worst {
                        (worst, at) = (above, [p[0], p[2]]);
                    }
                }
            }
        }
    }
    (count, worst, at)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::layout::Layout;

    /// The land is drawn at or below the ground the physics feels, everywhere in the
    /// place: nowhere does a wheel sink into drawn land.
    #[test]
    fn the_drawn_ground_is_never_above_the_physics_ground() {
        let c = Circuit::new();
        let (mut l, mut f) = (MeshBuilder::new(), FlatMesh::default());
        land(
            &mut l,
            &mut f,
            &c.area,
            &LoopMask::new(&c.area, BOUNDS),
            false,
        );
        l.pos.extend(f.idx.iter().map(|&i| f.pos[i as usize]));
        let (n, worst, at) = drawn_above(&l.pos, |x, z| c.area.height(x, z));
        assert_eq!(n, 0, "{n} points above, worst {:.3} m at {at:?}", worst);
    }

    #[test]
    fn circuit_mesh_size() {
        let c = Circuit::new();
        let t = Layout::parking_lot().terrain();
        let mut b = MeshBuilder::new();
        let t0 = std::time::Instant::now();
        let flat = build(&mut b, &c, &t, false);
        let tris = b.pos.len() / 3;
        let (mut l, mut f) = (MeshBuilder::new(), FlatMesh::default());
        land(
            &mut l,
            &mut f,
            &c.area,
            &LoopMask::new(&c.area, BOUNDS),
            false,
        );
        println!(
            "circuit mesh: {tris} triangles ({} of them the land under the pieces' edges), \
             flat land {}, built in {:.0} ms",
            l.pos.len() / 3,
            flat.triangles(),
            t0.elapsed().as_secs_f64() * 1e3
        );
        // (About 1.5 times the 271 000 and 55 000 measured; the track cut to 0.6 m for
        // its driving lines.)
        assert!(tris > 5_000 && tris < 400_000, "{tris}");
        assert!(flat.triangles() < 82_000, "{}", flat.triangles());
    }

    /// Goal 12: each place has one chequered start line and one chequered finish line
    /// (the loop's are the same line), of half-metre squares, with no plain line under
    /// them.
    #[test]
    fn each_place_has_a_chequered_start_and_finish_line() {
        use crate::test_yard::{Check, TestYard};
        let same = |l: &([f64; 2], [f64; 2]), s: [[f64; 2]; 2]| {
            (l.0 == s[0] && l.1 == s[1]) || (l.0 == s[1] && l.1 == s[0])
        };
        // The yard: the start line is the box's exit edge (the car leaves it southwards).
        let y = TestYard::shared();
        let b = y.start_box;
        assert_eq!(y.start_line, [[b[0], b[3]], [b[1], b[3]]]);
        assert!(
            !y.lines.iter().any(|l| same(l, y.start_line)),
            "not doubled"
        );
        // (The box's other three sides are still painted.)
        for side in [
            [[b[0], b[2]], [b[1], b[2]]],
            [[b[0], b[2]], [b[0], b[3]]],
            [[b[1], b[2]], [b[1], b[3]]],
        ] {
            assert!(y.lines.iter().any(|l| same(l, side)), "{side:?}");
        }
        // Its finish: across the mouth of the last bay, between the two parked cars.
        let park = y.challenges.last().unwrap();
        assert_eq!(park.key, "park");
        let Check::Park { c, half, out } = park.checks[0] else {
            panic!("the last challenge is the parking")
        };
        let mouth = c[1] + out[1] * half[1];
        assert_eq!(
            y.finish_line,
            [[c[0] - half[0], mouth], [c[0] + half[0], mouth]]
        );
        let xs: Vec<f64> = y.parked.iter().map(|p| p.0[0]).collect();
        assert_eq!(xs.len(), 2);
        assert!(xs[0] < y.finish_line[0][0] && xs[1] > y.finish_line[1][0]);
        assert!(!y.lines.iter().any(|l| same(l, y.finish_line)));
        assert_ne!(y.start_line, y.finish_line);
        // The loop: one line for both, between its posts at the start.
        let c = Circuit::shared();
        let line = c.start_line;
        assert_eq!(c.finish_line(), line);
        assert_eq!(line, [c.stations[0].a, c.stations[0].b]);
        assert!(line[0][1] == START[1] && line[1][1] == START[1]);
        assert!(c.posts[0][0] < line[0][0] && c.posts[1][0] > line[1][0]);
        assert!(!c.lines.iter().any(|l| same(l, line)), "not doubled");
        // The timing line the run uses is the one painted.
        let course = crate::courses::Course::circuit(c, 0);
        let crate::courses::Start::Line(l) = course.start else {
            panic!("the loop starts at a line")
        };
        assert_eq!(l, line);
        // The squares: two rows of half-metre squares, black and white in turn, covering
        // the line's length.
        for (what, l) in [
            ("yard start", y.start_line),
            ("yard finish", y.finish_line),
            ("loop", line),
        ] {
            let len = (l[1][0] - l[0][0]).hypot(l[1][1] - l[0][1]);
            let cells = chequer_cells(l[0], l[1]);
            let n = (len / CHEQUER).round() as usize;
            assert_eq!(cells.len(), 2 * n, "{what}");
            let mut area = 0.0;
            for (k, (q, black)) in cells.iter().enumerate() {
                let (col, row) = (k / 2, k % 2);
                assert_eq!(*black, (col + row) % 2 == 0, "{what}: cell {k}");
                let side = |i: usize, j: usize| (q[i][0] - q[j][0]).hypot(q[i][1] - q[j][1]);
                for (i, j) in [(0, 1), (1, 2), (2, 3), (3, 0)] {
                    assert!((side(i, j) - CHEQUER).abs() < 1e-9, "{what}: a square");
                }
                area += side(0, 1) * side(1, 2);
            }
            assert!((area - len * 2.0 * CHEQUER).abs() < 1e-6, "{what}");
            assert_eq!(
                cells.iter().filter(|c| c.1).count(),
                n,
                "{what}: half black"
            );
        }
    }
}

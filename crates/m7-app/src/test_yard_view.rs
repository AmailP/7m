//! The yard on screen (`test_yard`): the asphalt between its pieces (the pieces'
//! rectangles cut out, as the training area's yard), the wet pad and the ramp drawn as
//! the physics' own triangles (`training_view::piece`), the painted lines and labels,
//! and a sign on the lot's asphalt before the gate. The cones and the parked cars are
//! the lot's (`world`).

use crate::ground_look::{self, lines, FlatMesh, Grid};
use crate::meshes::MeshBuilder;
use crate::test_yard::{Check, TestYard, BOUNDS, GATE_X};
use crate::training::Look;
use crate::training_view::{ground_arrow, ground_text, piece};
use bevy::prelude::*;
use m7_physics::Terrain;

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
    for &(a, c) in &y.lines {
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
    for &(c, yaw, s) in &y.labels {
        let fwd = Vec3::new(yaw.cos() as f32, 0.0, -yaw.sin() as f32);
        let px = (5.5 / crate::scenery_view::text_cols(s) as f32).min(0.2);
        ground_text(b, Vec3::new(c[0] as f32, 0.004, c[1] as f32), fwd, s, px);
    }
    // Numbers of the challenges, on the ground before each start point; the drift exit's
    // (whose start point is the pad's middle) by its gate, on the way out to it.
    for (k, ch) in y.challenges.iter().enumerate() {
        let fwd = Vec3::new(ch.yaw.cos() as f32, 0.0, -ch.yaw.sin() as f32);
        let at = match (ch.key, ch.checks.first()) {
            ("drift-gate", Some(Check::Gate { a, b })) => {
                Vec3::new(0.5 * (a[0] + b[0]) as f32, 0.0, 0.5 * (a[1] + b[1]) as f32) - fwd * 3.0
            }
            _ => Vec3::new(ch.start[0] as f32, 0.0, ch.start[1] as f32) - fwd * 2.5,
        };
        if t.height(at.x as f64, at.z as f64) == 0.0 && k > 0 {
            ground_text(b, at + Vec3::Y * 0.004, fwd, &format!("{}", k + 1), 0.25);
        }
    }
    // On the lot's asphalt before the gate: where it leads.
    let xm = 0.5 * (x0 + x1);
    let south = Vec3::Z;
    ground_text(b, Vec3::new(xm, 0.004, 50.0), south, "TEST YARD", 0.14);
    ground_arrow(b, Vec3::new(xm, 0.004, 56.0), south, 4.0);
    flat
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
        // (About 1.5 times the 8 000 and 59 000 measured.)
        assert!(tris > 500 && tris < 12_000, "{tris}");
        assert!(flat.triangles() < 89_000, "{}", flat.triangles());
    }
}

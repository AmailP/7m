//! The circuit on screen (`circuit`): its ground drawn as exactly the triangles the
//! physics uses (`field::Field::triangles`), flat-shaded so the land shows its facets,
//! coloured per vertex (`ground_look::loop_tone`: the worn line, the dusty edges, the
//! windrows, the land); the bushes, rocks and trees on the land, the spectators' rail
//! and the marshals' hut, the start/finish gate and line, a pair of small flags at each
//! station, and a sign on the lot's asphalt before the gate.
//!
//! A triangle is cut into smaller ones in its own plane where the colours need it (the
//! track's driving lines, the land's patches): the surface stays the physics' own.

use crate::circuit::{Circuit, PropKind, BOUNDS, FORD_D, GATE_Z, HUT, RAIL, START};
use crate::ground_look::{self, lines, FlatMesh, Grid};
use crate::meshes::{cylinder, MeshBuilder};
use crate::training_view::{ground_arrow, ground_text};
use bevy::prelude::*;
use m7_physics::Terrain;

const PAINT: [f32; 4] = [0.97, 0.97, 0.93, 1.0];

/// The circuit's ground into `b`: every triangle of its field, cut for its colours
/// (`coarse`, the `low` preset's lighter geometry: as the physics has them).
pub fn ground(b: &mut MeshBuilder, c: &Circuit, coarse: bool) {
    let Some(f) = &c.area.field else { return };
    let colour = |q: Vec3, n: Vec3| ground_look::loop_tone(&c.geo, q, n);
    f.triangles(|t, surf, cut| {
        let p: [Vec3; 3] =
            std::array::from_fn(|k| Vec3::new(t[k][0] as f32, t[k][1] as f32, t[k][2] as f32));
        // The open land's 4 m facets to 2.8 m for its patches; a way's own ground cut
        // twice (to 0.5 m on its 1 m cells) for its driving lines; the rest (verges,
        // windrows, banks) as the physics has it.
        let on_way = f.surfaces[surf as usize].line.is_some();
        let max = if coarse {
            8.0
        } else if cut == 1 {
            2.9
        } else if on_way {
            0.75 * 4.0 / cut as f32
        } else {
            8.0
        };
        let mid = (p[0] + p[1] + p[2]) / 3.0;
        ground_look::subdivide(b, p[0], p[1], p[2], mid - Vec3::Y, max, &colour);
    });
}

/// A low rounded lump of `segs` sides and two rings round `c` (its foot), `r` wide and
/// `h` high, its points moved about by `seed`: a bush's clump, a rock.
fn lump(b: &mut MeshBuilder, c: Vec3, r: f32, h: f32, segs: usize, rough: f32, seed: u64) {
    let jig = |k: usize| {
        let v = (seed
            .wrapping_mul(6364136223846793005)
            .wrapping_add((k as u64 + 1).wrapping_mul(1442695040888963407))
            >> 33) as f32
            / (1u64 << 31) as f32;
        1.0 + rough * (v - 0.5)
    };
    let ring = |y: f32, rr: f32, o: usize| -> Vec<Vec3> {
        (0..segs)
            .map(|i| {
                let a = (i as f32 + 0.5 * o as f32) / segs as f32 * std::f32::consts::TAU;
                let j = jig(o * segs + i);
                c + Vec3::new(
                    rr * j * a.cos(),
                    y * jig(o * segs + i + 31),
                    rr * j * a.sin(),
                )
            })
            .collect()
    };
    let (r0, r1) = (ring(-0.15, r, 0), ring(0.55 * h, 0.8 * r, 1));
    let top = c + Vec3::Y * h;
    let inside = c + Vec3::Y * (0.3 * h);
    for i in 0..segs {
        let j = (i + 1) % segs;
        b.tri(r0[i], r0[j], r1[i], Some(inside));
        b.tri(r0[j], r1[j], r1[i], Some(inside));
        b.tri(r1[i], r1[j], top, Some(inside));
    }
}

fn shade(c: [f32; 4], k: f32) -> [f32; 4] {
    [c[0] * k, c[1] * k, c[2] * k, c[3]]
}

/// The bushes, rocks and trees.
fn props(b: &mut MeshBuilder, c: &Circuit, t: &dyn Terrain, coarse: bool) {
    for p in &c.props {
        // (The `low` preset draws no bushes: the scene's triangle target, `bench`.)
        if coarse && p.kind == PropKind::Bush {
            continue;
        }
        let y = t.height(p.p[0], p.p[1]) as f32;
        let at = Vec3::new(p.p[0] as f32, y, p.p[1] as f32);
        let v = (p.seed % 1000) as f32 / 1000.0;
        let s = p.size as f32;
        match p.kind {
            PropKind::Tree => crate::world::tree(b, at - Vec3::Y * 0.2, s, 1),
            PropKind::Pine => crate::world::tree(b, at - Vec3::Y * 0.2, s, 0),
            PropKind::Bush => {
                // Two or three clumps, olive to dark green.
                let n = 2 + (p.seed % 2) as usize;
                for k in 0..n {
                    let a = v * 6.283 + 2.2 * k as f32;
                    let off = Vec3::new(a.cos(), 0.0, a.sin()) * (0.35 * s * k.min(1) as f32);
                    b.colour = shade(
                        if (p.seed / 7 + k as u64) % 3 == 0 {
                            [0.40, 0.47, 0.22, 1.0]
                        } else {
                            [0.24, 0.42, 0.18, 1.0]
                        },
                        0.9 + 0.2 * v,
                    );
                    let r = 0.5 * s * (1.0 - 0.25 * k as f32);
                    lump(b, at + off, r, 1.1 * r, 6, 0.35, p.seed + k as u64);
                }
            }
            PropKind::Rock => {
                b.colour = shade([0.60, 0.57, 0.52, 1.0], 0.85 + 0.3 * v);
                lump(b, at, 0.5 * s, 0.45 * s, 5, 0.6, p.seed);
            }
        }
    }
}

/// Muddy water, lit by the sky.
const WATER: [f32; 4] = [0.47, 0.45, 0.37, 1.0];

/// The ford's water: a level sheet `FORD_D` over the lowest of the ford's bed, wherever
/// the ground lies under it (each of the ground's triangles cut at the water's edge, so
/// the shore is the ground's own). Drawn only: the tyres run on the bed, and the water
/// itself (its drag, its wave, its spray) is NOT MODELLED.
fn water(b: &mut MeshBuilder, c: &Circuit) {
    let Some(f) = &c.area.field else { return };
    let lap = &c.geo.ways[0];
    let mid = lap.at(c.geo.ford.c).p;
    let reach = c.geo.ford.half + c.geo.ford.taper + 8.0;
    // The lowest of the bed along the ford's middle.
    let mut low = f64::MAX;
    let mut s = c.geo.ford.c - c.geo.ford.half;
    while s <= c.geo.ford.c + c.geo.ford.half {
        let p = lap.at(s).p;
        low = low.min(f.height(p[0], p[1]));
        s += 0.5;
    }
    let level = (low + FORD_D - 0.01) as f32;
    b.colour = WATER;
    f.triangles(|t, _, _| {
        if t.iter()
            .all(|q| (q[0] - mid[0]).hypot(q[2] - mid[1]) > reach)
        {
            return;
        }
        let p: [Vec3; 3] =
            std::array::from_fn(|k| Vec3::new(t[k][0] as f32, t[k][1] as f32, t[k][2] as f32));
        if p.iter().all(|q| q.y >= level) {
            return;
        }
        // The part of the triangle under the level, lifted onto it.
        let mut poly: Vec<Vec3> = Vec::with_capacity(4);
        for k in 0..3 {
            let (a, c) = (p[k], p[(k + 1) % 3]);
            if a.y < level {
                poly.push(a);
            }
            if (a.y < level) != (c.y < level) {
                poly.push(a.lerp(c, (level - a.y) / (c.y - a.y)));
            }
        }
        for q in &mut poly {
            q.y = level;
        }
        for k in 1..poly.len().saturating_sub(1) {
            b.tri(poly[0], poly[k], poly[k + 1], Some(poly[0] - Vec3::Y));
        }
    });
}

/// The spectators' rail along the bank's ridge (posts and two rails) and the marshals'
/// hut at its south end (a plank box under a lean-to roof): our own plain shapes.
fn bank_furniture(b: &mut MeshBuilder, t: &dyn Terrain) {
    let xr = RAIL.0 as f32;
    let y = |x: f32, z: f32| t.height(x as f64, z as f64) as f32;
    let (z0, z1) = (RAIL.1[0] as f32, RAIL.1[1] as f32);
    let n = ((z1 - z0) / 3.0).round() as usize;
    let wood = [0.55, 0.42, 0.28, 1.0];
    b.colour = wood;
    let mut last: Option<Vec3> = None;
    for i in 0..=n {
        let zz = z0 + (z1 - z0) * i as f32 / n as f32;
        let foot = Vec3::new(xr, y(xr, zz), zz);
        cylinder(b, foot - Vec3::Y * 0.1, Vec3::Y, 1.15, 0.05, 5);
        if let Some(p) = last {
            for h in [0.55, 0.95] {
                let (a, c) = (p + Vec3::Y * h, foot + Vec3::Y * h);
                let mid = 0.5 * (a + c);
                b.cuboid(
                    mid,
                    Vec3::new(0.03, 0.05, 0.5 * a.distance(c)),
                    Quat::from_rotation_arc(Vec3::Z, (c - a).normalize()),
                );
            }
        }
        last = Some(foot);
    }
    // The hut: 2 by 2.4 m, an open band under a lean-to roof.
    let (hx, hz) = (HUT.0[0] as f32, HUT.0[1] as f32);
    let base = y(hx, hz);
    b.colour = shade(wood, 0.9);
    b.cuboid(
        Vec3::new(hx, base + 0.4, hz),
        Vec3::new(1.0, 0.7, 1.2),
        Quat::IDENTITY,
    );
    for (dx, dz) in [(-0.95, -1.15), (0.95, -1.15), (-0.95, 1.15), (0.95, 1.15)] {
        b.cuboid(
            Vec3::new(hx + dx, base + 1.6, hz + dz),
            Vec3::new(0.05, 0.5, 0.05),
            Quat::IDENTITY,
        );
    }
    b.colour = [0.70, 0.24, 0.18, 1.0];
    b.cuboid(
        Vec3::new(hx, base + 2.2, hz),
        Vec3::new(1.25, 0.05, 1.45),
        Quat::from_rotation_z(-0.14),
    );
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

/// A small flag on a thin post at `p` (on the ground), flying along `fwd`.
fn flag(b: &mut MeshBuilder, p: Vec3, fwd: Vec3, colour: [f32; 4]) {
    b.colour = [0.85, 0.85, 0.82, 1.0];
    cylinder(b, p - Vec3::Y * 0.1, Vec3::Y, 1.6, 0.02, 5);
    b.colour = colour;
    let (a, c) = (p + Vec3::Y * 1.5, p + Vec3::Y * 1.15);
    let tip = p + Vec3::Y * 1.32 + fwd * 0.45;
    // (Seen from both sides.)
    b.tri(a, c, tip, None);
    b.tri(a, tip, c, None);
}

/// All of the circuit that stands on its ground or is painted on it, into `b`: the
/// props, the bank's rail and hut, the start/finish gate and line, the stations' flags,
/// the lettering on the lot before the gate. The gate's floor in the wall line is
/// returned as an indexed mesh of its own.
pub fn build(b: &mut MeshBuilder, c: &Circuit, t: &dyn Terrain, coarse: bool) -> FlatMesh {
    let mut flat = FlatMesh::default();
    props(b, c, t, coarse);
    bank_furniture(b, t);
    water(b, c);
    // The gate's floor in the wall line, in the tone of the way in beyond it.
    let (z0, z1) = (GATE_Z[0] as f32, GATE_Z[1] as f32);
    let gate = Grid::new(
        lines(100.0, BOUNDS[0] as f32, 0.3, &[]),
        lines(z0, z1, 1.0, &[]),
        |_, z| ground_look::loop_tone(&c.geo, Vec3::new(BOUNDS[0] as f32 + 0.3, 0.0, z), Vec3::Y),
    );
    gate.emit(&mut flat, 0.0, |_, _| true);
    // The start/finish line (the only line painted across the track).
    b.colour = PAINT;
    for &(a, e) in &c.lines {
        paint(b, t, a, e, 0.3);
    }
    // Start/finish gate: two posts and a chequered banner across the track.
    let (pa, pb) = (c.posts[0], c.posts[1]);
    b.colour = [0.85, 0.85, 0.85, 1.0];
    for p in [pa, pb] {
        let y = t.height(p[0], p[1]) as f32;
        cylinder(
            b,
            Vec3::new(p[0] as f32, y - 0.3, p[1] as f32),
            Vec3::Y,
            4.9 - y,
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
    // A pair of small flags at each station's line, one on either verge.
    for s in c.stations.iter().skip(1) {
        let dir = Vec3::new(
            s.b[0] as f32 - s.a[0] as f32,
            0.0,
            s.b[1] as f32 - s.a[1] as f32,
        )
        .normalize();
        // (`a` is on the left of the way round; the way round is `dir` turned left.)
        let fwd = Vec3::new(dir.z, 0.0, -dir.x);
        for (p, out) in [(s.a, -1.0f32), (s.b, 1.0)] {
            let at = Vec3::new(p[0] as f32, 0.0, p[1] as f32) + dir * (0.4 * out);
            let y = t.height(at.x as f64, at.z as f64) as f32;
            flag(b, at + Vec3::Y * y, fwd, [0.95, 0.45, 0.10, 1.0]);
        }
    }
    // On the lot's asphalt before the gate: where it leads.
    b.colour = PAINT;
    let east = Vec3::X;
    let zm = 0.5 * (z0 + z1);
    ground_text(b, Vec3::new(92.0, 0.004, zm), east, "SCRUB LOOP", 0.2);
    ground_arrow(b, Vec3::new(97.0, 0.004, zm), east, 4.0);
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

    /// The ground is drawn at or below the ground the physics feels, everywhere in the
    /// place: nowhere does a wheel sink into drawn ground.
    #[test]
    fn the_drawn_ground_is_never_above_the_physics_ground() {
        let c = Circuit::new();
        let mut g = MeshBuilder::new();
        ground(&mut g, &c, false);
        let (n, worst, at) = drawn_above(&g.pos, |x, z| c.area.height(x, z));
        assert_eq!(n, 0, "{n} points above, worst {:.4} m at {at:?}", worst);
    }

    #[test]
    fn circuit_mesh_size() {
        let c = Circuit::new();
        let t = Layout::parking_lot().terrain();
        let t0 = std::time::Instant::now();
        let mut g = MeshBuilder::new();
        ground(&mut g, &c, false);
        let mut b = MeshBuilder::new();
        let flat = build(&mut b, &c, &t, false);
        println!(
            "circuit mesh: ground {} triangles (the physics' {}), the rest {}, gate floor \
             {}, built in {:.0} ms",
            g.pos.len() / 3,
            c.area.field.as_ref().unwrap().triangle_count(),
            b.pos.len() / 3,
            flat.triangles(),
            t0.elapsed().as_secs_f64() * 1e3
        );
        // (The lap before this one drew 435 000; a budget, not a target.)
        assert!(g.pos.len() / 3 + b.pos.len() / 3 < 580_000);
    }
}

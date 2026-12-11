//! The parking lot on screen: asphalt, paint, walls, kerbed islands, light poles, parked
//! cars, trees, sky, sun, and the knockable cones. Static geometry is merged into a few
//! vertex-coloured, flat-shaded meshes.

use crate::cones::{CONE_BASE, CONE_HEIGHT};
use crate::layout::{GroundKind, Layout, ObstacleKind, Shape, LOT_HALF_X, LOT_HALF_Z};
use crate::meshes::{ball, cylinder, MeshBuilder};
use crate::SimRes;
use bevy::light::CascadeShadowConfigBuilder;
use bevy::prelude::*;
use m7_physics::{Edge, Feature, Terrain};

pub struct WorldPlugin;

impl Plugin for WorldPlugin {
    fn build(&self, app: &mut App) {
        app.insert_resource(ClearColor(Color::srgb(0.53, 0.79, 0.96)))
            .insert_resource(GlobalAmbientLight { color: Color::srgb(0.75, 0.85, 1.0), brightness: 350.0, ..default() })
            .add_systems(Startup, spawn_world)
            .add_systems(Update, update_cones.in_set(crate::Stage::View));
    }
}

#[derive(Component)]
struct ConeVis(usize);

const ASPHALT: [f32; 4] = [0.24, 0.25, 0.30, 1.0];
const PAINT: [f32; 4] = [0.97, 0.97, 0.93, 1.0];
const PAINT_Y: [f32; 4] = [1.0, 0.82, 0.1, 1.0];
const CONCRETE: [f32; 4] = [0.78, 0.76, 0.72, 1.0];
const GRASS: [f32; 4] = [0.30, 0.70, 0.22, 1.0];
const GRASS_OUT: [f32; 4] = [0.36, 0.66, 0.25, 1.0];
const KERB_R: [f32; 4] = [0.88, 0.12, 0.12, 1.0];
const KERB_W: [f32; 4] = [0.96, 0.96, 0.96, 1.0];
const POLE: [f32; 4] = [0.35, 0.38, 0.45, 1.0];
const LAMP: [f32; 4] = [1.0, 0.95, 0.6, 1.0];
const BOLLARD: [f32; 4] = [1.0, 0.78, 0.05, 1.0];
const CAR_COLOURS: [[f32; 4]; 6] = [
    [0.95, 0.30, 0.25, 1.0],
    [0.20, 0.45, 0.95, 1.0],
    [0.98, 0.85, 0.20, 1.0],
    [0.95, 0.95, 0.97, 1.0],
    [0.55, 0.25, 0.75, 1.0],
    [0.15, 0.75, 0.70, 1.0],
];

fn ground_quad(b: &mut MeshBuilder, x0: f32, z0: f32, x1: f32, z1: f32, y: f32) {
    b.quad(Vec3::new(x0, y, z0), Vec3::new(x1, y, z0), Vec3::new(x1, y, z1), Vec3::new(x0, y, z1), Some(Vec3::new((x0 + x1) * 0.5, y - 1.0, (z0 + z1) * 0.5)));
}

/// Painted strip from `a` to `b` (ground XZ), width `w`.
fn paint_line(b: &mut MeshBuilder, a: Vec2, c: Vec2, w: f32, y: f32) {
    let d = (c - a).normalize_or_zero();
    let n = Vec2::new(-d.y, d.x) * (w * 0.5);
    let p = |v: Vec2| Vec3::new(v.x, y, v.y);
    b.quad(p(a + n), p(c + n), p(c - n), p(a - n), Some(Vec3::new(a.x, y - 1.0, a.y)));
}

fn arrow(b: &mut MeshBuilder, c: Vec2, yaw: f32, y: f32) {
    // Yaw about +Y: forward = (cos, -sin) in (x, z).
    let f = Vec2::new(yaw.cos(), -yaw.sin());
    let s = Vec2::new(-f.y, f.x);
    let p = |u: f32, v: f32| {
        let q = c + f * u + s * v;
        Vec3::new(q.x, y, q.y)
    };
    let below = Vec3::new(c.x, y - 1.0, c.y);
    b.quad(p(-2.5, -0.25), p(1.0, -0.25), p(1.0, 0.25), p(-2.5, 0.25), Some(below));
    b.tri(p(1.0, -0.8), p(2.6, 0.0), p(1.0, 0.8), Some(below));
}

fn parked_car(b: &mut MeshBuilder, c: Vec2, yaw: f32, colour: [f32; 4]) {
    let rot = Quat::from_rotation_y(yaw);
    let at = |x: f32, y: f32, z: f32| Vec3::new(c.x, 0.0, c.y) + rot * Vec3::new(x, y, z);
    b.colour = colour;
    b.cuboid(at(0.0, 0.62, 0.0), Vec3::new(2.08, 0.30, 0.88), rot);
    b.cuboid(at(-0.25, 1.12, 0.0), Vec3::new(1.15, 0.24, 0.80), rot);
    // Glass band.
    b.colour = [0.15, 0.2, 0.3, 1.0];
    b.cuboid(at(-0.25, 1.10, 0.0), Vec3::new(1.17, 0.14, 0.81), rot);
    // Bumpers, lights.
    b.colour = [0.2, 0.2, 0.22, 1.0];
    b.cuboid(at(2.1, 0.45, 0.0), Vec3::new(0.05, 0.08, 0.86), rot);
    b.cuboid(at(-2.1, 0.45, 0.0), Vec3::new(0.05, 0.08, 0.86), rot);
    b.colour = [1.0, 1.0, 0.8, 1.0];
    for s in [-1.0f32, 1.0] {
        b.cuboid(at(2.09, 0.66, s * 0.65), Vec3::new(0.03, 0.06, 0.13), rot);
    }
    b.colour = [0.9, 0.1, 0.1, 1.0];
    for s in [-1.0f32, 1.0] {
        b.cuboid(at(-2.09, 0.66, s * 0.65), Vec3::new(0.03, 0.06, 0.13), rot);
    }
    // Wheels.
    b.colour = [0.06, 0.06, 0.07, 1.0];
    for (x, z) in [(1.35, 0.8), (1.35, -0.8), (-1.35, 0.8), (-1.35, -0.8)] {
        let axis = rot * Vec3::Z;
        cylinder(b, at(x, 0.32, z) - axis * 0.1, axis, 0.2, 0.32, 10);
    }
}

fn light_pole(b: &mut MeshBuilder, c: Vec2, ground: f32, base_r: f32, on_island: bool) {
    let base = Vec3::new(c.x, ground, c.y);
    b.colour = if on_island { CONCRETE } else { BOLLARD };
    cylinder(b, base, Vec3::Y, 0.55, base_r, 10);
    if !on_island {
        b.colour = [0.1, 0.1, 0.1, 1.0];
        cylinder(b, base + Vec3::Y * 0.2, Vec3::Y, 0.12, base_r + 0.005, 10);
    }
    b.colour = POLE;
    cylinder(b, base + Vec3::Y * 0.55, Vec3::Y, 7.5, 0.1, 8);
    // Arm and lamp head.
    let top = base + Vec3::Y * 8.0;
    b.prism(top, top + Vec3::new(1.4, 0.2, 0.0), 0.05);
    b.colour = LAMP;
    b.cuboid(top + Vec3::new(1.6, 0.15, 0.0), Vec3::new(0.45, 0.08, 0.2), Quat::IDENTITY);
}

/// Local (x, z) of a feature to world XZ (`yaw` turns local x from +X towards −Z).
fn to_world(c: Vec2, yaw: f32, lx: f32, lz: f32) -> Vec2 {
    let (sn, cs) = yaw.sin_cos();
    c + Vec2::new(cs, -sn) * lx + Vec2::new(sn, cs) * lz
}

/// A box-like solid between a bottom rectangle at y = 0 and a top rectangle at `h`, both
/// given as local [x0, x1, z0, z1].
#[allow(clippy::too_many_arguments)]
fn frustum(b: &mut MeshBuilder, c: Vec2, yaw: f32, bot: [f32; 4], top: [f32; 4], h0: f32, h: f32) {
    let ring = |r: [f32; 4], y: f32| -> Vec<Vec3> {
        [(r[0], r[2]), (r[1], r[2]), (r[1], r[3]), (r[0], r[3])]
            .iter()
            .map(|&(x, z)| {
                let w = to_world(c, yaw, x, z);
                Vec3::new(w.x, y, w.y)
            })
            .collect()
    };
    b.loft(&[ring(bot, h0), ring(top, h)], true, true);
}

/// One raised-ground feature, flat-shaded, with the dimensions of the physics feature.
fn ground_feature(b: &mut MeshBuilder, kind: GroundKind, f: &Feature) {
    match (kind, *f) {
        (GroundKind::Island, Feature::Block { x, z, half_x, half_z, yaw, height, .. }) => {
            let (c, yaw, hx, hz, h) = (Vec2::new(x as f32, z as f32), yaw as f32, half_x as f32, half_z as f32, height as f32);
            let kerb = 0.15;
            // Concrete kerb ring with square faces, grass inside.
            b.colour = CONCRETE;
            frustum(b, c, yaw, [-hx, hx, -hz, -hz + kerb], [-hx, hx, -hz, -hz + kerb], 0.0, h);
            frustum(b, c, yaw, [-hx, hx, hz - kerb, hz], [-hx, hx, hz - kerb, hz], 0.0, h);
            frustum(b, c, yaw, [-hx, -hx + kerb, -hz + kerb, hz - kerb], [-hx, -hx + kerb, -hz + kerb, hz - kerb], 0.0, h);
            frustum(b, c, yaw, [hx - kerb, hx, -hz + kerb, hz - kerb], [hx - kerb, hx, -hz + kerb, hz - kerb], 0.0, h);
            b.colour = GRASS;
            let i = [-hx + kerb, hx - kerb, -hz + kerb, hz - kerb];
            frustum(b, c, yaw, i, i, 0.0, h - 0.01);
        }
        (GroundKind::KerbStrip, Feature::Block { x, z, half_x, half_z, yaw, height, edge }) => {
            let (c, yaw, hx, hz, h) = (Vec2::new(x as f32, z as f32), yaw as f32, half_x as f32, half_z as f32, height as f32);
            let w = match edge {
                Edge::Chamfer { width } => width as f32,
                Edge::Square { .. } => 0.0,
            };
            // Red/white blocks along the strip, chamfered on the outside only.
            let n = (2.0 * hx).round().max(1.0) as usize;
            let step = 2.0 * hx / n as f32;
            for k in 0..n {
                let (x0, x1) = (-hx + step * k as f32, -hx + step * (k + 1) as f32);
                let t0 = if k == 0 { x0 + w } else { x0 };
                let t1 = if k == n - 1 { x1 - w } else { x1 };
                b.colour = if k % 2 == 0 { KERB_R } else { KERB_W };
                frustum(b, c, yaw, [x0, x1, -hz, hz], [t0, t1, -hz + w, hz - w], 0.0, h);
            }
        }
        (GroundKind::Platform, Feature::Block { x, z, half_x, half_z, yaw, height, .. }) => {
            let (c, yaw, hx, hz, h) = (Vec2::new(x as f32, z as f32), yaw as f32, half_x as f32, half_z as f32, height as f32);
            b.colour = [0.62, 0.60, 0.57, 1.0];
            frustum(b, c, yaw, [-hx, hx, -hz, hz], [-hx, hx, -hz, hz], 0.0, h);
            // Yellow edge lines on top (not on the ramp side).
            b.colour = PAINT_Y;
            let e = 0.12;
            for r in [[-hx, hx, -hz, -hz + e], [-hx, hx, hz - e, hz], [hx - e, hx, -hz, hz]] {
                frustum(b, c, yaw, r, r, h, h + 0.004);
            }
        }
        (GroundKind::DroppedKerb | GroundKind::PlatformRamp, Feature::Ramp { x, z, half_x, half_z, yaw, height }) => {
            let (c, yaw, hx, hz, h) = (Vec2::new(x as f32, z as f32), yaw as f32, half_x as f32, half_z as f32, height as f32);
            b.colour = if kind == GroundKind::DroppedKerb { CONCRETE } else { [0.55, 0.53, 0.50, 1.0] };
            let p = |lx: f32, y: f32, lz: f32| {
                let w = to_world(c, yaw, lx, lz);
                Vec3::new(w.x, y, w.y)
            };
            let inside = p(hx * 0.5, h * 0.25, 0.0);
            // Slope, two side triangles, high end face.
            b.quad(p(-hx, 0.0, -hz), p(hx, h, -hz), p(hx, h, hz), p(-hx, 0.0, hz), Some(inside));
            b.tri(p(-hx, 0.0, -hz), p(hx, 0.0, -hz), p(hx, h, -hz), Some(inside));
            b.tri(p(-hx, 0.0, hz), p(hx, 0.0, hz), p(hx, h, hz), Some(inside));
            b.quad(p(hx, 0.0, -hz), p(hx, h, -hz), p(hx, h, hz), p(hx, 0.0, hz), Some(inside));
        }
        (GroundKind::SpeedBump, Feature::Bump { x, z, half_x, half_z, yaw, height, side, .. }) => {
            // Raised-cosine profile, yellow/black chunks across the lane.
            let (c, yaw, hx, hz, h, side) = (Vec2::new(x as f32, z as f32), yaw as f32, half_x as f32, half_z as f32, height as f32, side as f32);
            let n = ((2.0 * hz) / 0.6).round().max(1.0) as usize;
            let step = 2.0 * hz / n as f32;
            let nx = 10;
            for k in 0..n {
                let (z0, z1) = (-hz + step * k as f32, -hz + step * (k + 1) as f32);
                b.colour = if k % 2 == 0 { PAINT_Y } else { [0.08, 0.08, 0.08, 1.0] };
                let hgt = |lx: f32, lz: f32| {
                    let along = 0.5 * (1.0 + (std::f32::consts::PI * lx / hx).cos());
                    let across = ((hz - lz.abs()) / side).clamp(0.0, 1.0);
                    h * along * across
                };
                let p = |lx: f32, lz: f32| {
                    let w = to_world(c, yaw, lx, lz);
                    Vec3::new(w.x, hgt(lx, lz) + 0.001, w.y)
                };
                for i in 0..nx {
                    let x0 = -hx + 2.0 * hx * i as f32 / nx as f32;
                    let x1 = -hx + 2.0 * hx * (i + 1) as f32 / nx as f32;
                    let below = {
                        let w = to_world(c, yaw, 0.5 * (x0 + x1), 0.5 * (z0 + z1));
                        Vec3::new(w.x, -1.0, w.y)
                    };
                    b.quad(p(x0, z0), p(x1, z0), p(x1, z1), p(x0, z1), Some(below));
                }
            }
        }
        _ => {}
    }
}

fn tree(b: &mut MeshBuilder, c: Vec3, h: f32, kind: usize) {
    b.colour = [0.45, 0.30, 0.18, 1.0];
    cylinder(b, c, Vec3::Y, h * 0.35, 0.18 * h / 6.0 + 0.08, 6);
    if kind.is_multiple_of(2) {
        // Conifer: stacked cones.
        b.colour = [0.10, 0.50, 0.25, 1.0];
        for k in 0..3 {
            let y0 = h * (0.25 + 0.22 * k as f32);
            let r = h * (0.32 - 0.07 * k as f32);
            let ring: Vec<Vec3> = (0..7)
                .map(|i| {
                    let a = i as f32 / 7.0 * std::f32::consts::TAU;
                    c + Vec3::new(r * a.cos(), y0, r * a.sin())
                })
                .collect();
            let tip = c + Vec3::Y * (y0 + h * 0.4);
            let centre = c + Vec3::Y * (y0 + 0.1);
            for i in 0..7 {
                b.tri(ring[i], ring[(i + 1) % 7], tip, Some(centre));
                b.tri(ring[i], ring[(i + 1) % 7], c + Vec3::Y * y0, Some(tip));
            }
        }
    } else {
        b.colour = [0.30, 0.68, 0.20, 1.0];
        ball(b, c + Vec3::Y * h * 0.62, h * 0.33, Vec3::new(1.0, 0.85, 1.0));
    }
}

pub fn cone_mesh() -> Mesh {
    let (cone_base, cone_height) = (CONE_BASE as f32, CONE_HEIGHT as f32);
    let mut b = MeshBuilder::new();
    // Square rubber base.
    b.colour = [0.08, 0.08, 0.09, 1.0];
    b.cuboid(Vec3::new(0.0, 0.015, 0.0), Vec3::new(cone_base + 0.02, 0.015, cone_base + 0.02), Quat::IDENTITY);
    // Cone body in three bands (orange / white / orange).
    let segs = 10;
    let ring = |y: f32| -> Vec<Vec3> {
        let r = (cone_base - 0.02) * (1.0 - y / cone_height) + 0.02;
        (0..segs)
            .map(|k| {
                let a = k as f32 / segs as f32 * std::f32::consts::TAU;
                Vec3::new(r * a.cos(), y, r * a.sin())
            })
            .collect()
    };
    let h = cone_height;
    for (y0, y1, col) in [
        (0.03, 0.22, [1.0, 0.40, 0.02, 1.0]),
        (0.22, 0.33, [0.98, 0.98, 0.98, 1.0]),
        (0.33, h, [1.0, 0.40, 0.02, 1.0]),
    ] {
        b.colour = col;
        b.loft(&[ring(y0), ring(y1)], false, y1 >= h);
    }
    b.build()
}

fn spawn_world(
    mut commands: Commands,
    sim: Res<SimRes>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
) {
    let layout: &Layout = &sim.0.layout;
    let vcol = materials.add(StandardMaterial { base_color: Color::WHITE, perceptual_roughness: 0.85, ..default() });
    let (hx, hz) = (LOT_HALF_X as f32, LOT_HALF_Z as f32);

    // Ground: grass around, asphalt inside.
    let mut g = MeshBuilder::new();
    g.colour = GRASS_OUT;
    ground_quad(&mut g, -hx - 220.0, -hz - 220.0, hx + 220.0, hz + 220.0, -0.02);
    g.colour = ASPHALT;
    ground_quad(&mut g, -hx, -hz, hx, hz, 0.0);
    // Slightly lighter patches for the bay rows (worn asphalt), for a bit of texture.
    g.colour = [0.28, 0.29, 0.34, 1.0];
    for s in [-1.0f32, 1.0] {
        let (a, c) = (s * 41.5, s * 28.5);
        ground_quad(&mut g, -69.0, a.min(c), 69.0, a.max(c), 0.001);
        let (a, c) = (s * 54.7, s * 59.7);
        ground_quad(&mut g, -91.0, a.min(c), 91.0, a.max(c), 0.001);
    }
    // Donut circle pad.
    g.colour = [0.36, 0.33, 0.42, 1.0];
    let cc = Vec2::new(layout.circle_centre[0] as f32, layout.circle_centre[1] as f32);
    let rr = layout.circle_radius as f32 + 6.0;
    for k in 0..32 {
        let a0 = k as f32 / 32.0 * std::f32::consts::TAU;
        let a1 = (k + 1) as f32 / 32.0 * std::f32::consts::TAU;
        let p = |a: f32| Vec3::new(cc.x + rr * a.cos(), 0.001, cc.y + rr * a.sin());
        g.tri(Vec3::new(cc.x, 0.001, cc.y), p(a0), p(a1), Some(Vec3::new(cc.x, -1.0, cc.y)));
    }
    commands.spawn((Mesh3d(meshes.add(g.build())), MeshMaterial3d(vcol.clone())));

    // Paint.
    let mut p = MeshBuilder::new();
    p.colour = PAINT;
    for (a, c) in &layout.lines {
        paint_line(&mut p, Vec2::new(a[0] as f32, a[1] as f32), Vec2::new(c[0] as f32, c[1] as f32), 0.12, 0.004);
    }
    for a in &layout.arrows {
        arrow(&mut p, Vec2::new(a.c[0] as f32, a.c[1] as f32), a.yaw as f32, 0.004);
    }
    // Yellow dashed centre line and the circle line.
    p.colour = PAINT_Y;
    let mut x = -70.0f32;
    while x < 85.0 {
        if !(cc.x - rr..cc.x + rr).contains(&x) {
            paint_line(&mut p, Vec2::new(x, 12.0), Vec2::new(x + 3.0, 12.0), 0.15, 0.004);
            paint_line(&mut p, Vec2::new(x, -12.0), Vec2::new(x + 3.0, -12.0), 0.15, 0.004);
        }
        x += 6.0;
    }
    let r = layout.circle_radius as f32;
    for k in 0..48 {
        let a0 = k as f32 / 48.0 * std::f32::consts::TAU;
        let a1 = (k + 1) as f32 / 48.0 * std::f32::consts::TAU;
        paint_line(&mut p, cc + Vec2::new(a0.cos(), a0.sin()) * r, cc + Vec2::new(a1.cos(), a1.sin()) * r, 0.15, 0.005);
    }
    // "START" box in yellow is already in the lines; slalom gate marks.
    for c in &layout.cones[..layout.slalom_cones] {
        let v = Vec2::new(c[0] as f32, c[1] as f32);
        paint_line(&mut p, v - Vec2::new(0.4, 0.0), v + Vec2::new(0.4, 0.0), 0.1, 0.005);
    }
    commands.spawn((Mesh3d(meshes.add(p.build())), MeshMaterial3d(vcol.clone())));

    // Walls, islands, kerbs, poles, parked cars, trees.
    let mut s = MeshBuilder::new();
    for ob in &layout.obstacles {
        if let (ObstacleKind::Wall, Shape::Aabb { c, half }) = (ob.kind, ob.shape) {
            s.colour = CONCRETE;
            s.cuboid(Vec3::new(c[0] as f32, 0.3, c[1] as f32), Vec3::new(half[0] as f32, 0.3, half[1] as f32), Quat::IDENTITY);
            // Yellow/black hazard cap.
            s.colour = PAINT_Y;
            s.cuboid(Vec3::new(c[0] as f32, 0.62, c[1] as f32), Vec3::new(half[0] as f32, 0.02, half[1] as f32), Quat::IDENTITY);
        }
    }
    // Raised ground, drawn from the same feature data the physics uses.
    for g in &layout.ground {
        ground_feature(&mut s, g.kind, &g.feature);
    }
    let terrain = sim.0.terrain.as_ref();
    for p in &layout.shrubs {
        let h = terrain.height(p[0], p[1]) as f32;
        s.colour = [0.2, 0.55, 0.2, 1.0];
        ball(&mut s, Vec3::new(p[0] as f32, h + 0.3, p[1] as f32), 0.6, Vec3::new(1.0, 0.7, 1.0));
    }
    for (c, r, on_island) in &layout.poles {
        let h = terrain.height(c[0], c[1]) as f32;
        light_pole(&mut s, Vec2::new(c[0] as f32, c[1] as f32), h, *r as f32, *on_island);
    }
    for pc in &layout.parked {
        parked_car(&mut s, Vec2::new(pc.c[0] as f32, pc.c[1] as f32), pc.yaw as f32, CAR_COLOURS[pc.colour % CAR_COLOURS.len()]);
    }
    // Trees outside the walls.
    let mut seed: u32 = 12345;
    let mut rnd = move || {
        seed = seed.wrapping_mul(1664525).wrapping_add(1013904223);
        (seed >> 8) as f32 / (1u32 << 24) as f32
    };
    for k in 0..90 {
        let side = k % 4;
        let t = rnd() * 2.0 - 1.0;
        let off = 6.0 + rnd() * 30.0;
        let pos = match side {
            0 => Vec3::new(t * (hx + 30.0), 0.0, -hz - off),
            1 => Vec3::new(t * (hx + 30.0), 0.0, hz + off),
            2 => Vec3::new(-hx - off, 0.0, t * (hz + 30.0)),
            _ => Vec3::new(hx + off, 0.0, t * (hz + 30.0)),
        };
        tree(&mut s, pos, 5.0 + rnd() * 6.0, k);
    }
    commands.spawn((Mesh3d(meshes.add(s.build())), MeshMaterial3d(vcol.clone())));

    // Cones.
    let cone = meshes.add(cone_mesh());
    let cone_mat = materials.add(StandardMaterial { base_color: Color::WHITE, perceptual_roughness: 0.5, ..default() });
    for (i, c) in sim.0.cones.iter().enumerate() {
        let p = c.base_position();
        commands.spawn((ConeVis(i), Mesh3d(cone.clone()), MeshMaterial3d(cone_mat.clone()), Transform::from_xyz(p.x as f32, p.y as f32, p.z as f32)));
    }

    // Sun with shadows.
    commands.spawn((
        DirectionalLight { illuminance: 9000.0, shadow_maps_enabled: true, color: Color::srgb(1.0, 0.97, 0.9), ..default() },
        Transform::from_xyz(0.0, 0.0, 0.0).looking_to(Vec3::new(-0.45, -0.8, 0.35), Vec3::Y),
        CascadeShadowConfigBuilder { num_cascades: 3, first_cascade_far_bound: 14.0, maximum_distance: 140.0, ..default() }.build(),
    ));
}

fn update_cones(sim: Res<SimRes>, mut q: Query<(&ConeVis, &mut Transform)>) {
    for (cv, mut t) in &mut q {
        if let Some(c) = sim.0.cones.get(cv.0) {
            let p = c.base_position();
            let r = c.q.quaternion();
            t.translation = Vec3::new(p.x as f32, p.y as f32, p.z as f32);
            t.rotation = Quat::from_xyzw(r.i as f32, r.j as f32, r.k as f32, r.w as f32);
        }
    }
}

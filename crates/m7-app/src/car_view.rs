//! The car on screen: flat-shaded low-poly roadster body (chassis frame), wheels and cycle
//! wings from `wheel_pose`, suspension rods from `links`, and the strain-coloured
//! spaceframe from `deformed_nodes` / `tube_strain`.

use crate::meshes::{arc_into, ball, cylinder, section, unit_rod, MeshBuilder};
use crate::sim::Sim;
use crate::SimRes;
use bevy::prelude::*;
use m7_physics::nalgebra::{Isometry3, Point3};
use m7_physics::TubeKind;

pub struct CarViewPlugin;

impl Plugin for CarViewPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<ViewSettings>()
            .add_systems(Startup, spawn_car)
            .add_systems(
                Update,
                (update_car, apply_body_mode)
                    .chain()
                    .in_set(crate::Stage::View),
            );
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum BodyMode {
    #[default]
    Solid,
    Translucent,
    FrameOnly,
}

impl BodyMode {
    pub fn next(self) -> Self {
        match self {
            BodyMode::Solid => BodyMode::Translucent,
            BodyMode::Translucent => BodyMode::FrameOnly,
            BodyMode::FrameOnly => BodyMode::Solid,
        }
    }
    pub fn label(self) -> &'static str {
        match self {
            BodyMode::Solid => "solid",
            BodyMode::Translucent => "translucent",
            BodyMode::FrameOnly => "frame only",
        }
    }
}

pub const FLEX_STEPS: [f64; 3] = [1.0, 20.0, 100.0];

#[derive(Resource, Default)]
pub struct ViewSettings {
    pub flex_idx: usize,
    pub body_mode: BodyMode,
}

impl ViewSettings {
    pub fn exaggeration(&self) -> f64 {
        FLEX_STEPS[self.flex_idx % FLEX_STEPS.len()]
    }
}

#[derive(Component)]
pub struct CarRoot;
/// Every top-level entity of the drawn car (body root, wheels, wings, links): hidden
/// together for the fixed cameras of `--shots`.
#[derive(Component)]
pub struct CarVisual;
#[derive(Component)]
struct BodyPart;
#[derive(Component)]
struct WheelVis(usize);
#[derive(Component)]
struct CycleWing(usize);
#[derive(Component)]
struct LinkRod(usize);
#[derive(Component)]
struct DeDionTube;
#[derive(Component)]
struct FrameVis;

#[derive(Resource)]
struct CarAssets {
    body_mat: Handle<StandardMaterial>,
    glass_mat: Handle<StandardMaterial>,
    frame_mesh: Handle<Mesh>,
    nodes: Vec<Point3<f64>>,
    strain: Vec<f64>,
    links: Vec<(Point3<f64>, Point3<f64>)>,
    applied_mode: Option<BodyMode>,
}

/// Strain giving full colour (σ ≈ 12 MPa in steel). Cornering hard reaches roughly this;
/// kerb strikes and crashes saturate it.
pub const STRAIN_FULL: f64 = 6.0e-5;

pub fn iso_to_transform(iso: &Isometry3<f64>) -> Transform {
    let t = iso.translation.vector;
    let q = iso.rotation.quaternion();
    Transform {
        translation: crate::origin::to_render(t.x, t.y, t.z),
        rotation: Quat::from_xyzw(q.i as f32, q.j as f32, q.k as f32, q.w as f32).normalize(),
        scale: Vec3::ONE,
    }
}

pub fn p3(p: &Point3<f64>) -> Vec3 {
    Vec3::new(p.x as f32, p.y as f32, p.z as f32)
}

/// A world point (physics) in render space.
pub fn wp3(p: &Point3<f64>) -> Vec3 {
    crate::origin::to_render(p.x, p.y, p.z)
}

// ---- Palette ------------------------------------------------------------------------
const GREEN: [f32; 4] = [0.05, 0.55, 0.22, 1.0];
const YELLOW: [f32; 4] = [1.0, 0.80, 0.05, 1.0];
const BLACK: [f32; 4] = [0.04, 0.04, 0.05, 1.0];
const DARK: [f32; 4] = [0.12, 0.12, 0.14, 1.0];
const ALU: [f32; 4] = [0.78, 0.80, 0.84, 1.0];
const CHROME: [f32; 4] = [0.92, 0.92, 0.95, 1.0];
const SUIT: [f32; 4] = [0.15, 0.25, 0.75, 1.0];
const HELMET: [f32; 4] = [0.98, 0.98, 0.98, 1.0];
const RED: [f32; 4] = [0.9, 0.1, 0.1, 1.0];
const LAMP: [f32; 4] = [1.0, 0.98, 0.8, 1.0];

/// The body shell in the chassis frame (X fwd, Y up, Z right; ground at Y = 0).
fn body_mesh(rear_wheel_centre: [Vec3; 2]) -> Mesh {
    let mut b = MeshBuilder::new();
    // Nose cone (yellow), x 1.72 → 1.45.
    b.colour = YELLOW;
    b.loft(
        &[
            section(1.74, 0.11, 0.21, 0.35, 0.05),
            section(1.64, 0.20, 0.15, 0.41, 0.06),
            section(1.45, 0.25, 0.12, 0.44, 0.07),
        ],
        true,
        false,
    );
    // Grille.
    b.colour = BLACK;
    b.cuboid(
        Vec3::new(1.742, 0.28, 0.0),
        Vec3::new(0.006, 0.05, 0.075),
        Quat::IDENTITY,
    );
    // Bonnet + tub (green), nose joint to the rear panel.
    b.colour = GREEN;
    b.loft(
        &[
            section(1.45, 0.25, 0.12, 0.44, 0.07),
            section(1.10, 0.30, 0.11, 0.50, 0.06),
            section(0.70, 0.36, 0.10, 0.53, 0.05),
            section(0.30, 0.50, 0.10, 0.58, 0.04),
            section(-0.75, 0.52, 0.10, 0.62, 0.04),
            section(-1.25, 0.47, 0.17, 0.64, 0.05),
            section(-1.42, 0.43, 0.22, 0.60, 0.06),
        ],
        false,
        true,
    );
    // Yellow stripe along the bonnet top.
    b.colour = YELLOW;
    b.quad(
        Vec3::new(1.44, 0.444, -0.05),
        Vec3::new(1.44, 0.444, 0.05),
        Vec3::new(0.32, 0.584, 0.05),
        Vec3::new(0.32, 0.584, -0.05),
        Some(Vec3::new(0.9, 0.0, 0.0)),
    );
    // Bonnet louvres.
    b.colour = DARK;
    for k in 0..4 {
        let x = 0.95 - 0.09 * k as f32;
        for s in [-1.0f32, 1.0] {
            b.cuboid(
                Vec3::new(x, 0.52, s * 0.22),
                Vec3::new(0.02, 0.012, 0.07),
                Quat::from_rotation_x(s * 0.35),
            );
        }
    }
    // Cockpit opening, seats, driver.
    b.colour = BLACK;
    b.cuboid(
        Vec3::new(-0.24, 0.607, 0.0),
        Vec3::new(0.46, 0.014, 0.44),
        Quat::IDENTITY,
    );
    b.colour = DARK;
    b.cuboid(
        Vec3::new(-0.62, 0.70, 0.24),
        Vec3::new(0.05, 0.16, 0.18),
        Quat::from_rotation_z(0.25),
    );
    b.cuboid(
        Vec3::new(-0.62, 0.68, -0.24),
        Vec3::new(0.05, 0.14, 0.18),
        Quat::from_rotation_z(0.25),
    );
    b.colour = SUIT;
    b.cuboid(
        Vec3::new(-0.50, 0.73, 0.24),
        Vec3::new(0.10, 0.13, 0.16),
        Quat::from_rotation_z(0.2),
    );
    // Arms toward the wheel.
    for s in [-1.0f32, 1.0] {
        b.prism(
            Vec3::new(-0.45, 0.80, 0.24 + s * 0.15),
            Vec3::new(0.08, 0.72, 0.24 + s * 0.11),
            0.032,
        );
    }
    b.colour = HELMET;
    ball(
        &mut b,
        Vec3::new(-0.47, 0.95, 0.24),
        0.13,
        Vec3::new(1.05, 1.0, 0.95),
    );
    b.colour = RED;
    b.cuboid(
        Vec3::new(-0.47, 1.065, 0.24),
        Vec3::new(0.11, 0.025, 0.025),
        Quat::IDENTITY,
    );
    b.colour = BLACK;
    b.cuboid(
        Vec3::new(-0.355, 0.95, 0.24),
        Vec3::new(0.03, 0.045, 0.085),
        Quat::IDENTITY,
    );
    // Steering wheel.
    b.colour = BLACK;
    let wc = Vec3::new(0.10, 0.71, 0.24);
    let n = 10;
    for k in 0..n {
        let a0 = k as f32 / n as f32 * std::f32::consts::TAU;
        let a1 = (k + 1) as f32 / n as f32 * std::f32::consts::TAU;
        let rot = Quat::from_rotation_z(0.35);
        let p0 = wc + rot * Vec3::new(0.0, a0.cos() * 0.13, a0.sin() * 0.13);
        let p1 = wc + rot * Vec3::new(0.0, a1.cos() * 0.13, a1.sin() * 0.13);
        b.prism(p0, p1, 0.011);
    }
    // Windscreen frame.
    b.colour = ALU;
    for s in [-1.0f32, 1.0] {
        b.prism(
            Vec3::new(0.33, 0.57, s * 0.48),
            Vec3::new(0.21, 0.90, s * 0.46),
            0.015,
        );
    }
    b.prism(
        Vec3::new(0.21, 0.90, -0.46),
        Vec3::new(0.21, 0.90, 0.46),
        0.015,
    );
    // Roll bar.
    b.colour = DARK;
    for s in [-1.0f32, 1.0] {
        b.prism(
            Vec3::new(-0.76, 0.60, s * 0.46),
            Vec3::new(-0.80, 1.06, s * 0.40),
            0.024,
        );
        b.prism(
            Vec3::new(-0.80, 1.06, s * 0.40),
            Vec3::new(-1.15, 0.63, s * 0.30),
            0.018,
        );
    }
    b.prism(
        Vec3::new(-0.80, 1.06, -0.40),
        Vec3::new(-0.80, 1.06, 0.40),
        0.024,
    );
    // Headlights on stalks.
    for s in [-1.0f32, 1.0] {
        b.colour = DARK;
        b.prism(
            Vec3::new(1.18, 0.42, s * 0.30),
            Vec3::new(1.24, 0.60, s * 0.40),
            0.015,
        );
        b.colour = CHROME;
        cylinder(
            &mut b,
            Vec3::new(1.18, 0.62, s * 0.40),
            Vec3::X,
            0.13,
            0.085,
            10,
        );
        b.colour = LAMP;
        cylinder(
            &mut b,
            Vec3::new(1.31, 0.62, s * 0.40),
            Vec3::X,
            0.006,
            0.07,
            10,
        );
    }
    // Side exhaust on the left (passenger side of the RHD car).
    b.colour = CHROME;
    cylinder(
        &mut b,
        Vec3::new(0.55, 0.27, -0.58),
        -Vec3::X,
        1.15,
        0.05,
        8,
    );
    for k in 0..4 {
        let z = -0.36;
        let x = 0.95 - 0.07 * k as f32;
        b.prism(
            Vec3::new(x, 0.38, z),
            Vec3::new(0.55 - 0.03 * k as f32, 0.27, -0.56),
            0.018,
        );
    }
    // Tail lights.
    b.colour = RED;
    for s in [-1.0f32, 1.0] {
        b.cuboid(
            Vec3::new(-1.43, 0.48, s * 0.33),
            Vec3::new(0.01, 0.035, 0.035),
            Quat::IDENTITY,
        );
    }
    // Rear wings (full mudguards), fixed to the body, plus their stays to the tub.
    for (i, c) in rear_wheel_centre.iter().enumerate() {
        let s = if i == 0 { -1.0 } else { 1.0 };
        b.colour = GREEN;
        arc_into(&mut b, *c, 0.31, 0.30, 0.02, 0.25, 2.95, 12);
        b.colour = GREEN;
        // Inner panel joining the wing to the body side.
        b.quad(
            *c + Vec3::new(0.20, 0.24, -s * 0.14),
            *c + Vec3::new(-0.27, 0.20, -s * 0.14),
            Vec3::new(c.x - 0.27, c.y + 0.20, s * 0.44),
            Vec3::new(c.x + 0.20, c.y + 0.24, s * 0.48),
            Some(*c + Vec3::new(0.0, -1.0, 0.0)),
        );
    }
    b.build()
}

/// Wheel mesh in the wheel frame (X fwd, Y up, axle Z): faceted tyre, dark rim, four
/// bright spokes so rotation is easy to read.
fn wheel_mesh(width: f32) -> Mesh {
    let mut b = MeshBuilder::new();
    let (r_tyre, r_rim, segs) = (0.27f32, 0.17f32, 14);
    let ring = |r: f32, z: f32| -> Vec<Vec3> {
        (0..segs)
            .map(|k| {
                let a = (k as f32 + 0.5) / segs as f32 * std::f32::consts::TAU;
                Vec3::new(r * a.cos(), r * a.sin(), z)
            })
            .collect()
    };
    let hw = width * 0.5;
    b.colour = [0.07, 0.07, 0.08, 1.0];
    b.loft(&[ring(r_tyre, -hw), ring(r_tyre, hw)], false, false);
    // Sidewalls (annulus) on both faces, slightly bulged.
    for s in [-1.0f32, 1.0] {
        let o = ring(r_tyre, s * hw);
        let i = ring(r_rim, s * (hw - 0.015));
        for k in 0..segs {
            let j = (k + 1) % segs;
            b.quad(o[k], o[j], i[j], i[k], Some(Vec3::new(0.0, 0.0, -s * 1.0)));
        }
        // Rim face.
        b.colour = [0.25, 0.26, 0.30, 1.0];
        let c = Vec3::new(0.0, 0.0, s * (hw - 0.03));
        let rim = ring(r_rim, s * (hw - 0.03));
        for k in 0..segs {
            let j = (k + 1) % segs;
            b.tri(c, rim[k], rim[j], Some(Vec3::new(0.0, 0.0, -s)));
        }
        // Spokes.
        b.colour = YELLOW;
        for k in 0..4 {
            let a = k as f32 * std::f32::consts::FRAC_PI_2;
            let rot = Quat::from_rotation_z(a);
            b.cuboid(
                c + rot * Vec3::new(0.09, 0.0, s * 0.006),
                Vec3::new(0.075, 0.017, 0.008),
                rot,
            );
        }
        // Hub nut.
        b.colour = CHROME;
        b.cuboid(
            c + Vec3::new(0.0, 0.0, s * 0.01),
            Vec3::new(0.03, 0.03, 0.012),
            Quat::IDENTITY,
        );
        b.colour = [0.07, 0.07, 0.08, 1.0];
    }
    b.build()
}

fn spawn_car(
    mut commands: Commands,
    sim: Res<SimRes>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
) {
    let car = &sim.0.car;
    let pose = car.chassis_pose();
    // Rear wheel centres in the chassis frame at design.
    let rear: [Vec3; 2] = [2, 3].map(|i| {
        let w = car.wheel_pose(i);
        p3(&pose.inverse_transform_point(&Point3::from(w.translation.vector)))
    });
    let body_mat = materials.add(StandardMaterial {
        base_color: Color::WHITE,
        perceptual_roughness: 0.45,
        metallic: 0.0,
        ..default()
    });
    let glass_mat = materials.add(StandardMaterial {
        base_color: Color::srgba(0.6, 0.85, 1.0, 0.28),
        alpha_mode: AlphaMode::Blend,
        perceptual_roughness: 0.1,
        double_sided: true,
        cull_mode: None,
        ..default()
    });
    let vcol_mat = materials.add(StandardMaterial {
        base_color: Color::WHITE,
        perceptual_roughness: 0.6,
        ..default()
    });

    let root = commands
        .spawn((
            CarRoot,
            CarVisual,
            iso_to_transform(&pose),
            Visibility::default(),
        ))
        .with_children(|p| {
            p.spawn((
                BodyPart,
                Mesh3d(meshes.add(body_mesh(rear))),
                MeshMaterial3d(body_mat.clone()),
            ));
            // Windscreen glass.
            let mut g = MeshBuilder::new();
            g.quad(
                Vec3::new(0.325, 0.585, -0.465),
                Vec3::new(0.325, 0.585, 0.465),
                Vec3::new(0.215, 0.885, 0.445),
                Vec3::new(0.215, 0.885, -0.445),
                None,
            );
            p.spawn((
                BodyPart,
                Mesh3d(meshes.add(g.build())),
                MeshMaterial3d(glass_mat.clone()),
            ));
            p.spawn((
                FrameVis,
                Mesh3d(meshes.add(MeshBuilder::placeholder())),
                MeshMaterial3d(vcol_mat.clone()),
                Visibility::Hidden,
            ));
        })
        .id();
    let _ = root;

    // Wheels.
    let front = meshes.add(wheel_mesh(0.19));
    let rear_m = meshes.add(wheel_mesh(0.215));
    for i in 0..4 {
        let m = if i < 2 { front.clone() } else { rear_m.clone() };
        commands.spawn((
            CarVisual,
            WheelVis(i),
            Mesh3d(m),
            MeshMaterial3d(vcol_mat.clone()),
            iso_to_transform(&car.wheel_pose(i)),
        ));
    }
    // Front cycle wings (steer and move with the uprights, do not spin).
    let mut w = MeshBuilder::new();
    w.colour = GREEN;
    arc_into(&mut w, Vec3::ZERO, 0.30, 0.24, 0.018, 0.35, 2.55, 10);
    // Stay down to the hub.
    w.colour = DARK;
    w.prism(Vec3::new(0.0, 0.0, 0.0), Vec3::new(-0.05, 0.29, 0.0), 0.012);
    let wing = meshes.add(w.build());
    for i in 0..2 {
        commands.spawn((
            CarVisual,
            BodyPart,
            CycleWing(i),
            Mesh3d(wing.clone()),
            MeshMaterial3d(body_mat.clone()),
            Transform::default(),
        ));
    }

    // Suspension rods.
    let rod = meshes.add(unit_rod(6));
    let wishbone = materials.add(StandardMaterial {
        base_color: Color::srgb(0.08, 0.08, 0.09),
        perceptual_roughness: 0.5,
        ..default()
    });
    let tie = materials.add(StandardMaterial {
        base_color: Color::srgb(0.85, 0.85, 0.9),
        metallic: 0.6,
        perceptual_roughness: 0.3,
        ..default()
    });
    let coil = materials.add(StandardMaterial {
        base_color: Color::srgb(1.0, 0.45, 0.05),
        perceptual_roughness: 0.4,
        ..default()
    });
    let dedion = materials.add(StandardMaterial {
        base_color: Color::srgb(0.25, 0.25, 0.28),
        perceptual_roughness: 0.5,
        ..default()
    });
    for k in 0..18 {
        let mat = match k {
            4 | 9 => tie.clone(),
            0..=9 => wishbone.clone(),
            10..=13 => dedion.clone(),
            _ => coil.clone(),
        };
        commands.spawn((
            CarVisual,
            LinkRod(k),
            Mesh3d(rod.clone()),
            MeshMaterial3d(mat),
            Transform::default(),
        ));
    }
    commands.spawn((
        CarVisual,
        DeDionTube,
        Mesh3d(rod),
        MeshMaterial3d(dedion),
        Transform::default(),
    ));

    commands.insert_resource(CarAssets {
        body_mat,
        glass_mat,
        frame_mesh: Handle::default(),
        nodes: Vec::new(),
        strain: Vec::new(),
        links: Vec::new(),
        applied_mode: None,
    });
}

fn rod_transform(a: Vec3, b: Vec3, r: f32) -> Transform {
    let d = b - a;
    let len = d.length().max(1e-4);
    Transform {
        translation: a,
        rotation: Quat::from_rotation_arc(Vec3::Y, d / len),
        scale: Vec3::new(r, len, r),
    }
}

fn strain_colour(s: f64) -> [f32; 4] {
    let grey = Vec3::new(0.55, 0.56, 0.6);
    let t = (s.abs() / STRAIN_FULL).min(1.0) as f32;
    let t = t.sqrt(); // make small strains visible
    let target = if s > 0.0 {
        Vec3::new(1.0, 0.08, 0.05)
    } else {
        Vec3::new(0.08, 0.3, 1.0)
    };
    let c = grey.lerp(target, t);
    [c.x, c.y, c.z, 1.0]
}

/// Frame tubes as square prisms in the chassis frame, coloured by axial strain.
pub fn frame_mesh(
    sim: &Sim,
    exaggeration: f64,
    nodes: &mut Vec<Point3<f64>>,
    strain: &mut Vec<f64>,
) -> Mesh {
    let car = &sim.car;
    car.deformed_nodes(exaggeration, nodes);
    car.tube_strain(strain);
    let mut b = MeshBuilder::new();
    for (t, s) in car.frame_tubes().iter().zip(strain.iter()) {
        let (a, c) = (p3(&nodes[t.a]), p3(&nodes[t.b]));
        let half = match t.kind {
            TubeKind::Panel => 0.006,
            _ => (t.size as f32 * 0.5 * 1.3).max(0.009),
        };
        b.colour = strain_colour(*s);
        if t.kind == TubeKind::Panel {
            let c4 = b.colour;
            b.colour = [
                c4[0] * 0.8 + 0.15,
                c4[1] * 0.8 + 0.15,
                c4[2] * 0.8 + 0.15,
                1.0,
            ];
        }
        b.prism(a, c, half);
    }
    // Node blobs make joints read better.
    b.colour = [0.3, 0.3, 0.33, 1.0];
    for n in nodes.iter() {
        b.cuboid(p3(n), Vec3::splat(0.017), Quat::IDENTITY);
    }
    b.build()
}

#[allow(clippy::too_many_arguments)]
fn update_car(
    sim: Res<SimRes>,
    settings: Res<ViewSettings>,
    mut assets: ResMut<CarAssets>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut q_root: Query<
        &mut Transform,
        (
            With<CarRoot>,
            Without<WheelVis>,
            Without<CycleWing>,
            Without<LinkRod>,
            Without<DeDionTube>,
        ),
    >,
    mut q_wheels: Query<
        (&WheelVis, &mut Transform),
        (Without<CycleWing>, Without<LinkRod>, Without<DeDionTube>),
    >,
    mut q_wings: Query<(&CycleWing, &mut Transform), (Without<LinkRod>, Without<DeDionTube>)>,
    mut q_links: Query<(&LinkRod, &mut Transform), Without<DeDionTube>>,
    mut q_tube: Query<&mut Transform, With<DeDionTube>>,
    mut q_frame: Query<(&mut Mesh3d, &mut Visibility), With<FrameVis>>,
    rewind: Res<crate::telemetry::Rewind>,
) {
    let car = &sim.0.car;
    // While replaying, the recorded snapshot at the cursor; else the live car.
    let replay = rewind.shown();
    let (root_t, wheel_t): (Transform, [Transform; 4]) = match replay {
        Some(v) => (
            Transform {
                translation: v.chassis.p,
                rotation: v.chassis.q,
                scale: Vec3::ONE,
            },
            v.wheels.map(|w| Transform {
                translation: w.p,
                rotation: w.q,
                scale: Vec3::ONE,
            }),
        ),
        None => (
            iso_to_transform(&car.chassis_pose()),
            std::array::from_fn(|i| iso_to_transform(&car.wheel_pose(i))),
        ),
    };
    for mut t in &mut q_root {
        *t = root_t;
    }
    let chassis_up = root_t.rotation * Vec3::Y;
    for (w, mut t) in &mut q_wheels {
        *t = wheel_t[w.0];
    }
    for (w, mut t) in &mut q_wings {
        let wt = wheel_t[w.0];
        let axle = (wt.rotation * Vec3::Z).normalize();
        let fwd = chassis_up.cross(axle).normalize();
        let up = axle.cross(fwd).normalize();
        *t = Transform {
            translation: wt.translation,
            rotation: Quat::from_mat3(&Mat3::from_cols(fwd, up, axle)),
            scale: Vec3::ONE,
        };
    }
    if replay.is_none() {
        car.links(&mut assets.links);
    }
    for (l, mut t) in &mut q_links {
        let ends = match replay {
            Some(v) => v.links.get(l.0).copied(),
            None => assets.links.get(l.0).map(|(a, b)| (wp3(a), wp3(b))),
        };
        if let Some((a, b)) = ends {
            let r = match l.0 {
                14..=17 => 0.032,
                4 | 9 => 0.010,
                _ => 0.012,
            };
            *t = rod_transform(a, b, r);
        }
    }
    for mut t in &mut q_tube {
        *t = rod_transform(wheel_t[2].translation, wheel_t[3].translation, 0.035);
    }

    // Frame: rebuild only when shown.
    // While replaying the strain mesh is not recorded: it keeps the paused live shape.
    let show_frame = settings.body_mode != BodyMode::Solid;
    for (mut mesh3d, mut vis) in &mut q_frame {
        *vis = if show_frame {
            Visibility::Inherited
        } else {
            Visibility::Hidden
        };
        if show_frame && (replay.is_none() || assets.frame_mesh == Handle::default()) {
            let CarAssets { nodes, strain, .. } = &mut *assets;
            let m = frame_mesh(&sim.0, settings.exaggeration(), nodes, strain);
            if assets.frame_mesh == Handle::default() {
                assets.frame_mesh = meshes.add(m);
                mesh3d.0 = assets.frame_mesh.clone();
            } else if let Some(mut existing) = meshes.get_mut(&assets.frame_mesh) {
                *existing = m;
            }
        }
    }
}

fn apply_body_mode(
    settings: Res<ViewSettings>,
    mut assets: ResMut<CarAssets>,
    mut materials: ResMut<Assets<StandardMaterial>>,
    mut q_body: Query<&mut Visibility, With<BodyPart>>,
) {
    if assets.applied_mode == Some(settings.body_mode) {
        return;
    }
    assets.applied_mode = Some(settings.body_mode);
    let mode = settings.body_mode;
    if let Some(mut m) = materials.get_mut(&assets.body_mat) {
        match mode {
            BodyMode::Translucent => {
                m.base_color = Color::srgba(1.0, 1.0, 1.0, 0.22);
                m.alpha_mode = AlphaMode::Blend;
            }
            _ => {
                m.base_color = Color::WHITE;
                m.alpha_mode = AlphaMode::Opaque;
            }
        }
    }
    if let Some(mut g) = materials.get_mut(&assets.glass_mat) {
        g.base_color = Color::srgba(
            0.6,
            0.85,
            1.0,
            if mode == BodyMode::Solid { 0.28 } else { 0.12 },
        );
    }
    for mut v in &mut q_body {
        *v = if mode == BodyMode::FrameOnly {
            Visibility::Hidden
        } else {
            Visibility::Inherited
        };
    }
}

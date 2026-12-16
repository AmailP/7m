//! The car on screen: flat-shaded low-poly roadster body (chassis frame), wheels and cycle
//! wings from `wheel_pose`, suspension rods from `links`, and the strain-coloured
//! spaceframe from `deformed_nodes` / `tube_strain`.
//!
//! The hatchback 4x4 is drawn from its vehicle model (`vehicles::build_driven`): the body
//! on the chassis pose, its four wheels (`wheel_part`) and its rigid rear axle on the wheel
//! poses, a plain cabin inside for the cockpit view; its "frame" is the unibody's
//! equivalent beam frame, strain coloured like the roadster's spaceframe.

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
                (respawn_car, update_car, update_cabin, update_sunroof, apply_body_mode)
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
/// A rigid rear axle drawn between the rear wheel centres (the hatchback 4x4's).
#[derive(Component)]
struct AxleVis;
/// A part tied between the body and the rigid axle (a leaf spring's half, the propeller
/// shaft): a rod from `body` (chassis frame) to `axle` (the axle's frame), radius `r`.
#[derive(Component)]
struct TiedRod {
    body: Vec3,
    axle: Vec3,
    r: f32,
}
/// The steering wheel: turns about its column (`axis`, through `centre`, chassis frame)
/// by the steering-wheel angle.
#[derive(Component)]
struct SteeringWheelVis {
    centre: Vec3,
    axis: Vec3,
    /// The wheel's frame at rest (its mesh's X along `axis`, +Y up the rim).
    base: Quat,
}

/// The city car's speedometer needle: turns about the dial's normal (`axis`, through
/// `centre`, chassis frame) with the road speed.
#[derive(Component)]
struct SpeedoNeedle {
    centre: Vec3,
    axis: Vec3,
    /// The needle's frame pointing straight up the dial.
    base: Quat,
}

/// The city car's gear lever: leans about its `pivot` (chassis frame) into the gear's
/// place in the gate, moving there over a moment (`lean`: forwards, to the right).
#[derive(Component)]
struct GearLeverVis {
    pivot: Vec3,
    /// The lever's frame in neutral.
    base: Quat,
    lean: Vec2,
}

/// The city car's fabric roof as drawn: how far open it is (0 closed, 1 folded right
/// back; it follows `cars::city_sunroof_open` in `SUNROOF_SECONDS`), and the cloth's two
/// meshes: the closed roof's own, and the one rebuilt while it moves and when open.
#[derive(Component)]
struct Sunroof {
    open: f32,
    closed: Handle<Mesh>,
    moving: Handle<Mesh>,
    lining: Handle<Mesh>,
}

/// A part that the roof's state shows or hides.
#[derive(Component, Clone, Copy, PartialEq, Debug)]
enum RoofPart {
    /// The cloth, outside: always there, its mesh follows the roof.
    Fabric,
    /// The cloth's underside, seen from the cabin while it moves.
    Lining,
    /// The cabin with the roof closed (lined right across).
    CabinClosed,
    /// The cabin with the roof not closed (no lining over the opening, daylight in it)
    /// and the opening's edge.
    CabinOpen,
}

impl RoofPart {
    fn shown(self, open: f32) -> bool {
        match self {
            RoofPart::Fabric => true,
            RoofPart::Lining => open > 0.0 && open < 1.0,
            RoofPart::CabinClosed => open <= 0.0,
            RoofPart::CabinOpen => open > 0.0,
        }
    }

    fn visibility(self, open: f32) -> Visibility {
        if self.shown(open) {
            Visibility::Inherited
        } else {
            Visibility::Hidden
        }
    }
}

/// How long the fabric roof takes to fold back or to be drawn forward [s].
pub const SUNROOF_SECONDS: f32 = 0.6;

/// Where the cloth is with the roof `open` (0..1) on its way: eased at both ends.
fn sunroof_eased(open: f32) -> f32 {
    let t = open.clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

/// The model's frame of the city car (ground, footprint centre) in its chassis frame: the
/// driven car's wheel centres on the physics model's at rest (`spawn_prop_car` works the
/// same out for any car; the test `city_car_drawn_where_physics_says` holds this to it).
pub const CITY_MODEL_OFFSET: [f32; 2] = [-0.065, -0.014];

/// The city car driver's eyes in the chassis frame (`city_cabin::EYE` in the model's).
pub const CITY_EYE: [f32; 3] = [
    crate::city_cabin::EYE.x + CITY_MODEL_OFFSET[0],
    crate::city_cabin::EYE.y + CITY_MODEL_OFFSET[1],
    crate::city_cabin::EYE.z,
];

#[derive(Resource)]
struct CarAssets {
    body_mat: Handle<StandardMaterial>,
    glass_mat: Handle<StandardMaterial>,
    /// A cabin with a material of its own (the city car's), see-through with the body.
    /// The city car's cabin materials (paint and bright parts; black trim).
    cabin_mat: Vec<Handle<StandardMaterial>>,
    /// The paint the car was drawn in (`cars::city_car_colour` for the city car).
    paint: usize,
    frame_mesh: Handle<Mesh>,
    nodes: Vec<Point3<f64>>,
    strain: Vec<f64>,
    links: Vec<(Point3<f64>, Point3<f64>)>,
    applied_mode: Option<BodyMode>,
    /// The car drawn (`Sim::car_gen`).
    car_gen: u32,
    /// The roadster's link rods have their own sizes by index; other cars' are all alike.
    roadster: bool,
    /// The physics tick and exaggeration the frame mesh was last built at.
    frame_built: Option<(u64, f64)>,
}

/// Physics ticks between rebuilds of the frame mesh (60 Hz of simulated time): its shape
/// changes no faster than the eye can follow, and at a high frame rate a rebuild every
/// frame costs more than the rest of the car's drawing.
const FRAME_REBUILD_TICKS: u64 = 16;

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
    spawn_kind(&mut commands, &sim.0, &mut meshes, &mut materials);
}

/// The drawn car for the sim's car kind.
fn spawn_kind(
    commands: &mut Commands,
    sim: &Sim,
    meshes: &mut Assets<Mesh>,
    materials: &mut Assets<StandardMaterial>,
) {
    match sim.kind.prop() {
        None => spawn_roadster(commands, sim, meshes, materials),
        Some((kind, colour)) => spawn_prop_car(commands, sim, meshes, materials, kind, colour),
    }
}

/// Another car chosen: the drawn one replaced.
fn respawn_car(
    mut commands: Commands,
    sim: Res<SimRes>,
    assets: Res<CarAssets>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
    q: Query<Entity, With<CarVisual>>,
) {
    let repainted = sim.0.kind.prop().is_some_and(|(_, colour)| colour != assets.paint);
    if assets.car_gen == sim.0.car_gen && !repainted {
        return;
    }
    for e in &q {
        commands.entity(e).despawn();
    }
    spawn_kind(&mut commands, &sim.0, &mut meshes, &mut materials);
}

fn spawn_roadster(
    commands: &mut Commands,
    sim: &Sim,
    meshes: &mut Assets<Mesh>,
    materials: &mut Assets<StandardMaterial>,
) {
    let car = &sim.car;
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
        cabin_mat: Vec::new(),
        paint: 0,
        frame_mesh: Handle::default(),
        nodes: Vec::new(),
        strain: Vec::new(),
        links: Vec::new(),
        applied_mode: None,
        car_gen: sim.car_gen,
        roadster: true,
        frame_built: None,
    });
}

/// A car drawn from its vehicle model: body and glass on the chassis pose (the model's
/// frame moved so its wheel centres sit on the physics model's), a plain cabin inside, a
/// steering wheel, four wheels and the rigid rear axle on the wheel poses, the suspension
/// links, the strain-coloured equivalent frame.
fn spawn_prop_car(
    commands: &mut Commands,
    sim: &Sim,
    meshes: &mut Assets<Mesh>,
    materials: &mut Assets<StandardMaterial>,
    kind: crate::vehicles::VehicleKind,
    colour: usize,
) {
    use crate::vehicles;
    let car = &sim.car;
    let pose = car.chassis_pose();
    let sp = vehicles::spec(kind);
    // The model's frame (ground, footprint centre) in the chassis frame: its wheel centres
    // on the physics model's (mean of the four, as they stand now).
    let phys: Vec3 = (0..4)
        .map(|i| {
            let w = car.wheel_pose(i);
            p3(&pose.inverse_transform_point(&Point3::from(w.translation.vector)))
        })
        .sum::<Vec3>()
        / 4.0;
    let model: Vec3 = sp.wheel_centres().iter().sum::<Vec3>() / 4.0;
    let offset = Vec3::new(phys.x - model.x, phys.y - model.y, 0.0);
    let city = kind == vehicles::VehicleKind::CityCar;
    // (The city car's fabric roof is a part of its own: it opens.)
    let (vm, fabric) = if city {
        let (vm, fabric) = vehicles::build_driven_city(colour);
        (vm, Some(fabric))
    } else {
        (vehicles::build_driven(kind, colour), None)
    };
    let paint = vehicles::PALETTE[colour % vehicles::PALETTE.len()].1;
    let body_mat = materials.add(StandardMaterial {
        base_color: Color::WHITE,
        perceptual_roughness: 0.5,
        ..default()
    });
    // Glass one-sided (clear from inside), see-through from outside.
    let glass_mat = materials.add(StandardMaterial {
        base_color: Color::srgba(1.0, 1.0, 1.0, 0.62),
        alpha_mode: AlphaMode::Blend,
        perceptual_roughness: 0.12,
        reflectance: 0.7,
        ..default()
    });
    let vcol_mat = materials.add(StandardMaterial {
        base_color: Color::WHITE,
        perceptual_roughness: 0.6,
        ..default()
    });
    let wheel_mat = materials.add(StandardMaterial {
        base_color: Color::WHITE,
        perceptual_roughness: 0.55,
        ..default()
    });
    let (wheel_c, axis, base) = if city {
        crate::city_cabin::wheel_place()
    } else {
        steering_wheel_place()
    };
    // The city car's cabin: its own materials, a little glossy for the painted metal and
    // the ivory and bright parts, dull for the black trim (carpet, vinyl, rubber), and
    // lit as if the roof cast no shadow into it (the shell is one-sided and the sun would
    // leave it black), so the body-colour dashboard reads as paint.
    let cabin_mats: Vec<Handle<StandardMaterial>> = if city {
        [0.45, 0.95]
            .map(|perceptual_roughness| {
                materials.add(StandardMaterial {
                    base_color: Color::WHITE,
                    perceptual_roughness,
                    ..default()
                })
            })
            .into()
    } else {
        Vec::new()
    };
    let cabin_mat = cabin_mats.first().cloned();
    commands
        .spawn((
            CarRoot,
            CarVisual,
            iso_to_transform(&pose),
            Visibility::default(),
        ))
        .with_children(|p| {
            let at = Transform::from_translation(offset);
            p.spawn((
                BodyPart,
                Mesh3d(meshes.add(vm.body.build())),
                MeshMaterial3d(body_mat.clone()),
                at,
            ));
            p.spawn((
                BodyPart,
                Mesh3d(meshes.add(vm.glass.build())),
                MeshMaterial3d(glass_mat.clone()),
                at,
            ));
            if let Some(cabin_mat) = &cabin_mat {
                use crate::city_cabin as cc;
                use bevy::light::NotShadowReceiver;
                let mat = || MeshMaterial3d(cabin_mat.clone());
                // The roof as it stands (no folding when the car is put down), and what
                // follows it: the cloth, and the cabin under a closed roof or an open one.
                let open = if crate::cars::city_sunroof_open() { 1.0 } else { 0.0 };
                let closed = meshes.add(fabric.unwrap_or_default().build());
                let moving = meshes.add(vehicles::city_fabric(1.0).build());
                let lining = meshes.add(cc::fabric_lining(0.5).build());
                let cloth = if open > 0.0 { moving.clone() } else { closed.clone() };
                let (painted, trim) = cc::split_trim(cc::cabin(paint));
                let (mut painted_open, mut trim_open) = cc::split_trim(cc::cabin_open(paint));
                cc::sky_lit(&mut painted_open);
                cc::sky_lit(&mut trim_open);
                let mut frame = cc::roof_frame(paint);
                cc::sky_lit(&mut frame);
                p.spawn((BodyPart, Sunroof { open, closed, moving, lining: lining.clone() }, at, Visibility::default()))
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
                    Mesh3d(meshes.add(cc::steering_wheel().build())),
                    mat(),
                    Transform::from_translation(wheel_c + offset).with_rotation(base),
                ));
                let (centre, axis, base) = cc::speedo_place();
                p.spawn((
                    BodyPart,
                    NotShadowReceiver,
                    SpeedoNeedle {
                        centre: centre + offset,
                        axis,
                        base,
                    },
                    Mesh3d(meshes.add(cc::needle().build())),
                    mat(),
                    Transform::from_translation(centre + offset).with_rotation(base),
                ));
                let (pivot, base) = cc::lever_place();
                p.spawn((
                    BodyPart,
                    NotShadowReceiver,
                    GearLeverVis {
                        pivot: pivot + offset,
                        base,
                        lean: Vec2::ZERO,
                    },
                    Mesh3d(meshes.add(cc::gear_lever().build())),
                    mat(),
                    Transform::from_translation(pivot + offset).with_rotation(base),
                ));
            } else {
                p.spawn((
                    BodyPart,
                    Mesh3d(meshes.add(hatch_cabin())),
                    MeshMaterial3d(body_mat.clone()),
                    at,
                ));
                p.spawn((
                    BodyPart,
                    SteeringWheelVis {
                        centre: wheel_c + offset,
                        axis,
                        base,
                    },
                    Mesh3d(meshes.add(steering_wheel_mesh())),
                    MeshMaterial3d(body_mat.clone()),
                    Transform::from_translation(wheel_c + offset).with_rotation(base),
                ));
            }
            p.spawn((
                FrameVis,
                Mesh3d(meshes.add(MeshBuilder::placeholder())),
                MeshMaterial3d(vcol_mat.clone()),
                Visibility::Hidden,
            ));
        });
    // Wheels: left ones with their outer face to -Z (the wheel pose's Z points right).
    for i in 0..4 {
        let side = if i % 2 == 0 { -1.0 } else { 1.0 };
        let m = meshes.add(vehicles::wheel_part_driven(kind, paint, side).build());
        commands.spawn((
            CarVisual,
            WheelVis(i),
            Mesh3d(m),
            MeshMaterial3d(wheel_mat.clone()),
            iso_to_transform(&car.wheel_pose(i)),
        ));
    }
    if let Some(axle) = vm.axle {
        commands.spawn((
            CarVisual,
            AxleVis,
            Mesh3d(meshes.add(axle.build())),
            MeshMaterial3d(vcol_mat.clone()),
            Transform::default(),
        ));
    }
    // Suspension links (struts, arms, tie rods, leaves), all alike.
    let rod = meshes.add(unit_rod(6));
    let link_mat = materials.add(StandardMaterial {
        base_color: Color::srgb(0.10, 0.10, 0.11),
        perceptual_roughness: 0.5,
        ..default()
    });
    for &(body, axle, r) in &vm.tied {
        commands.spawn((
            CarVisual,
            TiedRod {
                body: body + offset,
                axle,
                r,
            },
            Mesh3d(rod.clone()),
            MeshMaterial3d(link_mat.clone()),
            Transform::default(),
        ));
    }
    let mut links = Vec::new();
    car.links(&mut links);
    for k in 0..links.len() {
        commands.spawn((
            CarVisual,
            LinkRod(k),
            Mesh3d(rod.clone()),
            MeshMaterial3d(link_mat.clone()),
            Transform::default(),
        ));
    }
    commands.insert_resource(CarAssets {
        body_mat,
        glass_mat,
        cabin_mat: cabin_mats,
        paint: colour,
        frame_mesh: Handle::default(),
        nodes: Vec::new(),
        strain: Vec::new(),
        links,
        applied_mode: None,
        car_gen: sim.car_gen,
        roadster: false,
        frame_built: None,
    });
}

/// Where the hatchback's steering wheel sits in its model's frame (ground, footprint
/// centre; left-hand drive): its centre, the column's axis (towards the driver: back and
/// up) and the wheel's frame at rest (X along the axis, +Y up the rim, Z to the left).
/// A small car's proportions: the centre about 0.84 m off the ground and 0.6 m ahead of
/// and 0.3 m below the driver's eyes (`cars::CarCamera::eye`), so the bonnet and the road
/// show over the rim and the instruments through its top half.
fn steering_wheel_place() -> (Vec3, Vec3, Quat) {
    // The rim's plane leans back 25 degrees from upright.
    let a = 25f32.to_radians();
    let axis = Vec3::new(-a.cos(), a.sin(), 0.0);
    let up = Vec3::new(a.sin(), a.cos(), 0.0);
    let base = Quat::from_mat3(&Mat3::from_cols(axis, up, axis.cross(up)));
    (Vec3::new(0.32, 0.84, -0.33), axis, base)
}

/// Outer radius of the hatchback's steering wheel rim [m] (370 mm across) and the half
/// thickness of its rim.
const WHEEL_R: f32 = 0.185;
const WHEEL_RIM: f32 = 0.011;

/// A period two-spoke steering wheel in its own frame: a thin round rim in the YZ plane
/// about the origin, two flat spokes dipping a little from the hub to the rim's sides, a
/// hub pad, and the column out of the back of the hub along -X (the frame's X points at
/// the driver), short and thinner than the pad so it stays hidden behind it.
fn steering_wheel_mesh() -> Mesh {
    use std::f32::consts::TAU;
    let mut b = MeshBuilder::new();
    b.colour = [0.07, 0.07, 0.075, 1.0];
    // Rim: a closed ring of 28 segments with a six-sided section (no seams, no caps).
    let (n, m) = (28usize, 6usize);
    let rc = WHEEL_R - WHEEL_RIM;
    let ring = |k: usize, j: usize| {
        let a = k as f32 / n as f32 * TAU;
        let t = j as f32 / m as f32 * TAU;
        let radial = Vec3::new(0.0, a.cos(), a.sin());
        radial * (rc + WHEEL_RIM * t.cos()) + Vec3::X * (WHEEL_RIM * t.sin())
    };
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
    // Spokes: flat bars from the hub out to the rim at a little below its sides, a shade
    // lighter than the rim so the wheel's turning shows.
    b.colour = [0.20, 0.20, 0.21, 1.0];
    let dip = 12f32.to_radians();
    for s in [-1.0f32, 1.0] {
        let dir = Vec3::new(0.0, -dip.sin(), s * dip.cos());
        let (a, c) = (dir * 0.04, dir * (rc - 0.004));
        let mid = (a + c) * 0.5;
        let rot = Quat::from_rotation_arc(Vec3::Z, dir);
        b.cuboid(
            mid - Vec3::X * 0.006,
            Vec3::new(0.005, 0.016, 0.5 * (c - a).length()),
            rot,
        );
    }
    // Hub pad facing the driver, and the column behind it.
    b.colour = [0.10, 0.10, 0.105, 1.0];
    b.cuboid(
        Vec3::new(-0.004, -0.004, 0.0),
        Vec3::new(0.016, 0.042, 0.05),
        Quat::IDENTITY,
    );
    b.colour = [0.05, 0.05, 0.055, 1.0];
    b.prism(Vec3::new(-0.02, 0.0, 0.0), Vec3::new(-0.24, 0.0, 0.0), 0.024);
    b.build()
}

/// The hatchback 4x4's cabin as seen from the driver's seat, in its model's frame: the
/// shell is one-sided, so the inside of the doors, the roof, the pillars and the floor are
/// drawn here; a dashboard with the instruments in front of the left-hand seat; two seats.
fn hatch_cabin() -> Mesh {
    let mut b = MeshBuilder::new();
    let trim = [0.16, 0.16, 0.17, 1.0];
    let dark = [0.08, 0.08, 0.085, 1.0];
    let liner = [0.80, 0.78, 0.72, 1.0];
    // Roof lining (facing down) and floor (facing up).
    b.colour = liner;
    b.quad(
        Vec3::new(0.24, 1.37, -0.56),
        Vec3::new(0.24, 1.37, 0.56),
        Vec3::new(-1.18, 1.43, 0.56),
        Vec3::new(-1.18, 1.43, -0.56),
        Some(Vec3::new(-0.4, 3.0, 0.0)),
    );
    b.colour = dark;
    b.quad(
        Vec3::new(0.70, 0.27, -0.64),
        Vec3::new(0.70, 0.27, 0.64),
        Vec3::new(-1.20, 0.30, 0.64),
        Vec3::new(-1.20, 0.30, -0.64),
        Some(Vec3::new(-0.2, -3.0, 0.0)),
    );
    // Door and side trims up to the sills, facing in.
    b.colour = trim;
    for s in [-1.0f32, 1.0] {
        b.quad(
            Vec3::new(0.70, 0.28, s * 0.655),
            Vec3::new(-1.20, 0.30, s * 0.655),
            Vec3::new(-1.20, 0.97, s * 0.640),
            Vec3::new(0.70, 0.95, s * 0.640),
            Some(Vec3::new(-0.2, 0.6, s * 3.0)),
        );
        // A pillars (screen frame sides), B pillars.
        // (Kept inside the shell, which is thin: the pillars' inner faces.)
        b.prism(Vec3::new(0.66, 0.96, s * 0.60), Vec3::new(0.25, 1.33, s * 0.515), 0.025);
        b.prism(Vec3::new(-0.45, 0.99, s * 0.60), Vec3::new(-0.45, 1.36, s * 0.525), 0.03);
    }
    // The mirrors' sails: black triangles inside the glass at its front corners, where
    // the door mirrors are fixed outside.
    b.colour = dark;
    for s in [-1.0f32, 1.0] {
        b.tri(
            Vec3::new(0.67, 0.955, s * 0.635),
            Vec3::new(0.50, 0.955, s * 0.645),
            Vec3::new(0.62, 1.085, s * 0.600),
            Some(Vec3::new(0.6, 1.0, s * 3.0)),
        );
    }
    // Screen header.
    b.prism(Vec3::new(0.24, 1.345, -0.52), Vec3::new(0.24, 1.345, 0.52), 0.025);
    // Dashboard: a slab across under the screen; in front of the driver a binnacle on it,
    // its visor over a flat instrument face with two round dials and their needles.
    b.colour = dark;
    b.cuboid(Vec3::new(0.55, 0.84, 0.0), Vec3::new(0.13, 0.08, 0.63), Quat::IDENTITY);
    b.cuboid(Vec3::new(0.47, 0.915, -0.33), Vec3::new(0.06, 0.05, 0.15), Quat::IDENTITY);
    b.cuboid(Vec3::new(0.39, 0.968, -0.33), Vec3::new(0.035, 0.007, 0.16), Quat::IDENTITY);
    let behind = Vec3::new(1.0, 0.9, -0.33);
    b.colour = [0.025, 0.025, 0.03, 1.0];
    b.quad(
        Vec3::new(0.408, 0.872, -0.47),
        Vec3::new(0.408, 0.872, -0.19),
        Vec3::new(0.408, 0.958, -0.19),
        Vec3::new(0.408, 0.958, -0.47),
        Some(behind),
    );
    for z in [-0.395f32, -0.265] {
        let c = Vec3::new(0.406, 0.914, z);
        let rim = |k: usize| {
            let a = k as f32 / 10.0 * std::f32::consts::TAU;
            c + Vec3::new(0.0, a.sin(), a.cos()) * 0.038
        };
        b.colour = [0.14, 0.14, 0.15, 1.0];
        for k in 0..10 {
            b.tri(c, rim(k), rim(k + 1), Some(behind));
        }
        // The needle, resting down to the left.
        b.colour = [0.92, 0.55, 0.15, 1.0];
        let tip = c + Vec3::new(-0.001, -0.022, -0.022);
        let side = Vec3::new(0.0, 0.003, -0.003);
        b.tri(c - Vec3::X * 0.001 + side, c - Vec3::X * 0.001 - side, tip, Some(behind));
    }
    // Seats: cushion and back, each side; a rear bench.
    b.colour = trim;
    for z in [-0.33f32, 0.33] {
        b.cuboid(Vec3::new(-0.30, 0.45, z), Vec3::new(0.24, 0.06, 0.22), Quat::IDENTITY);
        b.cuboid(
            Vec3::new(-0.56, 0.78, z),
            Vec3::new(0.05, 0.30, 0.21),
            Quat::from_rotation_z(0.22),
        );
    }
    b.cuboid(Vec3::new(-1.00, 0.47, 0.0), Vec3::new(0.20, 0.07, 0.58), Quat::IDENTITY);
    // Gear lever and the 4x4 lever beside it.
    b.colour = dark;
    b.prism(Vec3::new(0.25, 0.36, 0.0), Vec3::new(0.18, 0.62, 0.0), 0.01);
    b.prism(Vec3::new(0.12, 0.33, 0.06), Vec3::new(0.08, 0.52, 0.06), 0.009);
    b.build()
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
    mut q_axle: Query<
        &mut Transform,
        (
            With<AxleVis>,
            Without<CarRoot>,
            Without<WheelVis>,
            Without<CycleWing>,
            Without<LinkRod>,
            Without<DeDionTube>,
        ),
    >,
    mut q_steer: Query<
        (&SteeringWheelVis, &mut Transform),
        (
            Without<AxleVis>,
            Without<CarRoot>,
            Without<WheelVis>,
            Without<CycleWing>,
            Without<LinkRod>,
            Without<DeDionTube>,
        ),
    >,
    mut q_tied: Query<
        (&TiedRod, &mut Transform),
        (
            Without<SteeringWheelVis>,
            Without<AxleVis>,
            Without<CarRoot>,
            Without<WheelVis>,
            Without<CycleWing>,
            Without<LinkRod>,
            Without<DeDionTube>,
        ),
    >,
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
    // A rigid rear axle: the beam on the two rear wheel centres, its forward axis square to
    // it in the plane of the chassis' forward and the beam.
    let axle_t = {
        let (a, b) = (wheel_t[2].translation, wheel_t[3].translation);
        let across = (b - a).normalize_or(root_t.rotation * Vec3::Z);
        let fwd0 = root_t.rotation * Vec3::X;
        let fwd = (fwd0 - across * fwd0.dot(across)).normalize_or(fwd0);
        let up = across.cross(fwd);
        Transform {
            translation: 0.5 * (a + b),
            rotation: Quat::from_mat3(&Mat3::from_cols(fwd, up, across)),
            scale: Vec3::ONE,
        }
    };
    for mut t in &mut q_axle {
        *t = axle_t;
    }
    for (tr, mut t) in &mut q_tied {
        *t = rod_transform(
            root_t.transform_point(tr.body),
            axle_t.transform_point(tr.axle),
            tr.r,
        );
    }
    for (sw, mut t) in &mut q_steer {
        // The steering-wheel angle: the rack's share of its travel times half the turns
        // lock to lock (the replay: the recorded steering input).
        let frac = match replay {
            Some(v) => v.ch[crate::rewind::ch::STEER] as f64,
            None => sim.0.controls.steer,
        };
        let turn = sim.0.kind.wheel_turn_deg(car.params()) * 0.5;
        // (Steering right turns the rim clockwise as the driver sees it: negative about the
        // column's axis, which points at the driver.)
        let ang = -(frac.clamp(-1.0, 1.0) * turn).to_radians() as f32;
        *t = Transform::from_translation(sw.centre).with_rotation(
            Quat::from_axis_angle(sw.axis, ang) * sw.base,
        );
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
                _ if !assets.roadster => 0.014,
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
        let (ticks, exag) = (sim.0.ticks, settings.exaggeration());
        let stale = match assets.frame_built {
            None => true,
            Some((t, e)) => e != exag || ticks < t || ticks - t >= FRAME_REBUILD_TICKS,
        };
        if show_frame
            && ((replay.is_none() && stale) || assets.frame_mesh == Handle::default())
        {
            assets.frame_built = Some((ticks, exag));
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

/// The city car's instruments and lever: the speedometer's needle on the road speed (the
/// replay: the recorded one), the gear lever where the gearbox is.
fn update_cabin(
    time: Res<Time>,
    sim: Res<SimRes>,
    rewind: Res<crate::telemetry::Rewind>,
    mut q_needle: Query<(&SpeedoNeedle, &mut Transform), Without<GearLeverVis>>,
    mut q_lever: Query<(&mut GearLeverVis, &mut Transform), Without<SpeedoNeedle>>,
) {
    let replay = rewind.shown();
    let (kmh, gear) = match replay {
        Some(v) => (
            v.ch[crate::rewind::ch::SPEED],
            v.ch[crate::rewind::ch::GEAR].round() as i32,
        ),
        None => (
            (sim.0.car.telemetry().speed * 3.6) as f32,
            sim.0.car.gearbox().gear,
        ),
    };
    for (n, mut t) in &mut q_needle {
        *t = needle_transform(n, kmh);
    }
    let k = 1.0 - (-time.delta_secs().min(0.1) * 14.0).exp();
    for (mut l, mut t) in &mut q_lever {
        let (fore, side) = crate::city_cabin::lever_lean(gear);
        let want = Vec2::new(fore, side);
        l.lean = if replay.is_some() { want } else { l.lean + (want - l.lean) * k };
        // (Forwards: about Z the other way from leaning back; to the right: about X.)
        let lean = Quat::from_rotation_x(l.lean.y) * Quat::from_rotation_z(-l.lean.x);
        *t = Transform::from_translation(l.pivot).with_rotation(lean * l.base);
    }
}

/// The needle at `kmh`: clockwise as the driver sees it (negative about the dial's normal,
/// which points at the driver).
fn needle_transform(n: &SpeedoNeedle, kmh: f32) -> Transform {
    let ang = crate::city_cabin::speedo_angle(kmh);
    Transform::from_translation(n.centre).with_rotation(Quat::from_axis_angle(n.axis, -ang) * n.base)
}

/// The city car's fabric roof follows `cars::city_sunroof_open`: the cloth slides back
/// into its folds (or forward again) in `SUNROOF_SECONDS`, its mesh rebuilt as it goes;
/// the lining over the opening goes with it, and the cabin is the open roof's as soon as
/// the cloth leaves the screen's top.
fn update_sunroof(
    time: Res<Time>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut q_roof: Query<(&mut Sunroof, &Children)>,
    mut q_parts: Query<(&RoofPart, &mut Visibility, &mut Mesh3d)>,
) {
    let want = if crate::cars::city_sunroof_open() { 1.0 } else { 0.0 };
    for (mut roof, children) in &mut q_roof {
        if roof.open == want {
            continue;
        }
        let step = time.delta_secs().min(0.1) / SUNROOF_SECONDS;
        roof.open = if want > roof.open { (roof.open + step).min(1.0) } else { (roof.open - step).max(0.0) };
        let open = roof.open;
        if open > 0.0 {
            let at = sunroof_eased(open);
            for (h, m) in [
                (&roof.moving, crate::vehicles::city_fabric(at)),
                (&roof.lining, crate::city_cabin::fabric_lining(at)),
            ] {
                if let Some(mut existing) = meshes.get_mut(h) {
                    *existing = m.build();
                }
            }
        }
        for &c in children {
            let Ok((part, mut vis, mut mesh)) = q_parts.get_mut(c) else {
                continue;
            };
            let v = part.visibility(open);
            if *vis != v {
                *vis = v;
            }
            if *part == RoofPart::Fabric {
                let h = if open > 0.0 { &roof.moving } else { &roof.closed };
                if mesh.0 != *h {
                    mesh.0 = h.clone();
                }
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
    for h in std::iter::once(&assets.body_mat).chain(assets.cabin_mat.iter()) {
        let Some(mut m) = materials.get_mut(h) else {
            continue;
        };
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
        g.base_color = if assets.roadster {
            Color::srgba(
                0.6,
                0.85,
                1.0,
                if mode == BodyMode::Solid { 0.28 } else { 0.12 },
            )
        } else {
            // (The vehicle model's glass is dark: lighter to see the frame through it.)
            Color::srgba(1.0, 1.0, 1.0, if mode == BodyMode::Solid { 0.62 } else { 0.15 })
        };
    }
    for mut v in &mut q_body {
        *v = if mode == BodyMode::FrameOnly {
            Visibility::Hidden
        } else {
            Visibility::Inherited
        };
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::cars::CarKind;
    use crate::shaping::RawInput;

    /// A headless app with the car view's systems (no window, no renderer).
    fn app(kind: CarKind) -> App {
        let mut app = App::new();
        app.add_plugins((MinimalPlugins, bevy::asset::AssetPlugin::default()))
            .init_asset::<Mesh>()
            .init_asset::<StandardMaterial>()
            .init_resource::<ViewSettings>()
            .init_resource::<crate::telemetry::Rewind>()
            .add_systems(Startup, spawn_car)
            .add_systems(Update, (respawn_car, update_car, update_cabin, update_sunroof, apply_body_mode).chain());
        let mut sim = Sim::new();
        sim.set_car(kind);
        app.insert_resource(SimRes(sim));
        app.update();
        app
    }

    fn close(a: &Transform, b: &Transform) -> bool {
        (a.translation - b.translation).length() < 1e-4 && a.rotation.angle_between(b.rotation) < 1e-3
    }

    /// The hatchback 4x4 driven off screen (accelerate, steer, brake, with the 4x4 lever
    /// in for a while): no physics faults, and every frame its wheels are drawn where the
    /// physics puts them, its rigid axle on the two rear wheel centres, its body on the
    /// chassis.
    #[test]
    fn hatchback_drawn_where_physics_says() {
        let mut app = app(CarKind::Hatchback4x4);
        let count = |app: &mut App| {
            let w = app.world_mut();
            let mut q = w.query_filtered::<(), With<WheelVis>>();
            let wheels = q.iter(w).count();
            let mut q = w.query_filtered::<(), With<AxleVis>>();
            let axles = q.iter(w).count();
            let mut q = w.query_filtered::<(), With<CycleWing>>();
            let wings = q.iter(w).count();
            let mut q = w.query_filtered::<(), With<TiedRod>>();
            let tied = q.iter(w).count();
            let mut q = w.query_filtered::<(), With<SteeringWheelVis>>();
            (wheels, axles, wings, tied, q.iter(w).count())
        };
        // (Two leaf springs in two halves each and the propeller shaft tied to the axle.)
        assert_eq!(count(&mut app), (4, 1, 0, 5, 1));
        let (mut max_steer, mut moved) = (0.0f64, 0.0);
        for frame in 0..420 {
            let t = frame as f64 / 60.0;
            let raw = RawInput {
                throttle: if t < 4.0 { 1.0 } else { 0.0 },
                brake: if t >= 5.0 { 1.0 } else { 0.0 },
                steer: if (2.0..5.0).contains(&t) { 0.8 } else { 0.0 },
                direct_steer: true,
                direct_pedals: true,
                ..Default::default()
            };
            {
                let mut sim = app.world_mut().resource_mut::<SimRes>();
                if frame == 60 {
                    sim.0.toggle_transfer();
                }
                if frame == 240 {
                    sim.0.toggle_transfer();
                }
                if frame % 50 == 0 && sim.0.car.telemetry().gear == 1 && sim.0.car.telemetry().rpm > 4500.0 {
                    sim.0.queue_shift(true);
                }
                for _ in 0..17 {
                    sim.0.tick(&raw);
                }
            }
            app.update();
            let w = app.world_mut();
            let sim = &w.resource::<SimRes>().0;
            assert_eq!(sim.faults, 0, "{:?}", sim.fault_message());
            assert!(sim.car_is_finite());
            let want: [Transform; 4] = std::array::from_fn(|i| iso_to_transform(&sim.car.wheel_pose(i)));
            let chassis = iso_to_transform(&sim.car.chassis_pose());
            // Front left wheel's heading against the chassis' (steer).
            let yaw = |q: Quat| {
                let f = q * Vec3::X;
                f.z.atan2(f.x) as f64
            };
            max_steer = max_steer.max((yaw(want[0].rotation) - yaw(chassis.rotation)).abs());
            moved = sim.car.telemetry().speed.max(moved);
            let mut q = w.query::<(&WheelVis, &Transform)>();
            for (wv, t) in q.iter(w) {
                assert!(close(t, &want[wv.0]), "frame {frame}: wheel {} at {:?}, physics {:?}", wv.0, t, want[wv.0]);
            }
            let mut q = w.query_filtered::<&Transform, With<AxleVis>>();
            for t in q.iter(w) {
                let mid = 0.5 * (want[2].translation + want[3].translation);
                assert!((t.translation - mid).length() < 1e-4);
                let across = (want[3].translation - want[2].translation).normalize();
                assert!((t.rotation * Vec3::Z).dot(across) > 0.9999);
            }
            let mut q = w.query_filtered::<&Transform, With<CarRoot>>();
            assert!(close(q.single(w).unwrap(), &chassis));
        }
        assert!(moved > 8.0, "the car hardly moved ({moved:.1} m/s)");
        assert!(max_steer > 0.1, "the front wheels hardly steered");
        // Another car: the drawn one is replaced.
        app.world_mut().resource_mut::<SimRes>().0.set_car(CarKind::Roadster);
        app.update();
        app.update();
        assert_eq!(count(&mut app), (4, 0, 2, 0, 0));
    }

    /// The city car's fabric roof: closed until opened; the sunroof key does nothing on
    /// the other cars; on the city car the cloth folds back in about `SUNROOF_SECONDS`
    /// (never jumping forward again on the way), the cabin under it changes to the open
    /// roof's, and it all comes back; a car put down with the roof open has it open at
    /// once.
    #[test]
    fn city_sunroof_opens_and_closes() {
        use crate::cars;
        let _lock = cars::SUNROOF_TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        cars::set_city_sunroof(false);
        let frame = std::time::Duration::from_millis(50);
        let new = || {
            let mut app = app(CarKind::CityCar);
            app.insert_resource(bevy::time::TimeUpdateStrategy::ManualDuration(frame));
            app.update();
            app
        };
        // (How far open; the cloth's mesh is the closed roof's; its vertices; the parts shown.)
        let state = |app: &mut App| {
            let w = app.world_mut();
            let mut q = w.query::<&Sunroof>();
            let roof = q.single(w).unwrap();
            let (open, closed) = (roof.open, roof.closed.clone());
            let mut q = w.query::<(&RoofPart, &Visibility, &Mesh3d)>();
            let mut shown = Vec::new();
            let mut cloth = (false, 0);
            for (part, vis, mesh) in q.iter(w) {
                assert_eq!(*vis == Visibility::Inherited, part.shown(open), "{part:?} at {open}");
                if *vis == Visibility::Inherited {
                    shown.push(*part);
                }
                if *part == RoofPart::Fabric {
                    cloth = (mesh.0 == closed, w.resource::<Assets<Mesh>>().get(&mesh.0).unwrap().count_vertices());
                }
            }
            let count = |p: RoofPart| shown.iter().filter(|&&s| s == p).count();
            (open, cloth.0, cloth.1, [RoofPart::Fabric, RoofPart::Lining, RoofPart::CabinClosed, RoofPart::CabinOpen].map(count))
        };
        let closed_n = crate::vehicles::build_driven_city(cars::city_car_colour()).1.pos.len();
        let open_n = crate::vehicles::city_fabric(1.0).pos.len();
        let mut app = new();
        assert_eq!(state(&mut app), (0.0, true, closed_n, [1, 0, 2, 0]));
        // The key on the other cars: nothing.
        assert!(!cars::toggle_sunroof(CarKind::Roadster) && !cars::toggle_sunroof(CarKind::Hatchback4x4));
        assert!(!cars::city_sunroof_open());
        app.update();
        assert_eq!(state(&mut app), (0.0, true, closed_n, [1, 0, 2, 0]));
        for (want, end) in [(1.0f32, (1.0, false, open_n, [1, 0, 0, 3])), (0.0, (0.0, true, closed_n, [1, 0, 2, 0]))] {
            assert!(cars::toggle_sunroof(CarKind::CityCar));
            assert_eq!(cars::city_sunroof_open(), want > 0.0);
            let (mut was, mut frames) = (1.0 - want, 0);
            while was != want {
                app.update();
                frames += 1;
                let (open, closed_mesh, _, shown) = state(&mut app);
                assert!((open - was) * (want - was) > 0.0, "frame {frames}: from {was} to {open} on the way to {want}");
                assert!((open - was).abs() <= frame.as_secs_f32() / SUNROOF_SECONDS + 1e-4 || open == want);
                if open > 0.0 && open < 1.0 {
                    // On the way: the cloth's moving mesh, its underside, the open cabin.
                    assert!(!closed_mesh);
                    assert_eq!(shown, [1, 1, 0, 3]);
                }
                was = open;
                assert!(frames < 40);
            }
            assert!(frames >= 2 && frames as f32 * frame.as_secs_f32() < SUNROOF_SECONDS + 0.11, "{frames} frames");
            assert_eq!(state(&mut app), end);
            app.update();
            assert_eq!(state(&mut app), end);
        }
        // Put down with the roof open (a new run, another paint): open at once.
        cars::set_city_sunroof(true);
        let mut app = new();
        assert_eq!(state(&mut app), (1.0, false, open_n, [1, 0, 0, 3]));
        // Another car has no roof to open; back in the city car it is still open.
        app.world_mut().resource_mut::<SimRes>().0.set_car(CarKind::Hatchback4x4);
        app.update();
        app.update();
        assert!(app.world_mut().query::<&Sunroof>().iter(app.world()).next().is_none());
        assert!(app.world_mut().query::<&RoofPart>().iter(app.world()).next().is_none());
        app.world_mut().resource_mut::<SimRes>().0.set_car(CarKind::CityCar);
        app.update();
        app.update();
        assert_eq!(state(&mut app), (1.0, false, open_n, [1, 0, 0, 3]));
        cars::set_city_sunroof(false);
        assert!(sunroof_eased(0.0) == 0.0 && sunroof_eased(1.0) == 1.0 && sunroof_eased(0.5) == 0.5);
    }

    /// The city car driven off screen (pull away, change up through its gearbox, steer,
    /// brake): no physics faults; every frame its four wheels are drawn at the physics'
    /// poses, so the rear wheels lean as their swinging arms move (the camber the physics
    /// reports is the camber drawn, and it changes with the load in the turn) and the
    /// front ones steer; its body is on the chassis, the model's frame where
    /// `CITY_MODEL_OFFSET` says; the steering wheel turns with the steering, the
    /// speedometer's needle shows the road speed, the gear lever goes where the gearbox is.
    #[test]
    fn city_car_drawn_where_physics_says() {
        use crate::city_cabin as cc;
        let mut app = app(CarKind::CityCar);
        let count = |app: &mut App| {
            let w = app.world_mut();
            let mut q = w.query_filtered::<(), With<WheelVis>>();
            let wheels = q.iter(w).count();
            let mut q = w.query_filtered::<(), With<AxleVis>>();
            let axles = q.iter(w).count();
            let mut q = w.query_filtered::<(), With<SteeringWheelVis>>();
            let steering = q.iter(w).count();
            let mut q = w.query_filtered::<(), With<SpeedoNeedle>>();
            let needles = q.iter(w).count();
            let mut q = w.query_filtered::<(), With<GearLeverVis>>();
            (wheels, axles, steering, needles, q.iter(w).count())
        };
        assert_eq!(count(&mut app), (4, 0, 1, 1, 1));
        // The model's frame on the chassis: the steering wheel is where the cabin puts it.
        {
            let w = app.world_mut();
            let mut q = w.query::<&SteeringWheelVis>();
            let sw = q.single(w).unwrap();
            let off = sw.centre - cc::wheel_place().0;
            assert!((off.x - CITY_MODEL_OFFSET[0]).abs() < 0.004 && (off.y - CITY_MODEL_OFFSET[1]).abs() < 0.004 && off.z == 0.0, "{off:?}");
            let eye = Vec3::from_array(CITY_EYE) - Vec3::new(CITY_MODEL_OFFSET[0], CITY_MODEL_OFFSET[1], 0.0);
            assert!((eye - cc::EYE).length() < 1e-6);
        }
        // Camber of a drawn wheel against the drawn body [rad]: its axle's lean out of
        // the body's floor plane (positive: top of the wheel leaning to the car's right).
        let lean = |wheel: &Transform, body: &Transform| {
            let axle = body.rotation.inverse() * (wheel.rotation * Vec3::Z);
            (-axle.y).atan2(axle.z) as f64
        };
        let (mut moved, mut max_steer, mut turned, mut gears) = (0.0f64, 0.0f64, 0.0f32, Vec::new());
        let (mut camber_lo, mut camber_hi) = ([f64::INFINITY; 2], [f64::NEG_INFINITY; 2]);
        let (mut in_gear, mut lever_seen, mut lever_away, mut on_road) = (0, [false; 3], 0.0f32, 0);
        for frame in 0..900 {
            let t = frame as f64 / 60.0;
            let raw = RawInput {
                throttle: if t < 11.0 { 1.0 } else { 0.0 },
                brake: if t >= 13.0 { 1.0 } else { 0.0 },
                steer: if (7.0..13.0).contains(&t) { 0.45 } else { 0.0 },
                direct_steer: true,
                direct_pedals: true,
                ..Default::default()
            };
            {
                let mut sim = app.world_mut().resource_mut::<SimRes>();
                if sim.0.car.telemetry().gear == 1 && sim.0.car.telemetry().rpm > 4300.0 {
                    sim.0.queue_shift(true);
                }
                for _ in 0..17 {
                    sim.0.tick(&raw);
                }
            }
            app.update();
            let w = app.world_mut();
            let sim = &w.resource::<SimRes>().0;
            assert_eq!(sim.faults, 0, "{:?}", sim.fault_message());
            assert!(sim.car_is_finite());
            let tl = *sim.car.telemetry();
            let gear = sim.car.gearbox().gear;
            let steer = sim.controls.steer;
            let want: [Transform; 4] = std::array::from_fn(|i| iso_to_transform(&sim.car.wheel_pose(i)));
            let chassis = iso_to_transform(&sim.car.chassis_pose());
            let yaw = |q: Quat| {
                let f = q * Vec3::X;
                f.z.atan2(f.x) as f64
            };
            max_steer = max_steer.max((yaw(want[0].rotation) - yaw(chassis.rotation)).abs());
            moved = moved.max(tl.speed);
            let mut q = w.query_filtered::<&Transform, With<CarRoot>>();
            let root = *q.single(w).unwrap();
            assert!(close(&root, &chassis));
            let mut q = w.query::<(&WheelVis, &Transform)>();
            for (wv, t) in q.iter(w) {
                assert!(close(t, &want[wv.0]), "frame {frame}: wheel {} at {:?}, physics {:?}", wv.0, t, want[wv.0]);
                if wv.0 >= 2 {
                    // The lean drawn is the camber the physics reports for that wheel.
                    // (To the road, which is level here: the axle's tilt out of level.)
                    let to_road = ((t.rotation * Vec3::Z).y as f64).asin();
                    let told = tl.wheels[wv.0].camber;
                    // (Reported while the tyre is on the road; compared while the car
                    // rolls forwards: lifting off in the turn it ends up sliding to a stop
                    // tail first, where the report is a step behind the pose.)
                    if tl.wheels[wv.0].fz > 50.0 && tl.speed > 2.0 {
                        on_road += 1;
                        assert!((to_road.abs() - told.abs()).abs() < 0.004, "frame {frame}: rear wheel {} drawn leaning {:.2} deg to the road, physics camber {:.2} deg", wv.0, to_road.to_degrees(), told.to_degrees());
                    }
                    // And to the body, as the arm swings.
                    let drawn = lean(t, &root);
                    camber_lo[wv.0 - 2] = camber_lo[wv.0 - 2].min(drawn);
                    camber_hi[wv.0 - 2] = camber_hi[wv.0 - 2].max(drawn);
                }
            }
            // The cabin's moving parts (children of the body: local transforms).
            let mut q = w.query::<(&SteeringWheelVis, &Transform)>();
            let (sw, t) = q.single(w).unwrap();
            let ang = (t.rotation * sw.base.inverse()).to_axis_angle();
            turned = turned.max(ang.1.abs());
            if steer.abs() < 1e-9 {
                assert!(ang.1.abs() < 1e-4, "frame {frame}: wheel turned {} with the steering straight", ang.1);
            }
            let mut q = w.query::<(&SpeedoNeedle, &Transform)>();
            let (n, t) = q.single(w).unwrap();
            let want_n = needle_transform(n, (tl.speed * 3.6) as f32);
            assert!(t.translation == want_n.translation && t.rotation.abs_diff_eq(want_n.rotation, 1e-6), "frame {frame}: needle {t:?}, wanted {want_n:?} at {} km/h", tl.speed * 3.6);
            let up = t.rotation * Vec3::Y;
            // Its angle from straight up the dial (60 km/h) is the scale's.
            let shown = up.angle_between(n.base * Vec3::Y).to_degrees();
            let scale = cc::speedo_angle((tl.speed * 3.6) as f32).abs().to_degrees();
            assert!((shown - scale).abs() < 0.05, "frame {frame}: needle {shown} deg from upright at {:.1} km/h, scale {scale}", tl.speed * 3.6);
            let mut q = w.query::<(&GearLeverVis, &Transform)>();
            let (l, t) = q.single(w).unwrap();
            // (It eases to its place: always within the gate, and nearer every frame.)
            let (fore, side) = cc::lever_lean(gear);
            let gate = cc::lever_lean(1);
            assert!(l.lean.x.abs() <= gate.0.abs() + 1e-4 && l.lean.y.abs() <= gate.1.abs() + 1e-4, "frame {frame}: lever at {:?}", l.lean);
            in_gear = if gears.last() == Some(&gear) { in_gear + 1 } else { 0 };
            let away = (l.lean - Vec2::new(fore, side)).length();
            if in_gear > 0 {
                assert!(away <= lever_away + 1e-6, "frame {frame}: lever at {:?} moving away from gear {gear}", l.lean);
                lever_seen[gear.clamp(0, 2) as usize] |= away < 0.5 * gate.0;
            }
            lever_away = away;
            assert!((t.translation - l.pivot).length() < 1e-6);
            if gears.last() != Some(&gear) {
                gears.push(gear);
            }
        }
        assert!(moved > 7.0, "the car hardly moved ({moved:.1} m/s)");
        assert!(max_steer > 0.1, "the front wheels hardly steered");
        assert!(turned > 1.0, "the steering wheel hardly turned ({turned} rad)");
        assert!(gears.windows(3).any(|g| g == [1, 0, 2]), "gears seen: {gears:?}");
        assert!(lever_seen[1] && lever_seen[2], "the lever was not seen near its place in first and second");
        assert!(on_road > 1000, "rear wheels compared in {on_road} wheel-frames of 1800");
        for side in 0..2 {
            let swing = (camber_hi[side] - camber_lo[side]).to_degrees();
            assert!(swing > 1.0, "rear wheel {side}: camber drawn moved only {swing:.2} deg");
        }
        // Repainted: the drawn car is replaced, the cabin with it.
        let was = crate::cars::city_car_colour();
        crate::cars::set_city_paint((was + 1) % crate::vehicles::CLASSIC_COLOURS);
        app.update();
        app.update();
        assert_eq!(count(&mut app), (4, 0, 1, 1, 1));
        crate::cars::set_city_paint(was);
        // Another car: no cabin parts left behind.
        app.world_mut().resource_mut::<SimRes>().0.set_car(CarKind::Hatchback4x4);
        app.update();
        app.update();
        assert_eq!(count(&mut app), (4, 1, 1, 0, 0));
    }
}

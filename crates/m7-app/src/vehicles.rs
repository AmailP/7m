//! The drawing of the vehicles that stand parked: at the roadside, in the lot, and beside the car
//! (`--show-vehicle`). Which kinds there are, their size and colours: `vehicle_kinds`.
//!
//! Each vehicle is two meshes from its model file (`models`), in the frame of `vehicle_kinds`: the painted
//! body (wheels, lamps, bumpers included) and the dark glass (glossier material), so a parked vehicle
//! costs two draw calls.
//!
//! The tests also have bodies built in code (`in_code`): what the first models were, held by their
//! hashes, and what a test draws that reads no file.

use crate::layout::ObstacleGrid;
use crate::meshes::MeshBuilder;
use crate::vehicle_kinds::{obstacle, VehicleKind};
use bevy::prelude::*;

#[cfg(test)]
mod in_code;
#[cfg(test)]
pub use in_code::*;

/// The two meshes of a vehicle, before upload.
pub struct VehicleMesh {
    pub body: MeshBuilder,
    pub glass: MeshBuilder,
    /// Whether the four wheels are merged into `body` (`build`) or left out (`build_body`): the tests' models built in code.
    #[cfg(test)]
    pub wheels: bool,
    /// The tests' models built in code: a rigid rear axle (beam and differential) as a part of its
    /// own, in a frame centred between the rear wheel centres (`build_driven`); None: merged into `body`.
    #[cfg(test)]
    pub axle: Option<MeshBuilder>,
    /// Parts tied between the body and that axle (leaf springs, propeller shaft), drawn
    /// as rods by the driven car: (end on the body in the model frame, end in the axle's
    /// frame, radius). Empty unless `axle` is a part of its own.
    #[cfg(test)]
    pub tied: Vec<(Vec3, Vec3, f32)>,
    /// How the glass material is tinted over the glass' own vertex colours when the
    /// model is driven.
    #[cfg(test)]
    pub tint: GlassTint,
    /// Suspension links of the physics (`m7_physics::Car::links`, by index) that the
    /// driven car does not draw as rods: ones that stand for no part of the car as drawn.
    #[cfg(test)]
    pub hidden_links: &'static [usize],
}

/// The colour of a driven model's glass material, which multiplies the glass' vertex
/// colours: in the solid body mode, and in the see-through ones (translucent, frame
/// only), where the glass is fainter to show the frame.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct GlassTint {
    pub solid: Color,
    pub see_through: Color,
}

impl GlassTint {
    /// Dark glass: the colour is the model's own (its vertex colours), about two thirds
    /// opaque. (For the tests alone, with `VehicleMesh::tint`.)
    #[cfg(test)]
    pub const DARK: GlassTint = GlassTint {
        solid: Color::srgba(1.0, 1.0, 1.0, 0.62),
        see_through: Color::srgba(1.0, 1.0, 1.0, 0.15),
    };

    /// The material's colour in body `mode`.
    pub fn colour(self, mode: crate::car_view::BodyMode) -> Color {
        if mode == crate::car_view::BodyMode::Solid {
            self.solid
        } else {
            self.see_through
        }
    }
}

impl VehicleMesh {
    pub fn triangles(&self) -> usize {
        (self.body.pos.len() + self.glass.pos.len()) / 3
    }
}

/// Build a vehicle in its local frame, wheels included.
pub fn build(kind: VehicleKind, colour: usize) -> VehicleMesh {
    assemble(kind, colour, true)
}

/// Build a vehicle's body alone in its local frame: everything but the four wheels (the
/// dark wells behind them stay).
pub fn build_body(kind: VehicleKind, colour: usize) -> VehicleMesh {
    assemble(kind, colour, false)
}

/// A vehicle without a face yet.
pub(crate) fn new_mesh() -> VehicleMesh {
    VehicleMesh {
        body: MeshBuilder::new(),
        glass: MeshBuilder::new(),
        #[cfg(test)]
        wheels: false,
        #[cfg(test)]
        axle: None,
        #[cfg(test)]
        tied: Vec::new(),
        #[cfg(test)]
        tint: GlassTint::DARK,
        #[cfg(test)]
        hidden_links: &[],
    }
}

/// The vehicle from this run's model files. (A kind whose file was refused is left out of the run
/// and never drawn.)
#[cfg(not(test))]
fn assemble(kind: VehicleKind, colour: usize, wheels: bool) -> VehicleMesh {
    let files = crate::models::of_this_run();
    files.vehicle(kind, colour, wheels).unwrap_or_else(new_mesh)
}

/// The most triangles a parked vehicle of the kind may have: its file's figure, held by
/// `vehicles_within_budget_and_size`.
pub(crate) fn budget(kind: VehicleKind) -> usize {
    kind.folder().figures.triangles
}

/// Where a parked vehicle, wheels included, misses the kind's figures: its size (2 cm), the
/// ground under it (1 cm) and its middle (2.5 cm along, 5 mm across). The limits are
/// regression bands, set round the models built in code (`vehicles_within_budget_and_size`):
/// what those keep to, not a tolerance taken from anywhere. `mirrors_in_body`: the door
/// mirrors are part of `vm`'s body, as in the models built in code, and are left out of the
/// width by a height for each kind. (A file's own mirror nodes are not in `vm`, and all of the
/// body is its width; a car's full file without them, whose mirrors may be anywhere in its
/// body, has them left out by their size: `models::without_mirrors`.)
pub(crate) fn size_faults(
    kind: VehicleKind,
    vm: &VehicleMesh,
    mirrors_in_body: bool,
) -> Vec<String> {
    let points = || vm.body.pos.iter().chain(&vm.glass.pos).map(|p| Vec3::from(*p));
    let lo = points().fold(Vec3::INFINITY, Vec3::min);
    let hi = points().fold(Vec3::NEG_INFINITY, Vec3::max);
    let mut size = hi - lo;
    let mirrors = kind.folder().figures.mirrors_from.map(|y| y as f32);
    if let Some(below) = mirrors.filter(|_| mirrors_in_body) {
        // (its door mirrors stand out beyond the body: the width without them)
        let sides = vm.body.pos.iter().filter(|p| p[1] < below);
        size.z = 2.0 * sides.map(|p| p[2].abs()).fold(0.0f32, f32::max);
    }
    let want = kind.dims();
    let mut faults = Vec::new();
    for (got, want, axis) in [
        (size.x, want.x, "length"),
        (size.y, want.y, "height"),
        (size.z, want.z, "width"),
    ] {
        // (Written so that a figure that is no number fails too.)
        if !((got - want).abs() <= 0.02) {
            faults.push(format!("{axis} {got:.3}, the kind's is {want:.3}"));
        }
    }
    faults.extend(place_faults(lo, hi));
    faults
}

/// Where a parked vehicle with these bounds misses the ground (1 cm) and the middle of its
/// footprint (`size_faults`).
pub(crate) fn place_faults(lo: Vec3, hi: Vec3) -> Vec<String> {
    let mut faults = Vec::new();
    if !(lo.y.abs() < 0.01) {
        faults.push(format!("stands {:.3} m from the ground", lo.y));
    }
    let middle = 0.5 * (lo + hi);
    if !(middle.x.abs() < 0.025 && middle.z.abs() < 0.005) {
        faults.push(format!(
            "its middle is {:.3} m along and {:.3} m across from the origin",
            middle.x, middle.z
        ));
    }
    faults
}

/// The parked vehicles' glass on `low`, drawn opaque in the body's mesh (`parking_view::append_low`):
/// the dark of a window seen from outside in daylight (estimate, as `GLASS`).
pub const LOW_GLASS: [f32; 4] = [0.16, 0.18, 0.21, 1.0];

/// A static, non-driven prop: the vehicle at `transform` (render space; the root follows
/// the floating origin). Returns the root entity. Collision is separate: see [`obstacle`].
pub fn spawn_vehicle(
    commands: &mut Commands,
    meshes: &mut Assets<Mesh>,
    materials: &mut Assets<StandardMaterial>,
    kind: VehicleKind,
    colour: usize,
    transform: Transform,
) -> Entity {
    spawn_mesh(commands, meshes, materials, kind, build(kind, colour), transform)
}

/// [`spawn_vehicle`] for a mesh already built (`build`, or `build_body` for the body alone).
fn spawn_mesh(
    commands: &mut Commands,
    meshes: &mut Assets<Mesh>,
    materials: &mut Assets<StandardMaterial>,
    kind: VehicleKind,
    vm: VehicleMesh,
    transform: Transform,
) -> Entity {
    info!(
        "vehicle {}: {} triangles, 2 draw calls",
        kind.name(),
        vm.triangles()
    );
    let paint = materials.add(StandardMaterial {
        base_color: Color::WHITE,
        perceptual_roughness: 0.5,
        ..default()
    });
    let glass = materials.add(StandardMaterial {
        base_color: Color::WHITE,
        perceptual_roughness: 0.12,
        reflectance: 0.7,
        ..default()
    });
    let (body, glass_mesh) = (meshes.add(vm.body.build()), meshes.add(vm.glass.build()));
    commands
        .spawn((
            Name::new(kind.name()),
            transform,
            Visibility::default(),
            crate::origin::Rebased,
        ))
        .with_children(|p| {
            p.spawn((Mesh3d(body), MeshMaterial3d(paint)));
            p.spawn((Mesh3d(glass_mesh), MeshMaterial3d(glass)));
        })
        .id()
}

// ---- `--show-vehicle KIND[,COLOUR]` ----------------------------------------------------

#[derive(Resource, Clone, Copy)]
pub struct ShowSpec {
    kind: VehicleKind,
    colour: usize,
    /// The body alone, its wheels left out (`build_body`).
    bare: bool,
}

#[cfg(test)]
impl ShowSpec {
    /// Some vehicle, by itself.
    pub fn any() -> ShowSpec {
        let kind = VehicleKind::all().next().unwrap();
        ShowSpec { kind, colour: 0, bare: false }
    }
}

/// `KIND[,COLOUR]` with KIND a parked kind's name and COLOUR an index or a name of its colours (a third
/// field, `body`, is `install_show`'s).
pub fn parse_show(spec: &str) -> Result<(VehicleKind, usize), String> {
    let mut it = spec.split(',');
    let name = it.next().unwrap_or("");
    let kind = VehicleKind::parse(name).ok_or_else(|| {
        let known: Vec<&str> = VehicleKind::all().map(|k| k.name()).collect();
        format!("unknown vehicle '{name}' ({})", known.join(", "))
    })?;
    let colour = match it.next() {
        Some(c) => {
            let named = || kind.palette().iter().position(|(n, _)| *n == c.trim().replace('-', "_"));
            c.trim().parse().ok().or_else(named).ok_or_else(|| format!("unknown colour '{c}'"))?
        }
        None => 0,
    };
    Ok((kind, colour))
}

/// Place the vehicle 4 m to the right of the car's start, facing the same way, and in the
/// orbit camera turn round it instead of the car (close-up screenshots: `--orbit` then sets
/// the angles and distance about the shown vehicle, with the car alongside for scale).
/// `KIND,COLOUR,body` shows the body alone, without its wheels.
pub fn install_show(app: &mut App, spec: &str) {
    match parse_show(spec) {
        Ok((kind, colour)) => {
            let bare = spec.split(',').nth(2).map(str::trim) == Some("body");
            app.insert_resource(ShowSpec { kind, colour, bare })
                .add_systems(Startup, show_vehicle)
                .add_systems(Update, focus_on_shown.after(crate::Stage::Camera));
        }
        Err(e) => warn!("--show-vehicle: {e}"),
    }
}

/// The shown vehicle's root entity.
#[derive(Resource)]
struct ShownVehicle(Entity);

fn show_vehicle(
    spec: Res<ShowSpec>,
    mut sim: ResMut<crate::SimRes>,
    mut commands: Commands,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
) {
    let pose = sim.0.cars[0].car.chassis_pose();
    let p = pose.translation.vector;
    let f = pose.rotation * m7_physics::nalgebra::Vector3::x();
    let yaw = (-f.z).atan2(f.x);
    let (x, z) = (p.x + 4.0 * yaw.sin(), p.z + 4.0 * yaw.cos());
    let h = sim.0.terrain.height(x, z);
    let t = Transform::from_translation(crate::origin::to_render(x, h, z))
        .with_rotation(Quat::from_rotation_y(yaw as f32));
    let (c, m, mt) = (&mut commands, &mut *meshes, &mut *materials);
    let e = if spec.bare {
        spawn_mesh(c, m, mt, spec.kind, build_body(spec.kind, spec.colour), t)
    } else {
        spawn_vehicle(c, m, mt, spec.kind, spec.colour, t)
    };
    commands.insert_resource(ShownVehicle(e));
    let layout = &mut sim.0.layout;
    layout.obstacles.push(obstacle(spec.kind, [x, z], yaw));
    if layout.grid.is_some() {
        layout.grid = Some(ObstacleGrid::build(&layout.obstacles));
    }
}

/// Orbit cameras: keep the view the camera system chose round the car, moved so it looks at
/// the middle of the shown vehicle.
fn focus_on_shown(
    shown: Option<Res<ShownVehicle>>,
    sim: Res<crate::SimRes>,
    roots: Query<&Transform, Without<crate::camera::MainCamera>>,
    mut cams: Query<(&crate::camera::CamState, &mut Transform), With<crate::camera::MainCamera>>,
) {
    let Some(shown) = shown else { return };
    let Ok(v) = roots.get(shown.0) else { return };
    let car = crate::car_view::iso_to_transform(&sim.0.cars[0].car.chassis_pose()).translation
        + Vec3::Y * 0.5;
    let target = v.translation + Vec3::Y * 0.6;
    for (st, mut cam) in &mut cams {
        if st.mode == crate::camera::CamMode::Orbit {
            cam.translation += target - car;
        }
    }
}

// ---- Shared colours ------------------------------------------------------------------
/// Every parked vehicle's glass, drawn solid.
pub(crate) const GLASS: [f32; 4] = [0.10, 0.13, 0.17, 1.0];
const TYRE: [f32; 4] = [0.07, 0.07, 0.08, 1.0];
const DARK: [f32; 4] = [0.10, 0.10, 0.11, 1.0];
pub(crate) const CHROME: [f32; 4] = [0.88, 0.89, 0.92, 1.0];
const LAMP: [f32; 4] = [1.0, 0.98, 0.85, 1.0];
const AMBER: [f32; 4] = [1.0, 0.62, 0.12, 1.0];
const RED: [f32; 4] = [0.80, 0.08, 0.06, 1.0];
const PLATE: [f32; 4] = [0.90, 0.90, 0.86, 1.0];
const WHITE: [f32; 4] = [0.94, 0.93, 0.89, 1.0];

/// The shared colours by role, as `model_export` names their materials.
pub(crate) const ROLE_COLOURS: [(&str, [f32; 4]); 8] = [
    ("tyre", TYRE),
    ("dark", DARK),
    ("chrome", CHROME),
    ("lamp", LAMP),
    ("amber", AMBER),
    ("red", RED),
    ("plate", PLATE),
    ("white", WHITE),
];

#[cfg(test)]
pub(crate) fn shade(c: [f32; 4], k: f32) -> [f32; 4] {
    [c[0] * k, c[1] * k, c[2] * k, c[3]]
}

#[cfg(test)]
/// Smooth (area-weighted, welded by position) normals over the triangles in `range` of `b`:
/// each corner takes the mean of the faces round it that are within `crease_deg` of its
/// own face, so real creases stay sharp and the rest shades as one soft surface.
pub(crate) fn smooth_normals(b: &mut MeshBuilder, range: std::ops::Range<usize>, crease_deg: f32) {
    smooth_normals_grouped(b, range, crease_deg, &|_| Some(0));
}

#[cfg(test)]
/// [`smooth_normals`] with the triangles sorted into groups by their corners: a corner
/// takes only faces of its own group, and a triangle with no group (`None`) keeps its
/// flat normal and lends it to none (a lip under a panel that must shade clean to its
/// edge).
fn smooth_normals_grouped(
    b: &mut MeshBuilder,
    range: std::ops::Range<usize>,
    crease_deg: f32,
    group: &dyn Fn([Vec3; 3]) -> Option<u8>,
) {
    use std::collections::HashMap;
    let key = |p: [f32; 3]| {
        (
            (p[0] * 2e3).round() as i32,
            (p[1] * 2e3).round() as i32,
            (p[2] * 2e3).round() as i32,
        )
    };
    let tris: Vec<usize> = range.step_by(3).collect();
    let face: Vec<Vec3> = tris
        .iter()
        .map(|&t| {
            let [a, bb, c] = [b.pos[t], b.pos[t + 1], b.pos[t + 2]].map(Vec3::from);
            let n = (bb - a).cross(c - a);
            // Area-weighted, oriented as stored.
            if n.dot(Vec3::from(b.nor[t])) < 0.0 {
                -n
            } else {
                n
            }
        })
        .collect();
    let groups: Vec<Option<u8>> = tris
        .iter()
        .map(|&t| group([b.pos[t], b.pos[t + 1], b.pos[t + 2]].map(Vec3::from)))
        .collect();
    let mut at: HashMap<(i32, i32, i32), Vec<usize>> = HashMap::new();
    for (f, &t) in tris.iter().enumerate() {
        if groups[f].is_none() {
            continue;
        }
        for k in 0..3 {
            at.entry(key(b.pos[t + k])).or_default().push(f);
        }
    }
    let cos_max = crease_deg.to_radians().cos();
    for (f, &t) in tris.iter().enumerate() {
        if groups[f].is_none() {
            continue;
        }
        let own = face[f].normalize_or_zero();
        for k in 0..3 {
            let mut n = Vec3::ZERO;
            for &g in &at[&key(b.pos[t + k])] {
                if groups[g] == groups[f] && face[g].normalize_or_zero().dot(own) >= cos_max {
                    n += face[g];
                }
            }
            if let Some(n) = n.try_normalize() {
                b.nor[t + k] = n.into();
            }
        }
    }
}

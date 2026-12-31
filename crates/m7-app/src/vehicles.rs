//! The vehicles that stand parked: at the roadside, in the lot, and beside the car (`--show-vehicle`).
//!
//! A kind is a car's folder whose `car.ron` has a `parked:` part (`cars::game::Parked`: its size, how
//! often it is parked and beside which others, its colours). A folder without `physics` is parked and
//! nobody drives it. No kind is known here by its name.
//!
//! Local frame as the car's chassis: X forward, Y up, Z right, ground at Y = 0, origin in the middle
//! of the footprint; metres. Each vehicle is two meshes from its model file (`models`): the painted
//! body (wheels, lamps, bumpers included) and the dark glass (glossier material), so a parked vehicle
//! costs two draw calls.
//!
//! The tests also have bodies built in code (`in_code`): what the first models were, held by their
//! hashes, and what a test draws that reads no file.

use crate::car_files::ParkedFolder;
use crate::cars::CarKind;
use crate::layout::{Obstacle, ObstacleGrid, ObstacleKind, Shape};
use crate::meshes::MeshBuilder;
use bevy::prelude::*;

#[cfg(test)]
mod in_code;
#[cfg(test)]
pub use in_code::*;

/// One of the kinds read: its place among them (`car_files::parked`), the same for the whole run.
#[derive(Clone, Copy, PartialEq, Eq, Hash)]
pub struct VehicleKind(u16);

impl std::fmt::Debug for VehicleKind {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(self.name())
    }
}

impl VehicleKind {
    /// Every kind read at the start, those left out since among them.
    pub fn read() -> impl Iterator<Item = VehicleKind> + Clone {
        (0..crate::car_files::parked().len()).map(|i| VehicleKind(i as u16))
    }

    /// The kinds of this run, in their order (`cars::game::Parked::order`).
    pub fn all() -> impl Iterator<Item = VehicleKind> + Clone {
        VehicleKind::read().filter(|k| !k.folder().is_out())
    }

    /// Its place among the kinds read.
    pub fn index(self) -> usize {
        self.0.into()
    }

    /// The kind as read (`car_files`).
    pub fn folder(self) -> &'static ParkedFolder {
        &crate::car_files::parked()[self.index()]
    }

    /// The name of its folder.
    pub fn name(self) -> &'static str {
        &self.folder().key
    }

    /// The car that this kind is when driven: one model file serves both (`models`), unless the kind
    /// has its own.
    pub fn car(self) -> Option<CarKind> {
        let i = self.folder().car?;
        CarKind::all().find(|k| k.index() == i)
    }

    pub fn parse(s: &str) -> Option<VehicleKind> {
        VehicleKind::all().find(|k| k.name() == s.trim())
    }

    /// The colours it is painted in: its file's own, or the palette.
    pub fn palette(self) -> &'static [Colour] {
        own_or_palette(&self.folder().colours)
    }

    /// The paint (sRGB) of colour `colour`, which wraps.
    pub fn paint(self, colour: usize) -> [f32; 4] {
        let all = self.palette();
        all[colour % all.len()].1
    }

    /// How many numbers a parked one's colour is drawn from: of the palette, its first colours. (A
    /// kind with colours of its own draws from as many as the palette has, and `paint` wraps: which
    /// colours a file names then changes no other vehicle's draw, and its first ones come up a little more often.)
    pub fn colours(self) -> usize {
        self.folder().figures.colours.unwrap_or(PALETTE.len())
    }

    /// The kinds tried in turn where this one was drawn at the roadside: itself, then the shorter
    /// ones its file names. (One that is not in this run is passed over.)
    pub fn or_instead(self) -> Vec<VehicleKind> {
        let instead = self.folder().figures.roadside.iter().flat_map(|r| &r.instead);
        std::iter::once(self).chain(instead.filter_map(|key| VehicleKind::parse(key))).collect()
    }

    /// Overall size in the local frame [m]: length (X), height (Y), width (Z); bumpers and
    /// wheels included.
    pub fn dims(self) -> Vec3 {
        let s = spec(self);
        Vec3::new(s.length, s.height, s.width)
    }

    /// Front and rear axle positions along the length (local X, from the footprint's
    /// centre) and the track (the mean of front and rear) [m]: where the wheels touch the
    /// ground.
    pub fn axles(self) -> (f32, f32, f32) {
        let s = spec(self);
        let [xf, xr] = s.axle_x();
        (xf, xr, 0.5 * (s.track[0] + s.track[1]))
    }
}

/// The kinds parked at the roadside, in their order, and how often each is tried first.
pub fn at_the_roadside() -> Vec<(VehicleKind, f64)> {
    VehicleKind::all().filter_map(|k| Some((k, k.folder().figures.roadside.as_ref()?.share))).collect()
}

/// The kinds parked in the lot and how often each is, the most frequent first.
pub fn in_the_lot() -> Vec<(VehicleKind, f64)> {
    let mut kinds: Vec<_> = VehicleKind::all().filter_map(|k| Some((k, k.folder().figures.lot?))).collect();
    kinds.sort_by(|a, b| b.1.total_cmp(&a.1));
    kinds
}

/// The kind of `kinds` that `u` (from 0 to 1) draws, each as often as its share says. The shares are
/// of their sum, so a run with a kind more or a kind less still draws one of them every time. None:
/// there is no kind to draw.
pub fn drawn(kinds: &[(VehicleKind, f64)], u: f64) -> Option<VehicleKind> {
    let sum: f64 = kinds.iter().map(|(_, share)| share).sum();
    // (A sum that is one but for its rounding is one.)
    let u = if (sum - 1.0).abs() < 1e-9 { u } else { u * sum };
    let mut up_to = 0.0;
    let hit = kinds.iter().find(|(_, share)| {
        up_to += share;
        u < up_to
    });
    hit.or(kinds.last()).map(|(k, _)| *k)
}

/// A vehicle's period figures [m]: the mesh, the collider, the wheel contacts, the `low`
/// boxes and the kerbside slots all derive from these (and a drivable model can later).
/// Width is the body's without mirrors, height at the roof, unladen.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct VehicleSpec {
    pub length: f32,
    pub width: f32,
    pub height: f32,
    pub wheelbase: f32,
    /// Front and rear track (tyre centre to tyre centre).
    pub track: [f32; 2],
    pub tyre_diameter: f32,
    pub tyre_section: f32,
    /// Front and rear overhang (bumper to axle).
    pub overhang: [f32; 2],
    pub ground_clearance: f32,
}

impl VehicleSpec {
    /// Height of the wheel centres above the ground (the tyre's rolling radius unladen).
    pub fn axle_height(&self) -> f32 {
        0.5 * self.tyre_diameter
    }

    /// Front and rear axle positions along the length (local X from the footprint's
    /// centre).
    pub fn axle_x(&self) -> [f32; 2] {
        let xf = 0.5 * self.length - self.overhang[0];
        [xf, xf - self.wheelbase]
    }

    /// The wheel centres in the local frame: front left, front right, rear left, rear
    /// right (left is -Z).
    pub fn wheel_centres(&self) -> [Vec3; 4] {
        let [xf, xr] = self.axle_x();
        let (y, [tf, tr]) = (self.axle_height(), self.track);
        [
            Vec3::new(xf, y, -0.5 * tf),
            Vec3::new(xf, y, 0.5 * tf),
            Vec3::new(xr, y, -0.5 * tr),
            Vec3::new(xr, y, 0.5 * tr),
        ]
    }
}

/// The figures of a kind, from its file.
pub fn spec(kind: VehicleKind) -> VehicleSpec {
    kind.folder().figures.spec()
}

/// Period body colours (sRGB), selectable by index (wraps) or name. The first six
/// are the 1950s/60s pastels; a kind's file says how many of the first it is painted in.
pub const PALETTE: [(&str, [f32; 4]); 16] = [
    ("pastel_blue", [0.55, 0.70, 0.82, 1.0]),
    ("ivory", [0.93, 0.89, 0.76, 1.0]),
    ("red", [0.72, 0.13, 0.12, 1.0]),
    ("mint", [0.56, 0.78, 0.64, 1.0]),
    ("yellow", [0.95, 0.80, 0.35, 1.0]),
    ("sea_blue", [0.22, 0.42, 0.58, 1.0]),
    ("mustard", [0.78, 0.60, 0.16, 1.0]),
    ("bronze", [0.45, 0.30, 0.18, 1.0]),
    ("white", [0.90, 0.90, 0.88, 1.0]),
    ("dark_green", [0.13, 0.30, 0.20, 1.0]),
    ("orange", [0.88, 0.42, 0.10, 1.0]),
    ("leaf_green", [0.36, 0.62, 0.14, 1.0]),
    ("orange_red", [0.86, 0.26, 0.10, 1.0]),
    ("anthracite", [0.11, 0.11, 0.12, 1.0]),
    ("beige", [0.70, 0.64, 0.52, 1.0]),
    ("burgundy", [0.46, 0.09, 0.20, 1.0]),
];

/// A body colour: its name (`_` between its words) and its sRGB.
pub type Colour = (String, [f32; 4]);

/// `PALETTE`, as a car's own colours are held.
pub fn palette() -> &'static [Colour] {
    static ALL: std::sync::OnceLock<Vec<Colour>> = std::sync::OnceLock::new();
    ALL.get_or_init(|| PALETTE.map(|(n, c)| (n.to_string(), c)).to_vec())
}

/// The colours a car or a kind is painted in: its file's own (`cars::game::Game::own_colours`), or the palette.
pub fn own_or_palette(own: &'static [Colour]) -> &'static [Colour] {
    if own.is_empty() { palette() } else { own }
}

/// A palette index from a number or a colour name.
#[cfg(test)]
pub fn palette_index(s: &str) -> Option<usize> {
    let s = s.trim();
    s.parse::<usize>()
        .ok()
        .map(|i| i % PALETTE.len())
        .or_else(|| PALETTE.iter().position(|(n, _)| *n == s))
}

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

/// The parked vehicles' glass on `low`, drawn opaque in the body's mesh (`parking::append_low`):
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

/// The collider of a vehicle parked at world `c` = [x, z] with its nose at `yaw` (radians
/// about Y, 0 = +X), in the layout's terms: a parked-car obstacle, the box of its footprint.
pub fn obstacle(kind: VehicleKind, c: [f64; 2], yaw: f64) -> Obstacle {
    let d = kind.dims();
    Obstacle {
        shape: Shape::Turned {
            c,
            half: [0.5 * d.x as f64, 0.5 * d.z as f64],
            turn: yaw,
        },
        kind: ObstacleKind::ParkedCar,
    }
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

//! The car on screen: the body, its glass and its cabin on the chassis pose, wheels, cycle
//! wings and a rigid axle from `wheel_pose`, suspension rods from `links`, and the
//! strain-coloured frame from `deformed_nodes` / `tube_strain` (the roadster's spaceframe, the
//! others' unibody as its equivalent beam frame).
//!
//! Every car's body and cabin come from its model file (`Body::File`, `model_car`). In code are
//! what the physics shows (the rods, the frame, the contact shadow) and the city car's cloth
//! roof as it slides (`cloth_roof`).

use crate::camera::{CamState, MainCamera};
use crate::figure::LimbRule;
use crate::meshes::{unit_rod, MeshBuilder};
use crate::model_extras::LinkLook;
use crate::rewind::{ch, Pose, View};
use crate::sim::Sim;
use crate::sim_car::SimCar;
use crate::views::{Follows, ViewId};
use crate::SimRes;
use bevy::camera::visibility::RenderLayers;
use bevy::prelude::*;
use bevy::transform::TransformSystems;
use m7_physics::nalgebra::{Isometry3, Point3};
use m7_physics::TubeKind;

pub struct CarViewPlugin;

impl Plugin for CarViewPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<ViewSettings>()
            .insert_resource(DrawnAs::this_run())
            .add_systems(Startup, (spawn_car, spawn_blob))
            .add_systems(
                Update,
                (respawn_car, show_cars, update_car, update_arms, update_frame, update_cabin, update_dials, update_sunroof, apply_body_mode)
                    .chain()
                    .in_set(crate::Stage::View),
            )
            // (By where this frame's cameras are: a jump from the globe moves them last.)
            .add_systems(Update, hide_heads.after(crate::Stage::Camera).after(crate::globe_shot::fly))
            .add_systems(PostUpdate, place_blob.before(TransformSystems::Propagate));
    }
}

// ---------------------------------------------------------------------------------------
// The contact shadow

/// A soft dark patch on the ground under the car where the sun casts no shadows (`low`),
/// so the car does not float: the rectangle the four tyres stand on, laid in their plane,
/// opaque to `BLOB_DARK` inside and fading to nothing over `BLOB_FADE` of its size at the
/// edge.
#[derive(Component)]
struct ContactBlob;

/// Darkness at the patch's middle (opacity of black; a choice, by eye: about the shade
/// under a car in the sun on `high`).
const BLOB_DARK: f32 = 0.6;
/// The faded rim, as a share of the patch's half size (a choice).
const BLOB_FADE: f32 = 0.25;
/// How far the patch reaches past the tyres' centre lines: lengthwise about a tyre's
/// radius plus the overhangs' shade, crosswise half a tyre and a little (choices) [m].
const BLOB_PAST_AXLE: f32 = 0.8;
const BLOB_PAST_TRACK: f32 = 0.35;

fn blob_mesh() -> Mesh {
    use bevy::asset::RenderAssetUsages;
    use bevy::mesh::{Indices, PrimitiveTopology};
    // A unit square (x across, z along) in two rings: the inner one dark, the outer clear.
    let i = 0.5 * (1.0 - BLOB_FADE);
    let ring = |h: f32| [[-h, 0.0, -h], [h, 0.0, -h], [h, 0.0, h], [-h, 0.0, h]];
    let mut pos: Vec<[f32; 3]> = ring(i).to_vec();
    pos.extend(ring(0.5));
    let col: Vec<[f32; 4]> = (0..8)
        .map(|k| [0.0, 0.0, 0.0, if k < 4 { BLOB_DARK } else { 0.0 }])
        .collect();
    let mut idx: Vec<u32> = vec![0, 2, 1, 0, 3, 2];
    for k in 0..4u32 {
        let (a, b) = (k, (k + 1) % 4);
        idx.extend([a, b, b + 4, a, b + 4, a + 4]);
    }
    Mesh::new(
        PrimitiveTopology::TriangleList,
        RenderAssetUsages::default(),
    )
    .with_inserted_attribute(Mesh::ATTRIBUTE_POSITION, pos)
    .with_inserted_attribute(Mesh::ATTRIBUTE_NORMAL, vec![[0.0, 1.0, 0.0]; 8])
    .with_inserted_attribute(Mesh::ATTRIBUTE_COLOR, col)
    .with_inserted_indices(Indices::U32(idx))
}

fn spawn_blob(
    mut commands: Commands,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
) {
    commands.spawn((
        ContactBlob,
        Mesh3d(meshes.add(blob_mesh())),
        MeshMaterial3d(materials.add(StandardMaterial {
            base_color: Color::WHITE,
            unlit: true,
            alpha_mode: AlphaMode::Blend,
            cull_mode: None,
            depth_bias: 20.0,
            ..default()
        })),
        Transform::default(),
        Visibility::Hidden,
        // (the road view only: not on the minimap)
        bevy::camera::visibility::RenderLayers::layer(0),
        bevy::light::NotShadowCaster,
        bevy::light::NotShadowReceiver,
    ));
}

/// Lay the patch under the shown car's tyres (the drawn wheels, so a replay shows it too:
/// each wheel's centre less its tyre's unloaded radius, the tyre's few centimetres of
/// deflection ignored) when the sun casts no shadows.
#[allow(clippy::type_complexity)]
fn place_blob(
    sim: Res<SimRes>,
    suns: Query<&DirectionalLight, With<crate::views::SceneSun>>,
    // (the wheels have no parent: their `Transform` is this frame's place, the global one
    // is last frame's until propagation)
    wheels: Query<(&WheelVis, &CarVisual, &Transform), Without<ContactBlob>>,
    cars: Query<&SimCarOf>,
    mut blob: Query<(&mut Transform, &mut Visibility), With<ContactBlob>>,
) {
    let Ok((mut t, mut vis)) = blob.single_mut() else {
        return;
    };
    let shadows = suns.iter().any(|s| s.shadow_maps_enabled);
    let mut p = [None; 4];
    for (w, of, g) in &wheels {
        if w.0 < 4 && cars.contains(of.0) {
            let r = sim.0.cars[0].car.params().tyre(w.0 / 2).radius as f32;
            p[w.0] = Some(g.translation - Vec3::Y * r);
        }
    }
    let (false, [Some(fl), Some(fr), Some(rl), Some(rr)]) = (shadows, p) else {
        if *vis != Visibility::Hidden {
            *vis = Visibility::Hidden;
        }
        return;
    };
    let (front, rear) = ((fl + fr) * 0.5, (rl + rr) * 0.5);
    let up = (fr - rl).cross(fl - rr).normalize_or(Vec3::Y);
    let up = if up.y < 0.0 { -up } else { up };
    let fwd = (front - rear).reject_from(up).normalize_or(Vec3::Z);
    let back = -fwd;
    let right = up.cross(back);
    let length = (front - rear).length() + 2.0 * BLOB_PAST_AXLE;
    let width = 0.5 * ((fl - fr).length() + (rl - rr).length()) + 2.0 * BLOB_PAST_TRACK;
    *t = Transform {
        translation: (front + rear) * 0.5 + up * 0.02,
        rotation: Quat::from_mat3(&Mat3::from_cols(right, up, back)),
        scale: Vec3::new(width, 1.0, length),
    };
    if *vis != Visibility::Inherited {
        *vis = Visibility::Inherited;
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

/// How many times larger than it is the frame's deflection is drawn: fixed at 1, the frame
/// at its true size. The one place the view takes the factor from (`frame_mesh`).
pub const FRAME_FLEX: f64 = 1.0;

#[derive(Resource, Default)]
pub struct ViewSettings {
    pub body_mode: BodyMode,
}

/// The body of a drawn car, on its chassis; what is fixed to the body is its child.
#[derive(Component)]
pub struct CarRoot;
/// Every top-level entity of a drawn car (body root, wheels, wings, links), with the car's
/// root: hidden together for the fixed cameras of `--shots`.
#[derive(Component)]
pub struct CarVisual(pub Entity);

/// On a drawn car's root: where the car is and what its driver does, set by whoever has it
/// drawn before `update_car` puts every part there. The simulation's cars are set by
/// `show_cars`, a ghost by `ghost`.
#[derive(Component)]
pub struct Shown {
    pub view: crate::rewind::View,
    /// The steering wheel's turn from the middle to the lock [deg].
    pub lock_deg: f32,
    /// As it happens: the lever moves over (a replay's stands where it stood).
    pub live: bool,
}

impl Shown {
    /// How far the steering wheel is turned to the right [deg], past a full turn too.
    pub(crate) fn wheel_deg(&self) -> f32 {
        self.view.ch[ch::STEER].clamp(-1.0, 1.0) * self.lock_deg
    }
}

/// How a car is fitted as far as it shows: its paint (`cars::CarKind::paint`) and its tyres'
/// radius and width [m], where they are drawn as fitted (`cars::CarKind::tyre_drawn`).
#[derive(Component, Clone, Copy, PartialEq, Debug, Default)]
pub struct Look {
    pub paint: usize,
    pub tyre: Option<(f32, f32)>,
}

impl Look {
    pub fn of(car: &SimCar) -> Look {
        Look {
            paint: car.kind.paint(),
            tyre: car.kind.tyre_drawn(car.car.params()).map(|(r, w)| (r as f32, w as f32)),
        }
    }
}

/// On a drawn car's root: the simulation's car it is.
#[derive(Component)]
pub struct SimCarOf(pub usize);
#[derive(Component)]
pub(crate) struct BodyPart;
/// The head of the figure in the driver's seat, with what it wears (a car from its file,
/// `model_car`): not drawn in the view from its own eyes (`hide_heads`).
#[derive(Component)]
pub(crate) struct DriversHead;
#[derive(Component)]
pub(crate) struct WheelVis(pub(crate) usize);
#[derive(Component)]
pub(crate) struct CycleWing(pub(crate) usize);
/// A link of the suspension by its place among the physics', and its radius [m].
#[derive(Component)]
pub(crate) struct LinkRod(pub(crate) usize, pub(crate) f32);
/// A tube between two wheels' middles (a De Dion axle's), and its radius [m].
#[derive(Component)]
pub(crate) struct WheelTube {
    pub(crate) wheels: [usize; 2],
    pub(crate) r: f32,
}
#[derive(Component)]
pub(crate) struct FrameVis;
/// A rigid axle drawn between its wheels' centres: the front one (0) or the rear one (1).
#[derive(Component)]
pub(crate) struct AxleVis(pub(crate) usize);
/// A part tied between the body and a rigid axle, front (0) or rear (1) (`on`; a leaf spring's half, the propeller
/// shaft): a rod from `body` (chassis frame) to `axle` (the axle's frame), radius `r`.
#[derive(Component)]
pub(crate) struct TiedRod {
    pub(crate) body: Vec3,
    pub(crate) axle: Vec3,
    pub(crate) r: f32,
    pub(crate) on: usize,
}
/// The steering wheel: turns about its column (`axis`, through `centre`, chassis frame)
/// by the steering-wheel angle.
#[derive(Component)]
pub(crate) struct SteeringWheelVis {
    pub(crate) centre: Vec3,
    pub(crate) axis: Vec3,
    /// The wheel's frame at rest (its mesh's X along `axis`, +Y up the rim).
    pub(crate) base: Quat,
}

impl SteeringWheelVis {
    /// The wheel turned `deg` to the right. (That is clockwise as the driver sees it: negative
    /// about the column's axis, which points at the driver.)
    pub(crate) fn turned(&self, deg: f32) -> Transform {
        Transform::from_translation(self.centre)
            .with_rotation(Quat::from_axis_angle(self.axis, -deg.to_radians()) * self.base)
    }
}

/// A part of an arm whose hand holds the steering wheel (a car from its file, `model_car`): the
/// hand goes with its place on the rim as far as the figure's hands go, and holds there while
/// the wheel turns on (`update_arms`).
#[derive(Component, Clone, Copy)]
pub(crate) struct ArmVis {
    pub(crate) rule: LimbRule,
    /// Which of the arm's two parts this is, from the shoulder.
    pub(crate) part: usize,
    /// The shoulder's joint, which stays where it is (chassis frame).
    pub(crate) shoulder: Vec3,
    /// Where the hand holds, in the steering wheel's own frame.
    pub(crate) hand: Vec3,
    /// How far the hand goes round with the wheel, each way [deg]
    /// (`figure::Figure::hands_fixed_deg`: never less than nought).
    pub(crate) fixed_deg: f32,
}

/// What a dial shows (`DialNeedle`).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum DialSource {
    /// The road speed [km/h].
    Speed,
    /// The engine speed [rpm].
    Revs,
}

/// A dial's needle: it turns about `axis` (the dial's normal, towards the driver) through
/// `centre`, both in the chassis frame, to where its `scale` has the value of its `source`, in
/// the replay too (`update_dials`).
#[derive(Component)]
pub(crate) struct DialNeedle {
    pub(crate) centre: Vec3,
    pub(crate) axis: Vec3,
    /// The needle's frame pointing straight up the dial.
    pub(crate) base: Quat,
    pub(crate) scale: DialScale,
    pub(crate) source: DialSource,
}

/// A dial's scale: the values at its two ends and where the needle points there [deg],
/// clockwise from straight up as the driver sees it. A car's file gives it on the needle's node
/// (`model_extras::dial`).
#[derive(Clone, Copy, PartialEq, Debug)]
pub(crate) struct DialScale {
    pub(crate) values: [f32; 2],
    pub(crate) deg: [f32; 2],
}

impl DialScale {
    /// A scale from 0 at the lower left to `max` at the lower right, over 270 degrees: the
    /// cars' dials, for the tests.
    #[cfg(test)]
    pub(crate) const fn to(max: f32) -> DialScale {
        DialScale {
            values: [0.0, max],
            deg: [-135.0, 135.0],
        }
    }

    /// Where the needle points at `value`: the angle clockwise from straight up [rad] as the
    /// driver sees it, held at the scale's ends.
    pub(crate) fn angle(&self, value: f32) -> f32 {
        let ([low, high], [from, to]) = (self.values, self.deg);
        let k = if value.is_finite() && high > low {
            ((value - low) / (high - low)).clamp(0.0, 1.0)
        } else {
            0.0
        };
        (0.5 * (from + to) + (to - from) * (k - 0.5)).to_radians()
    }
}

/// A gear lever, or the 4x4 lever: leans about its `pivot` (chassis frame) into the place in its gate that
/// it is in, moving there over a moment (`lean`: forwards, to the right).
#[derive(Component)]
pub(crate) struct GearLeverVis {
    pub(crate) pivot: Vec3,
    /// The lever's frame in neutral.
    pub(crate) base: Quat,
    pub(crate) lean: Vec2,
    /// Where the gate puts it in a gear.
    pub(crate) gate: Gate,
    /// It is the 4x4 lever: its gate's places are the transfer case's (`transfer_lever::index`).
    pub(crate) transfer: bool,
}

/// Where a gear lever leans in each gear (forwards, to the right) [rad], from the car's file
/// (`model_extras::GATE` on its `gear_lever`): reverse first, then each gear. Gear 0 is neutral,
/// a negative one reverse; neutral is upright, and so is a gear the table does not have.
#[derive(Clone)]
pub(crate) struct Gate(pub(crate) Vec<(f32, f32)>);

impl Gate {
    pub(crate) fn at(&self, gear: i32) -> (f32, f32) {
        let leans = &self.0;
        match gear {
            0 => (0.0, 0.0),
            g if g < 0 => leans.first().copied().unwrap_or_default(),
            g => leans.get(g as usize).copied().unwrap_or_default(),
        }
    }
}

/// A shift light, lit from `rpm`: as far below the engine's limiter as its node in the car's
/// file says (`model_extras::LAMP_BELOW`).
#[derive(Component)]
pub(crate) struct ShiftLamp {
    pub(crate) rpm: f32,
}

/// Where a driver's eyes are, on the root of a car drawn from its file: its `camera_forward`,
/// which goes with the model as it stands on the chassis. (The camera takes it from here,
/// `camera::update_camera`.)
#[derive(Component, Clone, Copy)]
pub(crate) struct DriversEye {
    /// The car it was drawn for: a car just changed keeps the old one's root for a frame.
    pub(crate) car: crate::cars::CarKind,
    /// In the chassis frame.
    pub(crate) at: Vec3,
}

/// The city car's fabric roof as drawn: how far open it is (0 closed, 1 folded right
/// back; it follows the car's roof option, `cars::options::roof_open`, in
/// `SUNROOF_SECONDS`), and the cloth's two meshes: the closed roof's own, and the one
/// rebuilt while it moves and when open.
#[derive(Component)]
pub(crate) struct Sunroof {
    /// The car whose roof it is (its `cars::options::Role::Roof` option).
    pub(crate) car: crate::cars::CarKind,
    pub(crate) roof: crate::cloth_roof::ClothRoof,
    pub(crate) open: f32,
    pub(crate) closed: Handle<Mesh>,
    pub(crate) moving: Handle<Mesh>,
    pub(crate) lining: Handle<Mesh>,
}

/// A part that the roof's state shows or hides.
#[derive(Component, Clone, Copy, PartialEq, Debug)]
pub(crate) enum RoofPart {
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

    pub(crate) fn visibility(self, open: f32) -> Visibility {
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

/// On a drawn car's root: what it was drawn from.
#[derive(Component)]
pub(crate) struct CarAssets {
    pub(crate) body_mat: Handle<StandardMaterial>,
    pub(crate) glass_mat: Handle<StandardMaterial>,
    /// The materials of the other parts (the cabin's, the figures'), see-through with the body.
    pub(crate) cabin_mat: Vec<Handle<StandardMaterial>>,
    frame_mesh: Handle<Mesh>,
    nodes: Vec<Point3<f64>>,
    strain: Vec<f64>,
    applied_mode: Option<BodyMode>,
    /// The car drawn (`SimCar::car_gen`).
    pub(crate) car_gen: u32,
    /// How the glass material is tinted in each body mode (the model's own,
    /// `vehicles::GlassTint`).
    pub(crate) glass: crate::vehicles::GlassTint,
    /// The physics tick the frame mesh was last built at.
    frame_built: Option<u64>,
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

/// How the driven car is drawn: from which files, and in which paint.
#[derive(Resource, Clone, Copy, Default)]
pub(crate) struct DrawnAs {
    /// The cars that come from files (`--models`).
    pub(crate) files: Option<&'static crate::models::Registry>,
    /// Another paint (`vehicles::PALETTE`) than its option's, the option left alone.
    pub(crate) paint: Option<usize>,
}

impl DrawnAs {
    fn this_run() -> Self {
        DrawnAs {
            files: crate::models::in_use(),
            paint: None,
        }
    }

    fn look(&self, car: &SimCar) -> Look {
        let look = Look::of(car);
        Look {
            paint: self.paint.unwrap_or(look.paint),
            ..look
        }
    }
}

fn spawn_car(
    mut commands: Commands,
    sim: Res<SimRes>,
    drawn: Res<DrawnAs>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
) {
    draw_sim_car(&mut commands, &sim.0, 0, &drawn, &mut meshes, &mut materials);
}

/// The car drawn as the game draws it, just put down, in an app with no window and no
/// renderer, with the options of a tool run (as `main` starts one, no flag given), for the
/// tests. `drawn`: from which files, and in which paint. (Two frames: on the
/// first the body mode shows every part of the body, the shift lamps with them, and the next
/// puts those out.)
#[cfg(all(test, not(target_arch = "wasm32")))]
pub(crate) fn windowless_as(kind: crate::cars::CarKind, drawn: DrawnAs) -> App {
    let mut app = App::new();
    app.add_plugins((MinimalPlugins, bevy::asset::AssetPlugin::default()))
        .init_asset::<Mesh>()
        .init_asset::<StandardMaterial>()
        // (What the game's visibility plugin gives every mesh: the body modes act on it.)
        .register_required_components::<Mesh3d, Visibility>();
    app.init_resource::<ViewSettings>()
        .init_resource::<crate::telemetry::Rewind>()
        // (Sixty frames a second whatever the machine does: what eases is the same each run.)
        .insert_resource(bevy::time::TimeUpdateStrategy::ManualDuration(
            std::time::Duration::from_micros(16_667),
        ))
        .insert_resource(drawn)
        .add_systems(Startup, spawn_car)
        .add_systems(
            Update,
            (respawn_car, show_cars, update_car, update_arms, update_frame, update_cabin, update_dials, update_sunroof, apply_body_mode, hide_heads).chain(),
        );
    let values = crate::cars::options::all_from_args(&[], true, kind);
    for (k, v) in crate::cars::CarKind::all().zip(&values) {
        crate::cars::options::put_stored(k, v);
    }
    // (It stands: only the tests drive it, on the frozen figures.)
    let mut sim = Sim::with_settings(crate::controls::settings::Settings::fixture());
    crate::cars::options::start(&mut sim, kind, &values);
    app.insert_resource(SimRes(sim));
    app.update();
    app.update();
    app
}

/// On a drawn car's root, for the tests: the model's frame in the chassis frame.
#[cfg(test)]
#[derive(Component)]
pub(crate) struct OwnFrame(pub(crate) Vec3);

/// The model's frame in the chassis frame, of the one car drawn in `w`.
#[cfg(all(test, not(target_arch = "wasm32")))]
pub(crate) fn own_frame_of(w: &World) -> Vec3 {
    w.try_query::<&OwnFrame>()
        .and_then(|mut q| q.single(w).ok())
        .expect("one drawn car")
        .0
}

/// What the one car drawn in `w` was drawn from.
#[cfg(all(test, not(target_arch = "wasm32")))]
pub(crate) fn assets_of(w: &World) -> &CarAssets {
    w.try_query::<&CarAssets>()
        .and_then(|mut q| q.single(w).ok())
        .expect("one drawn car")
}

/// Draw car `i` of the simulation.
fn draw_sim_car(
    commands: &mut Commands,
    sim: &Sim,
    i: usize,
    drawn: &DrawnAs,
    meshes: &mut Assets<Mesh>,
    materials: &mut Assets<StandardMaterial>,
) {
    let car = &sim.cars[i];
    let root = spawn_kind(commands, car, drawn.look(car), drawn.files, meshes, materials);
    commands.entity(root).insert(SimCarOf(i));
}

/// Draw a car like `car` with this look, from its file among `files`: its root. (Without
/// `files`, in tests, from the game's own file.)
pub fn spawn_kind(
    commands: &mut Commands,
    car: &SimCar,
    look: Look,
    files: Option<&crate::models::Registry>,
    meshes: &mut Assets<Mesh>,
    materials: &mut Assets<StandardMaterial>,
) -> Entity {
    let root = commands.spawn_empty().id();
    let given = files.and_then(|f| f.car(car.kind));
    let file = given.unwrap_or_else(|| crate::models::own_car(car.kind));
    file.spawn(commands, root, car, look, meshes, materials);
    let shown = Shown {
        view: live_view(car),
        lock_deg: lock_deg(car),
        live: true,
    };
    commands.entity(root).insert((look, shown));
    root
}

/// The steering wheel's turn from the middle to the lock [deg]: half its turns lock to lock.
pub(crate) fn lock_deg(car: &SimCar) -> f32 {
    (car.kind.wheel_turn_deg(car.car.params()) * 0.5) as f32
}

/// A car of the simulation as it is now.
fn live_view(car: &SimCar) -> View {
    let pose = |iso: &Isometry3<f64>| {
        let t = iso_to_transform(iso);
        Pose { p: t.translation, q: t.rotation }
    };
    let c = &car.car;
    let (at, v, t) = (c.chassis_pose(), c.velocity(), c.telemetry());
    let mut ch = [0.0; crate::rewind::NCH];
    ch[ch::SPEED] = (t.speed * 3.6) as f32;
    ch[ch::GEAR] = c.gearbox().gear as f32;
    ch[ch::RPM] = t.rpm as f32;
    ch[ch::STEER] = car.controls.steer as f32;
    ch[ch::TRANSFER] = crate::transfer_lever::index(c.transfer_place()) as f32;
    let mut ends = Vec::new();
    c.links(&mut ends);
    View {
        chassis: pose(&at),
        world: at.translation.vector.into(),
        vel: Vec3::new(v.x as f32, v.y as f32, v.z as f32),
        wheels: std::array::from_fn(|i| pose(&c.wheel_pose(i))),
        links: std::array::from_fn(|k| {
            ends.get(k).map_or((Vec3::ZERO, Vec3::ZERO), |(a, b)| (wp3(a), wp3(b)))
        }),
        ch,
        sliding: false,
    }
}

/// The simulation's drawn cars: as recorded at the cursor while replaying, else as they are.
fn show_cars(
    sim: Res<SimRes>,
    rewind: Res<crate::telemetry::Rewind>,
    mut q: Query<(&SimCarOf, &mut Shown)>,
) {
    for (of, mut shown) in &mut q {
        let car = &sim.0.cars[of.0];
        let replay = rewind.shown_of(of.0);
        *shown = Shown {
            view: replay.cloned().unwrap_or_else(|| live_view(car)),
            lock_deg: lock_deg(car),
            live: replay.is_none(),
        };
    }
}

/// Another car chosen: the drawn one replaced.
fn respawn_car(
    mut commands: Commands,
    sim: Res<SimRes>,
    drawn_as: Res<DrawnAs>,
    drawn: Query<(Entity, &SimCarOf, &Look, &CarAssets)>,
    parts: Query<(Entity, &CarVisual)>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
) {
    for (root, of, look, assets) in &drawn {
        let car = &sim.0.cars[of.0];
        if assets.car_gen == car.car_gen && *look == drawn_as.look(car) {
            continue;
        }
        despawn(&mut commands, root, &parts);
        draw_sim_car(&mut commands, &sim.0, of.0, &drawn_as, &mut meshes, &mut materials);
    }
}

/// Take away the drawn car of `root`, every part of it.
pub fn despawn(commands: &mut Commands, root: Entity, parts: &Query<(Entity, &CarVisual)>) {
    for (e, _) in parts.iter().filter(|(_, of)| of.0 == root) {
        commands.entity(e).despawn();
    }
}

/// The radius of a link that its car's file gives no look of its own [m].
const LINK_RADIUS: f32 = 0.014;

/// What the drawn car's links and its `CarAssets` take from its body
/// (`model_car::DrivenCar::spawn`).
pub(crate) struct DrawnBody<'a> {
    /// The model's frame in the chassis frame.
    pub(crate) offset: Vec3,
    pub(crate) glass_tint: crate::vehicles::GlassTint,
    /// What its file says (`model_extras`).
    pub(crate) tied: &'a [(Vec3, Vec3, f32, usize)],
    pub(crate) hidden_links: &'a [usize],
    pub(crate) looks: &'a [LinkLook],
    pub(crate) body_mat: Handle<StandardMaterial>,
    pub(crate) glass_mat: Handle<StandardMaterial>,
    pub(crate) cabin_mats: Vec<Handle<StandardMaterial>>,
}

/// The rods tied to a rigid axle and the suspension links, and the drawn car's `CarAssets`.
pub(crate) fn spawn_links(
    commands: &mut Commands,
    root: Entity,
    sim_car: &SimCar,
    meshes: &mut Assets<Mesh>,
    materials: &mut Assets<StandardMaterial>,
    body: DrawnBody,
) {
    let DrawnBody { offset, glass_tint, tied, hidden_links, looks, body_mat, glass_mat, cabin_mats } = body;
    let car = &sim_car.car;
    // Suspension links (struts, arms, tie rods, leaves), all alike but for those that the file gives
    // a look of their own.
    let rod = meshes.add(unit_rod(6));
    let link_mat = materials.add(StandardMaterial {
        base_color: Color::srgb(0.10, 0.10, 0.11),
        perceptual_roughness: 0.5,
        ..default()
    });
    for &(body, axle, r, on) in tied {
        commands.spawn((
            CarVisual(root),
            TiedRod {
                body: body + offset,
                axle,
                r,
                on,
            },
            Mesh3d(rod.clone()),
            MeshMaterial3d(link_mat.clone()),
            Transform::default(),
        ));
    }
    let mut links = Vec::new();
    car.links(&mut links);
    let mut own: Vec<Option<(f32, Handle<StandardMaterial>)>> = vec![None; links.len()];
    for look in looks {
        let [r, g, b] = look.colour;
        let mat = materials.add(StandardMaterial {
            base_color: Color::srgb(r, g, b),
            metallic: look.metallic,
            perceptual_roughness: look.roughness,
            ..default()
        });
        if let Some(wheels) = look.wheels() {
            commands.spawn((
                CarVisual(root),
                WheelTube { wheels, r: look.radius },
                Mesh3d(rod.clone()),
                MeshMaterial3d(mat.clone()),
                Transform::default(),
            ));
        }
        for &k in &look.links {
            if let Some(own) = own.get_mut(k) {
                *own = Some((look.radius, mat.clone()));
            }
        }
    }
    for (k, own) in own.into_iter().enumerate().filter(|(k, _)| !hidden_links.contains(k)) {
        let (r, mat) = own.unwrap_or_else(|| (LINK_RADIUS, link_mat.clone()));
        commands.spawn((
            CarVisual(root),
            LinkRod(k, r),
            Mesh3d(rod.clone()),
            MeshMaterial3d(mat),
            Transform::default(),
        ));
    }
    commands.entity(root).insert(CarAssets {
        body_mat,
        glass_mat,
        cabin_mat: cabin_mats,
        frame_mesh: Handle::default(),
        nodes: Vec::new(),
        strain: Vec::new(),
        applied_mode: None,
        car_gen: sim_car.car_gen,
        glass: glass_tint,
        frame_built: None,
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
    car: &m7_physics::Car,
    nodes: &mut Vec<Point3<f64>>,
    strain: &mut Vec<f64>,
) -> Mesh {
    car.deformed_nodes(FRAME_FLEX, nodes);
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

/// A rigid axle's place between its wheels, the front's (0) or the rear's (1): the beam on the two wheel centres, its
/// forward axis square to it in the plane of the chassis' forward and the beam.
fn axle_place(v: &View, end: usize) -> Transform {
    let (a, b) = (v.wheels[2 * end].p, v.wheels[2 * end + 1].p);
    let across = (b - a).normalize_or(v.chassis.q * Vec3::Z);
    let fwd0 = v.chassis.q * Vec3::X;
    let fwd = (fwd0 - across * fwd0.dot(across)).normalize_or(fwd0);
    let up = across.cross(fwd);
    Transform {
        translation: 0.5 * (a + b),
        rotation: Quat::from_mat3(&Mat3::from_cols(fwd, up, across)),
        scale: Vec3::ONE,
    }
}

/// Every part of every drawn car where its car is shown (`Shown`).
#[allow(clippy::type_complexity)]
fn update_car(
    cars: Query<&Shown, With<CarAssets>>,
    mut parts: Query<
        (
            &CarVisual,
            &mut Transform,
            Has<CarRoot>,
            Option<&WheelVis>,
            Option<&CycleWing>,
            Option<&LinkRod>,
            Option<&WheelTube>,
            Option<&AxleVis>,
            Option<&TiedRod>,
        ),
        Without<SteeringWheelVis>,
    >,
    mut steering: Query<(&SteeringWheelVis, &ChildOf, &mut Transform)>,
) {
    let at = |p: &Pose| Transform::from_translation(p.p).with_rotation(p.q);
    for (of, mut t, root, wheel, wing, link, tube, axle, tied) in &mut parts {
        let Ok(Shown { view: v, .. }) = cars.get(of.0) else {
            continue;
        };
        if root {
            *t = at(&v.chassis);
        } else if let Some(w) = wheel {
            *t = at(&v.wheels[w.0]);
        } else if let Some(w) = wing {
            let wt = &v.wheels[w.0];
            let axle = (wt.q * Vec3::Z).normalize();
            let fwd = (v.chassis.q * Vec3::Y).cross(axle).normalize();
            let up = axle.cross(fwd).normalize();
            *t = Transform::from_translation(wt.p)
                .with_rotation(Quat::from_mat3(&Mat3::from_cols(fwd, up, axle)));
        } else if let Some((l, (a, b))) = link.and_then(|l| Some((l, *v.links.get(l.0)?))) {
            *t = rod_transform(a, b, l.1);
        } else if let Some(tube) = tube {
            let [a, b] = tube.wheels.map(|w| v.wheels[w].p);
            *t = rod_transform(a, b, tube.r);
        } else if let Some(axle) = axle {
            *t = axle_place(v, axle.0);
        } else if let Some(r) = tied {
            *t = rod_transform(
                at(&v.chassis).transform_point(r.body),
                axle_place(v, r.on).transform_point(r.axle),
                r.r,
            );
        }
    }
    for (sw, of, mut t) in &mut steering {
        let Ok(shown) = cars.get(of.parent()) else {
            continue;
        };
        *t = sw.turned(shown.wheel_deg());
    }
}

/// The driver's arms on the steering wheel: each hand goes round with the place it holds for the
/// first degrees each way (`ArmVis::fixed_deg`) and stays there beyond, the rim sliding through
/// it. (By the wheel's turn as `update_car` has it, from what is shown: in a replay and on a ghost
/// as in the car. A wheel's drawn turn would not say which time round it is.)
fn update_arms(
    cars: Query<&Shown>,
    wheels: Query<(&ChildOf, &SteeringWheelVis)>,
    mut arms: Query<(&ArmVis, &ChildOf, &mut Transform)>,
) {
    for (arm, of, mut t) in &mut arms {
        let wheel = wheels.iter().find(|(w, _)| w.parent() == of.parent());
        let (Some((_, wheel)), Ok(shown)) = (wheel, cars.get(of.parent())) else {
            continue;
        };
        let deg = shown.wheel_deg().clamp(-arm.fixed_deg, arm.fixed_deg);
        let hand = wheel.turned(deg).transform_point(arm.hand);
        t.set_if_neq(arm.rule.posed(arm.shoulder, hand).0[arm.part]);
    }
}

/// The strain-coloured frame of the simulation's cars, rebuilt only when shown. (While
/// replaying it keeps the paused live shape: the strain is not recorded.)
fn update_frame(
    sim: Res<SimRes>,
    settings: Res<ViewSettings>,
    mut cars: Query<(&SimCarOf, &Shown, &mut CarAssets)>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut frames: Query<(&ChildOf, &mut Mesh3d, &mut Visibility), With<FrameVis>>,
) {
    let show_frame = settings.body_mode != BodyMode::Solid;
    for (of, mut mesh3d, mut vis) in &mut frames {
        let Ok((car, shown, mut assets)) = cars.get_mut(of.parent()) else {
            continue;
        };
        *vis = if show_frame {
            Visibility::Inherited
        } else {
            Visibility::Hidden
        };
        let ticks = sim.0.ticks;
        let stale = match assets.frame_built {
            None => true,
            Some(t) => ticks < t || ticks - t >= FRAME_REBUILD_TICKS,
        };
        if show_frame && ((shown.live && stale) || assets.frame_mesh == Handle::default()) {
            assets.frame_built = Some(ticks);
            let CarAssets { nodes, strain, .. } = &mut *assets;
            let m = frame_mesh(&sim.0.cars[car.0].car, nodes, strain);
            if assets.frame_mesh == Handle::default() {
                assets.frame_mesh = meshes.add(m);
                mesh3d.0 = assets.frame_mesh.clone();
            } else if let Some(mut existing) = meshes.get_mut(&assets.frame_mesh) {
                *existing = m;
            }
        }
    }
}

/// The gear lever where the gearbox is, the 4x4 lever where the transfer case is, and the shift lamps by the engine speed (the replay:
/// the recorded ones).
fn update_cabin(
    time: Res<Time>,
    cars: Query<&Shown>,
    mut q_lever: Query<(&mut GearLeverVis, &ChildOf, &mut Transform)>,
    mut q_lamps: Query<(&ShiftLamp, &ChildOf, &mut Visibility)>,
) {
    let of = |c: &ChildOf| cars.get(c.parent()).ok();
    for (l, c, mut v) in &mut q_lamps {
        let lit = of(c).is_some_and(|car| car.view.ch[ch::RPM] >= l.rpm);
        v.set_if_neq(if lit { Visibility::Inherited } else { Visibility::Hidden });
    }
    let k = 1.0 - (-time.delta_secs().min(0.1) * 14.0).exp();
    for (mut l, c, mut t) in &mut q_lever {
        let Some(car) = of(c) else {
            continue;
        };
        let (fore, side) = if l.transfer {
            let place = car.view.ch[ch::TRANSFER].round().max(0.0) as usize;
            l.gate.0.get(place).copied().unwrap_or_default()
        } else {
            l.gate.at(car.view.ch[ch::GEAR].round() as i32)
        };
        let want = Vec2::new(fore, side);
        l.lean = if car.live { l.lean + (want - l.lean) * k } else { want };
        // (Forwards: about Z the other way from leaning back; to the right: about X.)
        let lean = Quat::from_rotation_x(l.lean.y) * Quat::from_rotation_z(-l.lean.x);
        *t = Transform::from_translation(l.pivot).with_rotation(lean * l.base);
    }
}

/// The dials' needles (`DialNeedle`) on the road speed and the engine speed (the replay:
/// the recorded ones).
fn update_dials(
    cars: Query<&Shown>,
    mut q_needle: Query<(&DialNeedle, &ChildOf, &mut Transform)>,
) {
    for (n, c, mut t) in &mut q_needle {
        if let Ok(car) = cars.get(c.parent()) {
            let ch = &car.view.ch;
            let v = if n.source == DialSource::Speed { ch[ch::SPEED].abs() } else { ch[ch::RPM] };
            *t = dial_transform(n, v);
        }
    }
}

/// A dial's needle at `value`: clockwise as the driver sees it (negative about the dial's
/// normal, which points at the driver).
fn dial_transform(n: &DialNeedle, value: f32) -> Transform {
    let ang = n.scale.angle(value);
    Transform::from_translation(n.centre).with_rotation(Quat::from_axis_angle(n.axis, -ang) * n.base)
}

/// The city car's fabric roof follows its roof option (`cars::options::roof_open`): the
/// cloth slides back into its folds (or forward again) in `SUNROOF_SECONDS`, its mesh
/// rebuilt as it goes; the lining over the opening goes with it, and the cabin is the open
/// roof's as soon as the cloth leaves the screen's top.
fn update_sunroof(
    time: Res<Time>,
    mut meshes: ResMut<Assets<Mesh>>,
    cars: Query<(), With<SimCarOf>>,
    mut q_roof: Query<(&mut Sunroof, &Children, &ChildOf)>,
    mut q_parts: Query<(&RoofPart, &mut Visibility, &mut Mesh3d)>,
) {
    // (A ghost's roof stays as it was drawn: the option is the driver's car's.)
    for (mut roof, children, of) in &mut q_roof {
        if !cars.contains(of.parent()) {
            continue;
        }
        let want = if crate::cars::options::roof_open(roof.car).unwrap_or(false) {
            1.0
        } else {
            0.0
        };
        if roof.open == want {
            continue;
        }
        let step = time.delta_secs().min(0.1) / SUNROOF_SECONDS;
        roof.open = if want > roof.open { (roof.open + step).min(1.0) } else { (roof.open - step).max(0.0) };
        let open = roof.open;
        if open > 0.0 {
            let at = sunroof_eased(open);
            for (h, m) in [
                (&roof.moving, roof.roof.moving(at)),
                (&roof.lining, roof.roof.underside(at)),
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

/// A driver's head is not drawn in a view from that driver's own eyes, and is in every other:
/// another player's, the minimap, the cameras outside. (By the views' layers: the body modes
/// have the parts' visibility. It keeps its shadow, `views::SHADOW_LAYER`.) A ghost's is
/// always drawn: no view sits in it.
fn hide_heads(
    views: Query<(&ViewId, &Follows, &CamState), With<MainCamera>>,
    cars: Query<&SimCarOf>,
    mut heads: Query<(&ChildOf, &mut RenderLayers), With<DriversHead>>,
) {
    // (What nearly every head has, made once.)
    let everyone = crate::views::world_layers();
    for (of, mut layers) in &mut heads {
        let car = cars.get(of.parent()).ok().map(|c| c.0);
        let inside = |f: &Follows, st: &CamState| Some(f.car) == car && st.from_the_seat();
        let want = if views.iter().any(|(_, f, st)| inside(f, st)) {
            let outside = views.iter().filter(|(_, f, st)| !inside(f, st));
            crate::views::layers_of(outside.map(|(id, ..)| *id))
        } else {
            everyone.clone()
        };
        layers.set_if_neq(want);
    }
}

fn apply_body_mode(
    settings: Res<ViewSettings>,
    mut cars: Query<(Entity, &mut CarAssets), With<SimCarOf>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
    mut q_body: Query<(Option<&ChildOf>, Option<&CarVisual>, &mut Visibility), With<BodyPart>>,
) {
    for (root, mut assets) in &mut cars {
        if assets.applied_mode == Some(settings.body_mode) {
            continue;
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
            g.base_color = assets.glass.colour(mode);
        }
        for (child, top, mut v) in &mut q_body {
            if child.map(|c| c.parent()).or(top.map(|t| t.0)) == Some(root) {
                *v = if mode == BodyMode::FrameOnly {
                    Visibility::Hidden
                } else {
                    Visibility::Inherited
                };
            }
        }
    }
}

#[cfg(all(test, not(target_arch = "wasm32")))]
mod drawn_tests;

#[cfg(test)]
mod tests {
    use super::*;

    /// A needle given a value that is no number stands at its scale's start, and so does one
    /// given less than that; the speedometer shows the speed without its sign, so reversing is
    /// read off it as going ahead is.
    #[test]
    fn a_needle_without_a_number_and_in_reverse() {
        let scale = DialScale::to(120.0);
        for v in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY, -30.0] {
            assert_eq!(scale.angle(v), scale.angle(0.0), "{v}");
        }
        assert_eq!(scale.angle(200.0), scale.angle(120.0));

        let _lock = crate::cars::SUNROOF_TEST_LOCK
            .lock()
            .unwrap_or_else(|e| e.into_inner());
        let mut app = windowless_as(crate::cars::CarKind::Piera, DrawnAs::default());
        // (As a ghost is: what is put in `Shown` stays there.)
        let w = app.world_mut();
        let mut q = w.query_filtered::<Entity, With<CarRoot>>();
        let root = q.single(w).unwrap();
        w.entity_mut(root).remove::<SimCarOf>();
        for (speed, reads) in [(60.0, 60.0), (-60.0, 60.0), (f32::NAN, 0.0)] {
            let w = app.world_mut();
            let mut q = w.query::<&mut Shown>();
            q.single_mut(w).unwrap().view.ch[ch::SPEED] = speed;
            app.update();
            let w = app.world_mut();
            let mut q = w.query::<(&DialNeedle, &Transform)>();
            let (n, at) = q.single(w).unwrap();
            assert_eq!(n.source, DialSource::Speed);
            assert_eq!(*at, dial_transform(n, reads), "{speed} km/h");
        }
    }

    /// Looking back from the driver's seat (`camera::cockpit_seat`, turned half way and
    /// all the way), no cabin is see-through. The shells are one-sided, so from inside a
    /// painted panel of the body is not drawn: wherever the picture's ray has crossed
    /// every panel in its way from behind before it meets anything that is drawn (a face
    /// of the cabin or of the body seen from its front, a pane from either side), or
    /// meets nothing drawn at all, the outside shows through the metal. (A housing of the
    /// body's that stands a little into the cabin in front of a lining is crossed from
    /// behind too, and is no hole.) Every ray of a 1600 x 900 picture's 10 pixel grid, for
    /// il Camoscio, la Peperina, la Paciosa and la Piera under her closed roof, measured on
    /// their files (the roadster is its frame and panels; the bus's cabin has its own test in every
    /// direction, the turned eye among its eyes).
    #[test]
    fn looking_back_no_cabin_is_see_through() {
        use crate::cars::CarKind;
        // The distance along the ray to a triangle, and whether its front is seen.
        let ray_hit = |o: Vec3, d: Vec3, t: &[Vec3; 3]| -> Option<(f32, bool)> {
            let (e1, e2) = (t[1] - t[0], t[2] - t[0]);
            let p = d.cross(e2);
            let det = e1.dot(p);
            if det.abs() < 1e-12 {
                return None;
            }
            let s = o - t[0];
            let u = s.dot(p) / det;
            let q = s.cross(e1);
            let v = d.dot(q) / det;
            if u < 0.0 || v < 0.0 || u + v > 1.0 {
                return None;
            }
            let dist = e2.dot(q) / det;
            (dist > 1e-4).then_some((dist, e1.cross(e2).dot(d) < 0.0))
        };
        // The body, the glass and the cabin, by the names of the file's nodes, and the eyes; and
        // the metal that hides the outside: the body (a closed cloth roof with it) without its
        // bright trims, which stand outside the glass on its edges (a window's frame is lifted
        // off the shell with its glass, and the eye sees past its inner half as it does through
        // the glass).
        let filed = |kind: CarKind| {
            let s = crate::glb::read(crate::model_files::car(kind));
            let eye = s.nodes.iter().find(|n| n.name == "camera_forward").unwrap();
            let eye = Vec3::from(crate::glb::axes::vector_back(eye.translation));
            let of = |which: &dyn Fn(&str) -> bool| crate::glb::faces(&s, which);
            let all = |v: Vec<(usize, [Vec3; 3])>| v.into_iter().map(|(_, t)| t).collect::<Vec<_>>();
            let body = of(&|n| {
                let cloth = n == "roof_fabric";
                n.starts_with("body") || cloth || crate::model_contract::attachment(n)
            });
            let bright = |m: usize| s.materials[m].name.starts_with("chrome");
            let metal = body.iter().filter(|(m, _)| !bright(*m)).map(|(_, t)| *t).collect();
            let glass = all(of(&|n| n.starts_with("glass")));
            let cab = all(of(&|n| n.starts_with("cabin") && !n.starts_with("cabin_open")));
            (kind, [all(body), metal, glass, cab], eye)
        };
        // (the car, its body, its metal, its glass and its cabin, the eyes in the model's frame)
        let cars = [CarKind::Camoscio, CarKind::Peperina, CarKind::Paciosa, CarKind::Piera];
        // A lining may lie a little beyond the skin it lines (the 4x4's trims lean out
        // to the glass): within 5 cm it lines it.
        const LINED: f32 = 0.05;
        let mut worst: Vec<(CarKind, f32, usize)> = Vec::new();
        for (kind, [body, metal, glass, cab], eye) in cars.map(filed) {
            let cc = crate::cars::CarCamera {
                eye: eye.to_array(),
                ..kind.camera()
            };
            for e in [0.5, 1.0] {
                let (o, look) = crate::camera::cockpit_seat(&cc, e);
                let tan = 37.5f32.to_radians().tan();
                let mut open = Vec::new();
                for py in (5..900).step_by(10) {
                    for px in (5..1600).step_by(10) {
                        let (x, y) = (px as f32 / 450.0 - 16.0 / 9.0, 1.0 - py as f32 / 450.0);
                        let d = (look * Vec3::new(x * tan, y * tan, -1.0)).normalize();
                        let near = |m: &[[Vec3; 3]], fronts: Option<bool>| {
                            m.iter()
                                .filter_map(|t| ray_hit(o, d, t))
                                .filter(|h| fronts.is_none_or(|f| h.1 == f))
                                .map(|h| h.0)
                                .min_by(f32::total_cmp)
                                .unwrap_or(f32::MAX)
                        };
                        let drawn = near(&cab, Some(true))
                            .min(near(&body, Some(true)))
                            .min(near(&glass, None));
                        let skin = near(&metal, Some(false));
                        let last = metal
                            .iter()
                            .filter_map(|t| ray_hit(o, d, t))
                            .filter(|h| !h.1)
                            .map(|h| h.0)
                            .fold(0.0, f32::max);
                        if skin + LINED < drawn && last < drawn {
                            open.push((px, py, o + d * skin));
                        }
                    }
                }
                println!("{kind:?} turned {e}: see-through at {} of 14400", open.len());
                // (Where on the body, in 0.1 m cells: how many rays, and one pixel of them.)
                let mut cells = std::collections::BTreeMap::new();
                for (px, py, at) in &open {
                    let cell = [at.x, at.y, at.z].map(|v| (v * 10.0).round() as i32);
                    let c = cells.entry(cell).or_insert((0, (*px, *py)));
                    c.0 += 1;
                }
                for ([x, y, z], (n, (px, py))) in cells {
                    let at = [x, y, z].map(|v| v as f32 / 10.0);
                    println!("  {n:4} rays at {at:?}, as at pixel {px},{py}");
                }
                worst.push((kind, e, open.len()));
            }
        }
        // (Closed all the way round: 2 rays of 14,400 are room for a ray along an edge. A lining
        // that comes apart shows as hundreds.)
        for (kind, e, n) in worst {
            assert!(n <= 2, "{kind:?} turned {e}: {n} rays see through");
        }
    }

    /// The contact patch is dark in the middle and clear at its rim, a unit square to be
    /// scaled to the car, facing up, every triangle of it.
    #[test]
    fn contact_patch_fades_to_its_rim() {
        use bevy::mesh::VertexAttributeValues as V;
        let m = blob_mesh();
        let Some(V::Float32x3(pos)) = m.attribute(Mesh::ATTRIBUTE_POSITION) else {
            panic!()
        };
        let Some(V::Float32x4(col)) = m.attribute(Mesh::ATTRIBUTE_COLOR) else {
            panic!()
        };
        for (p, c) in pos.iter().zip(col) {
            let rim = p[0].abs().max(p[2].abs());
            assert_eq!(p[1], 0.0);
            assert!(rim <= 0.5);
            assert_eq!(c[3], if rim == 0.5 { 0.0 } else { BLOB_DARK });
        }
        let Some(bevy::mesh::Indices::U32(idx)) = m.indices() else {
            panic!()
        };
        assert_eq!(idx.len(), 3 * 10);
        for t in idx.chunks(3) {
            let [a, b, c] = [0, 1, 2].map(|k| Vec3::from(pos[t[k] as usize]));
            assert!((b - a).cross(c - a).y > 0.0, "a triangle faces down: {t:?}");
        }
    }
    use crate::cars::CarKind;
    use crate::controls::shaping::RawInput;

    /// A headless app with the car view's systems (no window, no renderer).
    fn app(kind: CarKind) -> App {
        let mut app = App::new();
        app.add_plugins((MinimalPlugins, bevy::asset::AssetPlugin::default()))
            .init_asset::<Mesh>()
            .init_asset::<StandardMaterial>()
            .init_resource::<ViewSettings>()
            .init_resource::<DrawnAs>()
            .init_resource::<crate::telemetry::Rewind>()
            .add_systems(Startup, spawn_car)
            .add_systems(Update, (respawn_car, show_cars, update_car, update_arms, update_frame, update_cabin, update_dials, update_sunroof, apply_body_mode).chain());
        let mut sim = Sim::new();
        sim.set_car(0, kind);
        app.insert_resource(SimRes(sim));
        app.update();
        app
    }

    fn close(a: &Transform, b: &Transform) -> bool {
        (a.translation - b.translation).length() < 1e-4 && a.rotation.angle_between(b.rotation) < 1e-3
    }

    /// The hatchback 4x4, drawn from its file, driven off screen (accelerate, steer, brake, with
    /// the 4x4 lever in for a while): no physics faults, and every frame its wheels are drawn where the
    /// physics puts them, its rigid axle on the two rear wheel centres, its body on the
    /// chassis.
    #[test]
    fn camoscio_drawn_where_physics_says() {
        let mut app = app(CarKind::Camoscio);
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
        let w = app.world_mut();
        assert_eq!(w.query::<&DialNeedle>().iter(w).count(), 1);
        assert_eq!(w.query::<&GearLeverVis>().iter(w).count(), 1);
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
                    sim.0.cars[0].toggle_transfer();
                }
                if frame == 240 {
                    sim.0.cars[0].toggle_transfer();
                }
                if frame % 50 == 0
                    && sim.0.cars[0].car.telemetry().gear == 1
                    && sim.0.cars[0].car.telemetry().rpm > 4500.0
                {
                    sim.0.cars[0].queue_shift(true);
                }
                for _ in 0..17 {
                    sim.0.tick(&raw);
                }
            }
            app.update();
            let w = app.world_mut();
            let sim = &w.resource::<SimRes>().0;
            assert_eq!(sim.cars[0].faults, 0, "{:?}", sim.cars[0].fault_message());
            assert!(sim.cars[0].car_is_finite());
            let want: [Transform; 4] =
                std::array::from_fn(|i| iso_to_transform(&sim.cars[0].car.wheel_pose(i)));
            let chassis = iso_to_transform(&sim.cars[0].car.chassis_pose());
            // Front left wheel's heading against the chassis' (steer).
            let yaw = |q: Quat| {
                let f = q * Vec3::X;
                f.z.atan2(f.x) as f64
            };
            max_steer = max_steer.max((yaw(want[0].rotation) - yaw(chassis.rotation)).abs());
            moved = sim.cars[0].car.telemetry().speed.max(moved);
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
        app.world_mut()
            .resource_mut::<SimRes>()
            .0
            .set_car(0, CarKind::Scheggia);
        app.update();
        app.update();
        assert_eq!(count(&mut app), (4, 0, 2, 0, 1));
    }

    /// The open 4x4: both rigid axles are drawn on their own two wheels' centres and the leaves and shafts tied to each
    /// follow it, with the body leaning over them, and her short lever stands where the transfer case is.
    #[test]
    fn gipippa_drawn_where_physics_says() {
        use m7_physics::TransferPlace::{High2, High4, Low4};
        let mut app = app(CarKind::Gipippa);
        let w = app.world_mut();
        let mut ends: Vec<usize> = w.query::<&AxleVis>().iter(w).map(|a| a.0).collect();
        ends.sort();
        assert_eq!(ends, [0, 1]);
        // (Two leaves in two halves each and a shaft, on each axle.)
        let on: Vec<usize> = w.query::<&TiedRod>().iter(w).map(|r| r.on).collect();
        assert_eq!([0, 1].map(|a| on.iter().filter(|x| **x == a).count()), [5, 5]);
        let lever = |app: &mut App, place| {
            crate::transfer_lever::ask(&mut app.world_mut().resource_mut::<SimRes>().0.cars[0], place).unwrap();
            // (Standing: the low range goes in. The lever takes a few frames of real time to get there.)
            for _ in 0..60 {
                std::thread::sleep(std::time::Duration::from_millis(10));
                app.update();
            }
            let w = app.world_mut();
            let mut q = w.query::<&GearLeverVis>();
            let l = q.iter(w).find(|l| l.transfer).expect("the 4x4 lever");
            let want = l.gate.0[crate::transfer_lever::index(place)];
            assert!((l.lean - Vec2::new(want.0, want.1)).length() < 0.01, "{place:?}: {:?}, {want:?}", l.lean);
            l.lean.x
        };
        for _ in 0..500 {
            app.world_mut().resource_mut::<SimRes>().0.tick(&RawInput { brake: 1.0, ..Default::default() });
        }
        let (high2, high4, low) = (lever(&mut app, High2), lever(&mut app, High4), lever(&mut app, Low4));
        assert!(high4 < high2 && high2 < low);
        lever(&mut app, High2);
        let mut lean = 0.0f32;
        for frame in 0..420 {
            let t = frame as f64 / 60.0;
            let raw = RawInput {
                throttle: if t < 5.0 { 0.8 } else { 0.0 },
                steer: if t > 3.0 { 0.5 } else { 0.0 },
                direct_steer: true,
                direct_pedals: true,
                ..Default::default()
            };
            for _ in 0..17 {
                app.world_mut().resource_mut::<SimRes>().0.tick(&raw);
            }
            app.update();
            let w = app.world_mut();
            let sim = &w.resource::<SimRes>().0;
            assert_eq!(sim.cars[0].faults, 0, "{:?}", sim.cars[0].fault_message());
            let wheels: [Vec3; 4] = std::array::from_fn(|i| iso_to_transform(&sim.cars[0].car.wheel_pose(i)).translation);
            let chassis = iso_to_transform(&sim.cars[0].car.chassis_pose());
            let mut axles = [Transform::IDENTITY; 2];
            for (a, t) in w.query::<(&AxleVis, &Transform)>().iter(w) {
                let (l, r) = (wheels[2 * a.0], wheels[2 * a.0 + 1]);
                assert!((t.translation - 0.5 * (l + r)).length() < 1e-4, "frame {frame}, axle {}", a.0);
                assert!((t.rotation * Vec3::Z).dot((r - l).normalize()) > 0.9999);
                axles[a.0] = *t;
            }
            for (r, t) in w.query::<(&TiedRod, &Transform)>().iter(w) {
                let (from, to) = (chassis.transform_point(r.body), axles[r.on].transform_point(r.axle));
                let off = (t.translation - from).length().max((t.transform_point(Vec3::Y) - to).length());
                assert!(off < 1e-3, "frame {frame}: a rod of axle {}, {off} m off", r.on);
            }
            lean = lean.max(axles[0].rotation.angle_between(chassis.rotation));
        }
        assert!(lean > 0.05, "the body hardly leaned over its front axle ({lean:.3} rad)");
    }

    /// The roadster, drawn from its file, driven off screen (pull away, steer, brake): no physics
    /// faults, and every frame its wheels are drawn where the physics puts them, its front wings
    /// on the front wheels' centres and across their axles, upright on the car, and its body on
    /// the chassis; the steering wheel turns with the steering and the needles with their dials.
    #[test]
    fn scheggia_drawn_where_physics_says() {
        let mut app = app(CarKind::Scheggia);
        let w = app.world_mut();
        assert_eq!(w.query::<&WheelVis>().iter(w).count(), 4);
        assert_eq!(w.query::<&CycleWing>().iter(w).count(), 2);
        assert_eq!(w.query::<&DialNeedle>().iter(w).count(), 2);
        assert_eq!(w.query::<&GearLeverVis>().iter(w).count(), 1);
        assert_eq!(w.query::<&LinkRod>().iter(w).count(), 18);
        assert_eq!(w.query::<&WheelTube>().iter(w).count(), 1);
        let (mut turned, mut fastest) = (0.0f32, 0.0f32);
        for frame in 0..300 {
            let t = frame as f64 / 60.0;
            let raw = RawInput {
                throttle: if t < 3.0 { 0.6 } else { 0.0 },
                brake: if t >= 4.0 { 1.0 } else { 0.0 },
                steer: if (1.0..4.0).contains(&t) { 0.4 } else { 0.0 },
                direct_steer: true,
                direct_pedals: true,
                ..Default::default()
            };
            {
                let mut sim = app.world_mut().resource_mut::<SimRes>();
                for _ in 0..17 {
                    sim.0.tick(&raw);
                }
            }
            app.update();
            let w = app.world_mut();
            let sim = &w.resource::<SimRes>().0;
            assert_eq!(sim.cars[0].faults, 0, "{:?}", sim.cars[0].fault_message());
            let want: [Transform; 4] =
                std::array::from_fn(|i| iso_to_transform(&sim.cars[0].car.wheel_pose(i)));
            let chassis = iso_to_transform(&sim.cars[0].car.chassis_pose());
            let tl = sim.cars[0].car.telemetry();
            let (kmh, rpm) = ((tl.speed * 3.6).abs() as f32, tl.rpm as f32);
            fastest = fastest.max(kmh);
            let mut q = w.query::<(&WheelVis, &Transform)>();
            for (v, t) in q.iter(w) {
                assert!(close(t, &want[v.0]), "frame {frame}: wheel {} at {t:?}", v.0);
            }
            let mut q = w.query::<(&CycleWing, &Transform)>();
            for (v, t) in q.iter(w) {
                let wheel = &want[v.0];
                assert!((t.translation - wheel.translation).length() < 1e-4, "frame {frame}");
                let along = (t.rotation * Vec3::Z).dot(wheel.rotation * Vec3::Z);
                assert!(along > 0.9999, "frame {frame}: wing {} off its axle", v.0);
                let up = (t.rotation * Vec3::Y).dot(chassis.rotation * Vec3::Y);
                assert!(up > 0.9, "frame {frame}: wing {} turns with its wheel", v.0);
            }
            let mut q = w.query_filtered::<&Transform, With<CarRoot>>();
            assert!(close(q.single(w).unwrap(), &chassis));
            let mut q = w.query::<(&DialNeedle, &Transform)>();
            for (n, t) in q.iter(w) {
                let v = if n.source == DialSource::Speed { kmh } else { rpm };
                assert!(close(t, &dial_transform(n, v)), "frame {frame}: {:?}", n.source);
            }
            let mut q = w.query::<(&SteeringWheelVis, &Transform)>();
            let (v, t) = q.single(w).unwrap();
            turned = turned.max(v.base.angle_between(t.rotation));
        }
        assert!(fastest > 20.0, "the car hardly moved ({fastest:.1} km/h)");
        assert!(turned > 0.5, "the steering wheel hardly turned ({turned:.2} rad)");
    }

    /// The city car's fabric roof: closed until opened; the sunroof key does nothing on
    /// the other cars; on the city car the cloth folds back in about `SUNROOF_SECONDS`
    /// (never jumping forward again on the way), the cabin under it changes to the open
    /// roof's, and it all comes back; a car put down with the roof open has it open at
    /// once.
    #[test]
    fn piera_sunroof_opens_and_closes() {
        use crate::cars;
        let _lock = cars::SUNROOF_TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        cars::set_piera_sunroof(false);
        let frame = std::time::Duration::from_millis(50);
        let new = || {
            let mut app = app(CarKind::Piera);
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
        let cloth = crate::models::own_car(CarKind::Piera).cloth.as_ref().unwrap();
        let (closed_n, open_n) = (cloth.closed().pos.len(), cloth.moving(1.0).pos.len());
        let mut app = new();
        assert_eq!(state(&mut app), (0.0, true, closed_n, [1, 0, 2, 0]));
        // The key on the other cars: nothing.
        assert!(!cars::toggle_sunroof(CarKind::Scheggia) && !cars::toggle_sunroof(CarKind::Camoscio));
        assert!(!cars::piera_sunroof_open());
        app.update();
        assert_eq!(state(&mut app), (0.0, true, closed_n, [1, 0, 2, 0]));
        for (want, end) in [(1.0f32, (1.0, false, open_n, [1, 0, 0, 3])), (0.0, (0.0, true, closed_n, [1, 0, 2, 0]))] {
            assert!(cars::toggle_sunroof(CarKind::Piera));
            assert_eq!(cars::piera_sunroof_open(), want > 0.0);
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
        cars::set_piera_sunroof(true);
        let mut app = new();
        assert_eq!(state(&mut app), (1.0, false, open_n, [1, 0, 0, 3]));
        // Another car has no roof to open; back in the city car it is still open.
        app.world_mut()
            .resource_mut::<SimRes>()
            .0
            .set_car(0, CarKind::Camoscio);
        app.update();
        app.update();
        assert!(app.world_mut().query::<&Sunroof>().iter(app.world()).next().is_none());
        assert!(app.world_mut().query::<&RoofPart>().iter(app.world()).next().is_none());
        app.world_mut().resource_mut::<SimRes>().0.set_car(0, CarKind::Piera);
        app.update();
        app.update();
        assert_eq!(state(&mut app), (1.0, false, open_n, [1, 0, 0, 3]));
        cars::set_piera_sunroof(false);
        assert!(sunroof_eased(0.0) == 0.0 && sunroof_eased(1.0) == 1.0 && sunroof_eased(0.5) == 0.5);
    }

    /// The city car driven off screen (pull away, change up through its gearbox, steer,
    /// brake): no physics faults; every frame its four wheels are drawn at the physics'
    /// poses, so the rear wheels lean as their swinging arms move (the camber the physics
    /// reports is the camber drawn, and it changes with the load in the turn) and the
    /// front ones steer; its body is on the chassis, its eyes and its steering wheel where its
    /// file has them there; the steering wheel turns with the steering, the
    /// speedometer's needle shows the road speed, the gear lever goes where the gearbox is.
    #[test]
    fn piera_drawn_where_physics_says() {
        let mut app = app(CarKind::Piera);
        let count = |app: &mut App| {
            let w = app.world_mut();
            let mut q = w.query_filtered::<(), With<WheelVis>>();
            let wheels = q.iter(w).count();
            let mut q = w.query_filtered::<(), With<AxleVis>>();
            let axles = q.iter(w).count();
            let mut q = w.query_filtered::<(), With<SteeringWheelVis>>();
            let steering = q.iter(w).count();
            let mut q = w.query_filtered::<(), With<DialNeedle>>();
            let needles = q.iter(w).count();
            let mut q = w.query_filtered::<(), With<GearLeverVis>>();
            (wheels, axles, steering, needles, q.iter(w).count())
        };
        assert_eq!(count(&mut app), (4, 0, 1, 1, 1));
        // The model's frame on the chassis: the steering wheel is where the file has it, and so
        // are the eyes, which are its `car.ron`'s too.
        let file = crate::glb::read(crate::model_files::car(CarKind::Piera));
        let node = |name: &str| file.nodes.iter().find(|n| n.name == name).unwrap();
        {
            let w = app.world_mut();
            let place = |name: &str| Vec3::from(crate::glb::axes::vector_back(node(name).translation));
            let offset = own_frame_of(w);
            let mut q = w.query::<&SteeringWheelVis>();
            let hub = q.single(w).unwrap().centre;
            assert!((hub - place("steering_wheel") - offset).length() < 1e-6, "{hub:?}");
            let mut q = w.query::<&DriversEye>();
            let eye = q.single(w).unwrap().at;
            assert!((eye - place("camera_forward") - offset).length() < 1e-6, "{eye:?}");
            let own = Vec3::from_array(CarKind::Piera.camera().eye);
            assert!((eye - own).length() < 1e-5, "{eye:?}, its car.ron's {own:?}");
        }
        // The lever's lean in a gear, forwards and to the right [rad], from the gate in the file
        // (reverse first, then each gear).
        let says = node("gear_lever").extras.as_ref().unwrap();
        let leans = says[crate::model_extras::GATE].as_array().unwrap().clone();
        let lever_lean = |gear: i32| {
            let of = |k: usize| (leans[k].as_f64().unwrap() as f32).to_radians();
            match gear {
                0 => (0.0, 0.0),
                g => (of(2 * g.max(0) as usize), of(2 * g.max(0) as usize + 1)),
            }
        };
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
                if sim.0.cars[0].car.telemetry().gear == 1
                    && sim.0.cars[0].car.telemetry().rpm > 4300.0
                {
                    sim.0.cars[0].queue_shift(true);
                }
                for _ in 0..17 {
                    sim.0.tick(&raw);
                }
            }
            app.update();
            let w = app.world_mut();
            let sim = &w.resource::<SimRes>().0;
            assert_eq!(sim.cars[0].faults, 0, "{:?}", sim.cars[0].fault_message());
            assert!(sim.cars[0].car_is_finite());
            let tl = *sim.cars[0].car.telemetry();
            let gear = sim.cars[0].car.gearbox().gear;
            let steer = sim.cars[0].controls.steer;
            let want: [Transform; 4] =
                std::array::from_fn(|i| iso_to_transform(&sim.cars[0].car.wheel_pose(i)));
            let chassis = iso_to_transform(&sim.cars[0].car.chassis_pose());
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
            let mut q = w.query::<(&DialNeedle, &Transform)>();
            let (n, t) = q.single(w).unwrap();
            // (Backwards it reads the speed too: `update_dials`.)
            let want_n = dial_transform(n, (tl.speed * 3.6).abs() as f32);
            assert!(t.translation == want_n.translation && t.rotation.abs_diff_eq(want_n.rotation, 1e-6), "frame {frame}: needle {t:?}, wanted {want_n:?} at {} km/h", tl.speed * 3.6);
            let up = t.rotation * Vec3::Y;
            // Its angle from straight up the dial (60 km/h) is the scale's: 135 degrees at 0 and
            // at 120, evenly between.
            let shown = up.angle_between(n.base * Vec3::Y).to_degrees();
            let scale = 135.0 * ((tl.speed * 3.6).abs().min(120.0) as f32 / 60.0 - 1.0).abs();
            assert!((shown - scale).abs() < 0.05, "frame {frame}: needle {shown} deg from upright at {:.1} km/h, scale {scale}", tl.speed * 3.6);
            let mut q = w.query::<(&GearLeverVis, &Transform)>();
            let (l, t) = q.single(w).unwrap();
            // (It eases to its place: always within the gate, and nearer every frame.)
            let (fore, side) = lever_lean(gear);
            let gate = lever_lean(1);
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
        {
            let _lock = crate::cars::SUNROOF_TEST_LOCK
                .lock()
                .unwrap_or_else(|e| e.into_inner());
            let was = crate::cars::piera_colour();
            crate::cars::set_piera_paint((was + 1) % crate::vehicles::CLASSIC_COLOURS);
            app.update();
            app.update();
            assert_eq!(count(&mut app), (4, 0, 1, 1, 1));
            crate::cars::set_piera_paint(was);
        }
        // Another car: no cabin parts left behind.
        app.world_mut()
            .resource_mut::<SimRes>()
            .0
            .set_car(0, CarKind::Camoscio);
        app.update();
        app.update();
        assert_eq!(count(&mut app), (4, 1, 1, 1, 1));
    }

    /// The cup hatchback, drawn from its file, driven off screen (pull away up through the
    /// gears, a hard turn at speed, brake): no physics faults; every frame its four wheels are drawn at the
    /// physics' poses, the inside rear one too as it goes light in the turn (drawn where
    /// the physics has it: off the road if the physics lifts it, which at this car's roll
    /// stiffness is a few millimetres at most, not put back on the road); its body on the
    /// chassis, the cockpit camera's eye where the file has it (in the body, where the body
    /// is); the deep-dish wheel turns with the steering (lock to lock what the rack gives), the
    /// rev counter's needle shows the engine speed, the speedometer's the road speed, and the
    /// shift lights come on from the first near the limiter.
    #[test]
    fn peperina_drawn_where_physics_says() {
        let _lock = crate::cars::SUNROOF_TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        let mut app = app(CarKind::Peperina);
        let file = crate::glb::read(crate::model_files::car(CarKind::Peperina));
        let place = |name: &str| {
            let n = file.nodes.iter().find(|n| n.name == name).unwrap();
            Vec3::from(crate::glb::axes::vector_back(n.translation))
        };
        let count = |app: &mut App| {
            let w = app.world_mut();
            let mut q = w.query_filtered::<(), With<WheelVis>>();
            let wheels = q.iter(w).count();
            let mut q = w.query_filtered::<(), With<SteeringWheelVis>>();
            let steering = q.iter(w).count();
            let mut q = w.query_filtered::<(), With<DialNeedle>>();
            let needles = q.iter(w).count();
            let mut q = w.query_filtered::<(), With<ShiftLamp>>();
            let lamps = q.iter(w).count();
            let mut q = w.query_filtered::<(), With<GearLeverVis>>();
            (wheels, steering, needles, lamps, q.iter(w).count())
        };
        assert_eq!(count(&mut app), (4, 1, 2, 5, 1));
        {
            let w = app.world_mut();
            let mut q = w.query::<&SteeringWheelVis>();
            let sw = q.single(w).unwrap();
            let off = sw.centre - place("steering_wheel");
            // (The model's frame on the physics' wheel centres, as the sim has them.)
            let sim = &w.resource::<SimRes>().0;
            let pose = sim.cars[0].car.chassis_pose();
            let phys = (0..4).map(|i| p3(&pose.inverse_transform_point(&Point3::from(sim.cars[0].car.wheel_pose(i).translation.vector)))).sum::<Vec3>() / 4.0;
            let model = crate::vehicles::spec(crate::vehicles::VehicleKind::Peperina).wheel_centres().iter().sum::<Vec3>() / 4.0;
            let want = phys - model;
            let o = own_frame_of(w);
            assert!(off.distance(o) < 1e-5 && o.z == 0.0, "{off:?} {o:?}");
            assert!((o.x - want.x).abs() < 0.004 && (o.y - want.y).abs() < 0.004, "{o:?} {want:?}");
            // (The eye of its `car.ron`, which stands in where no car is drawn, is the model's, on
            // the slicks at rest.)
            let mut q = w.query_filtered::<&DriversEye, With<CarRoot>>();
            let eye = q.single(w).unwrap().at;
            assert!(eye.distance(place("camera_forward") + o) < 1e-5, "{eye}");
            let table = Vec3::from_array(CarKind::Peperina.camera().eye);
            assert!(eye.distance(table) < 1e-5, "{eye}");
        }
        let (mut lifted, mut lift_max, mut turned, mut max_rpm, mut lamps_lit) = (0, 0.0f64, 0.0f32, 0.0f32, 0);
        let mut gears = Vec::new();
        for frame in 0..1200 {
            let t = frame as f64 / 60.0;
            {
                let mut sim = app.world_mut().resource_mut::<SimRes>();
                let tl = *sim.0.cars[0].car.telemetry();
                // Up through three gears, slow to 50 km/h, then a hard half turn on the
                // lot (held at 50 km/h: about 30 m across, clear of its poles and edges),
                // and a stop.
                let hold = (0.3 + 0.5 * (50.0 / 3.6 - tl.speed)).clamp(0.0, 1.0);
                let raw = RawInput {
                    throttle: if t < 7.2 { 1.0 } else if (8.2..10.8).contains(&t) { hold } else { 0.0 },
                    brake: if (7.2..8.2).contains(&t) && tl.speed > 50.0 / 3.6 || t >= 10.8 { 1.0 } else { 0.0 },
                    steer: if (8.2..10.8).contains(&t) { 0.5 } else { 0.0 },
                    direct_steer: true,
                    direct_pedals: true,
                    ..Default::default()
                };
                if (1..3).contains(&tl.gear) && tl.rpm > 6800.0 && t < 7.2 {
                    sim.0.cars[0].queue_shift(true);
                }
                for _ in 0..17 {
                    sim.0.tick(&raw);
                }
            }
            app.update();
            let w = app.world_mut();
            let sim = &w.resource::<SimRes>().0;
            assert_eq!(sim.cars[0].faults, 0, "{:?}", sim.cars[0].fault_message());
            assert!(sim.cars[0].car_is_finite());
            let tl = *sim.cars[0].car.telemetry();
            if gears.last() != Some(&tl.gear) {
                gears.push(tl.gear);
            }
            let want: [Transform; 4] =
                std::array::from_fn(|i| iso_to_transform(&sim.cars[0].car.wheel_pose(i)));
            let chassis = iso_to_transform(&sim.cars[0].car.chassis_pose());
            let steer = sim.cars[0].controls.steer;
            // How far each tyre's bottom is off the (level) lot.
            let r = [
                sim.cars[0].car.params().tyre_front.radius,
                sim.cars[0].car.params().tyre_rear.radius,
            ];
            let off: [f64; 4] = std::array::from_fn(|i| want[i].translation.y as f64 - r[i / 2]);
            let mut q = w.query_filtered::<&Transform, With<CarRoot>>();
            let root = *q.single(w).unwrap();
            assert!(close(&root, &chassis));
            let mut q = w.query::<(&WheelVis, &Transform)>();
            for (wv, t) in q.iter(w) {
                assert!(close(t, &want[wv.0]), "frame {frame}: wheel {} at {:?}, physics {:?}", wv.0, t, want[wv.0]);
                if wv.0 >= 2 && off[wv.0] > 0.001 && tl.wheels[wv.0].fz < 1.0 {
                    // In the air, and drawn there.
                    lifted += 1;
                    lift_max = lift_max.max(off[wv.0]);
                }
            }
            let mut q = w.query::<(&SteeringWheelVis, &Transform)>();
            let (sw, t) = q.single(w).unwrap();
            let ang = (t.rotation * sw.base.inverse()).to_axis_angle();
            turned = turned.max(ang.1.abs());
            if steer.abs() < 1e-9 {
                assert!(ang.1.abs() < 1e-4, "frame {frame}: wheel turned {} with the steering straight", ang.1);
            }
            let mut q = w.query::<(&DialNeedle, &Transform)>();
            for (n, t) in q.iter(w) {
                let shown = match n.source {
                    DialSource::Revs => tl.rpm as f32,
                    DialSource::Speed => (tl.speed * 3.6).abs() as f32,
                };
                let want_n = dial_transform(n, shown);
                assert!(
                    t.translation == want_n.translation
                        && t.rotation.abs_diff_eq(want_n.rotation, 1e-6),
                    "frame {frame}: {:?} needle {t:?} at {shown}",
                    n.source
                );
            }
            max_rpm = max_rpm.max(tl.rpm as f32);
            let mut q = w.query::<(&ShiftLamp, &Visibility)>();
            for (l, v) in q.iter(w) {
                assert_eq!(*v == Visibility::Inherited, tl.rpm as f32 >= l.rpm, "frame {frame}: lamp at {} rpm, engine {}", l.rpm, tl.rpm);
                if *v == Visibility::Inherited {
                    lamps_lit += 1;
                }
            }
        }
        assert!(gears.len() >= 3, "gears {gears:?}");
        assert!(max_rpm > 6000.0 && lamps_lit > 0, "{max_rpm} rpm, lamps lit {lamps_lit} times");
        // The wheel turned as far as half the steering gives: a quarter of its turn lock
        // to lock (3 turns, the rack's travel over its ratio).
        let p = CarKind::Peperina.params();
        let half = 0.25 * CarKind::Peperina.wheel_turn_deg(&p).to_radians() as f32;
        assert!((turned - half).abs() < 0.05 * half, "wheel turned {turned} rad, want {half}");
        // (Not required: the physics may keep the inside rear on the road.)
        println!("inside rear drawn off the ground in {lifted} frames, up to {:.1} mm", lift_max * 1000.0);
    }

    /// The cup hatchback's five shift lamps light from the first to the last over the last
    /// 1000 rpm before the shift point, 400 rpm under the limiter of the engine fitted, with
    /// either engine.
    #[test]
    fn shift_lamps_follow_the_limiter() {
        use crate::cars::options::{choose, find, Role};
        let _lock = crate::cars::SUNROOF_TEST_LOCK
            .lock()
            .unwrap_or_else(|e| e.into_inner());
        let kind = CarKind::Peperina;
        let mut app = app(kind);
        for (engine, limiter) in [(0, 7200.0f32), (1, 7500.0)] {
            {
                let car = &mut app.world_mut().resource_mut::<SimRes>().0.cars[0];
                choose(car, find(kind, Role::Engine).unwrap(), engine).unwrap();
                assert_eq!(car.car.params().engine.limiter_rpm as f32, limiter);
                // (Drawn anew, as when it is put down.)
                car.car_gen += 1;
            }
            app.update();
            app.update();
            let w = app.world_mut();
            let mut lit: Vec<f32> = w.query::<&ShiftLamp>().iter(w).map(|l| l.rpm).collect();
            lit.sort_by(f32::total_cmp);
            let want = [1400.0, 1150.0, 900.0, 650.0, 400.0].map(|below| limiter - below);
            assert_eq!(lit, want);
        }
    }

    /// The bus as drawn from its file: on the physics' four wheels (no axle
    /// part: the swing axles' wheels follow their own poses, camber and all), its model
    /// frame on the physics' wheel centres and its ground within 25 mm of the road under
    /// the settled bus, the cockpit camera's eye where the file has it; one dial, the
    /// speedometer to 120 km/h, and no rev counter; the wheel turns with the steering
    /// (2.8 turns lock to lock), the lever is there; driven off screen (up through three
    /// gears, a turn, a stop) the wheels are drawn where the physics puts them every
    /// frame and the needle shows the road speed; no more links than the replay keeps.
    #[test]
    fn bus_drawn_where_physics_says() {
        let mut app = app(CarKind::Bus);
        let file = crate::glb::read(crate::model_files::car(CarKind::Bus));
        let place = |name: &str| {
            let n = file.nodes.iter().find(|n| n.name == name).unwrap();
            Vec3::from(crate::glb::axes::vector_back(n.translation))
        };
        {
            let w = app.world_mut();
            let mut q = w.query_filtered::<(), With<WheelVis>>();
            assert_eq!(q.iter(w).count(), 4);
            let mut q = w.query_filtered::<(), Or<(With<AxleVis>, With<TiedRod>)>>();
            assert_eq!(q.iter(w).count(), 0);
            let mut q = w.query::<&DialNeedle>();
            let dials: Vec<(DialSource, DialScale)> = q.iter(w).map(|d| (d.source, d.scale)).collect();
            assert_eq!(dials, [(DialSource::Speed, DialScale::to(120.0))]);
            let mut q = w.query_filtered::<(), With<GearLeverVis>>();
            assert_eq!(q.iter(w).count(), 1);
            let mut q = w.query::<&SteeringWheelVis>();
            let sw = q.single(w).unwrap();
            let off = sw.centre - place("steering_wheel");
            let sim = &w.resource::<SimRes>().0;
            let pose = sim.cars[0].car.chassis_pose();
            let phys = (0..4)
                .map(|i| {
                    p3(&pose.inverse_transform_point(&Point3::from(
                        sim.cars[0].car.wheel_pose(i).translation.vector,
                    )))
                })
                .sum::<Vec3>()
                / 4.0;
            let model = crate::vehicles::spec(crate::vehicles::VehicleKind::Berta)
                .wheel_centres()
                .iter()
                .sum::<Vec3>()
                / 4.0;
            let want = phys - model;
            let o = own_frame_of(w);
            assert!(off.distance(o) < 1e-5 && o.z == 0.0, "{off:?} {o:?}");
            assert!(
                (o.x - want.x).abs() < 0.004 && (o.y - want.y).abs() < 0.004,
                "{o:?} {want:?}"
            );
            let ground = pose.translation.vector.y as f32 + o.y;
            let mut links = Vec::new();
            sim.cars[0].car.links(&mut links);
            println!(
                "bus: model offset {o:?}, the model's ground {:.1} mm over the lot, {} links",
                ground * 1000.0,
                links.len()
            );
            assert!(ground.abs() < 0.025, "{ground}");
            assert!(links.len() <= crate::rewind::NLINK);
            // (The eye of its `car.ron`, which stands in where no car is drawn, is the model's.)
            let mut q = w.query_filtered::<&DriversEye, With<CarRoot>>();
            let eye = q.single(w).unwrap().at;
            assert!(eye.distance(place("camera_forward") + o) < 1e-5, "{eye}");
            let table = Vec3::from_array(CarKind::Bus.camera().eye);
            assert!(eye.distance(table) < 1e-5, "{eye}");
        }
        let (mut turned, mut max_kmh, mut camber) =
            (0.0f32, 0.0f32, [f32::INFINITY, f32::NEG_INFINITY]);
        let mut gears = Vec::new();
        for frame in 0..1300 {
            let t = frame as f64 / 60.0;
            {
                let mut sim = app.world_mut().resource_mut::<SimRes>();
                let tl = *sim.0.cars[0].car.telemetry();
                // Up through three gears, slow to 30 km/h, a half turn held at that speed
                // (about 0.3 g), and a stop.
                let hold = (0.3 + 0.5 * (30.0 / 3.6 - tl.speed)).clamp(0.0, 1.0);
                let raw = RawInput {
                    throttle: if t < 9.0 {
                        1.0
                    } else if (10.5..13.5).contains(&t) {
                        hold
                    } else {
                        0.0
                    },
                    brake: if (9.0..10.5).contains(&t) && tl.speed > 30.0 / 3.6 || t >= 13.5 {
                        1.0
                    } else {
                        0.0
                    },
                    steer: if (10.5..13.5).contains(&t) { 0.5 } else { 0.0 },
                    direct_steer: true,
                    direct_pedals: true,
                    ..Default::default()
                };
                if (1..3).contains(&tl.gear) && tl.rpm > 3600.0 && t < 9.0 {
                    sim.0.cars[0].queue_shift(true);
                }
                for _ in 0..17 {
                    sim.0.tick(&raw);
                }
            }
            app.update();
            let w = app.world_mut();
            let sim = &w.resource::<SimRes>().0;
            assert_eq!(sim.cars[0].faults, 0, "{:?}", sim.cars[0].fault_message());
            assert!(sim.cars[0].car_is_finite());
            let tl = *sim.cars[0].car.telemetry();
            if gears.last() != Some(&tl.gear) {
                gears.push(tl.gear);
            }
            let want: [Transform; 4] =
                std::array::from_fn(|i| iso_to_transform(&sim.cars[0].car.wheel_pose(i)));
            let chassis = iso_to_transform(&sim.cars[0].car.chassis_pose());
            let steer = sim.cars[0].controls.steer;
            let mut q = w.query_filtered::<&Transform, With<CarRoot>>();
            let root = *q.single(w).unwrap();
            assert!(close(&root, &chassis));
            let mut q = w.query::<(&WheelVis, &Transform)>();
            for (wv, t) in q.iter(w) {
                assert!(
                    close(t, &want[wv.0]),
                    "frame {frame}: wheel {} at {:?}, physics {:?}",
                    wv.0,
                    t,
                    want[wv.0]
                );
                if wv.0 == 2 {
                    // The left rear wheel's lean in the body's frame, as drawn [deg].
                    let axis = root.rotation.inverse() * (t.rotation * Vec3::Z);
                    let lean = axis.y.atan2(axis.z.abs()).to_degrees();
                    camber = [camber[0].min(lean), camber[1].max(lean)];
                }
            }
            let mut q = w.query::<(&SteeringWheelVis, &Transform)>();
            let (sw, t) = q.single(w).unwrap();
            let ang = (t.rotation * sw.base.inverse()).to_axis_angle();
            turned = turned.max(ang.1.abs());
            if steer.abs() < 1e-9 {
                assert!(
                    ang.1.abs() < 1e-4,
                    "frame {frame}: wheel turned {} with the steering straight",
                    ang.1
                );
            }
            let kmh = (tl.speed * 3.6) as f32;
            let mut q = w.query::<(&DialNeedle, &Transform)>();
            let (n, t) = q.single(w).unwrap();
            let want_n = dial_transform(n, kmh.abs());
            assert!(
                t.translation == want_n.translation
                    && t.rotation.abs_diff_eq(want_n.rotation, 1e-6),
                "frame {frame}: needle {t:?} at {kmh}"
            );
            max_kmh = max_kmh.max(kmh);
        }
        assert!(
            gears.len() >= 3 && max_kmh > 45.0,
            "gears {gears:?}, {max_kmh} km/h"
        );
        let p = CarKind::Bus.params();
        let lock = CarKind::Bus.wheel_turn_deg(&p);
        assert!((lock - 2.8 * 360.0).abs() < 30.0, "{lock} deg lock to lock");
        let half = 0.25 * lock.to_radians() as f32;
        assert!(
            (turned - half).abs() < 0.05 * half,
            "wheel turned {turned} rad, want {half}"
        );
        // The swing axle's camber shows: the drawn rear wheel leans by different angles
        // as the tail rises and falls.
        println!("bus: gears {gears:?}, up to {max_kmh:.0} km/h, the left rear wheel's lean as drawn from {:.1} to {:.1} deg", camber[0], camber[1]);
        assert!(camber[1] - camber[0] > 1.0, "{camber:?}");
    }

    /// The saloon as drawn from its file: four wheels at the physics' poses in every frame of
    /// a drive (pulling away, up through its gears, a turn, a stop), the rigid axle with its
    /// differential housing between the rear wheel centres, its body on the chassis at
    /// the physics' ride height (the model's frame on the physics' wheel centres), the
    /// cockpit camera's eye where the file has it; the thin-rimmed wheel turns with the
    /// steering (lock to lock what the steering gear gives: 4 turns), its two dials'
    /// needles (`DialNeedle`) show the engine speed to 7000 rpm and the road speed to
    /// 200 km/h.
    #[test]
    fn paciosa_drawn_where_physics_says() {
        let mut app = app(CarKind::Paciosa);
        let file = crate::glb::read(crate::model_files::car(CarKind::Paciosa));
        let place = |name: &str| {
            let n = file.nodes.iter().find(|n| n.name == name).unwrap();
            Vec3::from(crate::glb::axes::vector_back(n.translation))
        };
        {
            let w = app.world_mut();
            let mut q = w.query_filtered::<(), With<WheelVis>>();
            assert_eq!(q.iter(w).count(), 4);
            let mut q = w.query_filtered::<(), With<AxleVis>>();
            assert_eq!(q.iter(w).count(), 1);
            let mut q = w.query_filtered::<(), With<TiedRod>>();
            assert_eq!(q.iter(w).count(), 1, "the propeller shaft");
            let mut q = w.query::<&DialNeedle>();
            let mut dials: Vec<(DialSource, DialScale)> = q.iter(w).map(|d| (d.source, d.scale)).collect();
            dials.sort_by(|a, b| a.1.values[1].total_cmp(&b.1.values[1]));
            assert_eq!(dials, [(DialSource::Speed, DialScale::to(200.0)), (DialSource::Revs, DialScale::to(7000.0))]);
            let mut q = w.query_filtered::<(), With<GearLeverVis>>();
            assert_eq!(q.iter(w).count(), 1);
            let mut q = w.query::<&SteeringWheelVis>();
            let sw = q.single(w).unwrap();
            let off = sw.centre - place("steering_wheel");
            let sim = &w.resource::<SimRes>().0;
            let pose = sim.cars[0].car.chassis_pose();
            let phys = (0..4).map(|i| p3(&pose.inverse_transform_point(&Point3::from(sim.cars[0].car.wheel_pose(i).translation.vector)))).sum::<Vec3>() / 4.0;
            let model = crate::vehicles::spec(crate::vehicles::VehicleKind::Paciosa).wheel_centres().iter().sum::<Vec3>() / 4.0;
            let want = phys - model;
            let o = own_frame_of(w);
            assert!(off.distance(o) < 1e-5 && o.z == 0.0, "{off:?} {o:?}");
            assert!((o.x - want.x).abs() < 0.004 && (o.y - want.y).abs() < 0.004, "{o:?} {want:?}");
            // The body's height: the model's ground within 25 mm of the road under the
            // settled car (the physics' loaded wheel centres against the model's 0.295 m).
            let ground = pose.translation.vector.y as f32 + o.y;
            println!("la Paciosa: model offset {o:?}, the model's ground {:.1} mm over the lot", ground * 1000.0);
            assert!(ground.abs() < 0.025, "{ground}");
            // The links not drawn are the front springs, found by what they are: the
            // only links from pickups high in the wings (over 0.8 m, ahead of the
            // cabin), one a side.
            let mut links = Vec::new();
            sim.cars[0].car.links(&mut links);
            let ends = |k: usize| {
                let (a, b) = links[k];
                [a, b].map(|p| pose.inverse_transform_point(&p))
            };
            let springs: Vec<usize> = (0..links.len())
                .filter(|&k| ends(k).iter().any(|p| p.y > 0.8 && p.x > 1.0))
                .collect();
            assert_eq!(springs.len(), 2);
            assert!(ends(springs[0])[0].z * ends(springs[1])[0].z < 0.0, "one a side");
            let all = links.len();
            let mut q = w.query::<&LinkRod>();
            let drawn: Vec<usize> = q.iter(w).map(|l| l.0).collect();
            let missing: Vec<usize> = (0..all).filter(|k| !drawn.contains(k)).collect();
            assert_eq!(springs, missing);
            // (The eye of its `car.ron`, which stands in where no car is drawn, is the model's.)
            let mut q = w.query_filtered::<&DriversEye, With<CarRoot>>();
            let eye = q.single(w).unwrap().at;
            assert!(eye.distance(place("camera_forward") + o) < 1e-5, "{eye}");
            let table = Vec3::from_array(CarKind::Paciosa.camera().eye);
            assert!(eye.distance(table) < 1e-5, "{eye}");
        }
        let (mut turned, mut max_rpm, mut max_kmh) = (0.0f32, 0.0f32, 0.0f32);
        let (mut travel, mut gears) = ([f32::INFINITY, f32::NEG_INFINITY], Vec::new());
        for frame in 0..1300 {
            let t = frame as f64 / 60.0;
            {
                let mut sim = app.world_mut().resource_mut::<SimRes>();
                let tl = *sim.0.cars[0].car.telemetry();
                // Up through three gears, slow to 45 km/h, a hard half turn held at that
                // speed, and a stop.
                let hold = (0.3 + 0.5 * (45.0 / 3.6 - tl.speed)).clamp(0.0, 1.0);
                let raw = RawInput {
                    throttle: if t < 9.0 { 1.0 } else if (10.5..13.5).contains(&t) { hold } else { 0.0 },
                    brake: if (9.0..10.5).contains(&t) && tl.speed > 45.0 / 3.6 || t >= 13.5 { 1.0 } else { 0.0 },
                    steer: if (10.5..13.5).contains(&t) { 0.5 } else { 0.0 },
                    direct_steer: true,
                    direct_pedals: true,
                    ..Default::default()
                };
                if (1..3).contains(&tl.gear) && tl.rpm > 5400.0 && t < 9.0 {
                    sim.0.cars[0].queue_shift(true);
                }
                for _ in 0..17 {
                    sim.0.tick(&raw);
                }
            }
            app.update();
            let w = app.world_mut();
            let sim = &w.resource::<SimRes>().0;
            assert_eq!(sim.cars[0].faults, 0, "{:?}", sim.cars[0].fault_message());
            assert!(sim.cars[0].car_is_finite());
            let tl = *sim.cars[0].car.telemetry();
            if gears.last() != Some(&tl.gear) {
                gears.push(tl.gear);
            }
            let want: [Transform; 4] =
                std::array::from_fn(|i| iso_to_transform(&sim.cars[0].car.wheel_pose(i)));
            let chassis = iso_to_transform(&sim.cars[0].car.chassis_pose());
            let steer = sim.cars[0].controls.steer;
            let mut q = w.query_filtered::<&Transform, With<CarRoot>>();
            let root = *q.single(w).unwrap();
            assert!(close(&root, &chassis));
            let mut q = w.query::<(&WheelVis, &Transform)>();
            for (wv, t) in q.iter(w) {
                assert!(close(t, &want[wv.0]), "frame {frame}: wheel {} at {:?}, physics {:?}", wv.0, t, want[wv.0]);
            }
            // The axle between the rear wheel centres, along the line through them; its
            // height in the body's frame is the rear wheels' travel as drawn.
            let mut q = w.query_filtered::<&Transform, With<AxleVis>>();
            let axle = q.single(w).unwrap();
            let mid = 0.5 * (want[2].translation + want[3].translation);
            assert!((axle.translation - mid).length() < 1e-4, "frame {frame}: axle {:?}, wheels' middle {mid:?}", axle.translation);
            let across = (want[3].translation - want[2].translation).normalize();
            assert!((axle.rotation * Vec3::Z).dot(across) > 0.9999);
            let mid = root.compute_affine().inverse().transform_point3(mid);
            travel = [travel[0].min(mid.y), travel[1].max(mid.y)];
            let mut q = w.query::<(&SteeringWheelVis, &Transform)>();
            let (sw, t) = q.single(w).unwrap();
            let ang = (t.rotation * sw.base.inverse()).to_axis_angle();
            turned = turned.max(ang.1.abs());
            if steer.abs() < 1e-9 {
                assert!(ang.1.abs() < 1e-4, "frame {frame}: wheel turned {} with the steering straight", ang.1);
            }
            let kmh = (tl.speed * 3.6) as f32;
            let mut q = w.query::<(&DialNeedle, &Transform)>();
            for (n, t) in q.iter(w) {
                let value = if n.source == DialSource::Speed { kmh.abs() } else { tl.rpm as f32 };
                let want_n = dial_transform(n, value);
                assert!(t.translation == want_n.translation && t.rotation.abs_diff_eq(want_n.rotation, 1e-6), "frame {frame}: {:?} needle {t:?} at {value}", n.source);
                // (From its rest at the lower left, clockwise with the value: 270 degrees
                // for the full scale.)
                let rest = dial_transform(n, 0.0).rotation;
                let swept = (t.rotation * rest.inverse()).to_axis_angle().1.to_degrees();
                assert!((swept - (n.scale.angle(value) - n.scale.angle(0.0)).to_degrees()).abs() < 0.05, "frame {frame}: {:?} {swept} deg at {value}", n.source);
            }
            max_rpm = max_rpm.max(tl.rpm as f32);
            max_kmh = max_kmh.max(kmh);
        }
        assert!(gears.len() >= 3, "gears {gears:?}");
        assert!(max_rpm > 5000.0 && max_kmh > 70.0, "{max_rpm} rpm, {max_kmh} km/h");
        // A quarter of the wheel's turn lock to lock for half the steering.
        let p = CarKind::Paciosa.params();
        let lock = CarKind::Paciosa.wheel_turn_deg(&p);
        assert!((lock - 4.0 * 360.0).abs() < 30.0, "{lock} deg lock to lock");
        let half = 0.25 * lock.to_radians() as f32;
        assert!((turned - half).abs() < 0.05 * half, "wheel turned {turned} rad, want {half}");
        println!(
            "la Paciosa: gears {gears:?}, up to {max_kmh:.0} km/h and {max_rpm:.0} rpm, the axle's middle from {:.0} to {:.0} mm in the body's frame",
            travel[0] * 1000.0,
            travel[1] * 1000.0
        );
    }

    /// What the player sees of the cup hatchback's body roll and pitch, next to the
    /// physics': the car as `--car peperina` builds it (the same parameters as
    /// `crate::cars::CarKind::Peperina.params()`, on slicks), steady on the lot's 16 m circle at 0.9 to
    /// 1.2 g with the steering in directly, on the steering keys at speed, and in a stop
    /// from 100 km/h. The drawn body is the chassis (no roll added or doubled); the
    /// numbers are printed (`--nocapture`) for the report.
    #[test]
    fn peperina_roll_as_drawn() {
        let mut app = app(CarKind::Peperina);
        {
            let sim = &app.world().resource::<SimRes>().0;
            let built = format!("{:?}", sim.cars[0].car.params());
            let p = crate::cars::CarKind::Peperina.params();
            assert_eq!(built, format!("{p:?}"), "the app's Peperina is the physics crate's");
            assert_eq!(crate::tuning::tyres_of(sim.cars[0].kind, sim.cars[0].car.params()).map(|t| t.key()), Some("slick"));
        }
        // Roll (+: right side down) and pitch (+: nose up) of a rotation [deg].
        let rp = |q: Quat| {
            let (z, x) = (q * Vec3::Z, q * Vec3::X);
            ((-z.y).asin().to_degrees(), x.y.asin().to_degrees())
        };
        // One frame: (lat g, long g, physics roll, drawn roll, drawn roll against the wheel
        // centres' lines, physics pitch, drawn pitch, inside rear tyre off the ground [mm]).
        let sample = |app: &mut App| {
            let w = app.world_mut();
            let mut q = w.query_filtered::<&Transform, With<CarRoot>>();
            let root = *q.single(w).unwrap();
            let mut q = w.query::<(&WheelVis, &Transform)>();
            let mut wc = [Vec3::ZERO; 4];
            for (wv, t) in q.iter(w) {
                wc[wv.0] = t.translation;
            }
            let sim = &w.resource::<SimRes>().0;
            let tl = *sim.cars[0].car.telemetry();
            let (pr, pp) = rp(iso_to_transform(&sim.cars[0].car.chassis_pose()).rotation);
            let (dr, dp) = rp(root.rotation);
            // The wheel centres' lines' lean across the car (+: right side down).
            let right = root.rotation * Vec3::Z;
            let axle = |l: Vec3, r: Vec3| {
                let d = r - l;
                (-(d.y) / d.dot(right).abs().max(1e-3)).atan().to_degrees()
            };
            let wheels = 0.5 * (axle(wc[0], wc[1]) + axle(wc[2], wc[3]));
            let r = sim.cars[0].car.params().tyre_rear.radius;
            let lift = [2usize, 3].map(|i| (wc[i].y as f64 - r) * 1000.0);
            (tl.lat_g, tl.long_g, pr as f64, dr as f64, (dr - wheels) as f64, pp as f64, dp as f64, lift)
        };
        let step = |app: &mut App, raw: &RawInput| {
            {
                let mut sim = app.world_mut().resource_mut::<SimRes>();
                for _ in 0..17 {
                    sim.0.tick(raw);
                }
            }
            app.update();
        };
        let drive = |sim: &mut Sim, want: f64, c: [f64; 2], radius: f64| {
            let p = sim.cars[0].car.chassis_pose().translation.vector;
            let th = (p.z - c[1]).atan2(p.x - c[0]);
            let v = sim.cars[0].car.telemetry().speed;
            let a = th + (0.6 * v).max(6.0) / radius;
            let target = m7_physics::nalgebra::Point3::new(c[0] + radius * a.cos(), 0.0, c[1] + radius * a.sin());
            let l = sim.cars[0].car.chassis_pose().inverse_transform_point(&target);
            let d2 = (l.x * l.x + l.z * l.z).max(1.0);
            let lock = sim.cars[0].car.info().full_lock_deg.abs().to_radians();
            let steer = (1.2 * (2.0 * l.z / d2 * sim.cars[0].car.params().wheelbase).atan() / lock)
                .clamp(-1.0, 1.0);
            let e = want - v;
            if sim.cars[0].car.telemetry().gear == 1 && sim.cars[0].car.telemetry().rpm > 6500.0 {
                sim.cars[0].queue_shift(true);
            }
            RawInput {
                steer,
                throttle: (0.25 + 0.6 * e).clamp(0.0, 1.0),
                brake: (-0.3 * e).clamp(0.0, 1.0),
                direct_steer: true,
                direct_pedals: true,
                ..Default::default()
            }
        };
        let (c, radius) = {
            let w = app.world_mut();
            let mut sim = w.resource_mut::<SimRes>();
            let c = sim.0.layout.circle_centre;
            sim.0.teleport(0, [c[0] - 8.0, c[1] - 16.0], 0.0);
            (c, 16.0)
        };
        println!("la Peperina body roll, as drawn and in the physics (deg; + right side down); 16 m circle, right-hand");
        let mut worst = 0.0f64;
        for want in [11.5, 12.5, 13.3] {
            let mut acc = Vec::new();
            for frame in 0..60 * 10 {
                let raw = {
                    let mut sim = app.world_mut().resource_mut::<SimRes>();
                    drive(&mut sim.0, want, c, radius)
                };
                step(&mut app, &raw);
                let s = sample(&mut app);
                worst = worst.max((s.2 - s.3).abs());
                if frame >= 60 * 7 {
                    acc.push(s);
                }
            }
            let n = acc.len() as f64;
            let m = |f: &dyn Fn(&(f64, f64, f64, f64, f64, f64, f64, [f64; 2])) -> f64| acc.iter().map(f).sum::<f64>() / n;
            let (g, pr, dr, dw) = (m(&|s| s.0.abs()), m(&|s| s.2), m(&|s| s.3), m(&|s| s.4));
            let lift = acc.iter().map(|s| s.7[1].max(s.7[0])).fold(f64::MIN, f64::max);
            println!(
                "  {:.0} km/h: {g:.2} g; physics chassis roll {pr:+.2} ({:.2} deg/g); drawn body to the road {dr:+.2}, to the wheel centres' lines {dw:+.2}; inside rear tyre up to {lift:.0} mm off the ground",
                want * 3.6,
                pr.abs() / g
            );
        }
        // On the keys at 50 km/h: the left steering key held (the keyboard's shaping), on
        // open tarmac (the circle it runs clears the lot's kerbs, poles and walls).
        {
            let mut sim = app.world_mut().resource_mut::<SimRes>();
            sim.0.teleport(0, [-85.0, 26.0], 0.0);
        }
        let mut t = 0.0;
        let mut acc = Vec::new();
        while t < 14.0 {
            let (v, gear, rpm) = {
                let sim = &app.world().resource::<SimRes>().0;
                (
                    sim.cars[0].car.telemetry().speed,
                    sim.cars[0].car.telemetry().gear,
                    sim.cars[0].car.telemetry().rpm,
                )
            };
            if gear == 1 && rpm > 6500.0 {
                app.world_mut().resource_mut::<SimRes>().0.cars[0].queue_shift(true);
            }
            let keys = t > 6.0;
            let raw = RawInput {
                steer: if keys { -1.0 } else { 0.0 },
                throttle: (0.25 + 0.6 * (50.0 / 3.6 - v)).clamp(0.0, 1.0),
                direct_pedals: true,
                ..Default::default()
            };
            step(&mut app, &raw);
            t += 1.0 / 60.0;
            let s = sample(&mut app);
            worst = worst.max((s.2 - s.3).abs());
            if t > 9.0 {
                acc.push(s);
            }
            if t > 6.0 && std::env::var_os("M7_TRACE").is_some() && ((t * 60.0) as usize) % 10 == 0 {
                let sim = &app.world().resource::<SimRes>().0;
                let p = sim.cars[0].car.chassis_pose().translation.vector;
                let tl = sim.cars[0].car.telemetry();
                println!("    t {t:.2} at ({:.1}, {:.1}) {:.0} km/h steer {:.3} lat {:.2} g roll {:+.1} underbody {:.0} N fz {:?}", p.x, p.z, tl.speed * 3.6, sim.cars[0].controls.steer, tl.lat_g, s.2, tl.underbody_force, tl.wheels.map(|w| w.fz.round()));
            }
        }
        let gmax = acc.iter().map(|s| s.0.abs()).fold(0.0, f64::max);
        let rmax = acc.iter().map(|s| s.2.abs()).fold(0.0, f64::max);
        let lift = acc.iter().map(|s| s.7[0].max(s.7[1])).fold(f64::MIN, f64::max);
        println!("  left steering key held from 50 km/h (3 s on): up to {gmax:.2} g, chassis roll up to {rmax:.2} deg, inside rear tyre up to {lift:.0} mm off the ground");
        // A stop from 100 km/h.
        {
            let mut sim = app.world_mut().resource_mut::<SimRes>();
            sim.0.teleport(0, [-90.0, 26.0], 0.0);
        }
        let (mut t, mut braking, mut acc) = (0.0, false, Vec::new());
        while t < 30.0 {
            let (v, gear, rpm) = {
                let sim = &app.world().resource::<SimRes>().0;
                (
                    sim.cars[0].car.telemetry().speed,
                    sim.cars[0].car.telemetry().gear,
                    sim.cars[0].car.telemetry().rpm,
                )
            };
            if (1..5).contains(&gear) && rpm > 6800.0 && !braking {
                app.world_mut().resource_mut::<SimRes>().0.cars[0].queue_shift(true);
            }
            braking |= v > 100.0 / 3.6;
            if braking && v < 0.5 {
                break;
            }
            let raw = RawInput {
                throttle: if braking { 0.0 } else { 1.0 },
                brake: if braking { 1.0 } else { 0.0 },
                steer: {
                    let sim = &app.world().resource::<SimRes>().0;
                    let p = sim.cars[0].car.chassis_pose().translation.vector;
                    (-(p.z - 26.0) * 0.1).clamp(-0.2, 0.2)
                },
                direct_steer: true,
                direct_pedals: true,
                ..Default::default()
            };
            step(&mut app, &raw);
            t += 1.0 / 60.0;
            let s = sample(&mut app);
            worst = worst.max((s.5 - s.6).abs());
            if braking && v > 5.0 {
                acc.push(s);
            }
        }
        let n = acc.len().max(1) as f64;
        let g = acc.iter().map(|s| -s.1).sum::<f64>() / n;
        let pitch = acc.iter().map(|s| s.5).sum::<f64>() / n;
        let dpitch = acc.iter().map(|s| s.6).sum::<f64>() / n;
        println!("  stop from 100 km/h: mean {g:.2} g; physics pitch {pitch:+.2} deg (nose down negative; {:.2} deg/g), drawn {dpitch:+.2}", pitch.abs() / g.max(1e-3));
        println!("  largest difference drawn - physics over the run: {worst:.4} deg");
        assert!(worst < 0.01, "the drawn body is the physics chassis: {worst} deg apart");
    }
}

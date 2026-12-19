//! The parking lot on screen: asphalt, paint, walls, kerbed islands, light poles, parked
//! cars, trees, sky, sun, and the knockable cones. Static geometry is merged into a few
//! vertex-coloured, flat-shaded meshes.

use crate::cones::{CONE_BASE, CONE_HEIGHT};
use crate::layout::{GroundKind, Layout, ObstacleKind, Shape, LOT_HALF_X, LOT_HALF_Z};
use crate::meshes::{ball, cylinder, MeshBuilder};
use crate::SimRes;
use crate::{
    circuit, circuit_view, ground_look, test_yard, test_yard_view, training, training_view,
};
use bevy::light::CascadeShadowConfigBuilder;
use bevy::prelude::*;
use m7_physics::{Edge, Feature};

pub struct WorldPlugin;

impl Plugin for WorldPlugin {
    fn build(&self, app: &mut App) {
        // (With the real sky, `sky.rs`: black behind the atmosphere, which adds its light
        // over the clear colour, and its own light in place of the ambient.)
        let real_sky = crate::sky::enabled();
        app.insert_resource(ClearColor(if hole_check() > 0 {
            srgb(HOLE)
        } else if real_sky {
            Color::BLACK
        } else {
            srgb(HORIZON)
        }))
        .insert_resource(GlobalAmbientLight {
            color: AMBIENT_COLOUR,
            brightness: if real_sky { 0.0 } else { PAINTED_AMBIENT },
            ..default()
        })
        .add_systems(Startup, (spawn_sun, spawn_sky))
        .add_systems(
            Update,
            (sync_world, update_cones, update_start_marks)
                .chain()
                .in_set(crate::Stage::View),
        )
        .add_systems(Update, follow_sky.after(crate::Stage::Camera))
        .init_resource::<FlatLight>()
        .add_systems(Update, switch_sky.after(crate::Stage::Hud))
        // (after Update, so a material added this frame is drawn flat from its first frame)
        .add_systems(PostUpdate, flat_light);
    }
}

// ---------------------------------------------------------------------------------------
// Sky and haze
// ---------------------------------------------------------------------------------------

/// Sky at the zenith, part way up, and at the horizon (sRGB): a Mediterranean midday, deep
/// blue overhead, paler and a little warm towards the horizon. The distance fog has the
/// horizon's colour, so far terrain and the sea fade into the sky's lowest band.
pub const ZENITH: [f32; 3] = [0.13, 0.35, 0.78];
const MID_SKY: [f32; 3] = [0.38, 0.62, 0.92];
/// The painted midday's sun [lux] and ambient light [cd/m^2] and the ambient's colour (the
/// look the minimap keeps under the real sky, `minimap.rs`).
pub const PAINTED_SUN_LUX: f32 = 9000.0;
pub const PAINTED_AMBIENT: f32 = 350.0;
pub const AMBIENT_COLOUR: Color = Color::srgb(0.75, 0.85, 1.0);

pub const HORIZON: [f32; 3] = [0.80, 0.85, 0.88];
/// Just above the horizon: a faint warm haze line.
const HAZE: [f32; 3] = [0.86, 0.87, 0.85];

/// Aerial perspective on a road scene: exponential fog of this density [1/m] (about 2 %
/// at 400 m, 20 % at 4 km, 80 % at the panorama's 30 km).
pub const ROAD_FOG_DENSITY: f32 = 5.5e-5;

/// The hole detector (`M7_HOLE_CHECK`): 1 shows every pixel where no geometry is drawn
/// below the horizon in `HOLE` magenta (the clear colour and the sky dome's skirt under the
/// horizon), so a look through a house wall, behind a wall or under a deck into nothing is
/// unmistakable; 2 also draws the scene's back faces in `BACK_FACE` yellow (a one-sided
/// mesh seen from the wrong side); 3 (diagnosis) keeps every chunk layer its own mesh and
/// draws its back faces in the layer's colour (`layer_flag`). 0 (default): off.
pub fn hole_check() -> u8 {
    static MODE: std::sync::OnceLock<u8> = std::sync::OnceLock::new();
    *MODE.get_or_init(|| {
        std::env::var("M7_HOLE_CHECK")
            .ok()
            .and_then(|v| v.trim().parse().ok())
            .unwrap_or(0)
    })
}

/// The hole detector's colours (sRGB): nothing drawn below the horizon, a back face.
pub const HOLE: [f32; 3] = [1.0, 0.0, 1.0];
pub const BACK_FACE: [f32; 3] = [1.0, 1.0, 0.0];

/// `M7_HOLE_CHECK=3`: a chunk layer's back-face colour (linear; 0.5 comes out as sRGB 188).
pub fn layer_flag(layer: u8) -> [f32; 3] {
    const P: [[f32; 3]; 19] = [
        [1.0, 0.0, 0.0], // 0 terrain
        [0.0, 1.0, 0.0], // 1 road surfaces
        [0.0, 0.0, 1.0], // 2 rails, barriers, railway
        [0.5, 0.5, 1.0], // 3
        [1.0, 1.0, 0.0], // 4 buildings
        [0.0, 1.0, 1.0], // 5 walls
        [0.5, 1.0, 0.5], // 6
        [1.0, 0.5, 0.0], // 7 junction surfaces
        [0.5, 1.0, 0.0], // 8 junction paint
        [1.0, 0.0, 0.5], // 9 structures
        [0.0, 0.5, 1.0], // 10 scenery
        [1.0, 0.5, 1.0], // 11
        [0.5, 0.0, 1.0], // 12 water
        [1.0, 1.0, 0.5], // 13
        [0.0, 1.0, 0.5], // 14 masonry
        [0.5, 0.0, 0.0], // 15
        [0.0, 0.5, 0.0], // 16
        [0.0, 0.0, 0.5], // 17
        [0.5, 0.5, 0.0], // 18 minor roads
    ];
    P[layer as usize % 19]
}

fn srgb(c: [f32; 3]) -> Color {
    Color::srgb(c[0], c[1], c[2])
}

/// Sky colour at elevation sine `y` (below the horizon: the horizon's).
pub fn sky_colour(y: f32) -> [f32; 3] {
    let lerp = |a: [f32; 3], b: [f32; 3], t: f32| {
        [
            a[0] + (b[0] - a[0]) * t,
            a[1] + (b[1] - a[1]) * t,
            a[2] + (b[2] - a[2]) * t,
        ]
    };
    let y = y.clamp(0.0, 1.0);
    if y < 0.02 {
        lerp(HORIZON, HAZE, y / 0.02)
    } else if y < 0.30 {
        // (Fast off the haze line, easing into the mid sky.)
        let t = (y - 0.02) / 0.28;
        lerp(HAZE, MID_SKY, 1.0 - (1.0 - t) * (1.0 - t))
    } else {
        let t = (y - 0.30) / 0.70;
        lerp(MID_SKY, ZENITH, t.powf(0.8))
    }
}

/// The sky dome: an unlit, fog-free hemisphere (and a skirt below the horizon in the
/// horizon's colour) around the camera, vertex coloured by elevation.
#[derive(Component)]
struct SkyDome;

/// Radius of the sky dome [m] (inside the camera's far plane, outside the 60 km sea).
const SKY_R: f32 = 90_000.0;

fn sky_mesh() -> Mesh {
    // Rings by elevation, dense near the horizon where the colour changes fastest.
    let elev_deg = [
        -30.0f32, -2.0, 0.0, 0.6, 1.2, 2.5, 4.0, 6.0, 9.0, 13.0, 18.0, 25.0, 34.0, 45.0, 58.0,
        72.0, 90.0,
    ];
    let segs = 32;
    let mut b = MeshBuilder::new();
    let ring = |e: f32| -> (Vec<Vec3>, [f32; 4]) {
        let (s, c) = e.to_radians().sin_cos();
        // (the hole detector: the skirt under the horizon in its flag colour)
        let col = if hole_check() > 0 && e < 0.0 {
            HOLE
        } else {
            sky_colour(s)
        };
        (
            (0..segs)
                .map(|k| {
                    let a = k as f32 / segs as f32 * std::f32::consts::TAU;
                    Vec3::new(c * a.cos(), s, c * a.sin()) * SKY_R
                })
                .collect(),
            [col[0], col[1], col[2], 1.0],
        )
    };
    for w in elev_deg.windows(2) {
        let ((r0, c0), (r1, c1)) = (ring(w[0]), ring(w[1]));
        for k in 0..segs {
            let j = (k + 1) % segs;
            // Facing inwards (seen from the centre); colours per vertex for a smooth ramp.
            let n0 = b.pos.len();
            b.quad(r0[k], r1[k], r1[j], r0[j], Some((r0[k] + r1[j]) * 1.01));
            for (v, p) in b.pos[n0..].iter().zip(b.col[n0..].iter_mut()) {
                let up = v[1] / SKY_R;
                *p = if (up - (w[0].to_radians().sin())).abs()
                    < (up - (w[1].to_radians().sin())).abs()
                {
                    c0
                } else {
                    c1
                };
            }
        }
    }
    b.build()
}

fn spawn_sky(
    mut commands: Commands,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
) {
    if crate::sky::enabled() {
        return;
    }
    spawn_dome(&mut commands, &mut meshes, &mut materials);
}

fn spawn_dome(
    commands: &mut Commands,
    meshes: &mut Assets<Mesh>,
    materials: &mut Assets<StandardMaterial>,
) {
    commands.spawn((
        SkyDome,
        Mesh3d(meshes.add(sky_mesh())),
        MeshMaterial3d(materials.add(StandardMaterial {
            base_color: Color::WHITE,
            unlit: true,
            fog_enabled: false,
            cull_mode: None,
            ..default()
        })),
        Transform::default(),
        bevy::light::NotShadowCaster,
        bevy::light::NotShadowReceiver,
        bevy::camera::visibility::NoFrustumCulling,
    ));
}

/// The materials `flat_light` made unlit (and gives their light back when `low` is left).
#[derive(Resource, Default)]
pub(crate) struct FlatLight {
    on: bool,
    made: bevy::platform::collections::HashSet<AssetId<StandardMaterial>>,
}

/// Flat lighting on `low` where the build also draws the real sky (`sky::supported`; the
/// web and iPad builds keep their lit painted sky): every lit opaque standard material is
/// drawn unlit, in its own colour (`set_flat`), and lit again when another preset is chosen. On the owner's HD 630 the lit path cost
/// about 3.5 ms a frame and half the slow tail (design.md, "What each part costs on the
/// HD 630").
fn flat_light(mut st: ResMut<FlatLight>, mut materials: ResMut<Assets<StandardMaterial>>) {
    let flat = crate::sky::supported() && !crate::sky::enabled();
    set_flat(flat, &mut st, &mut materials);
}

/// Whether flat lighting draws a material unlit: opaque ones only (see-through materials,
/// glass and smoke, take their tint from the light, and a flat windscreen was a pale sheet
/// over the cockpit's view).
fn flattens(m: &StandardMaterial) -> bool {
    matches!(m.alpha_mode, AlphaMode::Opaque | AlphaMode::Mask(_))
}

/// `flat_light` for a given mode, every frame (a few hundred materials: a look at each,
/// a write only where one changes). While flat: every lit opaque material is made unlit and
/// remembered, new ones included, and one of those that has since turned see-through (the
/// car's body in its translucent mode) is lit again. Otherwise every remembered one is lit
/// again. Materials their owner made unlit stay as they are.
pub(crate) fn set_flat(flat: bool, st: &mut FlatLight, materials: &mut Assets<StandardMaterial>) {
    st.on = flat;
    if !flat {
        for id in std::mem::take(&mut st.made) {
            if let Some(mut m) = materials.get_mut(id) {
                m.unlit = false;
            }
        }
        return;
    }
    st.made.retain(|id| materials.get(*id).is_some());
    let mut to_flat = Vec::new();
    let mut to_lit = Vec::new();
    for (id, m) in materials.iter() {
        if !m.unlit && flattens(m) {
            to_flat.push(id);
        } else if m.unlit && !flattens(m) && st.made.contains(&id) {
            to_lit.push(id);
        }
    }
    for id in to_flat {
        if let Some(mut m) = materials.get_mut(id) {
            m.unlit = true;
            st.made.insert(id);
        }
    }
    for id in to_lit {
        if let Some(mut m) = materials.get_mut(id) {
            m.unlit = false;
            st.made.remove(&id);
        }
    }
}

/// What `set_sky` changes.
#[derive(bevy::ecs::system::SystemParam)]
#[allow(clippy::type_complexity)]
pub(crate) struct SkyParts<'w, 's> {
    commands: Commands<'w, 's>,
    suns: Query<
        'w,
        's,
        (&'static mut DirectionalLight, &'static mut Transform),
        (Without<SkyFill>, Without<crate::minimap::MapSun>),
    >,
    fills: Query<'w, 's, Entity, With<SkyFill>>,
    domes: Query<'w, 's, Entity, With<SkyDome>>,
    air: crate::sky::AirQuery<'w, 's>,
    clear: ResMut<'w, ClearColor>,
    ambient: ResMut<'w, GlobalAmbientLight>,
    meshes: ResMut<'w, Assets<Mesh>>,
    materials: ResMut<'w, Assets<StandardMaterial>>,
    media: ResMut<'w, Assets<bevy::light::atmosphere::ScatteringMedium>>,
    curves: ResMut<'w, Assets<bevy::post_process::auto_exposure::AutoExposureCompensationCurve>>,
}

/// Follow the sky asked for (`sky::enabled`: the real sky, or the painted one on `low`)
/// where this build can draw both: the clear colour and the ambient light, the sun's
/// strength, colour and direction, the painted sky's dome and fill light, the atmosphere
/// and the camera's dress (`sky::dress`, `sky::undress`). The startup systems spawn the
/// sky of the preset the run starts on; this follows a change of preset (the drawer, the
/// governor, the adapter's pick on the first frame).
fn switch_sky(
    mut last: Local<Option<bool>>,
    cams: Query<Entity, With<crate::camera::MainCamera>>,
    new_cam: Query<(), Added<crate::camera::MainCamera>>,
    parts: Option<SkyParts>,
) {
    if !crate::sky::supported() {
        return;
    }
    let real = crate::sky::enabled();
    if *last == Some(real) && new_cam.is_empty() {
        return;
    }
    let (Ok(cam), Some(mut parts)) = (cams.single(), parts) else {
        return;
    };
    *last = Some(real);
    set_sky(real, cam, &mut parts);
}

/// Put on the real sky (`real`) or the painted one, from either.
pub(crate) fn set_sky(real: bool, cam: Entity, p: &mut SkyParts) {
    p.clear.0 = if real { Color::BLACK } else { srgb(HORIZON) };
    p.ambient.brightness = if real { 0.0 } else { PAINTED_AMBIENT };
    for (mut sun, mut t) in &mut p.suns {
        if real {
            // (its direction follows the clock: `sky::update_sun`)
            sun.illuminance = bevy::light::light_consts::lux::RAW_SUNLIGHT;
            sun.color = Color::WHITE;
        } else {
            sun.illuminance = PAINTED_SUN_LUX;
            sun.color = PAINTED_SUN_COLOUR;
            *t = Transform::default().looking_to(PAINTED_SUN_DIR, Vec3::Y);
        }
    }
    crate::sky::undress(&mut p.commands, cam, p.air.iter());
    if real {
        for e in p.fills.iter().chain(p.domes.iter()) {
            p.commands.entity(e).despawn();
        }
        p.commands
            .entity(cam)
            .remove::<DistanceFog>()
            .insert(bevy::core_pipeline::tonemapping::DebandDither::Enabled);
        crate::sky::dress(&mut p.commands, cam, &mut p.media, &mut p.curves);
    } else {
        if p.fills.is_empty() {
            spawn_fill(&mut p.commands);
        }
        if p.domes.is_empty() {
            spawn_dome(&mut p.commands, &mut p.meshes, &mut p.materials);
        }
        // No tone mapping or debanding either: on the owner's HD 630 they cost about
        // 1.5 ms a frame (design.md, "What each part costs on the HD 630"); the painted
        // sky's colours are within the 8-bit range without them.
        p.commands.entity(cam).insert((
            crate::camera::painted_fog(),
            bevy::core_pipeline::tonemapping::Tonemapping::None,
            bevy::core_pipeline::tonemapping::DebandDither::Disabled,
        ));
    }
}

/// Keep the dome centred on the camera.
fn follow_sky(
    cam: Query<&Transform, (With<crate::camera::MainCamera>, Without<SkyDome>)>,
    mut sky: Query<&mut Transform, With<SkyDome>>,
) {
    let Ok(c) = cam.single() else { return };
    for mut t in &mut sky {
        t.translation = c.translation;
    }
}

/// Everything that belongs to the current scene (despawned on a scene switch).
#[derive(Component)]
pub struct WorldEntity;

/// Rebuild the scene's meshes when the sim changes worlds (and on the first frame).
fn sync_world(
    mut commands: Commands,
    sim: Res<SimRes>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
    old: Query<Entity, With<WorldEntity>>,
    mut fog: Query<&mut DistanceFog>,
    mut shown: Local<Option<(u32, bool)>>,
    graphics: Option<Res<crate::quality::Graphics>>,
) {
    // On `auto` the preset is picked from the adapter in the first frame's HUD stage:
    // the world waits for it, rather than building the lot finely and again for `low`.
    if graphics.is_some_and(|g| g.detect) {
        return;
    }
    let key = world_key(
        sim.0.scene_gen,
        sim.0.road.is_some(),
        crate::quality::current(),
    );
    if *shown == Some(key) {
        return;
    }
    *shown = Some(key);
    for e in &old {
        commands.entity(e).despawn();
    }
    let base = match &sim.0.road {
        Some(road) => {
            crate::road_view::spawn_road(&mut commands, road, &mut meshes, &mut materials);
            // Aerial perspective: next to nothing within a few hundred metres, a clear tint
            // by 3-5 km, the mountains 15-30 km inland pale silhouettes.
            FogBase::Exponential(ROAD_FOG_DENSITY)
        }
        None => {
            spawn_lot(&mut commands, &sim.0, &mut meshes, &mut materials, key.1);
            // (The lot's grass ends 300 m out: it fades into the horizon before that.)
            FogBase::Linear(160.0, 520.0)
        }
    };
    for mut f in &mut fog {
        f.color = srgb(HORIZON);
        f.falloff = base.falloff(0.0);
    }
    commands.insert_resource(base);
}

/// What the world is built for: the scene, and on the lot whether its geometry is the
/// `low` preset's lighter one. A change rebuilds the world: on the lot also when the
/// quality changes (the governor's steps; auto's first pick is waited for). The cones are drawn again where the simulation has them; the car, the marks
/// and the runs are not the world's. A road scene follows the quality itself
/// (`stream`).
fn world_key(scene_gen: u32, road: bool, q: crate::quality::Preset) -> (u32, bool) {
    (scene_gen, !road && q.coarse_terrain())
}

/// The scene's fog (the top-down camera thins it with its height).
#[derive(Resource, Clone, Copy)]
pub enum FogBase {
    /// Linear from start to end [m].
    Linear(f32, f32),
    /// Exponential, density [1/m].
    Exponential(f32),
}

impl FogBase {
    /// The falloff for a camera `lift` metres above the car (the top-down view).
    pub fn falloff(self, lift: f32) -> FogFalloff {
        match self {
            FogBase::Linear(start, end) => FogFalloff::Linear {
                start: start.max(1.5 * lift),
                end: end.max(4.0 * lift),
            },
            FogBase::Exponential(d) => FogFalloff::Exponential {
                density: d / (1.0 + lift / 150.0),
            },
        }
    }
}

#[derive(Component)]
struct ConeVis(usize);

/// How the cones are drawn: the lot's always, solid; a challenge's (the loop's, the
/// yard's) only while they are out (`course_run::cones_out`), through its place's own
/// see-through material while they come or go and the solid one otherwise.
#[derive(Resource)]
struct ConeLook {
    solid: Handle<StandardMaterial>,
    /// Each challenge's fading material (`challenges::Place::lot`'s order).
    fading: Vec<Handle<StandardMaterial>>,
    /// Where each challenge's cones begin in the sim's list (after the lot's).
    first: Vec<usize>,
    /// One past the last cone.
    end: usize,
}

impl ConeLook {
    /// Where each challenge's cones begin in the sim's list: the courses' own offsets
    /// (`cs`, the lot's courses from `courses::courses`, which places them after the
    /// lot's), in the order of the lot's challenges (`challenges::Place::lot`).
    fn first(cs: &[crate::courses::Course]) -> Vec<usize> {
        crate::challenges::Place::lot()
            .map(|(p, _)| {
                cs.iter()
                    .find(|c| c.place == p)
                    .expect("a course for each place")
                    .cone_offset
            })
            .collect()
    }

    /// A challenge cone's place (its index among the lot's challenges: 0 the loop, 1 the
    /// yard) and how far along its place's list it is (0..1); `None` for a lot cone. (A
    /// place with no cones has an empty range: its cones' index is the next's.)
    fn place(&self, i: usize) -> Option<(usize, f32)> {
        let k = self.first.iter().rposition(|&f| f <= i)?;
        let (a, b) = (
            self.first[k],
            self.first.get(k + 1).copied().unwrap_or(self.end),
        );
        Some((k, (i - a) as f32 / (b - a).max(2).saturating_sub(1) as f32))
    }
}

/// How far a challenge cone is drawn from where it stands [m, up] while its place's
/// cones come out (`fade` 0..1) or go (1..0): it rises out of the ground from its own
/// height below, with a small hop over its spot at the end, the cones of a place one
/// after the other along its list (`along` 0..1). 0 at `fade` 1. Drawing only: the
/// cone itself stands on its spot from the fade's beginning.
pub fn cone_rise(fade: f32, along: f32) -> f32 {
    /// The share of the fade the last cone waits before it begins (a drawing choice).
    const WAIT: f32 = 0.6;
    /// The hop: a cubic that overshoots its end by about a tenth (the usual "back"
    /// easing constant).
    const BACK: f32 = 1.70158;
    let g = (fade * (1.0 + WAIT) - WAIT * along).clamp(0.0, 1.0) - 1.0;
    ((BACK + 1.0) * g * g * g + BACK * g * g) * CONE_HEIGHT as f32
}

/// The HUD's gold (`hud`: the gear, the notes), for the start markers.
const GOLD: [f32; 3] = [1.0, 0.85, 0.2];
/// The same gold as a light (linear, a little under white: a soft warm tint over the
/// sky or the ground that the bloom barely spreads; at twice this it was a glaring shaft
/// under the real sky, toned down at the owner's word), and on the board's face.
const GOLD_LIGHT: [f32; 3] = [1.0, 0.72, 0.08];
const GOLD_BOARD: [f32; 4] = [1.3, 0.98, 0.0, 1.0];
/// The start marker's light: its radius and its height [m] (drawing choices: about a
/// car's width across, tall enough to be seen over the lot's walls and the parked cars
/// from across the lot).
const BEAM_R: f32 = 1.8;
const BEAM_H: f32 = 16.0;
/// How far the light lifts over a car stopped under it [m] (a drawing choice: over a
/// car's roof; its soft foot begins there).
const BEAM_LIFT: f32 = 2.4;

/// A part of a place's start marker (`course_run::start_marker`): the column of light
/// over its start box, or the board beside it.
#[derive(Component)]
struct StartMark {
    place: crate::courses::Place,
    beam: bool,
    /// Where it stands (the light lifts from here).
    at: Vec3,
}

/// The column of light, at the origin: six upright see-through sheets through its axis,
/// each densest along the axis and fading to nothing at its edges, in over its first
/// metre and out upwards, so from any side they add up to a soft-edged column, densest
/// at its middle and near its foot. Vertex colours carry the fade; the material the
/// gold (one colour throughout, so the order the sheets are drawn in does not show).
/// `coarse` (the `low` preset, whose triangle budget the lot's world fills): three sheets
/// of four bands up and four across, 96 triangles in place of 1536, the same foot and
/// fade, less smooth.
fn beam_mesh(coarse: bool) -> Mesh {
    use bevy::asset::RenderAssetUsages;
    use bevy::mesh::{Indices, PrimitiveTopology};
    let (sheets, across): (u32, u32) = if coarse { (3, 4) } else { (6, 8) };
    // The rings' heights (shares of the height): the first a metre up (the foot), then
    // even steps; 16 rings, or 4 on `low`.
    let rings: Vec<f32> = if coarse {
        vec![0.0, 1.0 / 16.0, 0.3, 0.6, 1.0]
    } else {
        (0..=16).map(|r| r as f32 / 16.0).collect()
    };
    let (mut pos, mut nor, mut col, mut idx) = (Vec::new(), Vec::new(), Vec::new(), Vec::new());
    for sheet in 0..sheets {
        let th = sheet as f32 / sheets as f32 * std::f32::consts::PI;
        let (x, z) = (th.cos(), th.sin());
        let base = pos.len() as u32;
        for (ring, &v) in rings.iter().enumerate() {
            // In over the first ring (a soft foot), then thinner upwards, gone at the top.
            let up = if ring == 0 { 0.0 } else { (1.0 - v).powf(1.5) };
            for k in 0..=across {
                let u = 2.0 * k as f32 / across as f32 - 1.0;
                pos.push([x * u * BEAM_R, v * BEAM_H, z * u * BEAM_R]);
                nor.push([-z, 0.0, x]);
                col.push([1.0, 1.0, 1.0, 0.2 * up * (1.0 - u * u).powi(2)]);
            }
        }
        let w = across + 1;
        for ring in 0..rings.len() as u32 - 1 {
            for k in 0..across {
                let (a, b) = (base + ring * w + k, base + ring * w + k + 1);
                let (c, d) = (a + w, b + w);
                idx.extend([a, c, b, b, c, d]);
            }
        }
    }
    Mesh::new(
        PrimitiveTopology::TriangleList,
        RenderAssetUsages::default(),
    )
    .with_inserted_attribute(Mesh::ATTRIBUTE_POSITION, pos)
    .with_inserted_attribute(Mesh::ATTRIBUTE_NORMAL, nor)
    .with_inserted_attribute(Mesh::ATTRIBUTE_COLOR, col)
    .with_inserted_indices(Indices::U32(idx))
}

/// The start board, at the origin on the ground, read by a driver heading +Z (and from
/// the other side): a gold board with "START" in dark letters on one post.
fn start_board_mesh() -> Mesh {
    let mut b = MeshBuilder::new();
    let px = 0.075;
    let w = crate::scenery_view::text_cols("START") as f32 * px + 0.36;
    let (mid, half_h) = (2.75, 0.42);
    b.colour = [0.16, 0.16, 0.18, 1.0];
    cylinder(&mut b, Vec3::ZERO, Vec3::Y, mid - half_h, 0.05, 8);
    // A dark frame behind the gold face.
    b.cuboid(
        Vec3::new(0.0, mid, 0.0),
        Vec3::new(0.5 * w + 0.05, half_h + 0.05, 0.02),
        Quat::IDENTITY,
    );
    b.colour = GOLD_BOARD;
    b.cuboid(
        Vec3::new(0.0, mid, 0.0),
        Vec3::new(0.5 * w, half_h, 0.035),
        Quat::IDENTITY,
    );
    b.colour = [0.07, 0.07, 0.08, 1.0];
    for fwd in [-Vec3::Z, Vec3::Z] {
        circuit_view::board_text(
            &mut b,
            Vec3::new(0.0, mid, 0.0) + fwd * 0.01,
            fwd,
            "START",
            px,
        );
    }
    b.build()
}

const PAINT: [f32; 4] = [0.97, 0.97, 0.93, 1.0];
const PAINT_Y: [f32; 4] = [1.0, 0.82, 0.1, 1.0];
const CONCRETE: [f32; 4] = [0.78, 0.76, 0.72, 1.0];
const GRASS: [f32; 4] = [0.30, 0.70, 0.22, 1.0];
pub(crate) const GRASS_OUT: [f32; 4] = [0.36, 0.66, 0.25, 1.0];
const KERB_R: [f32; 4] = [0.88, 0.12, 0.12, 1.0];
const KERB_W: [f32; 4] = [0.96, 0.96, 0.96, 1.0];
const POLE: [f32; 4] = [0.35, 0.38, 0.45, 1.0];
const LAMP: [f32; 4] = [1.0, 0.95, 0.6, 1.0];
const BOLLARD: [f32; 4] = [1.0, 0.78, 0.05, 1.0];

fn ground_quad(b: &mut MeshBuilder, x0: f32, z0: f32, x1: f32, z1: f32, y: f32) {
    b.quad(
        Vec3::new(x0, y, z0),
        Vec3::new(x1, y, z0),
        Vec3::new(x1, y, z1),
        Vec3::new(x0, y, z1),
        Some(Vec3::new((x0 + x1) * 0.5, y - 1.0, (z0 + z1) * 0.5)),
    );
}

/// Painted strip from `a` to `b` (ground XZ), width `w`.
/// A painted line from `a` to `c`, `w` wide, in pieces of half a metre at most (so its
/// wear can vary along it, `ground_look::worn_paint`).
fn paint_line(b: &mut MeshBuilder, a: Vec2, c: Vec2, w: f32, y: f32) {
    let d = (c - a).normalize_or_zero();
    let n = Vec2::new(-d.y, d.x) * (w * 0.5);
    let p = |v: Vec2| Vec3::new(v.x, y, v.y);
    let pieces = (a.distance(c) / 0.5).ceil().max(1.0) as usize;
    for k in 0..pieces {
        let (a, c) = (
            a.lerp(c, k as f32 / pieces as f32),
            a.lerp(c, (k + 1) as f32 / pieces as f32),
        );
        b.quad(
            p(a + n),
            p(c + n),
            p(c - n),
            p(a - n),
            Some(Vec3::new(a.x, y - 1.0, a.y)),
        );
    }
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
    b.quad(
        p(-2.5, -0.25),
        p(1.0, -0.25),
        p(1.0, 0.25),
        p(-2.5, 0.25),
        Some(below),
    );
    b.tri(p(1.0, -0.8), p(2.6, 0.0), p(1.0, 0.8), Some(below));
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
    b.cuboid(
        top + Vec3::new(1.6, 0.15, 0.0),
        Vec3::new(0.45, 0.08, 0.2),
        Quat::IDENTITY,
    );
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
        (
            GroundKind::Island,
            Feature::Block {
                x,
                z,
                half_x,
                half_z,
                yaw,
                height,
                ..
            },
        ) => {
            let (c, yaw, hx, hz, h) = (
                Vec2::new(x as f32, z as f32),
                yaw as f32,
                half_x as f32,
                half_z as f32,
                height as f32,
            );
            let kerb = 0.15;
            // Concrete kerb ring with square faces, grass inside.
            b.colour = CONCRETE;
            frustum(
                b,
                c,
                yaw,
                [-hx, hx, -hz, -hz + kerb],
                [-hx, hx, -hz, -hz + kerb],
                0.0,
                h,
            );
            frustum(
                b,
                c,
                yaw,
                [-hx, hx, hz - kerb, hz],
                [-hx, hx, hz - kerb, hz],
                0.0,
                h,
            );
            frustum(
                b,
                c,
                yaw,
                [-hx, -hx + kerb, -hz + kerb, hz - kerb],
                [-hx, -hx + kerb, -hz + kerb, hz - kerb],
                0.0,
                h,
            );
            frustum(
                b,
                c,
                yaw,
                [hx - kerb, hx, -hz + kerb, hz - kerb],
                [hx - kerb, hx, -hz + kerb, hz - kerb],
                0.0,
                h,
            );
            b.colour = GRASS;
            let i = [-hx + kerb, hx - kerb, -hz + kerb, hz - kerb];
            frustum(b, c, yaw, i, i, 0.0, h - 0.01);
        }
        (
            GroundKind::KerbStrip,
            Feature::Block {
                x,
                z,
                half_x,
                half_z,
                yaw,
                height,
                edge,
            },
        ) => {
            let (c, yaw, hx, hz, h) = (
                Vec2::new(x as f32, z as f32),
                yaw as f32,
                half_x as f32,
                half_z as f32,
                height as f32,
            );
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
                frustum(
                    b,
                    c,
                    yaw,
                    [x0, x1, -hz, hz],
                    [t0, t1, -hz + w, hz - w],
                    0.0,
                    h,
                );
            }
        }
        (
            GroundKind::Platform,
            Feature::Block {
                x,
                z,
                half_x,
                half_z,
                yaw,
                height,
                ..
            },
        ) => {
            let (c, yaw, hx, hz, h) = (
                Vec2::new(x as f32, z as f32),
                yaw as f32,
                half_x as f32,
                half_z as f32,
                height as f32,
            );
            b.colour = [0.62, 0.60, 0.57, 1.0];
            frustum(b, c, yaw, [-hx, hx, -hz, hz], [-hx, hx, -hz, hz], 0.0, h);
            // Yellow edge lines on top (not on the ramp side).
            b.colour = PAINT_Y;
            let e = 0.12;
            for r in [
                [-hx, hx, -hz, -hz + e],
                [-hx, hx, hz - e, hz],
                [hx - e, hx, -hz, hz],
            ] {
                frustum(b, c, yaw, r, r, h, h + 0.004);
            }
        }
        (
            GroundKind::DroppedKerb | GroundKind::PlatformRamp,
            Feature::Ramp {
                x,
                z,
                half_x,
                half_z,
                yaw,
                height,
            },
        ) => {
            let (c, yaw, hx, hz, h) = (
                Vec2::new(x as f32, z as f32),
                yaw as f32,
                half_x as f32,
                half_z as f32,
                height as f32,
            );
            b.colour = if kind == GroundKind::DroppedKerb {
                CONCRETE
            } else {
                [0.55, 0.53, 0.50, 1.0]
            };
            let p = |lx: f32, y: f32, lz: f32| {
                let w = to_world(c, yaw, lx, lz);
                Vec3::new(w.x, y, w.y)
            };
            let inside = p(hx * 0.5, h * 0.25, 0.0);
            // Slope, two side triangles, high end face.
            b.quad(
                p(-hx, 0.0, -hz),
                p(hx, h, -hz),
                p(hx, h, hz),
                p(-hx, 0.0, hz),
                Some(inside),
            );
            b.tri(
                p(-hx, 0.0, -hz),
                p(hx, 0.0, -hz),
                p(hx, h, -hz),
                Some(inside),
            );
            b.tri(p(-hx, 0.0, hz), p(hx, 0.0, hz), p(hx, h, hz), Some(inside));
            b.quad(
                p(hx, 0.0, -hz),
                p(hx, h, -hz),
                p(hx, h, hz),
                p(hx, 0.0, hz),
                Some(inside),
            );
        }
        (
            GroundKind::SpeedBump,
            Feature::Bump {
                x,
                z,
                half_x,
                half_z,
                yaw,
                height,
                side,
                ..
            },
        ) => {
            // Raised-cosine profile, yellow/black chunks across the lane.
            let (c, yaw, hx, hz, h, side) = (
                Vec2::new(x as f32, z as f32),
                yaw as f32,
                half_x as f32,
                half_z as f32,
                height as f32,
                side as f32,
            );
            let n = ((2.0 * hz) / 0.6).round().max(1.0) as usize;
            let step = 2.0 * hz / n as f32;
            let nx = 10;
            for k in 0..n {
                let (z0, z1) = (-hz + step * k as f32, -hz + step * (k + 1) as f32);
                b.colour = if k % 2 == 0 {
                    PAINT_Y
                } else {
                    [0.08, 0.08, 0.08, 1.0]
                };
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

pub(crate) fn tree(b: &mut MeshBuilder, c: Vec3, h: f32, kind: usize) {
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
        ball(
            b,
            c + Vec3::Y * h * 0.62,
            h * 0.33,
            Vec3::new(1.0, 0.85, 1.0),
        );
    }
}

pub fn cone_mesh() -> Mesh {
    let (cone_base, cone_height) = (CONE_BASE as f32, CONE_HEIGHT as f32);
    let mut b = MeshBuilder::new();
    // Square rubber base.
    b.colour = [0.08, 0.08, 0.09, 1.0];
    b.cuboid(
        Vec3::new(0.0, 0.015, 0.0),
        Vec3::new(cone_base + 0.02, 0.015, cone_base + 0.02),
        Quat::IDENTITY,
    );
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

/// The lot's world; `coarse`: the `low` preset's lighter geometry (`world_key`).
fn spawn_lot(
    commands: &mut Commands,
    sim: &crate::sim::Sim,
    meshes: &mut Assets<Mesh>,
    materials: &mut Assets<StandardMaterial>,
    coarse: bool,
) {
    let layout: &Layout = &sim.layout;
    let vcol = materials.add(StandardMaterial {
        base_color: Color::WHITE,
        perceptual_roughness: 0.85,
        ..default()
    });
    let (hx, hz) = (LOT_HALF_X as f32, LOT_HALF_Z as f32);

    // Ground: grass around (not under the places outside the walls, which draw their
    // own ground: the training area's holes and the circuit's dips go below it),
    // asphalt inside.
    let mut g = MeshBuilder::new();
    g.colour = GRASS_OUT;
    let outer = [
        -hx - 220.0,
        circuit::BOUNDS[1] as f32 + 120.0,
        -hz - 220.0,
        test_yard::BOUNDS[3] as f32 + 120.0,
    ];
    let holes = place_rects();
    let mut xs = vec![outer[0], outer[1]];
    let mut zs = vec![outer[2], outer[3]];
    for r in &holes {
        xs.extend([r[0], r[1]]);
        zs.extend([r[2], r[3]]);
    }
    for v in [&mut xs, &mut zs] {
        v.sort_by(f32::total_cmp);
        v.dedup();
    }
    for k in 0..zs.len() - 1 {
        for i in 0..xs.len() - 1 {
            let (xm, zm) = (0.5 * (xs[i] + xs[i + 1]), 0.5 * (zs[k] + zs[k + 1]));
            if !holes
                .iter()
                .any(|r| xm > r[0] && xm < r[1] && zm > r[2] && zm < r[3])
            {
                ground_quad(&mut g, xs[i], zs[k], xs[i + 1], zs[k + 1], -0.02);
            }
        }
    }
    commands.spawn((
        WorldEntity,
        Mesh3d(meshes.add(g.build())),
        MeshMaterial3d(vcol.clone()),
    ));
    // The asphalt (`ground_look`): a fine grid of tones, and laid over it the repairs and
    // the pad under the cone circle, and blended over those oil stains, sealed cracks and
    // tyre marks. (Flat on the ground: casts no shadow.) On `low` a coarser grid, no
    // blended marks and the parked cars as boxes.
    let cc = Vec2::new(
        layout.circle_centre[0] as f32,
        layout.circle_centre[1] as f32,
    );
    let circle = (cc, layout.circle_radius as f32);
    let rr = layout.circle_radius as f32 + ground_look::PAD_MARGIN;
    let asphalt = ground_look::lot_grid(hx, hz, coarse);
    let mut flat = ground_look::FlatMesh::default();
    asphalt.emit(&mut flat, 0.0, |_, _| true);
    let slalom: Vec<Vec2> = layout.cones[..layout.slalom_cones]
        .iter()
        .map(|c| Vec2::new(c[0] as f32, c[1] as f32))
        .collect();
    let (details, marks) = ground_look::lot_details(circle, &slalom);
    info!(
        "lot asphalt: {} triangles in the grid, {} laid over it, {} of marks",
        flat.triangles(),
        details.pos.len() / 3,
        marks.pos.len() / 3
    );
    for m in [flat.build(), details.build()] {
        commands.spawn((
            WorldEntity,
            Mesh3d(meshes.add(m)),
            MeshMaterial3d(vcol.clone()),
            bevy::light::NotShadowCaster,
        ));
    }
    let blended = materials.add(StandardMaterial {
        base_color: Color::WHITE,
        perceptual_roughness: 0.85,
        alpha_mode: AlphaMode::Blend,
        ..default()
    });
    if !coarse {
        commands.spawn((
            WorldEntity,
            Mesh3d(meshes.add(marks.build())),
            MeshMaterial3d(blended),
            bevy::light::NotShadowCaster,
        ));
    }

    // Paint.
    let mut p = MeshBuilder::new();
    p.colour = PAINT;
    for (a, c) in &layout.lines {
        paint_line(
            &mut p,
            Vec2::new(a[0] as f32, a[1] as f32),
            Vec2::new(c[0] as f32, c[1] as f32),
            0.12,
            0.004,
        );
    }
    for a in &layout.arrows {
        arrow(
            &mut p,
            Vec2::new(a.c[0] as f32, a.c[1] as f32),
            a.yaw as f32,
            0.004,
        );
    }
    // Yellow dashed centre line and the circle line.
    p.colour = PAINT_Y;
    let mut x = -70.0f32;
    while x < 85.0 {
        if !(cc.x - rr..cc.x + rr).contains(&x) {
            paint_line(
                &mut p,
                Vec2::new(x, 12.0),
                Vec2::new(x + 3.0, 12.0),
                0.15,
                0.004,
            );
            paint_line(
                &mut p,
                Vec2::new(x, -12.0),
                Vec2::new(x + 3.0, -12.0),
                0.15,
                0.004,
            );
        }
        x += 6.0;
    }
    let r = layout.circle_radius as f32;
    for k in 0..48 {
        let a0 = k as f32 / 48.0 * std::f32::consts::TAU;
        let a1 = (k + 1) as f32 / 48.0 * std::f32::consts::TAU;
        paint_line(
            &mut p,
            cc + Vec2::new(a0.cos(), a0.sin()) * r,
            cc + Vec2::new(a1.cos(), a1.sin()) * r,
            0.15,
            0.005,
        );
    }
    // "START" box in yellow is already in the lines; slalom gate marks.
    for c in &layout.cones[..layout.slalom_cones] {
        let v = Vec2::new(c[0] as f32, c[1] as f32);
        paint_line(
            &mut p,
            v - Vec2::new(0.4, 0.0),
            v + Vec2::new(0.4, 0.0),
            0.1,
            0.005,
        );
    }
    // Worn: each piece of paint a little thinner or thicker, the asphalt under it
    // showing through, most in the wheel paths.
    for t in (0..p.pos.len()).step_by(3) {
        let m = (Vec3::from(p.pos[t]) + Vec3::from(p.pos[t + 1]) + Vec3::from(p.pos[t + 2])) / 3.0;
        let c = ground_look::worn_paint(
            p.col[t],
            ground_look::lot_under(&asphalt, circle, m.x, m.z),
            m.x,
            m.z,
        );
        p.col[t..t + 3].fill(c);
    }
    commands.spawn((
        WorldEntity,
        Mesh3d(meshes.add(p.build())),
        MeshMaterial3d(vcol.clone()),
        bevy::light::NotShadowCaster,
    ));

    // Walls, islands, kerbs, poles, parked cars, trees.
    let mut s = MeshBuilder::new();
    for ob in &layout.obstacles {
        if let (ObstacleKind::Wall, Shape::Aabb { c, half }) = (ob.kind, ob.shape) {
            s.colour = CONCRETE;
            s.cuboid(
                Vec3::new(c[0] as f32, 0.3, c[1] as f32),
                Vec3::new(half[0] as f32, 0.3, half[1] as f32),
                Quat::IDENTITY,
            );
            // Yellow/black hazard cap.
            s.colour = PAINT_Y;
            s.cuboid(
                Vec3::new(c[0] as f32, 0.62, c[1] as f32),
                Vec3::new(half[0] as f32, 0.02, half[1] as f32),
                Quat::IDENTITY,
            );
        }
    }
    // Raised ground, drawn from the same feature data the physics uses.
    for g in &layout.ground {
        ground_feature(&mut s, g.kind, &g.feature);
    }
    let terrain = sim.terrain.as_ref();
    for p in &layout.shrubs {
        let h = terrain.height(p[0], p[1]) as f32;
        s.colour = [0.2, 0.55, 0.2, 1.0];
        ball(
            &mut s,
            Vec3::new(p[0] as f32, h + 0.3, p[1] as f32),
            0.6,
            Vec3::new(1.0, 0.7, 1.0),
        );
    }
    for (c, r, on_island) in &layout.poles {
        let h = terrain.height(c[0], c[1]) as f32;
        light_pole(
            &mut s,
            Vec2::new(c[0] as f32, c[1] as f32),
            h,
            *r as f32,
            *on_island,
        );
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
        let h = 5.0 + rnd() * 6.0;
        // (None in the training area.)
        if !near_area(pos) {
            tree(&mut s, pos, h, k);
        }
    }
    // Trees round the training area, outside it.
    for k in 0..60 {
        let t = rnd();
        let off = 8.0 + rnd() * 25.0;
        let (x0, x1) = (training::AREA_X[0] as f32, training::AREA_X[1] as f32);
        let az = training::AREA_HALF_Z as f32;
        let pos = match k % 3 {
            0 => Vec3::new(x0 - off, 0.0, (2.0 * t - 1.0) * (az + 20.0)),
            1 => Vec3::new(x0 + t * (x1 - x0 - 12.0), 0.0, -az - off),
            _ => Vec3::new(x0 + t * (x1 - x0 - 12.0), 0.0, az + off),
        };
        let h = 5.0 + rnd() * 6.0;
        if !near_area(pos) {
            tree(&mut s, pos, h, k);
        }
    }
    // Trees round the circuit and the yard, outside them (their own sequence, so the
    // lot's and the training area's trees stay where they were).
    let mut seed2: u32 = 4242;
    let mut rnd2 = move || {
        seed2 = seed2.wrapping_mul(1664525).wrapping_add(1013904223);
        (seed2 >> 8) as f32 / (1u32 << 24) as f32
    };
    let [_, c, y] = place_rects();
    for k in 0..90 {
        let (t, off) = (rnd2(), 8.0 + rnd2() * 25.0);
        let pos = match k % 5 {
            0 => Vec3::new(c[1] + off, 0.0, c[2] + t * (c[3] - c[2])),
            1 => Vec3::new(c[0] + t * (c[1] - c[0]), 0.0, c[2] - off),
            2 => Vec3::new(c[0] + t * (c[1] - c[0]), 0.0, c[3] + off),
            3 => Vec3::new(y[0] + t * (y[1] - y[0]), 0.0, y[3] + off),
            _ => Vec3::new(y[0] - off, 0.0, y[2] + t * (y[3] - y[2])),
        };
        let h = 5.0 + rnd2() * 6.0;
        if !near_area(pos) {
            tree(&mut s, pos, h, k);
        }
    }
    commands.spawn((
        WorldEntity,
        Mesh3d(meshes.add(s.build())),
        MeshMaterial3d(vcol.clone()),
    ));

    // The parked cars: the real-road scenes' vehicles (`parking::mesh`), merged into one
    // body mesh and one glass mesh with the scenes' two vehicle materials.
    // (On `low`: two boxes each, as the road scenes draw them, in the body mesh.)
    let (mut body, mut glass) = (MeshBuilder::new(), MeshBuilder::new());
    for pc in &layout.parked {
        let pos = Vec3::new(pc.at[0] as f32, 0.0, pc.at[1] as f32);
        let rot = Quat::from_rotation_y(pc.yaw as f32);
        if coarse {
            for (c, h, col) in crate::vehicles::low_boxes(pc.kind, pc.colour) {
                body.colour = col;
                body.cuboid(pos + rot * c, h, rot);
            }
            continue;
        }
        let vm = crate::parking::mesh(pc.kind, pc.colour);
        crate::parking::append(&mut body, &vm.body, pos, rot);
        crate::parking::append(&mut glass, &vm.glass, pos, rot);
    }
    info!(
        "lot: {} parked cars, {} triangles, 2 draw calls",
        layout.parked.len(),
        (body.pos.len() + glass.pos.len()) / 3
    );
    let paint = materials.add(StandardMaterial {
        base_color: Color::WHITE,
        perceptual_roughness: 0.5,
        ..default()
    });
    let glass_mat = materials.add(StandardMaterial {
        base_color: Color::WHITE,
        perceptual_roughness: 0.12,
        reflectance: 0.7,
        ..default()
    });
    // (Indexed: corners of one flat face share their vertices.)
    let mut verts = 0;
    for (m, mat) in [(body, paint), (glass, glass_mat)] {
        let (mesh, v) = crate::meshes::indexed(&m, 0..m.pos.len() / 3, None);
        verts += v;
        commands.spawn((WorldEntity, Mesh3d(meshes.add(mesh)), MeshMaterial3d(mat)));
    }
    info!("lot: parked cars on {verts} vertices");

    // The places outside the gates: the training area (west), the circuit (east), the
    // yard (south); their flat ground as indexed meshes of its own (no shadow).
    let mut a = MeshBuilder::new();
    let flat = training_view::build(&mut a, training::Area::shared(), coarse);
    let n_area = a.pos.len() / 3;
    // The Scrub Loop: its ground and what stands on it flat-shaded (the land shows its
    // facets), a mesh of its own; the gate's floor with the flat grounds.
    let n_before = a.pos.len() / 3;
    let mut loop_mesh = MeshBuilder::new();
    circuit_view::ground(&mut loop_mesh, circuit::Circuit::shared(), coarse);
    let n_loop_ground = loop_mesh.pos.len() / 3;
    let flat_c = circuit_view::build(&mut loop_mesh, circuit::Circuit::shared(), terrain, coarse);
    let n_circuit = loop_mesh.pos.len() / 3;
    debug_assert_eq!(a.pos.len() / 3, n_before);
    let flat_y = test_yard_view::build(&mut a, test_yard::TestYard::shared(), terrain, coarse);
    info!(
        "places: training area {} triangles of flat ground, {} of pieces, stones and paint; \
         circuit {} flat, {} the rest; yard {} flat, {} the rest",
        flat.triangles(),
        n_area,
        flat_c.triangles(),
        n_circuit,
        flat_y.triangles(),
        a.pos.len() / 3 - n_area
    );
    // The loop's ground casts shadows only where it is steep (a bank, a windrow, a berm);
    // what stands on it always.
    let steep = |t: usize| t >= n_loop_ground || loop_mesh.nor[3 * t][1] < 0.97;
    let (casting, v0) = crate::meshes::indexed(&loop_mesh, (0..n_circuit).filter(|&t| steep(t)), None);
    let (lying, v1) = crate::meshes::indexed(&loop_mesh, (0..n_circuit).filter(|&t| !steep(t)), None);
    info!(
        "circuit: {} triangles of ground, {} standing on it, on {} vertices",
        n_loop_ground,
        n_circuit - n_loop_ground,
        v0 + v1
    );
    commands.spawn((
        WorldEntity,
        Mesh3d(meshes.add(casting)),
        MeshMaterial3d(vcol.clone()),
    ));
    commands.spawn((
        WorldEntity,
        Mesh3d(meshes.add(lying)),
        MeshMaterial3d(vcol.clone()),
        bevy::light::NotShadowCaster,
    ));
    // Indexed, the ground's normals smoothed over creases under 35° (the pieces are cut
    // into many triangles sharing their corners; flat-shaded, a bumpy piece showed every
    // physics facet). Triangles lying flat within 15 cm of the land's level cast no
    // shadow: they have nothing to shade but the ground they are.
    let low_flat = |t: usize| {
        let p = &a.pos[3 * t..3 * t + 3];
        p.iter().all(|v| v[1].abs() < 0.15) && a.nor[3 * t][1] > 0.95
    };
    let n = a.pos.len() / 3;
    let crease = Some(35f32.to_radians().cos());
    let (casting, v0) = crate::meshes::indexed(&a, (0..n).filter(|&t| !low_flat(t)), crease);
    let (lying, v1) = crate::meshes::indexed(&a, (0..n).filter(|&t| low_flat(t)), crease);
    info!(
        "places: {} triangles of pieces, stones and paint on {} vertices (3 a triangle \
         unindexed), {} of them casting shadows",
        n,
        v0 + v1,
        (0..n).filter(|&t| !low_flat(t)).count()
    );
    commands.spawn((
        WorldEntity,
        Mesh3d(meshes.add(casting)),
        MeshMaterial3d(vcol.clone()),
    ));
    commands.spawn((
        WorldEntity,
        Mesh3d(meshes.add(lying)),
        MeshMaterial3d(vcol.clone()),
        bevy::light::NotShadowCaster,
    ));
    // The Test Yard's guide marks: faint tyre lines of the way round, blended over the
    // asphalt (drawing only; on every preset).
    let guide = test_yard_view::guide_marks(test_yard::TestYard::shared(), terrain);
    info!("yard: guide marks {} triangles", guide.triangles());
    commands.spawn((
        WorldEntity,
        Mesh3d(meshes.add(guide.build())),
        MeshMaterial3d(materials.add(StandardMaterial {
            base_color: Color::WHITE,
            perceptual_roughness: 0.85,
            alpha_mode: AlphaMode::Blend,
            ..default()
        })),
        bevy::light::NotShadowCaster,
    ));
    let mut flat = flat;
    flat.append(flat_c);
    flat.append(flat_y);
    commands.spawn((
        WorldEntity,
        Mesh3d(meshes.add(flat.build())),
        MeshMaterial3d(vcol.clone()),
        bevy::light::NotShadowCaster,
    ));

    // Cones. (The lot's courses, built once here: the cones' places in the list and the
    // start markers' boxes.)
    let courses = crate::courses::courses(layout.lot_cones);
    let cone = meshes.add(cone_mesh());
    let cone_mat = materials.add(StandardMaterial {
        base_color: Color::WHITE,
        perceptual_roughness: 0.5,
        ..default()
    });
    let look = ConeLook {
        solid: cone_mat.clone(),
        fading: crate::challenges::Place::lot()
            .map(|_| {
                materials.add(StandardMaterial {
                    base_color: Color::WHITE,
                    perceptual_roughness: 0.5,
                    alpha_mode: AlphaMode::Blend,
                    ..default()
                })
            })
            .collect(),
        first: ConeLook::first(&courses),
        end: sim.cones.len(),
    };
    for (i, c) in sim.cones.iter().enumerate() {
        let p = c.base_position();
        commands.spawn((
            WorldEntity,
            ConeVis(i),
            Mesh3d(cone.clone()),
            MeshMaterial3d(cone_mat.clone()),
            Transform::from_xyz(p.x as f32, p.y as f32, p.z as f32),
            // (A challenge's cones show when they come out: `update_cones`.)
            if look.place(i).is_some() {
                Visibility::Hidden
            } else {
                Visibility::Inherited
            },
        ));
    }
    commands.insert_resource(look);

    // The start markers: over each place's start box a column of light, and a board on
    // the left of its exit edge (drawn only: nothing to hit).
    let beam = meshes.add(beam_mesh(coarse));
    let board = meshes.add(start_board_mesh());
    // (Unlit: the board keeps the HUD's gold whichever way the sun stands.)
    let board_mat = materials.add(StandardMaterial {
        base_color: Color::WHITE,
        unlit: true,
        ..default()
    });
    // (Each challenge's box is its course's, its board where its entry puts it:
    // `challenges::Challenge::board`.)
    for ((place, ch), course) in crate::challenges::Place::lot().zip(&courses) {
        let sb = course.start_box;
        let (side, turn) = (ch.board)(sb);
        let on = |x: f64, z: f64| Vec3::new(x as f32, sim.terrain.height(x, z) as f32, z as f32);
        let mid = on(0.5 * (sb[0] + sb[1]), 0.5 * (sb[2] + sb[3]));
        commands.spawn((
            WorldEntity,
            StartMark {
                place,
                beam: true,
                at: mid,
            },
            Mesh3d(beam.clone()),
            MeshMaterial3d(materials.add(StandardMaterial {
                base_color: Color::NONE,
                unlit: true,
                fog_enabled: false,
                cull_mode: None,
                alpha_mode: AlphaMode::Blend,
                ..default()
            })),
            Transform::from_translation(mid),
            Visibility::Hidden,
            bevy::light::NotShadowCaster,
            bevy::light::NotShadowReceiver,
        ));
        let at = on(side, sb[3]);
        commands.spawn((
            WorldEntity,
            StartMark {
                place,
                beam: false,
                at,
            },
            Mesh3d(board.clone()),
            MeshMaterial3d(board_mat.clone()),
            Transform::from_translation(at).with_rotation(Quat::from_rotation_y(turn)),
            Visibility::Hidden,
            bevy::light::NotShadowReceiver,
        ));
        // On the minimap: a gold dot at the box.
        crate::minimap::spawn_dot(commands, meshes, materials, mid, GOLD);
    }
}

/// The places outside the walls (x0, x1, z0, z1): the training area, the circuit, the
/// yard.
fn place_rects() -> [[f32; 4]; 3] {
    let (az, c, y) = (
        training::AREA_HALF_Z as f32,
        circuit::BOUNDS,
        test_yard::BOUNDS,
    );
    [
        [
            training::AREA_X[0] as f32,
            training::AREA_X[1] as f32,
            -az,
            az,
        ],
        [c[0] as f32, c[1] as f32, c[2] as f32, c[3] as f32],
        [y[0] as f32, y[1] as f32, y[2] as f32, y[3] as f32],
    ]
}

/// Whether a tree at `p` would stand in a place outside the walls (or within 6 m of it).
fn near_area(p: Vec3) -> bool {
    place_rects()
        .iter()
        .any(|r| p.x > r[0] - 6.0 && p.x < r[1] + 6.0 && p.z > r[2] - 6.0 && p.z < r[3] + 6.0)
}

/// Sun with shadows (shared by every scene).
fn spawn_sun(mut commands: Commands) {
    let real_sky = crate::sky::enabled();
    commands.spawn((
        DirectionalLight {
            // The real sky (`sky.rs`): sunlight above the air (Bevy's `RAW_SUNLIGHT`, the
            // solar constant's 130 000 lux), dimmed and coloured by the atmosphere on its
            // way down; `sky.rs` points it. Else the painted midday's sun.
            illuminance: if real_sky {
                bevy::light::light_consts::lux::RAW_SUNLIGHT
            } else {
                PAINTED_SUN_LUX
            },
            shadow_maps_enabled: true,
            color: if real_sky {
                Color::WHITE
            } else {
                PAINTED_SUN_COLOUR
            },
            ..default()
        },
        Transform::from_xyz(0.0, 0.0, 0.0).looking_to(PAINTED_SUN_DIR, Vec3::Y),
        CascadeShadowConfigBuilder {
            num_cascades: 3,
            first_cascade_far_bound: 14.0,
            maximum_distance: 140.0,
            ..default()
        }
        .build(),
    ));
    if real_sky {
        // (the atmosphere's environment light lights the shaded side)
        return;
    }
    spawn_fill(&mut commands);
}

/// The painted midday sun's direction (the real sky's follows the clock, `sky::update_sun`).
const PAINTED_SUN_DIR: Vec3 = Vec3::new(-0.45, -0.8, 0.35);
/// The painted sun's colour.
const PAINTED_SUN_COLOUR: Color = Color::srgb(1.0, 0.97, 0.9);

fn spawn_fill(commands: &mut Commands) {
    // The light the sunlit ground and the sky throw back onto the faces turned away from
    // the sun: a low, warm light from the opposite side, no shadows. (With the ambient
    // light alone a cream wall facing south or west read dark grey, 30 % of white, its
    // sunlit side 90 %: the Castel di Tusa station's front; now about 65 %.)
    commands.spawn((
        SkyFill,
        // (on the minimap's layer too: it lights the map as it lights the road)
        bevy::camera::visibility::RenderLayers::from_layers(&[0, crate::minimap::MAP_LAYER]),
        DirectionalLight {
            illuminance: 3000.0,
            shadow_maps_enabled: false,
            color: Color::srgb(1.0, 0.95, 0.88),
            ..default()
        },
        Transform::from_xyz(0.0, 0.0, 0.0).looking_to(Vec3::new(0.6, -0.3, -0.47), Vec3::Y),
    ));
}

/// The sun's fill on the shaded side (`spawn_sun`): no shadows, whatever the quality.
#[derive(Component)]
pub struct SkyFill;

#[allow(clippy::type_complexity)]
fn update_cones(
    sim: Res<SimRes>,
    runs: Res<crate::course_run::Runs>,
    look: Option<Res<ConeLook>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
    mut q: Query<(
        &ConeVis,
        &mut Transform,
        &mut Visibility,
        &mut MeshMaterial3d<StandardMaterial>,
    )>,
    // Each challenge's fade this frame (kept, so a frame allocates nothing).
    mut fades: Local<Vec<Option<f32>>>,
) {
    let Some(look) = look else {
        return;
    };
    // Each place's cones: not there, coming or going (see-through, by so much), or out.
    fades.clear();
    fades.extend(
        crate::challenges::Place::lot()
            .map(|(p, _)| crate::course_run::cones_out(&runs, p).map(|f| f as f32)),
    );
    for (k, f) in fades.iter().enumerate() {
        let Some(f) = f.filter(|f| *f < 1.0) else {
            continue;
        };
        if materials
            .get(&look.fading[k])
            .is_some_and(|m| m.base_color.alpha() != f)
        {
            if let Some(mut m) = materials.get_mut(&look.fading[k]) {
                m.base_color = Color::srgba(1.0, 1.0, 1.0, f);
            }
        }
    }
    for (cv, mut t, mut vis, mut mat) in &mut q {
        let Some(c) = sim.0.cones.get(cv.0) else {
            continue;
        };
        let (show, lift, want) = match look.place(cv.0) {
            None => (true, 0.0, &look.solid),
            Some((k, along)) => match fades[k] {
                None => (false, 0.0, &look.solid),
                Some(f) if f >= 1.0 => (true, 0.0, &look.solid),
                Some(f) => (true, cone_rise(f, along), &look.fading[k]),
            },
        };
        let v = if show {
            Visibility::Inherited
        } else {
            Visibility::Hidden
        };
        if *vis != v {
            *vis = v;
        }
        if !show {
            continue;
        }
        if mat.0 != *want {
            mat.0 = want.clone();
        }
        let p = c.base_position();
        let r = c.q.quaternion();
        t.translation = Vec3::new(p.x as f32, p.y as f32 + lift, p.z as f32);
        t.rotation = Quat::from_xyzw(r.i as f32, r.j as f32, r.k as f32, r.w as f32);
    }
}

/// The start markers follow the runs (`course_run::start_marker`): shown while no run
/// is under way in their place; with the car stopped in the box the light lifts over
/// it and pulses; after the start they go as the cones come out.
fn update_start_marks(
    time: Res<Time>,
    runs: Res<crate::course_run::Runs>,
    mut materials: ResMut<Assets<StandardMaterial>>,
    mut q: Query<(
        &StartMark,
        &mut Transform,
        &mut Visibility,
        &MeshMaterial3d<StandardMaterial>,
    )>,
    // Per challenge (`challenges::Place::lot`'s order: the loop, the yard): how much
    // shows and how far the light is lifted, both eased (0..1).
    mut eased: Local<Vec<[f32; 2]>>,
) {
    let dt = time.delta_secs();
    eased.resize(crate::challenges::Place::lot().count(), [0.0; 2]);
    for (k, (place, _)) in crate::challenges::Place::lot().enumerate() {
        let (level, pulse) = crate::course_run::start_marker(&runs, place);
        let want = [level as f32, if pulse { 1.0 } else { 0.0 }];
        for (e, w) in eased[k].iter_mut().zip(want) {
            // (0.4 s from one end to the other: a drawing choice.)
            *e += (w - *e).clamp(-dt / 0.4, dt / 0.4);
        }
    }
    // The pulse: a slow breath, 0.8 Hz, a quarter of the light's density either way.
    let breath = (time.elapsed_secs() * 0.8 * std::f32::consts::TAU).sin();
    for (mark, mut t, mut vis, mat) in &mut q {
        let Some([level, lifted]) = mark.place.lot_index().map(|k| eased[k]) else {
            continue;
        };
        let v = if level > 0.003 {
            Visibility::Inherited
        } else {
            Visibility::Hidden
        };
        if *vis != v {
            *vis = v;
        }
        if level <= 0.003 {
            continue;
        }
        if mark.beam {
            let at = mark.at + Vec3::Y * (BEAM_LIFT * lifted * lifted * (3.0 - 2.0 * lifted));
            if t.translation != at {
                t.translation = at;
            }
            let [r, g, b] = GOLD_LIGHT;
            let c = Color::linear_rgba(r, g, b, level * (1.0 + 0.25 * lifted * breath) / 1.25);
            if materials.get(&mat.0).is_some_and(|m| m.base_color != c) {
                if let Some(mut m) = materials.get_mut(&mat.0) {
                    m.base_color = c;
                }
            }
        } else {
            // The board grows out of its post's foot.
            let s = Vec3::splat(level * level * (3.0 - 2.0 * level));
            if t.scale != s {
                t.scale = s;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Flat lighting (`low`): every lit opaque material drawn unlit, new ones too, the
    /// see-through and the already unlit ones left alone, and all lit again as they were
    /// when `low` is left.
    #[test]
    fn low_draws_opaque_materials_flat_and_gives_their_light_back() {
        let mut mats = Assets::<StandardMaterial>::default();
        let lit = mats.add(StandardMaterial::default()).id();
        let body = mats.add(StandardMaterial::default()).id();
        let glass = mats
            .add(StandardMaterial {
                alpha_mode: AlphaMode::Blend,
                ..default()
            })
            .id();
        let unlit = mats
            .add(StandardMaterial {
                unlit: true,
                ..default()
            })
            .id();
        let mut st = FlatLight::default();
        set_flat(true, &mut st, &mut mats);
        let later = mats.add(StandardMaterial::default()).id();
        // (the car's body turned see-through while flat)
        mats.get_mut(body).unwrap().alpha_mode = AlphaMode::Blend;
        set_flat(true, &mut st, &mut mats);
        let u = |m: &Assets<StandardMaterial>, id| m.get(id).unwrap().unlit;
        assert!(u(&mats, lit) && u(&mats, later) && u(&mats, unlit));
        assert!(!u(&mats, glass) && !u(&mats, body));
        // (and solid again)
        mats.get_mut(body).unwrap().alpha_mode = AlphaMode::Opaque;
        mats.remove(later);
        set_flat(true, &mut st, &mut mats);
        assert!(u(&mats, body));
        set_flat(false, &mut st, &mut mats);
        assert!(!u(&mats, lit) && !u(&mats, body) && !u(&mats, glass));
        assert!(u(&mats, unlit));
        assert!(st.made.is_empty());
    }

    /// `low` draws the painted sky (`quality::Preset::painted_sky`): `set_sky` takes the
    /// real sky's parts off the camera (high dynamic range, the atmosphere and its light,
    /// the exposure meter, the glow) and puts the painted sky's on (the dome, the fill
    /// light, the fog, the midday sun, the ambient light), and back, as often as the preset
    /// changes, with one dome and one fill light at most.
    #[test]
    fn low_takes_the_real_sky_off_and_puts_it_back() {
        use bevy::ecs::system::RunSystemOnce;
        use bevy::post_process::auto_exposure::{AutoExposure, AutoExposureCompensationCurve};
        let mut app = App::new();
        app.add_plugins((MinimalPlugins, bevy::asset::AssetPlugin::default()))
            .init_asset::<Mesh>()
            .init_asset::<StandardMaterial>()
            .init_asset::<bevy::light::atmosphere::ScatteringMedium>()
            .init_asset::<AutoExposureCompensationCurve>()
            .insert_resource(ClearColor(Color::WHITE))
            .insert_resource(GlobalAmbientLight::default());
        let cam = app
            .world_mut()
            .spawn((crate::camera::MainCamera, Transform::default()))
            .id();
        let sun = app
            .world_mut()
            .spawn((DirectionalLight::default(), Transform::default()))
            .id();
        let set = |app: &mut App, real: bool| {
            app.world_mut()
                .run_system_once(move |mut p: SkyParts| set_sky(real, cam, &mut p))
                .unwrap();
        };
        let count = |app: &mut App| {
            let w = app.world_mut();
            (
                w.query_filtered::<(), With<SkyFill>>().iter(w).count(),
                w.query_filtered::<(), With<SkyDome>>().iter(w).count(),
                w.query_filtered::<(), With<bevy::light::Atmosphere>>()
                    .iter(w)
                    .count(),
            )
        };
        for _ in 0..2 {
            set(&mut app, true);
            let c = app.world().entity(cam);
            assert!(c.contains::<bevy::camera::Hdr>());
            assert!(c.contains::<bevy::pbr::AtmosphereSettings>());
            assert!(c.contains::<bevy::light::AtmosphereEnvironmentMapLight>());
            assert!(c.contains::<AutoExposure>());
            assert!(c.contains::<bevy::post_process::bloom::Bloom>());
            assert!(!c.contains::<DistanceFog>());
            assert_eq!(
                c.get::<bevy::core_pipeline::tonemapping::Tonemapping>(),
                Some(&bevy::core_pipeline::tonemapping::Tonemapping::TonyMcMapface)
            );
            assert_eq!(
                c.get::<bevy::core_pipeline::tonemapping::DebandDither>(),
                Some(&bevy::core_pipeline::tonemapping::DebandDither::Enabled)
            );
            assert_eq!(count(&mut app), (0, 0, 1));
            assert_eq!(app.world().resource::<GlobalAmbientLight>().brightness, 0.0);
            let l = app.world().get::<DirectionalLight>(sun).unwrap();
            assert_eq!(l.illuminance, bevy::light::light_consts::lux::RAW_SUNLIGHT);

            for _ in 0..2 {
                set(&mut app, false);
                let c = app.world().entity(cam);
                assert!(!c.contains::<bevy::camera::Hdr>());
                assert!(!c.contains::<bevy::pbr::AtmosphereSettings>());
                assert!(!c.contains::<bevy::light::AtmosphereEnvironmentMapLight>());
                assert!(!c.contains::<AutoExposure>());
                assert!(!c.contains::<bevy::camera::Exposure>());
                assert!(!c.contains::<bevy::post_process::bloom::Bloom>());
                assert!(c.contains::<DistanceFog>());
                assert_eq!(
                    c.get::<bevy::core_pipeline::tonemapping::Tonemapping>(),
                    Some(&bevy::core_pipeline::tonemapping::Tonemapping::None)
                );
                assert_eq!(
                    c.get::<bevy::core_pipeline::tonemapping::DebandDither>(),
                    Some(&bevy::core_pipeline::tonemapping::DebandDither::Disabled)
                );
                assert_eq!(count(&mut app), (1, 1, 0));
                assert_eq!(
                    app.world().resource::<GlobalAmbientLight>().brightness,
                    PAINTED_AMBIENT
                );
                let l = app.world().get::<DirectionalLight>(sun).unwrap();
                assert_eq!(l.illuminance, PAINTED_SUN_LUX);
            }
        }
    }
    use bevy::ecs::system::SystemState;

    /// The drawing's split of the cone list is the courses': each place's range starts at
    /// its course's offset, a place with cones has its first cone on that course's first
    /// spot, and the yard's last is the sim's last. (The Scrub Loop has none: its range
    /// is empty and every challenge cone is the yard's.)
    #[test]
    fn the_cone_look_splits_the_list_as_the_courses_do() {
        let sim = crate::sim::Sim::new();
        let cs = crate::courses::courses(sim.layout.lot_cones);
        let first = ConeLook::first(&cs);
        assert_eq!(first[0], sim.layout.lot_cones, "the loop's after the lot's");
        for (k, p) in [crate::courses::Place::Circuit, crate::courses::Place::Yard]
            .into_iter()
            .enumerate()
        {
            let c = cs.iter().find(|c| c.place == p).unwrap();
            assert_eq!(first[k], c.cone_offset, "{p:?}");
            if c.cones.is_empty() {
                continue;
            }
            let at = sim.cones[first[k]].base_position();
            assert!(
                (at.x - c.cones[0][0]).abs() < 1e-6 && (at.z - c.cones[0][1]).abs() < 1e-6,
                "{p:?}: {at:?} against {:?}",
                c.cones[0]
            );
        }
        let yard = cs
            .iter()
            .find(|c| c.place == crate::courses::Place::Yard)
            .unwrap();
        assert_eq!(first[1] + yard.cones.len(), sim.cones.len());
        let circuit = cs
            .iter()
            .find(|c| c.place == crate::courses::Place::Circuit)
            .unwrap();
        assert!(circuit.cones.is_empty() && first[0] == first[1]);
    }

    /// A challenge cone comes up from its own height under the ground to its spot, the
    /// last of its place later than the first, with a hop of a few centimetres at most.
    #[test]
    fn a_cone_rises_from_under_the_ground_to_its_spot() {
        let h = CONE_HEIGHT as f32;
        for along in [0.0, 0.3, 1.0] {
            assert!(
                (cone_rise(0.0, along) + h).abs() < 1e-6,
                "buried at the start"
            );
            assert_eq!(cone_rise(1.0, along), 0.0, "on its spot at the end");
            let mut top = f32::MIN;
            for k in 0..=100 {
                let y = cone_rise(k as f32 / 100.0, along);
                assert!(y >= -h - 1e-6);
                top = top.max(y);
            }
            assert!(top > 0.01 && top < 0.06, "a small hop: {top}");
        }
        // The last comes later than the first: still buried when the first is half out,
        // and still lower half way through the fade.
        assert!(cone_rise(0.3, 0.0) > -0.5 * h);
        assert!((cone_rise(0.3, 1.0) + h).abs() < 1e-6);
        assert!(cone_rise(0.5, 0.0) > -0.05);
        assert!(cone_rise(0.5, 1.0) < cone_rise(0.5, 0.0) - 0.1);
        // The places of the cones in the list: the lot's none, then the loop's, the yard's.
        let look = ConeLook {
            solid: Handle::default(),
            fading: vec![Handle::default(), Handle::default()],
            first: vec![10, 14],
            end: 20,
        };
        assert_eq!(look.place(0), None);
        assert_eq!(look.place(9), None);
        assert_eq!(look.place(10), Some((0, 0.0)));
        assert_eq!(look.place(13), Some((0, 1.0)));
        assert_eq!(look.place(14), Some((1, 0.0)));
        assert_eq!(look.place(19), Some((1, 1.0)));
    }

    /// The lot is rebuilt when the quality crosses to or from `low` (its geometry), not
    /// for a step that keeps it; a road scene is not rebuilt for the quality.
    #[test]
    fn the_lot_rebuilds_when_the_quality_changes_its_geometry() {
        use crate::quality::Preset::{High, Low, Medium};
        assert_ne!(world_key(3, false, High), world_key(3, false, Low));
        assert_ne!(world_key(3, false, Low), world_key(3, false, Medium));
        assert_eq!(world_key(3, false, High), world_key(3, false, Medium));
        assert_eq!(world_key(3, true, High), world_key(3, true, Low));
        assert_ne!(world_key(3, false, High), world_key(4, false, High));
    }

    /// Every triangle the lot's world spawns (ground, markings, walls, lamps, trees, the
    /// training area, the circuit, the yard), each entity counted with its mesh: an upper
    /// bound on what one view draws in the main pass (the bench counts what is drawn, in
    /// view, plus the shadow pass). Printed by group.
    #[test]
    fn lot_scene_triangles() {
        // `low` (the budget's preset) is held to the target; `high` is printed.
        for coarse in [true, false] {
            lot_scene_triangles_at(coarse);
        }
    }

    fn lot_scene_triangles_at(coarse: bool) {
        let mut world = World::new();
        world.init_resource::<Assets<Mesh>>();
        world.init_resource::<Assets<StandardMaterial>>();
        let sim = crate::sim::Sim::new();
        let mut st: SystemState<(
            Commands,
            ResMut<Assets<Mesh>>,
            ResMut<Assets<StandardMaterial>>,
        )> = SystemState::new(&mut world);
        {
            let (mut c, mut m, mut mat) = st.get_mut(&mut world).unwrap();
            spawn_lot(&mut c, &sim, &mut m, &mut mat, coarse);
        }
        st.apply(&mut world);
        let tri = |m: &Mesh| -> usize {
            match m.indices() {
                Some(i) => i.len() / 3,
                None => m.count_vertices() / 3,
            }
        };
        let mut q = world.query::<&Mesh3d>();
        let meshes = world.resource::<Assets<Mesh>>();
        let mut total = 0;
        let mut biggest = Vec::new();
        for h in q.iter(&world) {
            let n = meshes.get(&h.0).map_or(0, tri);
            total += n;
            biggest.push(n);
        }
        biggest.sort_unstable_by(|a, b| b.cmp(a));
        biggest.truncate(8);
        println!(
            "lot scene ({}): {total} triangles in {} meshes drawn; largest: {biggest:?}",
            if coarse { "low" } else { "medium, high" },
            q.iter(&world).count()
        );
        if coarse {
            assert!(total < crate::bench::BUDGET_TRIS_TARGET as usize, "{total}");
        }
    }
}

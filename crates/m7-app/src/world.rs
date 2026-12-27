//! The parking lot on screen: asphalt, paint, walls, kerbed islands, light poles, parked
//! cars, trees, sky, sun, and the knockable cones. Static geometry is merged into a few
//! vertex-coloured, flat-shaded meshes.

use crate::camera::MainCamera;
use crate::cones::{CONE_BASE, CONE_HEIGHT};
use crate::layout::{GroundKind, Layout, ObstacleKind, Shape, LOT_HALF_X, LOT_HALF_Z};
use crate::meshes::{ball, cylinder, MeshBuilder};
use crate::views::{SceneLit, ViewId};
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
            (
                sync_world,
                sync_lot_on_bricks,
                crate::course_view::world_starts,
                crate::course_view::course_marks,
                update_cones,
                update_start_marks,
            )
                .chain()
                .in_set(crate::Stage::View),
        )
        .add_systems(Update, follow_sky.after(crate::Stage::Camera))
        .init_resource::<FlatLight>()
        .add_systems(
            Update,
            (switch_sky, picture_fog)
                .chain()
                .after(crate::Stage::Hud),
        )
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
/// look a view in flat light keeps under the real sky, `views::Light`).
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
    const P: [[f32; 3]; 20] = [
        [1.0, 0.0, 0.0], // 0 terrain
        [0.0, 1.0, 0.0], // 1 road surfaces
        [0.0, 0.0, 1.0], // 2 barriers, railway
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
        [0.5, 0.0, 0.5], // 19 minor roads on the earth behind walls
    ];
    // (20 the setts, 21 the guard rails: the colours of 0 and 1 again)
    P[layer as usize % 20]
}

pub(crate) fn srgb(c: [f32; 3]) -> Color {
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
/// horizon's colour) around a view's camera, vertex coloured by elevation. One for each
/// view: a dome is centred on its camera, so two cameras a few metres apart would each see
/// another's a little off, and it lies on layers only its own view sees (its 3D camera,
/// `views::eye_layer`, and its pictures, `views::picture_layer`).
#[derive(Component)]
pub(crate) struct SkyDome;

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
    views: Query<&ViewId, With<MainCamera>>,
) {
    if crate::sky::enabled() {
        return;
    }
    spawn_domes(
        &mut commands,
        &mut meshes,
        &mut materials,
        views.iter().copied(),
    );
}

/// A dome for each of `views`.
fn spawn_domes(
    commands: &mut Commands,
    meshes: &mut Assets<Mesh>,
    materials: &mut Assets<StandardMaterial>,
    views: impl Iterator<Item = ViewId>,
) {
    let mesh = meshes.add(sky_mesh());
    let material = materials.add(StandardMaterial {
        base_color: Color::WHITE,
        unlit: true,
        fog_enabled: false,
        cull_mode: None,
        ..default()
    });
    for id in views {
        commands.spawn((
            SkyDome,
            id,
            Mesh3d(mesh.clone()),
            MeshMaterial3d(material.clone()),
            Transform::default(),
            bevy::camera::visibility::RenderLayers::from_layers(&[
                crate::views::eye_layer(id),
                crate::views::picture_layer(id),
            ]),
            bevy::light::NotShadowCaster,
            bevy::light::NotShadowReceiver,
            bevy::camera::visibility::NoFrustumCulling,
        ));
    }
}

/// The materials `flat_light` made unlit (and gives their light back when `low` is left).
#[derive(Resource, Default)]
pub(crate) struct FlatLight {
    on: bool,
    made: bevy::platform::collections::HashSet<AssetId<StandardMaterial>>,
}

/// Flat lighting on `low` where the build also draws the real sky (`sky::supported`; the
/// web and iPad builds keep their lit painted sky): every lit opaque standard material is
/// drawn unlit, in its own colour (`set_flat`), and lit again when another preset is chosen. On the low-end reference machine the lit path cost
/// about 3.5 ms a frame and half the slow tail (design.md, "What each part costs on
/// integrated graphics").
fn flat_light(
    mut st: ResMut<FlatLight>,
    mut materials: ResMut<Assets<StandardMaterial>>,
    dusk: Option<Res<crate::dusk::Dusk>>,
) {
    // (Flat colours are midday's: from sunset on the scene is lit, `dusk`.)
    let day = dusk.is_none_or(|d| d.night() == 0.0);
    let flat = crate::sky::supported() && !crate::sky::enabled() && day;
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
        (Without<SkyFill>, Without<crate::views::FlatSun>),
    >,
    fills: Query<'w, 's, Entity, With<SkyFill>>,
    domes: Query<'w, 's, (Entity, &'static ViewId), With<SkyDome>>,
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
/// and the dress of the cameras of the views in its light (`views::SceneLit`; `sky::dress`,
/// `sky::undress`). The startup systems spawn the
/// sky of the preset the run starts on; this follows a change of preset (the drawer, the
/// governor, the adapter's pick on the first frame).
fn switch_sky(
    mut last: Local<Option<bool>>,
    cams: Query<(Entity, &ViewId), With<SceneLit>>,
    new_cam: Query<(), Added<SceneLit>>,
    parts: Option<SkyParts>,
) {
    if !crate::sky::supported() {
        return;
    }
    let real = crate::sky::enabled();
    if *last == Some(real) && new_cam.is_empty() {
        return;
    }
    let Some(mut parts) = parts else {
        return;
    };
    let cams: Vec<(Entity, ViewId)> = cams.iter().map(|(e, v)| (e, *v)).collect();
    if cams.is_empty() {
        return;
    }
    *last = Some(real);
    set_sky(real, &cams, &mut parts);
}

/// Put on the real sky (`real`) or the painted one, from either, on the views' cameras.
pub(crate) fn set_sky(real: bool, cams: &[(Entity, ViewId)], p: &mut SkyParts) {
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
    crate::sky::undress(&mut p.commands, cams.iter().map(|c| c.0), p.air.iter());
    if real {
        for e in p.fills.iter().chain(p.domes.iter().map(|d| d.0)) {
            p.commands.entity(e).despawn();
        }
        for (cam, _) in cams {
            p.commands
                .entity(*cam)
                .remove::<DistanceFog>()
                .insert(bevy::core_pipeline::tonemapping::DebandDither::Enabled);
        }
        let cams = cams.iter().map(|c| c.0);
        crate::sky::dress(&mut p.commands, cams, &mut p.media, &mut p.curves);
    } else {
        if p.fills.is_empty() {
            spawn_fill(&mut p.commands);
        }
        let mut bare: Vec<ViewId> = cams
            .iter()
            .map(|c| c.1)
            .filter(|v| !p.domes.iter().any(|(_, of)| of == v))
            .collect();
        // (one for all the views of a player)
        bare.sort_by_key(|v| v.0);
        bare.dedup();
        if !bare.is_empty() {
            spawn_domes(
                &mut p.commands,
                &mut p.meshes,
                &mut p.materials,
                bare.into_iter(),
            );
        }
        // No tone mapping or debanding either: on the low-end reference machine they cost
        // about 1.5 ms a frame (design.md, "What each part costs on integrated graphics"); the painted
        // sky's colours are within the 8-bit range without them.
        for (cam, _) in cams {
            p.commands.entity(*cam).insert((
                crate::camera::painted_fog(),
                bevy::core_pipeline::tonemapping::Tonemapping::None,
                bevy::core_pipeline::tonemapping::DebandDither::Disabled,
            ));
        }
    }
}

/// Keep each view's dome centred on its camera.
fn follow_sky(
    cams: Query<(&ViewId, &Transform), (With<MainCamera>, Without<SkyDome>)>,
    mut sky: Query<(&ViewId, &mut Transform), With<SkyDome>>,
) {
    for (of, mut t) in &mut sky {
        if let Some((_, c)) = cams.iter().find(|(v, _)| *v == of) {
            t.translation = c.translation;
        }
    }
}

/// The scene's fog on the views in a picture, whatever last dressed them (the road's
/// camera takes it as it moves, `camera::update_camera`).
fn picture_fog(
    base: Option<Res<FogBase>>,
    mut fogs: Query<&mut DistanceFog, (With<SceneLit>, Without<MainCamera>)>,
) {
    if let Some(base) = base {
        for mut fog in &mut fogs {
            fog.falloff = base.falloff(0.0);
        }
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
        !sim.0.in_lot(),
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
        // (the world scene: its baked objects are drawn by `world_view`)
        None if !sim.0.in_lot() => FogBase::Exponential(ROAD_FOG_DENSITY),
        Some(road) => {
            crate::road_view::spawn_road(&mut commands, road, &mut meshes, &mut materials);
            spawn_road_starts(
                &mut commands,
                &mut meshes,
                &mut materials,
                road,
                crate::quality::current().light_lot(),
            );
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

/// A road scene's starts (`spawn_start`): the coast run's box, flag and dot, and its
/// board, which comes with the course when the run is accepted (`course_view`), drawn
/// only when its course is built there (`course_view::start_box`, from `road_course::for_scene` as the run's courses
/// are). The list's entries with no run on the scene have no start. Returns what was
/// spawned.
pub(crate) fn spawn_road_starts(
    commands: &mut Commands,
    meshes: &mut Assets<Mesh>,
    materials: &mut Assets<StandardMaterial>,
    road: &crate::scene::RoadScene,
    coarse: bool,
) -> Vec<Entity> {
    match crate::course_view::start_box(road) {
        Some(b) => spawn_start(
            commands,
            meshes,
            materials,
            &b.placed(crate::courses::Place::Coast),
            road.terrain.as_ref(),
            coarse,
        ),
        None => Vec::new(),
    }
}

/// What is drawn of a brick's exact piece in the world scene (the platform's lot at sea).
#[derive(Component)]
struct OnBricks;

/// The world scene: once the exact piece that carries the lot (named `lot_brick::LOT`, the
/// platform's) is in the physics, the lot drawn on it, as on the lot scene but under one
/// root placed at the piece's offset and lift (`origin::Rebased`), kept to the piece's
/// outline and drawn by its `between` (the bare deck, or today's grass and trees); the
/// deck's sides and underside; the cones where the simulation has them, and the courses'
/// start marks (their flags, boards and the minimaps' dots), placed. The lot's
/// picture is still drawn from the program's own record (`Layout::parking_lot`); the brick
/// holds its physics. Drawn again on a scene change, a change of the lot's fineness, or
/// when it is missing (`sync_world` takes it down with the rest of the world).
fn sync_lot_on_bricks(
    mut commands: Commands,
    sim: Res<SimRes>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
    old: Query<Entity, With<OnBricks>>,
    mut shown: Local<Option<(u32, bool)>>,
) {
    let Some(w) = &sim.0.world else {
        *shown = None;
        return;
    };
    let coarse = crate::quality::current().light_lot();
    let key = (sim.0.scene_gen, coarse);
    if *shown == Some(key) && !old.is_empty() {
        return;
    }
    // (its brick read, and its cones in the simulation)
    let Some(props) = sim.0.layout.lot_props else {
        return;
    };
    let Some((piece, ground)) = w.lot_piece(&props) else {
        return;
    };
    if sim.0.cones.len() < sim.0.layout.cones.len() {
        return;
    }
    *shown = Some(key);
    // (a scene change has `sync_world` take them down as well)
    for o in &old {
        commands.entity(o).try_despawn();
    }
    let n = spawn_lot_on(&mut commands, &mut meshes, &mut materials, coarse, &piece);
    // The cones, in render space (`update_cones`), the courses' where the lot's props
    // start; the courses' start marks, placed.
    let courses = crate::courses::courses(props.courses_from());
    let cone = meshes.add(cone_mesh());
    let look = ConeLook::new(&mut materials, &courses, sim.0.cones.len());
    for (i, c) in sim.0.cones.iter().enumerate() {
        let p = c.base_position();
        commands.spawn((
            WorldEntity,
            OnBricks,
            ConeVis(i),
            Mesh3d(cone.clone()),
            MeshMaterial3d(look.solid.clone()),
            Transform::from_translation(crate::origin::to_render(p.x, p.y, p.z)),
            if look.place(i).is_some() {
                Visibility::Hidden
            } else {
                Visibility::Inherited
            },
        ));
    }
    commands.insert_resource(look);
    let marks = spawn_lot_marks(
        &mut commands,
        &mut meshes,
        &mut materials,
        &courses,
        ground.as_ref(),
        Some(piece.at),
        coarse,
    );
    for e in marks {
        commands.entity(e).insert(OnBricks);
    }
    info!(
        "lot on bricks: drawn at {:?}, {} m up, {:?} between the places (the deck's box {n} triangles), {} cones",
        piece.at.offset,
        piece.at.lift,
        piece.between,
        sim.0.cones.len()
    );
}

/// The lot drawn on exact piece `p` (see `sync_lot_on_bricks`), its cones aside: the root
/// and its children spawned. Returns the triangles of the deck's box.
fn spawn_lot_on(
    commands: &mut Commands,
    meshes: &mut Assets<Mesh>,
    materials: &mut Assets<StandardMaterial>,
    coarse: bool,
    p: &crate::lot_brick::Piece,
) -> usize {
    let lot = Layout::parking_lot();
    let terrain = lot.terrain();
    let own = p.outline.map(|v| v as f32);
    let at = crate::origin::to_render(p.at.offset[0], p.at.lift, p.at.offset[1]);
    let root = commands
        .spawn((
            WorldEntity,
            OnBricks,
            crate::origin::Rebased,
            Transform::from_translation(at),
            Visibility::default(),
        ))
        .id();
    let on = LotOn {
        layout: &lot,
        terrain: &terrain,
        root: Some(root),
        clip: Some(own),
        bare: p.between == crate::lot_brick::Between::Bare,
        cones: None,
    };
    spawn_lot_in(commands, meshes, materials, coarse, &on);
    let deck = deck_box(own, crate::lot_brick::DECK_DEPTH);
    let n = deck.pos.len() / 3;
    let mat = materials.add(StandardMaterial {
        base_color: Color::WHITE,
        perceptual_roughness: 0.9,
        ..default()
    });
    put(
        commands,
        Some(root),
        (WorldEntity, Mesh3d(meshes.add(deck.build())), MeshMaterial3d(mat)),
    );
    n
}

#[cfg(test)]
/// The lot of exact piece `p` for a picture from above (`m7_scene::topview`), on cell `c`:
/// what the game draws there (`spawn_lot_on`), its meshes read back into one part in the
/// piece's own metres. Without what is blended over the ground (stains, tyre marks).
pub(crate) fn lot_from_above(p: &crate::lot_brick::Piece, c: m7_scene::s2cell::Cell) -> m7_scene::meshfile::MeshObject {
    use m7_scene::meshfile::{quantise_colour, quantise_normal, Kind, MeshObject, Part};
    let (mut meshes, mut materials) = (Assets::<Mesh>::default(), Assets::<StandardMaterial>::default());
    let mut world = World::new();
    let mut queue = bevy::ecs::world::CommandQueue::default();
    spawn_lot_on(&mut Commands::new(&mut queue, &world), &mut meshes, &mut materials, false, p);
    queue.apply(&mut world);
    let mut part = Part::default();
    for (mesh, material) in world.query::<(&Mesh3d, &MeshMaterial3d<StandardMaterial>)>().iter(&world) {
        if materials.get(&material.0).is_none_or(|m| m.alpha_mode != AlphaMode::Opaque) {
            continue;
        }
        let Some(m) = meshes.get(&mesh.0) else { continue };
        let floats = |a| m.attribute(a).and_then(|v| v.as_float3());
        let (Some(pos), Some(nor)) = (floats(Mesh::ATTRIBUTE_POSITION), floats(Mesh::ATTRIBUTE_NORMAL)) else { continue };
        let Some(bevy::mesh::VertexAttributeValues::Float32x4(col)) = m.attribute(Mesh::ATTRIBUTE_COLOR) else { continue };
        let corners: Vec<usize> = m.indices().map_or_else(|| (0..pos.len()).collect(), |i| i.iter().collect());
        for t in corners.chunks_exact(3) {
            for &k in t {
                part.pos.push(pos[k]);
                // (vertex colours are linear, the pictures' are the palette's sRGB)
                part.col.push(quantise_colour(Color::from(LinearRgba::from_f32_array(col[k])).to_srgba().to_f32_array()));
            }
            let n = t.iter().map(|&k| Vec3::from(nor[k])).sum::<Vec3>().normalize_or(Vec3::Y);
            part.nor.push(quantise_normal(n.into()));
        }
    }
    let reference = [p.at.offset[0], p.at.lift, p.at.offset[1]];
    MeshObject { cell: c, kind: Kind::ChunkFull, reference, parts: vec![part], grids: Vec::new(), calls: Vec::new(), kids: Vec::new() }
}

/// The deck's sides and underside under the outline `o` (x0, x1, z0, z1), `depth` deep below
/// its top at 0: a plain box with no top (the lot's ground is its top, and the places' dips
/// go below it).
fn deck_box(o: [f32; 4], depth: f32) -> MeshBuilder {
    let mut b = MeshBuilder::new();
    b.colour = CONCRETE;
    let (y0, y1) = (-depth, -0.02);
    let mid = Vec3::new(0.5 * (o[0] + o[1]), 0.5 * (y0 + y1), 0.5 * (o[2] + o[3]));
    let k = [
        Vec2::new(o[0], o[2]),
        Vec2::new(o[1], o[2]),
        Vec2::new(o[1], o[3]),
        Vec2::new(o[0], o[3]),
    ];
    for i in 0..4 {
        let (p, q) = (k[i], k[(i + 1) % 4]);
        b.quad(
            Vec3::new(p.x, y1, p.y),
            Vec3::new(q.x, y1, q.y),
            Vec3::new(q.x, y0, q.y),
            Vec3::new(p.x, y0, p.y),
            Some(mid),
        );
    }
    b.quad(
        Vec3::new(o[0], y0, o[2]),
        Vec3::new(o[1], y0, o[2]),
        Vec3::new(o[1], y0, o[3]),
        Vec3::new(o[0], y0, o[3]),
        Some(mid),
    );
    b
}

/// What the world is built for: the scene, and on the lot whether its geometry is the
/// `low` preset's lighter one. A change rebuilds the world: on the lot also when the
/// quality changes (the governor's steps; auto's first pick is waited for). The cones are drawn again where the simulation has them; the car, the marks
/// and the runs are not the world's. A road scene follows the quality itself
/// (`stream`).
fn world_key(scene_gen: u32, road: bool, q: crate::quality::Preset) -> (u32, bool) {
    (scene_gen, !road && q.light_lot())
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
    /// The cones' look for `end` cones, the challenges' among them where `courses` have
    /// them.
    fn new(materials: &mut Assets<StandardMaterial>, courses: &[crate::courses::Course], end: usize) -> ConeLook {
        let solid = materials.add(StandardMaterial {
            base_color: Color::WHITE,
            perceptual_roughness: 0.5,
            ..default()
        });
        ConeLook {
            solid,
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
            first: ConeLook::first(courses),
            end,
        }
    }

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
/// The board's face: a painted gold, lit by the sun, the sky and the night as the
/// scene round it is (a drawing choice: a saturated yellow paint, 0.95 of white at most,
/// so it reads from afar by day and darkens with the scene at night).
const GOLD_BOARD: [f32; 4] = [0.95, 0.7, 0.04, 1.0];

// The start flag: a chequered flag on a tall pole beside each start board, seen over the
// lot's walls and the parked cars from across the lot. Every size is a drawing choice.
/// The pole's height and radius [m] (an estimate: a ground-set flagpole of 8 to 10 m,
/// some 12 cm across at its foot; tall enough to stand well over a van's roof and the
/// lot's walls).
const POLE_H: f32 = 9.0;
const POLE_R: f32 = 0.06;
/// Where the pole stands from the board's foot, in the board's frame [m]: just inside
/// its outer end on the side away from the box (inside the margin beside its lettering,
/// so it hides no letter from behind) and this far behind its face (beyond the board for
/// a car leaving the box, out of its way). (Tests only, as `flag_choices`.)
#[cfg(test)]
const POLE_IN: f32 = 0.08;
#[cfg(test)]
const POLE_BACK: f32 = 0.3;
/// The cloth: its length out from the pole and its depth [m] (a 3:2 flag of about the
/// size flown on a pole that tall), its top this far under the pole's top, and the
/// chequer's squares along and down (0.4 m squares).
const CLOTH_LEN: f32 = 2.4;
const CLOTH_DEPTH: f32 = 1.6;
const CLOTH_TOP: f32 = 0.15;
const CHECKS: [u32; 2] = [6, 4];
/// The chequer's two colours and the pole's (sRGB, as the builder takes them: a soft
/// black, an off-white, the pole a light grey; no marks of anyone's).
const CHECK_DARK: [f32; 4] = [0.05, 0.05, 0.06, 1.0];
const CHECK_LIGHT: [f32; 4] = [0.9, 0.9, 0.88, 1.0];
const POLE_GREY: [f32; 4] = [0.72, 0.73, 0.76, 1.0];
/// The cloth in the wind (a drawing estimate, not a cloth model: a flag in a moderate
/// breeze, 5-8 m/s, flaps at about 1 to 2 per second): a wave running out along it, this
/// long [m], this often [Hz], swinging its free end this far either way [m], with a
/// quicker ripple of a fifth of that, and the free end hanging this much lower [m].
const WAVE_LEN: f32 = 1.8;
const WAVE_HZ: f32 = 1.1;
const WAVE_AMP: f32 = 0.22;
const DROOP: f32 = 0.12;
/// With a car stopped in the box (the run ready to start) the flag flaps this much
/// quicker and wider (a drawing choice: it shows the run is ready).
const WAVE_READY: f32 = 1.5;
/// Beyond this from the camera the cloth is not moved [m]: its 0.44 m swing end to end
/// is then under a pixel in the chase view (60 degrees over 900 pixels, 1.2 mrad a pixel:
/// 0.44 m at 370 m).
const WAVE_FAR: f32 = 350.0;

/// What part of a place's start marker (`course_run::start_marker`) an entity is.
#[derive(Clone, Copy, PartialEq)]
enum Part {
    /// The START board beside the box.
    Board,
    /// The flag on its pole; the cloth's vertices are the mesh's from `cloth` on, laid
    /// out at `coarse`'s fineness (`flag_mesh`), and `wave` the wave's phase [rad], kept
    /// so a change of pace does not make it jump.
    Flag {
        cloth: usize,
        coarse: bool,
        wave: f32,
    },
}

/// A part of a place's start marker: the board beside its start box, or the flag.
#[derive(Component)]
struct StartMark {
    place: crate::courses::Place,
    part: Part,
    /// Where it stands, world x, y, z (drawn in render space, `origin::to_render`: on a
    /// road scene the origin follows the car).
    at: [f64; 3],
}

/// Where a place's start box is, for the HUD (`start_arrow`): the box's middle
/// on the ground (`at`), and the point the arrow points to and that counts as the start
/// being in view (`aim`: the middle of the flag's cloth), world x, y, z. One per start
/// marker drawn, gone with the world.
#[derive(Component, Clone, Copy)]
pub struct StartSpot {
    pub place: crate::courses::Place,
    pub at: [f64; 3],
    pub aim: [f64; 3],
}

/// The cloth's grid in its own frame: `cols` by `rows` quads, the pole along +Y at the
/// origin, the cloth out along +X from it.
fn cloth_cells(coarse: bool) -> [u32; 2] {
    // (`low`: one quad a square, 48 triangles; else three along and two down a square,
    // for a smoother wave.)
    let sub = if coarse { [1, 1] } else { [3, 2] };
    [CHECKS[0] * sub[0], CHECKS[1] * sub[1]]
}

/// A point of the cloth at `u` along (0 at the pole, 1 at its free end) and `v` down
/// (0 at its top) with the wave at phase `wave` [rad] and `amp` times its swing.
fn cloth_point(u: f32, v: f32, wave: f32, amp: f32) -> Vec3 {
    use std::f32::consts::TAU;
    let k = TAU / WAVE_LEN * CLOTH_LEN;
    // (Tied at the pole, swinging more towards the free end; the ripple runs faster and
    // a little across.)
    let swing = WAVE_AMP * amp * u.powf(1.2);
    let z = swing * ((k * u - wave).sin() + 0.2 * (2.3 * k * u - 1.7 * wave + 2.0 * v).sin());
    // (Swung out of line, the cloth reaches a little less far.)
    let x = CLOTH_LEN * u - 0.25 * swing * swing;
    Vec3::new(x, POLE_H - CLOTH_TOP - CLOTH_DEPTH * v - DROOP * u * u, z)
}

/// Writes the cloth's positions and normals into `pos`, `nor` from index `from` on, in
/// the order `flag_mesh` lays them out (two triangles a quad, six corners).
fn wave_cloth(
    pos: &mut [[f32; 3]],
    nor: &mut [[f32; 3]],
    from: usize,
    coarse: bool,
    wave: f32,
    amp: f32,
) {
    let [cols, rows] = cloth_cells(coarse);
    let mut k = from;
    for r in 0..rows {
        for c in 0..cols {
            for (dc, dr) in [(0, 0), (1, 0), (1, 1), (0, 0), (1, 1), (0, 1)] {
                let (u, v) = ((c + dc) as f32 / cols as f32, (r + dr) as f32 / rows as f32);
                // (The normal from the surface's slopes, by small steps; the same at a
                // corner shared by four quads, so the cloth shades smoothly.)
                let e = 1e-3;
                let du = cloth_point(u + e, v, wave, amp) - cloth_point(u - e, v, wave, amp);
                let dv = cloth_point(u, v + e, wave, amp) - cloth_point(u, v - e, wave, amp);
                pos[k] = cloth_point(u, v, wave, amp).to_array();
                nor[k] = du.cross(dv).normalize_or(Vec3::Z).to_array();
                k += 1;
            }
        }
    }
}

/// The start flag at the origin: its pole up +Y with a small gold point on top, the
/// chequered cloth out along +X, still (`update_start_marks` sets it waving). The cloth
/// comes last: its vertices from the returned index on. `coarse` (the `low` preset,
/// whose triangle budget the lot's world fills, `tests::lot_scene_triangles`): a
/// six-sided pole and one quad a square, 68 triangles; else 312.
fn flag_mesh(coarse: bool) -> (Mesh, usize) {
    let mut b = MeshBuilder::new();
    b.colour = POLE_GREY;
    let segs = if coarse { 6 } else { 8 };
    // (No caps: its foot is in the ground, its top under the point.)
    let ring = |y: f32| -> Vec<Vec3> {
        (0..segs)
            .map(|k| {
                let t = k as f32 / segs as f32 * std::f32::consts::TAU;
                Vec3::new(t.cos() * POLE_R, y, t.sin() * POLE_R)
            })
            .collect()
    };
    b.loft(&[ring(0.0), ring(POLE_H)], false, false);
    // The point: an eight-faced gem on the pole's top, 8 triangles.
    b.colour = [GOLD[0], GOLD[1], GOLD[2], 1.0];
    let (mid, r) = (Vec3::Y * (POLE_H + 0.1), 0.1);
    let rim = [Vec3::X, Vec3::Z, -Vec3::X, -Vec3::Z].map(|d| mid + d * r);
    for i in 0..4 {
        for y in [r, -r] {
            b.tri(mid + Vec3::Y * y, rim[i], rim[(i + 1) % 4], Some(mid));
        }
    }
    // The cloth: six corners a quad (its own, so each square keeps its one colour).
    let cloth = b.pos.len();
    let [cols, rows] = cloth_cells(coarse);
    for r in 0..rows {
        for c in 0..cols {
            let sq = (c * CHECKS[0] / cols + r * CHECKS[1] / rows) % 2;
            b.colour = if sq == 0 { CHECK_DARK } else { CHECK_LIGHT };
            for _ in 0..6 {
                b.pos.push([0.0; 3]);
                b.nor.push([0.0; 3]);
                b.col.push(b.colour);
            }
        }
    }
    wave_cloth(&mut b.pos, &mut b.nor, cloth, coarse, 0.0, 1.0);
    (b.build(), cloth)
}

/// The START board's half width [m] (`start_board_mesh`).
fn board_half_w() -> f32 {
    0.5 * (crate::scenery_view::text_cols("START") as f32 * BOARD_PX + 0.36)
}
/// The board's letters' pixel [m].
const BOARD_PX: f32 = 0.075;

/// The start board, at the origin on the ground, read by a driver heading +Z (and from
/// the other side): a gold board with "START" in dark letters on one post.
fn start_board_mesh() -> Mesh {
    let mut b = MeshBuilder::new();
    let px = BOARD_PX;
    let w = 2.0 * board_half_w();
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
/// The bare deck's top between the places: weathered concrete, a little darker than the
/// kerbs' (a look choice).
const DECK_TOP: [f32; 4] = [0.62, 0.61, 0.58, 1.0];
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
    let on = LotOn {
        layout: &sim.layout,
        terrain: sim.terrain.as_ref(),
        root: None,
        clip: None,
        bare: false,
        cones: Some(&sim.cones),
    };
    spawn_lot_in(commands, meshes, materials, coarse, &on);
}

/// What the lot's world is drawn from and into (`spawn_lot_in`).
struct LotOn<'a> {
    /// The lot's layout and its ground, in its own metres.
    layout: &'a Layout,
    terrain: &'a dyn m7_physics::Terrain,
    /// The entity its meshes are children of (the deck's at sea, `sync_lot_on_bricks`);
    /// none: the lot scene's own, in the world's coordinates.
    root: Option<Entity>,
    /// The outline its grass and trees keep inside (x0, x1, z0, z1; the deck's); none: as
    /// far as they reach.
    clip: Option<[f32; 4]>,
    /// The bare deck between the places (`lot_brick::Between::Bare`): concrete where the
    /// grass is, no trees (their random numbers still drawn); the places and the lot
    /// itself as they are.
    bare: bool,
    /// The cones to draw, with the courses' start marks (the lot scene's); none: drawn by
    /// the caller.
    cones: Option<&'a [crate::cones::Cone]>,
}

/// A mesh entity of the lot's world, under `root` when there is one.
fn put(commands: &mut Commands, root: Option<Entity>, b: impl Bundle) {
    let mut e = commands.spawn(b);
    // (a child goes with its root, the one `WorldEntity` of the drawing)
    if let Some(r) = root {
        e.insert(ChildOf(r)).remove::<WorldEntity>();
    }
}

/// The lot's world as `on` says (see `LotOn`).
fn spawn_lot_in(
    commands: &mut Commands,
    meshes: &mut Assets<Mesh>,
    materials: &mut Assets<StandardMaterial>,
    coarse: bool,
    on: &LotOn,
) {
    let layout: &Layout = on.layout;
    let inside = |p: Vec3| on.clip.is_none_or(|c| p.x >= c[0] && p.x <= c[1] && p.z >= c[2] && p.z <= c[3]);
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
    g.colour = if on.bare { DECK_TOP } else { GRASS_OUT };
    let outer = [
        -hx - 220.0,
        circuit::BOUNDS[1] as f32 + 120.0,
        -hz - 220.0,
        test_yard::BOUNDS[3] as f32 + 120.0,
    ];
    let outer = match on.clip {
        None => outer,
        Some(c) => [outer[0].max(c[0]), outer[1].min(c[1]), outer[2].max(c[2]), outer[3].min(c[3])],
    };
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
    put(commands, on.root, (
        WorldEntity,
        Mesh3d(meshes.add(g.build())),
        MeshMaterial3d(vcol.clone()),
    ));
    // The asphalt (`ground_look`): a fine grid of tones, and laid over it the repairs and
    // the pad under the cone circle, and blended over those oil stains, sealed cracks and
    // tyre marks. (Flat on the ground: casts no shadow.) On `low` a coarser grid, no
    // blended marks and the parked cars in one opaque mesh.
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
        put(commands, on.root, (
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
        put(commands, on.root, (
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
    put(commands, on.root, (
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
    let terrain = on.terrain;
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
        // (None in the training area, nor off the deck: drawn after their numbers, so those
        // within it stand where they were.)
        if !near_area(pos) && inside(pos) && !on.bare {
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
        if !near_area(pos) && inside(pos) && !on.bare {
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
        if !near_area(pos) && inside(pos) && !on.bare {
            tree(&mut s, pos, h, k);
        }
    }
    put(commands, on.root, (
        WorldEntity,
        Mesh3d(meshes.add(s.build())),
        MeshMaterial3d(vcol.clone()),
    ));

    // The parked cars: the real-road scenes' vehicles (`parking::mesh`), merged into one
    // body mesh and one glass mesh with the scenes' two vehicle materials.
    // (On `low`: body and glass, opaque, in the body mesh, as the road scenes draw them.)
    let (mut body, mut glass) = (MeshBuilder::new(), MeshBuilder::new());
    for pc in &layout.parked {
        let pos = Vec3::new(pc.at[0] as f32, 0.0, pc.at[1] as f32);
        let rot = Quat::from_rotation_y(pc.yaw as f32);
        let vm = crate::parking::mesh(pc.kind, pc.colour);
        if coarse {
            crate::parking::append_low(&mut body, vm, pos, rot);
            continue;
        }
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
        put(commands, on.root, (WorldEntity, Mesh3d(meshes.add(mesh)), MeshMaterial3d(mat)));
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
    put(commands, on.root, (
        WorldEntity,
        Mesh3d(meshes.add(casting)),
        MeshMaterial3d(vcol.clone()),
    ));
    put(commands, on.root, (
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
    put(commands, on.root, (
        WorldEntity,
        Mesh3d(meshes.add(casting)),
        MeshMaterial3d(vcol.clone()),
    ));
    put(commands, on.root, (
        WorldEntity,
        Mesh3d(meshes.add(lying)),
        MeshMaterial3d(vcol.clone()),
        bevy::light::NotShadowCaster,
    ));
    // The Test Yard's guide marks: faint tyre lines of the way round, blended over the
    // asphalt (drawing only; on every preset).
    let guide = test_yard_view::guide_marks(test_yard::TestYard::shared(), terrain);
    info!("yard: guide marks {} triangles", guide.triangles());
    put(commands, on.root, (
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
    put(commands, on.root, (
        WorldEntity,
        Mesh3d(meshes.add(flat.build())),
        MeshMaterial3d(vcol.clone()),
        bevy::light::NotShadowCaster,
    ));

    let Some(cones) = on.cones else {
        return;
    };
    // Cones. (The lot's courses, built once here: the cones' places in the list and the
    // start markers' boxes.)
    let courses = crate::courses::courses(layout.lot_cones);
    let cone = meshes.add(cone_mesh());
    let look = ConeLook::new(materials, &courses, cones.len());
    let cone_mat = look.solid.clone();
    for (i, c) in cones.iter().enumerate() {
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
    spawn_lot_marks(commands, meshes, materials, &courses, terrain, None, coarse);
}

/// The lot's challenges' starts (`spawn_start`, the one path for every ground), of
/// `courses` on the lot's ground `terrain`, placed by `at` in the scene (the deck at sea;
/// none: the lot scene's own). Each is placed from its entry in the list of challenges
/// (`lot_start`). Returns what was spawned.
fn spawn_lot_marks(
    commands: &mut Commands,
    meshes: &mut Assets<Mesh>,
    materials: &mut Assets<StandardMaterial>,
    courses: &[crate::courses::Course],
    terrain: &dyn m7_physics::Terrain,
    at: Option<crate::lot_brick::Placement>,
    coarse: bool,
) -> Vec<Entity> {
    let mut spawned = Vec::new();
    let list = crate::challenge_list::list();
    let ground = LotGround { t: terrain, at };
    for ((place, ch), course) in crate::challenges::Place::lot().zip(courses) {
        let Some(m) = list
            .iter()
            .find(|e| e.id == place.key())
            .and_then(|e| e.marks(None))
        else {
            warn!(
                "{}: not in the list of challenges: its start is not drawn",
                place.key()
            );
            continue;
        };
        let s = lot_start(place, ch, course, m, at);
        spawned.extend(spawn_start(
            commands, meshes, materials, &s, &ground, coarse,
        ));
    }
    spawned
}

/// A lot challenge's start as placed (`PlacedStart`), in the scene's metres by `at`: the
/// box's middle and the run's way, and the flag, from its entry in the list (`m`, the
/// file); for now the box's size from its course (`course.start_box`) and the START board
/// from the table (`challenges::Challenge::board`), both to move into the challenge's own
/// file (`circuit.json`, `yard.json`) when those files exist. Its start line: the
/// course's line (the loop's, between its posts), or, for a course that starts on leaving
/// the box (the yard's), the box's exit edge. A list whose box lies more than
/// `course_view::LIST_BOX_OFF` from the course's, which the run judges, is reported and
/// the box is drawn where it is judged, so its paint and its start line are where the
/// clock starts.
pub(crate) fn lot_start(
    place: crate::courses::Place,
    ch: &crate::challenges::Challenge,
    course: &crate::courses::Course,
    m: crate::challenge_list::Marks,
    at: Option<crate::lot_brick::Placement>,
) -> PlacedStart {
    let frame = |p: [f64; 2]| at.map_or(p, |a| a.to_frame(p));
    let sb = course.start_box;
    let judged = [0.5 * (sb[0] + sb[1]), 0.5 * (sb[2] + sb[3])];
    let off = (judged[0] - m.box_at[0]).hypot(judged[1] - m.box_at[1]);
    let mid_at = if off > crate::course_view::LIST_BOX_OFF {
        warn!(
            "the list's start box for {} is {off:.1} m off its course's, which is judged: \
             drawn where it is judged",
            place.key()
        );
        judged
    } else {
        m.box_at
    };
    let q = std::f64::consts::FRAC_PI_2;
    let quarter = (m.box_yaw / q).round() * q;
    if (m.box_yaw - quarter).abs() > 1e-6 {
        warn!(
            "the list turns {}'s start box {:.1} degrees, not a quarter turn: its course's box \
             is drawn whole round it",
            place.key(),
            m.box_yaw.to_degrees()
        );
    }
    let (side, turn) = (ch.board)(sb);
    let size = turned_size(sb, m.box_yaw);
    let mid = frame(mid_at);
    let line = match course.start {
        crate::courses::Start::Line(l) => Some(l.map(frame)),
        crate::courses::Start::Box(_) => Some(exit_edge(mid, m.box_yaw, size)),
    };
    PlacedStart {
        place,
        mid,
        yaw: m.box_yaw,
        size,
        line,
        word: true,
        board: Some((frame([side, sb[3]]), turn)),
        flag: Some((frame(m.flag_at), m.flag_yaw as f32)),
    }
}

/// The sides of a box given along x and z (x0, x1, z0, z1) as seen from a run's way `yaw`
/// [m]: along it, and across it (exact at quarter turns, the lot's boxes' only turns).
fn turned_size(b: [f64; 4], yaw: f64) -> [f64; 2] {
    let (sx, sz) = (b[1] - b[0], b[3] - b[2]);
    let (sn, cs) = yaw.sin_cos();
    [
        (cs * sx).abs() + (sn * sz).abs(),
        (sn * sx).abs() + (cs * sz).abs(),
    ]
}

/// A box's far edge along the run's way (world x, z ends): the line a car leaves it by.
fn exit_edge(mid: [f64; 2], yaw: f64, size: [f64; 2]) -> [[f64; 2]; 2] {
    let (sn, cs) = yaw.sin_cos();
    let (f, n) = ([cs, -sn], [sn, cs]);
    let (ha, hc) = (0.5 * size[0], 0.5 * size[1]);
    let at = |v: f64| [mid[0] + f[0] * ha + n[0] * v, mid[1] + f[1] * ha + n[1] * v];
    // (From the way's right side to its left as the car leaves, `n` being its right: the
    // yard's order, so its squares stand as they were painted before.)
    [at(hc), at(-hc)]
}

/// The lot's ground under its starts, as `course_view::Ground` asks it (the one drawing
/// path's): the lot's own terrain, through the deck's placement at sea.
struct LotGround<'a> {
    t: &'a dyn m7_physics::Terrain,
    at: Option<crate::lot_brick::Placement>,
}

impl crate::course_view::Ground for LotGround<'_> {
    fn drawn_y(&self, p: [f64; 2]) -> f64 {
        match self.at {
            Some(a) => self.t.height(p[0] - a.offset[0], p[1] - a.offset[1]) + a.lift,
            None => self.t.height(p[0], p[1]),
        }
    }
    fn bare_y(&self, p: [f64; 2]) -> f64 {
        self.drawn_y(p)
    }
}

/// A challenge's start as placed on its ground, in the scene's metres: everything its
/// marks are drawn from (`spawn_start`), placed and sized from the challenge's files.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct PlacedStart {
    pub place: crate::courses::Place,
    /// The box's middle (world x, z) and its turn, a car's yaw: the run's way out of it.
    pub mid: [f64; 2],
    pub yaw: f64,
    /// Its sides [m]: along the run's way, and across it.
    pub size: [f64; 2],
    /// The start line painted chequered by the box (world x, z ends), where the course
    /// starts at one there; a box side it runs along is the line, not doubled. None where
    /// the course draws its own (the coast run's band, `course_view::spawn_marks`).
    pub line: Option<[[f64; 2]; 2]>,
    /// "START" painted 2 m before the box, read by a car coming in along the run's way.
    pub word: bool,
    /// The START board's foot (world x, z) and turn.
    pub board: Option<([f64; 2], f32)>,
    /// The flag's pole's foot (world x, z) and turn (its cloth along the turned +X).
    pub flag: Option<([f64; 2], f32)>,
}

/// The painted marks of a start (`start_paint`) as drawn: the start they are of.
#[derive(Component)]
pub(crate) struct StartPaint(
    // (Read by the tests only: what was drawn where.)
    #[cfg_attr(not(test), allow(dead_code))] pub PlacedStart,
);

/// A challenge's start on any ground (the lot scene, the deck at sea, a road scene, the
/// world's bricks), one path for all: the box's outline (`course_view::BOX_LINE` wide),
/// its start line and its START word painted on the ground `g` as a mesh of their own
/// (`start_paint`, drawn at all times), and its flag, board and minimap dot
/// (`spawn_start_mark`). Returns what was spawned.
pub(crate) fn spawn_start(
    commands: &mut Commands,
    meshes: &mut Assets<Mesh>,
    materials: &mut Assets<StandardMaterial>,
    s: &PlacedStart,
    g: &dyn crate::course_view::Ground,
    coarse: bool,
) -> Vec<Entity> {
    // (its vertices from the box's middle, placed there and moved with the origin)
    let paint = crate::meshes::with_origin(s.mid, || start_paint(s, g));
    let mut spawned = vec![commands
        .spawn((
            WorldEntity,
            StartPaint(*s),
            crate::origin::Rebased,
            Mesh3d(meshes.add(paint.build())),
            MeshMaterial3d(materials.add(StandardMaterial {
                base_color: Color::WHITE,
                perceptual_roughness: 0.5,
                ..default()
            })),
            Transform::from_translation(crate::origin::to_render(s.mid[0], 0.0, s.mid[1])),
            bevy::light::NotShadowCaster,
        ))
        .id()];
    spawned.extend(spawn_start_mark(
        commands,
        meshes,
        materials,
        s.place,
        [s.mid[0], g.drawn_y(s.mid), s.mid[1]],
        s.board.map(|(q, t)| ([q[0], g.bare_y(q), q[1]], t)),
        // (Its foot sunk 10 cm, so a slope under it leaves no gap.)
        s.flag.map(|(q, t)| ([q[0], g.bare_y(q) - 0.1, q[1]], t)),
        coarse,
    ));
    spawned
}

/// The sides of a start's box painted plain (`start_paint`): each along the run's way or
/// across it, on its side `k` (-1 or 1), with its ends from corner to corner (world x, z);
/// a side the start line runs along is the line's, painted chequered, not among them.
pub(crate) fn plain_sides(s: &PlacedStart) -> Vec<(bool, f64, [[f64; 2]; 2])> {
    let (sn, cs) = s.yaw.sin_cos();
    let (f, n) = ([cs, -sn], [sn, cs]);
    let (ha, hc) = (0.5 * s.size[0], 0.5 * s.size[1]);
    let pt = |u: f64, v: f64| {
        [
            s.mid[0] + f[0] * u + n[0] * v,
            s.mid[1] + f[1] * u + n[1] * v,
        ]
    };
    // (The line's middle: a side whose middle it is is the line's.)
    let line_mid = s
        .line
        .map(|l| [0.5 * (l[0][0] + l[1][0]), 0.5 * (l[0][1] + l[1][1])]);
    [(true, -1.0), (true, 1.0), (false, -1.0), (false, 1.0)]
        .into_iter()
        .filter_map(|(along, k)| {
            let (ends, middle) = if along {
                ([pt(-ha, k * hc), pt(ha, k * hc)], pt(0.0, k * hc))
            } else {
                ([pt(k * ha, -hc), pt(k * ha, hc)], pt(k * ha, 0.0))
            };
            let on_line =
                line_mid.is_some_and(|m| (m[0] - middle[0]).hypot(m[1] - middle[1]) < 0.1);
            (!on_line).then_some((along, k, ends))
        })
        .collect()
}

/// The lot's starts as the lot scene draws them (`spawn_lot_marks`' placing), in the
/// lot's challenges' order (`challenges::Place::lot`).
#[cfg(test)]
pub(crate) fn lot_starts() -> Vec<PlacedStart> {
    let list = crate::challenge_list::list();
    let courses = crate::courses::courses(0);
    crate::challenges::Place::lot()
        .zip(&courses)
        .map(|((place, ch), course)| {
            let m = list
                .iter()
                .find(|e| e.id == place.key())
                .and_then(|e| e.marks(None))
                .expect("each lot challenge listed");
            lot_start(place, ch, course, m, None)
        })
        .collect()
}

/// Whether two segments (x, z ends) are the same, either way round, to within 1 mm.
#[cfg(test)]
pub(crate) fn same_segment(a: [[f64; 2]; 2], b: [[f64; 2]; 2]) -> bool {
    let near = |p: [f64; 2], q: [f64; 2]| (p[0] - q[0]).hypot(p[1] - q[1]) < 1e-3;
    (near(a[0], b[0]) && near(a[1], b[1])) || (near(a[0], b[1]) && near(a[1], b[0]))
}

/// A start's paint on the ground `g`, its vertices from the thread's origin
/// (`road_view::v3`): the box's four sides, `course_view::BOX_LINE` wide, half inside and
/// half outside its edge, draped (a piece every metre or so); the start line, chequered
/// (`circuit_view::chequer_cells`), over them; and "START" 2 m before the box. Lifted over
/// the ground as the road's paint is (`road_view::PAINT_LIFT`), the chequer over the sides.
pub(crate) fn start_paint(s: &PlacedStart, g: &dyn crate::course_view::Ground) -> MeshBuilder {
    use crate::road_view::{v3, PAINT_LIFT};
    let mut b = MeshBuilder::new();
    let (sn, cs) = s.yaw.sin_cos();
    // Along the box (the run's way) and across it, world x, z.
    let (f, n) = ([cs, -sn], [sn, cs]);
    let (ha, hc) = (0.5 * s.size[0], 0.5 * s.size[1]);
    let pt = |u: f64, v: f64| {
        [
            s.mid[0] + f[0] * u + n[0] * v,
            s.mid[1] + f[1] * u + n[1] * v,
        ]
    };
    let on = |q: [f64; 2], lift: f64| v3(q[0], g.drawn_y(q) + lift, q[1]);
    let side_lift = 1.6 * PAINT_LIFT;
    b.colour = circuit_view::PAINT;
    let w = 0.5 * crate::course_view::BOX_LINE;
    // Each side from corner to corner, the corners' squares filled by the sides along
    // the run's way.
    for (along, k, _) in plain_sides(s) {
        let ext = if along { ha + w } else { hc - w };
        let pieces = (2.0 * ext).ceil().max(1.0) as usize;
        let c = |x: f64, o: f64| {
            if along {
                pt(x, k * hc + o)
            } else {
                pt(k * ha + o, x)
            }
        };
        for i in 0..pieces {
            let a = -ext + 2.0 * ext * i as f64 / pieces as f64;
            let e = -ext + 2.0 * ext * (i + 1) as f64 / pieces as f64;
            let mid = on(c(0.5 * (a + e), 0.0), side_lift);
            b.quad(
                on(c(a, -w), side_lift),
                on(c(e, -w), side_lift),
                on(c(e, w), side_lift),
                on(c(a, w), side_lift),
                Some(mid - Vec3::Y),
            );
        }
    }
    if let Some([a, e]) = s.line {
        for (q, black) in circuit_view::chequer_cells(a, e) {
            b.colour = if black {
                circuit_view::CHEQUER_BLACK
            } else {
                circuit_view::PAINT
            };
            let p = |v: [f64; 2]| on(v, 2.0 * PAINT_LIFT);
            b.quad(p(q[0]), p(q[1]), p(q[2]), p(q[3]), Some(p(q[0]) - Vec3::Y));
        }
    }
    if s.word {
        b.colour = circuit_view::PAINT;
        let fwd = Vec3::new(f[0] as f32, 0.0, f[1] as f32);
        let px = (5.5 / crate::scenery_view::text_cols("START") as f32).min(0.2);
        let at = on(pt(-ha - 2.0, 0.0), side_lift);
        training_view::ground_text(&mut b, at, fwd, "START", px);
    }
    b
}

/// Where the flag may stand beside a START board at `board` (x, z) turned by `turn`, for
/// a box whose middle is `mid` (x, z), best first: the pole's foot (x, z) and the flag's
/// turn (its cloth out along the turned +X). First at the board's end away from the box,
/// just inside it and `POLE_BACK` behind its face, the cloth flying out away from the box,
/// then back over the board; then behind the board's middle, the same two ways (a
/// shorter reach, where the first spots are not clear). Tests only: the game stands every
/// flag where the list of challenges puts it; this is how the list's flags were first
/// placed (`challenge_fix::write_list`), and a test holds the list's lot flags to it
/// (`challenge_list`'s `the_lot_entries_are_the_lot_s_courses`).
#[cfg(test)]
pub(crate) fn flag_choices(mid: [f64; 2], board: [f64; 2], turn: f32) -> Vec<([f64; 2], f32)> {
    let rot = Quat::from_rotation_y(turn);
    let local = |x: f32, z: f32| {
        let d = rot * Vec3::new(x, 0.0, z);
        [board[0] + d.x as f64, board[1] + d.z as f64]
    };
    let hw = board_half_w();
    let far = |s: f32| {
        let p = local(s * hw, 0.0);
        (p[0] - mid[0]).hypot(p[1] - mid[1])
    };
    let s = if far(1.0) >= far(-1.0) { 1.0 } else { -1.0 };
    let (out, back) = if s > 0.0 {
        (turn, turn + std::f32::consts::PI)
    } else {
        (turn + std::f32::consts::PI, turn)
    };
    let end = local(s * (hw - POLE_IN), POLE_BACK);
    let middle = local(0.0, POLE_BACK);
    vec![(end, out), (end, back), (middle, out), (middle, back)]
}

/// The ground the flag covers seen from above, for a pole at `pole` (x, z) with its turn
/// `fly`: the pole's foot and points every 0.4 m along the cloth's line out to its free
/// end (x, z). The cloth's swing either way (`WAVE_AMP`, 0.22 m at most) is left to the
/// clearance the caller asks for.
#[cfg(test)]
pub(crate) fn flag_sweep(pole: [f64; 2], fly: f32) -> Vec<[f64; 2]> {
    let d = Quat::from_rotation_y(fly) * Vec3::X;
    let n = (CLOTH_LEN / 0.4).ceil() as usize;
    (0..=n)
        .map(|k| {
            let r = (k as f32 * 0.4).min(CLOTH_LEN) as f64;
            [pole[0] + d.x as f64 * r, pole[1] + d.z as f64 * r]
        })
        .collect()
}

/// A place's start marker (`StartMark`): the START board at `board` turned by its angle
/// (none where no spot is clear for it), the flag on its pole at `flag` (its foot, world
/// x, y, z, and its turn; where none is given, 4.5 m from the box's middle along +X, so
/// every start has one), and the `StartSpot` of the box, its middle at `mid` (world x, y,
/// z), for the HUD's arrow and the minimaps' dots. (Drawn only: nothing to hit.)
pub(crate) fn spawn_start_mark(
    commands: &mut Commands,
    meshes: &mut Assets<Mesh>,
    materials: &mut Assets<StandardMaterial>,
    place: crate::courses::Place,
    mid: [f64; 3],
    board: Option<([f64; 3], f32)>,
    flag: Option<([f64; 3], f32)>,
    coarse: bool,
) -> Vec<Entity> {
    let mut spawned = Vec::new();
    let render = |p: [f64; 3]| crate::origin::to_render(p[0], p[1], p[2]);
    // (The cloth's middle at rest: half its length out and half its depth down.)
    let cloth_mid = |pole: [f64; 3], fly: f32| {
        let out = Quat::from_rotation_y(fly) * Vec3::X * (0.5 * CLOTH_LEN);
        let up = POLE_H - CLOTH_TOP - 0.5 * CLOTH_DEPTH;
        [
            pole[0] + out.x as f64,
            pole[1] + up as f64,
            pole[2] + out.z as f64,
        ]
    };
    // (The half box and 1.5 m more: off the box, in no car's way out of it.)
    let (pole, fly) = flag.unwrap_or(([mid[0] + 4.5, mid[1] - 0.1, mid[2]], 0.0));
    let aim = cloth_mid(pole, fly);
    spawned.push(
        commands
            .spawn((
                WorldEntity,
                StartSpot {
                    place,
                    at: mid,
                    aim,
                },
            ))
            .id(),
    );
    // The flag.
    {
        let (mesh, cloth) = flag_mesh(coarse);
        spawned.push(
            commands
                .spawn((
                    WorldEntity,
                    StartMark {
                        place,
                        part: Part::Flag {
                            cloth,
                            coarse,
                            wave: 0.0,
                        },
                        at: pole,
                    },
                    Mesh3d(meshes.add(mesh)),
                    MeshMaterial3d(materials.add(StandardMaterial {
                        base_color: Color::WHITE,
                        perceptual_roughness: 0.9,
                        double_sided: true,
                        cull_mode: None,
                        ..default()
                    })),
                    Transform::from_translation(render(pole))
                        .with_rotation(Quat::from_rotation_y(fly)),
                    Visibility::Hidden,
                ))
                .id(),
        );
    }
    if let Some((at, turn)) = board {
        spawned.push(
            commands
                .spawn((
                    WorldEntity,
                    StartMark {
                        place,
                        part: Part::Board,
                        at,
                    },
                    Mesh3d(meshes.add(start_board_mesh())),
                    // (A painted sign: lit as the scene round it, its shadows on it.)
                    MeshMaterial3d(materials.add(StandardMaterial {
                        base_color: Color::WHITE,
                        perceptual_roughness: 0.6,
                        ..default()
                    })),
                    Transform::from_translation(render(at))
                        .with_rotation(Quat::from_rotation_y(turn)),
                    Visibility::Hidden,
                ))
                .id(),
        );
    }
    spawned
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
        crate::views::SceneSun,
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
pub(crate) const PAINTED_SUN_DIR: Vec3 = Vec3::new(-0.45, -0.8, 0.35);
/// The painted sun's colour.
pub(crate) const PAINTED_SUN_COLOUR: Color = Color::srgb(1.0, 0.97, 0.9);

/// The painted sky's fill light [lux].
pub(crate) const FILL_LUX: f32 = 3000.0;

fn spawn_fill(commands: &mut Commands) {
    // The light the sunlit ground and the sky throw back onto the faces turned away from
    // the sun: a low, warm light from the opposite side, no shadows. (With the ambient
    // light alone a cream wall facing south or west read dark grey, 30 % of white, its
    // sunlit side 90 %: the Castel di Tusa station's front; now about 65 %.)
    commands.spawn((
        SkyFill,
        // (on the minimap's layer too: it lights the map as it lights the road)
        bevy::camera::visibility::RenderLayers::from_layers(&[0, crate::views::FLAT_LAYER]),
        DirectionalLight {
            illuminance: FILL_LUX,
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
    rewind: Res<crate::telemetry::Rewind>,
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
    let at = crate::changes::At::shown(&rewind);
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
        let Some(c) = sim.0.cone_at(cv.0, false, at) else {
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
        let [x, y, z] = c.base;
        // (in render space: the lot's origin stays at (0, 0), the world scene's follows the car)
        let v = crate::origin::to_render(x, y, z);
        t.translation = Vec3::new(v.x, v.y + lift, v.z);
        t.rotation = Quat::from_array(c.q.map(|v| v as f32));
    }
}

/// The start markers follow the runs (`course_run::start_marker`): shown while no run
/// is under way in their place, growing out of their feet; with the car stopped in the
/// box the flag flaps livelier; after the start they go as the cones come out. The flag's
/// cloth waves while it shows. The coast road's START board is the course's: it shows
/// only while its run is accepted (`course_run::accepted`), the first of its marks.
fn update_start_marks(
    time: Res<Time>,
    runs: Res<crate::course_run::Runs>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut q: Query<(
        &mut StartMark,
        &mut Transform,
        &mut Visibility,
        &ViewVisibility,
        &Mesh3d,
    )>,
    cams: Query<&GlobalTransform, With<MainCamera>>,
    // Per place (`challenges::Place::ALL`'s order): how much shows, how lively the flag
    // is and how far its run is accepted, all eased (0..1).
    mut eased: Local<Vec<[f32; 3]>>,
) {
    use crate::challenges::Place;
    let dt = time.delta_secs();
    eased.resize(Place::ALL.len(), [0.0; 3]);
    for (k, place) in Place::ALL.into_iter().enumerate() {
        let (level, ready) = crate::course_run::start_marker(&runs, place);
        let accepted = crate::course_run::accepted(&runs, place) as f32;
        let want = [level as f32, if ready { 1.0 } else { 0.0 }, accepted];
        for (e, w) in eased[k].iter_mut().zip(want) {
            // (0.4 s from one end to the other: a drawing choice.)
            *e += (w - *e).clamp(-dt / 0.4, dt / 0.4);
        }
    }
    for (mut mark, mut t, mut vis, seen, mesh) in &mut q {
        // (`ALL` is in the enum's order: a place's index there is its own.)
        let Some(&[level, ready, accepted]) = eased.get(mark.place as usize) else {
            continue;
        };
        let (level, ready) = match mark.part {
            Part::Board if mark.place == Place::Coast => (accepted, ready),
            _ => (level, ready),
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
        // Both grow out of their feet.
        let foot = crate::origin::to_render(mark.at[0], mark.at[1], mark.at[2]);
        let s = Vec3::splat(level * level * (3.0 - 2.0 * level));
        if t.scale != s {
            t.scale = s;
        }
        if t.translation != foot {
            t.translation = foot;
        }
        if let Part::Flag {
            cloth,
            coarse,
            wave,
        } = &mut mark.part
        {
            let pace = 1.0 + (WAVE_READY - 1.0) * ready;
            *wave = (*wave + std::f32::consts::TAU * WAVE_HZ * pace * dt)
                % (1000.0 * std::f32::consts::TAU);
            let (from, coarse, phase) = (*cloth, *coarse, *wave);
            // (Out of every view, or too far from them all for its swing to show: the cloth is left
            // as it is, the wave's phase going on.)
            let far = !cams.is_empty()
                && cams
                    .iter()
                    .all(|g| g.translation().distance(t.translation) > WAVE_FAR);
            if !seen.get() || far {
                continue;
            }
            let Some(mut m) = meshes.get_mut(&mesh.0) else {
                continue;
            };
            // (Positions and normals taken out and put back: one borrow of the mesh at
            // a time.)
            let (
                Some(bevy::mesh::VertexAttributeValues::Float32x3(mut pos)),
                Some(bevy::mesh::VertexAttributeValues::Float32x3(mut nor)),
            ) = (
                m.remove_attribute(Mesh::ATTRIBUTE_POSITION),
                m.remove_attribute(Mesh::ATTRIBUTE_NORMAL),
            )
            else {
                continue;
            };
            wave_cloth(&mut pos, &mut nor, from, coarse, phase, pace);
            m.insert_attribute(Mesh::ATTRIBUTE_POSITION, pos);
            m.insert_attribute(Mesh::ATTRIBUTE_NORMAL, nor);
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

    /// Two views: a painted dome for each, never a second one, one fill light and one air
    /// between them; the real sky takes both domes away and dresses both cameras.
    #[test]
    fn each_view_has_its_own_painted_dome() {
        use bevy::ecs::system::RunSystemOnce;
        use bevy::post_process::auto_exposure::AutoExposureCompensationCurve;
        let mut app = App::new();
        app.add_plugins((MinimalPlugins, bevy::asset::AssetPlugin::default()))
            .init_asset::<Mesh>()
            .init_asset::<StandardMaterial>()
            .init_asset::<bevy::light::atmosphere::ScatteringMedium>()
            .init_asset::<AutoExposureCompensationCurve>()
            .insert_resource(ClearColor(Color::WHITE))
            .insert_resource(GlobalAmbientLight::default());
        let w = app.world_mut();
        let cams = [0, 1].map(|k| {
            let at = Transform::from_xyz(k as f32 * 50.0, 2.0, 0.0);
            (w.spawn((MainCamera, ViewId(k), at)).id(), ViewId(k))
        });
        let set = |w: &mut World, real: bool| {
            w.run_system_once(move |mut p: SkyParts| set_sky(real, &cams, &mut p))
                .unwrap();
        };
        let hdr = |w: &World| cams.map(|c| w.entity(c.0).contains::<bevy::camera::Hdr>());
        let fog = |w: &World| cams.map(|c| w.entity(c.0).contains::<DistanceFog>());
        let air = |w: &mut World| w.query::<&bevy::light::Atmosphere>().iter(w).count();
        for _ in 0..2 {
            for _ in 0..2 {
                set(w, false);
                w.run_system_once(follow_sky).unwrap();
                let mut domes: Vec<(usize, f32)> = w
                    .query_filtered::<(&ViewId, &Transform), With<SkyDome>>()
                    .iter(w)
                    .map(|(v, t)| (v.0, t.translation.x))
                    .collect();
                domes.sort_by_key(|d| d.0);
                assert_eq!(domes, [(0, 0.0), (1, 50.0)], "each on its camera");
                let fills = w.query_filtered::<(), With<SkyFill>>().iter(w).count();
                assert_eq!((fills, air(w)), (1, 0));
                assert_eq!((hdr(w), fog(w)), ([false; 2], [true; 2]));
            }
            set(w, true);
            assert_eq!(w.query::<&SkyDome>().iter(w).count(), 0);
            assert_eq!(air(w), 1);
            assert_eq!((hdr(w), fog(w)), ([true; 2], [false; 2]));
        }
    }

    /// A view in a picture in the scene's light (a mirror): the sky's systems find it, and
    /// under the painted sky it has the scene's own fog, not the lot's.
    #[test]
    fn a_view_in_a_picture_has_the_scene_s_sky_and_fog() {
        use bevy::core_pipeline::tonemapping::DebandDither;
        use bevy::ecs::system::RunSystemOnce;
        use bevy::post_process::auto_exposure::AutoExposureCompensationCurve;
        let mut app = App::new();
        app.add_plugins((MinimalPlugins, bevy::asset::AssetPlugin::default()))
            .init_asset::<Mesh>()
            .init_asset::<StandardMaterial>()
            .init_asset::<bevy::light::atmosphere::ScatteringMedium>()
            .init_asset::<AutoExposureCompensationCurve>()
            .insert_resource(ClearColor(Color::WHITE))
            .insert_resource(GlobalAmbientLight::default());
        let w = app.world_mut();
        let cam = w.spawn((SceneLit, ViewId(0), Transform::default())).id();
        w.run_system_once(switch_sky).unwrap();
        assert!(w.entity(cam).contains::<DebandDither>(), "dressed");
        w.run_system_once(move |mut p: SkyParts| set_sky(false, &[(cam, ViewId(0))], &mut p))
            .unwrap();
        w.insert_resource(FogBase::Exponential(ROAD_FOG_DENSITY));
        w.run_system_once(picture_fog).unwrap();
        let fog = &w.get::<DistanceFog>(cam).unwrap().falloff;
        assert!(
            matches!(fog, FogFalloff::Exponential { density } if *density == ROAD_FOG_DENSITY),
            "{fog:?}"
        );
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
            .spawn((MainCamera, Transform::default()))
            .id();
        let sun = app
            .world_mut()
            .spawn((DirectionalLight::default(), Transform::default()))
            .id();
        let set = |app: &mut App, real: bool| {
            app.world_mut()
                .run_system_once(move |mut p: SkyParts| {
                    set_sky(real, &[(cam, ViewId::FIRST)], &mut p)
                })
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
        // (the parked cars' real bodies on `low`, 2026-12-19, took the lot from 299,806 to
        // 376,825 triangles, under the 400 k target set for them)
        if coarse {
            assert!(total < crate::bench::BUDGET_TRIS_TARGET as usize, "{total}");
        }
    }

    /// The deck in the globe's picture of its tile, though its brick holds no picture of it:
    /// its asphalt and concrete are drawn at the deck's middle, the sea off its edge.
    #[test]
    fn lot_brick_is_in_the_picture_from_above() {
        let b = crate::world_bricks::Bricks::open_uncached(crate::lot_brick::tests::baked()).unwrap();
        let piece = b.full(crate::lot_brick::brick()).unwrap().placed.clone().expect("the platform's sections").pieces[0].0.clone();
        let o = piece.outline;
        // (the colour at a point of the lot's own metres, in the picture of its tile)
        let at = |q: [f64; 2]| -> [u8; 3] {
            let p = piece.at.to_frame(q);
            let tile = b.frame.cell(p[0], p[1], m7_scene::world::TILE_LEVEL);
            let mut canvas = m7_scene::topview::Canvas::new(tile, b.frame.clone(), 256);
            b.draw_from_above(tile, &mut canvas, |_| true).unwrap();
            let pic = canvas.finish();
            assert!(pic.cover() > 0.99, "{}: {:.2} drawn", tile.token(), pic.cover());
            let ((_, s, t), st) = (b.frame.st(p[0], p[1]), tile.st_bounds());
            let [i, j] = [(s - st[0]) / (st[1] - st[0]), (t - st[2]) / (st[3] - st[2])].map(|v| (v * 256.0) as usize);
            let k = 4 * (j * 256 + i);
            [pic.rgba[k], pic.rgba[k + 1], pic.rgba[k + 2]]
        };
        let middle = at([0.5 * (o[0] + o[1]), 0.5 * (o[2] + o[3])]);
        let sea = at([o[1] + 60.0, 0.5 * (o[2] + o[3])]);
        let blue = |c: [u8; 3]| c[2] as i32 - c[0] as i32;
        assert!(blue(middle) < 15, "the deck: {middle:?}");
        assert!(blue(sea) > 15, "the sea: {sea:?}");
    }

    /// The platform's brick on `low` in the world scene, at the deck's middle: the lot as
    /// drawn there (kept to the deck, the bare deck as baked and today's garden), the deck's
    /// box, and what the world's view draws round it (every chunk of the brick, the mid
    /// objects within `world_view::MID_SHOW` and the far objects, each whole: an upper
    /// bound, as the view leaves out the distant patches under nearer ground). Held to the
    /// same target as the lot scene.
    #[test]
    fn lot_brick_triangles() {
        let root = crate::lot_brick::tests::baked();
        let b = crate::world_bricks::Bricks::open_uncached(root).unwrap();
        let brick = crate::lot_brick::brick();
        let placed = b.full(brick).unwrap().placed.clone().expect("the platform's sections");
        let baked = placed.pieces[0].0.clone();
        assert_eq!(baked.between, crate::lot_brick::Between::Bare);
        let tri = |m: &Mesh| -> usize {
            match m.indices() {
                Some(i) => i.len() / 3,
                None => m.count_vertices() / 3,
            }
        };
        let mut chunks = 0;
        for o in b.chunks(brick, true).unwrap().values() {
            let mut o = o.clone();
            crate::world_bake::expand(&mut o, crate::world_bake::build_origin(&b.frame, brick));
            chunks += o.triangles();
        }
        let d = baked.at.box_to_frame(baked.outline);
        let centre = [0.5 * (d[0] + d[1]), 0.5 * (d[2] + d[3])];
        let r = crate::world_view::MID_SHOW;
        let mid_cells = b.frame.cells_in(
            [centre[0] - r, centre[0] + r, centre[1] - r, centre[1] + r],
            crate::world_bake::MID_LEVEL,
            1000.0,
        );
        let far_cells = b.far_cells();
        let mut tris = |c: m7_scene::s2cell::Cell| match b.distant(c) {
            Ok(o) => o.triangles(),
            Err(e) => panic!("{}: {e}", c.token()),
        };
        let n_mid = mid_cells.len();
        let mids: usize = mid_cells.into_iter().map(&mut tris).sum();
        let n_far = far_cells.len();
        let fars: usize = far_cells.into_iter().map(|(c, _)| tris(c)).sum();
        for between in [crate::lot_brick::Between::Bare, crate::lot_brick::Between::Garden] {
            let piece = crate::lot_brick::Piece { between, ..baked.clone() };
            let mut world = World::new();
            world.init_resource::<Assets<Mesh>>();
            world.init_resource::<Assets<StandardMaterial>>();
            let mut st: SystemState<(Commands, ResMut<Assets<Mesh>>, ResMut<Assets<StandardMaterial>>)> =
                SystemState::new(&mut world);
            let deck = {
                let (mut c, mut m, mut mat) = st.get_mut(&mut world).unwrap();
                spawn_lot_on(&mut c, &mut m, &mut mat, true, &piece)
            };
            st.apply(&mut world);
            let mut q = world.query::<&Mesh3d>();
            let meshes = world.resource::<Assets<Mesh>>();
            let lot: usize = q.iter(&world).map(|h| meshes.get(&h.0).map_or(0, tri)).sum();
            let total = lot + chunks + mids + fars;
            println!(
                "lot brick (low, {between:?}): {total} triangles: the lot drawn on the deck {lot} (of which the deck's box {deck}), the brick's chunks {chunks}, {n_mid} mid objects {mids}, {n_far} far objects {fars}"
            );
            assert!(total < crate::bench::BUDGET_TRIS_TARGET as usize, "{between:?}: {total}");
        }
    }

    /// The flag's triangles at each fineness (the lot's budget at `low` holds 68), and
    /// its cloth: from the index `flag_mesh` gives, six corners a quad of `cloth_cells`,
    /// to the mesh's end, every one of them written by `wave_cloth`.
    #[test]
    fn the_flag_s_mesh_and_its_cloth() {
        for (coarse, tris) in [(true, 68), (false, 312)] {
            let (mesh, cloth) = flag_mesh(coarse);
            let n = mesh.count_vertices();
            assert!(mesh.indices().is_none());
            assert_eq!(n / 3, tris, "coarse {coarse}");
            let [cols, rows] = cloth_cells(coarse);
            assert_eq!(cloth + (cols * rows * 6) as usize, n, "coarse {coarse}");
            let mut pos = vec![[f32::NAN; 3]; n];
            let mut nor = vec![[f32::NAN; 3]; n];
            wave_cloth(&mut pos, &mut nor, cloth, coarse, 1.3, 1.5);
            assert!(
                pos[..cloth].iter().all(|p| p[0].is_nan()),
                "the pole untouched"
            );
            assert!(pos[cloth..].iter().all(|p| p.iter().all(|v| v.is_finite())));
            assert!(nor[cloth..]
                .iter()
                .all(|v| (Vec3::from_array(*v).length() - 1.0).abs() < 1e-3));
        }
    }

    /// The lot's start marks on its deck at sea are the lot scene's, placed: every spot,
    /// flag and board (the minimaps' dots are the spots) at the lot's point plus the
    /// placement's offset and lift.
    #[test]
    fn the_deck_s_marks_are_the_lot_s_placed() {
        type St<'w, 's> = (
            Commands<'w, 's>,
            ResMut<'w, Assets<Mesh>>,
            ResMut<'w, Assets<StandardMaterial>>,
        );
        let at = crate::lot_brick::placement();
        let lot = Layout::parking_lot();
        let terrain = lot.terrain();
        let courses = crate::courses::courses(lot.lot_cones);
        let marks = |placed: Option<crate::lot_brick::Placement>| {
            let mut world = World::new();
            world.init_resource::<Assets<Mesh>>();
            world.init_resource::<Assets<StandardMaterial>>();
            let mut st: SystemState<St> = SystemState::new(&mut world);
            let (mut c, mut m, mut mt) = st.get_mut(&mut world).unwrap();
            let n =
                spawn_lot_marks(&mut c, &mut m, &mut mt, &courses, &terrain, placed, false).len();
            st.apply(&mut world);
            let spots: Vec<_> = world
                .query::<&StartSpot>()
                .iter(&world)
                .map(|s| (s.place, s.at, s.aim))
                .collect();
            let parts: Vec<_> = world
                .query::<&StartMark>()
                .iter(&world)
                .map(|m| (m.place, m.part == Part::Board, m.at))
                .collect();
            (n, spots, parts)
        };
        let (n0, s0, p0) = marks(None);
        let (n1, s1, p1) = marks(Some(at));
        assert_eq!((n0, s0.len(), p0.len()), (n1, s1.len(), p1.len()));
        assert_eq!(s0.len(), crate::challenges::Place::lot().count());
        let moved = |a: [f64; 3]| [a[0] + at.offset[0], a[1] + at.lift, a[2] + at.offset[1]];
        let near = |a: [f64; 3], b: [f64; 3]| (0..3).all(|i| (a[i] - b[i]).abs() < 1e-9);
        for (a, b) in s0.iter().zip(&s1) {
            assert!(
                a.0 == b.0 && near(moved(a.1), b.1) && near(moved(a.2), b.2),
                "{a:?} {b:?}"
            );
        }
        for (a, b) in p0.iter().zip(&p1) {
            assert!(
                a.0 == b.0 && a.1 == b.1 && near(moved(a.2), b.2),
                "{a:?} {b:?}"
            );
        }
    }

    /// Every start marker spawns its `StartSpot` and its flag, with a board or without
    /// one (where no spot was clear for it), the flag given or not; and the lot spawns
    /// both of its challenges' (spot, flag, board).
    #[test]
    fn every_start_has_its_spot_and_flag() {
        use crate::courses::Place;
        let count = |world: &mut World| {
            let spots = world.query::<&StartSpot>().iter(world).count();
            let mut q = world.query::<&StartMark>();
            let flags = q
                .iter(world)
                .filter(|m| matches!(m.part, Part::Flag { .. }))
                .count();
            let boards = q.iter(world).filter(|m| m.part == Part::Board).count();
            (spots, flags, boards)
        };
        let fresh = || {
            let mut world = World::new();
            world.init_resource::<Assets<Mesh>>();
            world.init_resource::<Assets<StandardMaterial>>();
            world
        };
        type St<'w, 's> = (
            Commands<'w, 's>,
            ResMut<'w, Assets<Mesh>>,
            ResMut<'w, Assets<StandardMaterial>>,
        );
        let mid = [10.0, 0.0, 20.0];
        for (board, flag, want) in [
            (
                Some(([14.0, 0.0, 23.0], 0.0)),
                Some(([15.0, -0.1, 23.3], 0.0)),
                (1, 1, 1),
            ),
            (None, Some(([16.0, -0.1, 20.0], 1.0)), (1, 1, 0)),
            (None, None, (1, 1, 0)),
        ] {
            let mut world = fresh();
            let mut st: SystemState<St> = SystemState::new(&mut world);
            {
                let (mut c, mut m, mut mat) = st.get_mut(&mut world).unwrap();
                spawn_start_mark(
                    &mut c,
                    &mut m,
                    &mut mat,
                    Place::Coast,
                    mid,
                    board,
                    flag,
                    true,
                );
            }
            st.apply(&mut world);
            assert_eq!(count(&mut world), want, "board {board:?} flag {flag:?}");
            let aim = world.query::<&StartSpot>().single(&world).unwrap().aim;
            assert!(aim[1] > mid[1] + 6.0, "the arrow aims at the cloth: {aim:?}");
        }
        let mut world = fresh();
        let sim = crate::sim::Sim::new();
        let mut st: SystemState<St> = SystemState::new(&mut world);
        {
            let (mut c, mut m, mut mat) = st.get_mut(&mut world).unwrap();
            spawn_lot(&mut c, &sim, &mut m, &mut mat, true);
        }
        st.apply(&mut world);
        let n = crate::challenges::Place::lot().count();
        assert_eq!(count(&mut world), (n, n, n));
    }

    /// The lot's flags stand outside their start boxes, off the car's way out (beyond
    /// the box's far edge or beside it), and their cloth flies away from the box.
    #[test]
    fn the_lot_s_flags_stand_clear_of_their_boxes() {
        let sim = crate::sim::Sim::new();
        let courses = crate::courses::courses(sim.layout.lot_cones);
        for ((place, ch), course) in crate::challenges::Place::lot().zip(&courses) {
            let sb = course.start_box;
            let (side, turn) = (ch.board)(sb);
            let mid = [0.5 * (sb[0] + sb[1]), 0.5 * (sb[2] + sb[3])];
            let (q, fly) = flag_choices(mid, [side, sb[3]], turn)[0];
            let inside = |p: [f64; 2]| {
                p[0] > sb[0] - 1.0 && p[0] < sb[1] + 1.0 && p[1] > sb[2] - 1.0 && p[1] < sb[3] + 1.0
            };
            assert!(!inside(q), "{place:?}: the pole at {q:?} by the box {sb:?}");
            let sweep = flag_sweep(q, fly);
            let d = |p: [f64; 2]| (p[0] - mid[0]).hypot(p[1] - mid[1]);
            assert!(
                d(*sweep.last().unwrap()) > d(q),
                "{place:?}: the cloth flies away"
            );
        }
    }

    /// The starts drawn on `sim`'s ground by the paths the game draws them by (the lot
    /// scene's, `spawn_lot`; a road scene's, `spawn_road_starts`; the deck's at sea,
    /// `sync_lot_on_bricks`; a world's, `course_view::world_starts`), as the places of
    /// their `StartSpot`s, world boxes and painted boxes (`StartPaint`), and the places of
    /// the courses the run builds there (`course_run::Runs::courses`), each sorted; and
    /// what is off in the painted boxes (`boxes_off`).
    fn starts_and_courses(
        mut sim: crate::sim::Sim,
    ) -> (Vec<&'static str>, Vec<&'static str>, Vec<String>) {
        use bevy::ecs::system::RunSystemOnce;
        type St<'w, 's> = (
            Commands<'w, 's>,
            ResMut<'w, Assets<Mesh>>,
            ResMut<'w, Assets<StandardMaterial>>,
        );
        // (A world's ground read round every list entry's box and flag first, so a box it
        // would draw is drawn: a start drawn without its course shows.)
        if let Some(w) = sim.world.clone() {
            for (_, m) in crate::challenge_list::in_world(&w) {
                for p in [m.box_at, m.flag_at] {
                    let _ = w.read_round(p, &mut sim.layout);
                }
            }
        }
        let mut runs = crate::course_run::Runs::for_tests();
        crate::course_run::step(&mut runs, &mut sim, false);
        let mut built: Vec<&'static str> = runs.courses.iter().map(|c| c.place.key()).collect();
        let mut world = World::new();
        world.init_resource::<Assets<Mesh>>();
        world.init_resource::<Assets<StandardMaterial>>();
        let mut st: SystemState<St> = SystemState::new(&mut world);
        {
            let (mut c, mut m, mut mt) = st.get_mut(&mut world).unwrap();
            let coarse = crate::quality::current().light_lot();
            match &sim.road {
                Some(road) => {
                    spawn_road_starts(&mut c, &mut m, &mut mt, road, coarse);
                }
                None if sim.in_lot() => spawn_lot(&mut c, &sim, &mut m, &mut mt, coarse),
                None => {}
            }
        }
        st.apply(&mut world);
        world.insert_resource(SimRes(sim));
        world.insert_resource(runs);
        world.run_system_once(sync_lot_on_bricks).unwrap();
        world
            .run_system_once(crate::course_view::world_starts)
            .unwrap();
        let mut drawn: Vec<&'static str> = world
            .query::<&StartSpot>()
            .iter(&world)
            .map(|s| s.place.key())
            .collect();
        let paints: Vec<PlacedStart> = world
            .query::<&StartPaint>()
            .iter(&world)
            .map(|p| p.0)
            .collect();
        drawn.extend(paints.iter().map(|p| p.place.key()));
        let off = boxes_off(&paints, world.resource::<crate::course_run::Runs>());
        for v in [&mut drawn, &mut built] {
            v.sort_unstable();
            v.dedup();
        }
        (drawn, built, off)
    }

    /// What is off in the boxes painted (`paints`) against the courses built (`runs`) and
    /// the challenges' files: one box for each course built and none for any other, each
    /// box's middle within 1 mm of its file's (the list's start for the lot's, `list.json`,
    /// placed on the deck at sea; `coast.json`'s box for the coast run's), and its size
    /// within 1 mm (the lot's: the box's reach along x and z, its corners', against
    /// `Course::start_box`, the size's source until `circuit.json` and `yard.json` give
    /// it; the coast's: the file's `size_m`, which must be `road_course::BOX_SIDE`
    /// square, `road_course::from_file`).
    fn boxes_off(paints: &[PlacedStart], runs: &crate::course_run::Runs) -> Vec<String> {
        use crate::courses::Place;
        let list = crate::challenge_list::list();
        let mut off = Vec::new();
        for c in &runs.courses {
            let key = c.place.key();
            let mine: Vec<_> = paints.iter().filter(|p| p.place == c.place).collect();
            let [p] = mine.as_slice() else {
                off.push(format!("{key}: {} boxes drawn for its course", mine.len()));
                continue;
            };
            let (mid, size_off) = if c.place == Place::Coast {
                let Some(r) = runs.coast.as_ref() else {
                    off.push(format!("{key}: built with no run file"));
                    continue;
                };
                let s = crate::road_course::BOX_SIDE;
                (r.box_at.0, (p.size[0] - s).abs().max((p.size[1] - s).abs()))
            } else {
                let Some(m) = list
                    .iter()
                    .find(|e| e.id == key)
                    .and_then(|e| e.marks(None))
                else {
                    off.push(format!("{key}: not in the list"));
                    continue;
                };
                let sb = c.start_box;
                let (sn, cs) = p.yaw.sin_cos();
                let (f, n) = ([cs, -sn], [sn, cs]);
                let (mut lo, mut hi) = ([f64::MAX; 2], [f64::MIN; 2]);
                for (u, v) in [(-1.0, -1.0), (1.0, -1.0), (1.0, 1.0), (-1.0, 1.0)] {
                    let (u, v) = (0.5 * u * p.size[0], 0.5 * v * p.size[1]);
                    for i in 0..2 {
                        let q = p.mid[i] + f[i] * u + n[i] * v;
                        lo[i] = lo[i].min(q);
                        hi[i] = hi[i].max(q);
                    }
                }
                let reach = [hi[0] - lo[0], hi[1] - lo[1]];
                let d =
                    ((reach[0] - (sb[1] - sb[0])).abs()).max((reach[1] - (sb[3] - sb[2])).abs());
                (runs.scene(m.box_at), d)
            };
            let d = (p.mid[0] - mid[0]).hypot(p.mid[1] - mid[1]);
            if d > 1e-3 || size_off > 1e-3 {
                off.push(format!(
                    "{key}: box {d:.4} m from its file's, its size {size_off:.4} m off"
                ));
            }
        }
        for p in paints {
            if !runs.courses.iter().any(|c| c.place == p.place) {
                off.push(format!(
                    "{}: a box drawn with no course built",
                    p.place.key()
                ));
            }
        }
        off
    }

    /// On every ground the starts drawn (box, flag, board, the minimap's dot and the
    /// arrow, which follow the `StartSpot`s) are those of the courses built there, from
    /// the same list the run reads, each painted box where its challenge's files put it
    /// and of their size (`boxes_off`): the lot scene's two, the deck's two at sea in a world,
    /// the coast run's on tusa-cefalu (skipped without `M7_SCENES`) and on the world from
    /// bricks on the coast (skipped without `M7_WORLD`; the lot's, if its deck is in the
    /// pack and read, are its own). One row per ground: what must be built and drawn there, and what must
    /// not; every ground that is wrong is named in one message.
    #[test]
    fn every_ground_draws_the_starts_of_its_built_courses() {
        use crate::scene::SceneId;
        type Open = fn() -> Option<crate::sim::Sim>;
        let lot: &[&str] = &["circuit", "yard"];
        let coast: &[&str] = &["coast"];
        let rows: [(&str, Open, &[&str], &[&str]); 4] = [
            ("the lot scene", || Some(crate::sim::Sim::new()), lot, coast),
            (
                "the deck at sea in a world",
                || {
                    Some(crate::deck_tests::sim_at(
                        Some(crate::lot_brick::placement()),
                        crate::cars::CarKind::Scheggia,
                        Layout::parking_lot().spawn.0,
                        0.0,
                    ))
                },
                lot,
                coast,
            ),
            (
                "tusa-cefalu",
                || {
                    let mut s = crate::sim::Sim::new();
                    s.set_scene(SceneId::TusaCefalu).ok()?;
                    Some(s)
                },
                coast,
                lot,
            ),
            (
                "the world from bricks on the coast",
                || {
                    std::env::var_os("M7_WORLD")?;
                    let mut s = crate::road_bricks_tests::on_the_coast()?;
                    let at = crate::road_course::here(&s).expect("the coast run").box_at.0;
                    s.world.clone()?.read_round(at, &mut s.layout);
                    Some(s)
                },
                coast,
                &[],
            ),
        ];
        let mut wrong = Vec::new();
        for (ground, open, must, never) in rows {
            let Some(sim) = open() else {
                eprintln!("{ground}: not to be had here (M7_SCENES, M7_WORLD): skipped");
                continue;
            };
            let (drawn, built, off) = starts_and_courses(sim);
            let fits =
                must.iter().all(|p| built.contains(p)) && !never.iter().any(|p| built.contains(p));
            if drawn != built || !fits || !off.is_empty() {
                wrong.push(format!(
                    "{ground}: drawn {drawn:?}, built {built:?}; must {must:?}, never {never:?}; \
                     {off:?}"
                ));
            }
        }
        assert!(wrong.is_empty(), "{}", wrong.join("; "));
    }

    /// A list whose lot box lies further than `LIST_BOX_OFF` from its course's is drawn
    /// where the run judges it: the box and its start line where the clock starts, the flag
    /// where the list puts it.
    #[test]
    fn a_lot_box_moved_in_the_list_is_drawn_where_it_is_judged() {
        let list = crate::challenge_list::list();
        let courses = crate::courses::courses(0);
        for ((place, ch), course) in crate::challenges::Place::lot().zip(&courses) {
            let m = list
                .iter()
                .find(|e| e.id == place.key())
                .and_then(|e| e.marks(None))
                .expect("each lot challenge listed");
            let sb = course.start_box;
            let judged = [0.5 * (sb[0] + sb[1]), 0.5 * (sb[2] + sb[3])];
            let at = |box_at| {
                let marks = crate::challenge_list::Marks { box_at, ..m };
                lot_start(place, ch, course, marks, None)
            };
            let (exact, moved) = (at(judged), at([judged[0] + 3.0, judged[1]]));
            assert!(
                exact.mid == judged && moved.mid == judged && moved.line == exact.line,
                "{}: the box moved with a list 3 m off its course",
                place.key()
            );
        }
    }
}

//! The views. A view is a 3D camera that draws the one world for a player (`ViewId`: whose
//! it is, `Follows`: their car), as its `Profile` says: in which light, and into the window
//! or into a picture of its own. Each player, one for now, has the road (`MainCamera`, over
//! their part of the window) and the minimap (`minimap`, a picture in their HUD).
//!
//! What a user of a view in a picture (the minimap; a mirror) has here:
//! - `spawn_view`: the view, from its profile.
//! - `Picture::show`: from where it looks and through which lens, set in `Stage::Camera`
//!   before `draw_pictures`, on every frame; `None`: it is off.
//! - `Picture::node`: the HUD node that shows the picture and gives it its size;
//!   `FrameOf`: a HUD node that shows only while the view does.
//! - `Picture::shown`: what lies where in the picture on show, for marks laid over it.
//!
//! The view's camera, its light and sky, its layers, its image and when it draws are kept
//! here: a user neither reads nor writes them. There may be any number of views. (The hole
//! detector, `world::hole_check`, whose pictures are scanned for flag colours, draws none
//! in a picture.)
//!
//! What else is a player's carries the same `ViewId`: their HUD camera, their painted sky,
//! and every part of their HUD that a system writes. A reader names the player it means or
//! goes over them all (`Views`); what belongs to the window and needs a view (the touch
//! layer, the run cards, the globe, the notes) takes the first (`ViewId::FIRST`). What one
//! player must not see of another's (the sky round another's camera) is on render layers
//! of its own (`eye_layer`, `picture_layer`).

use crate::camera::{CamState, HudCamera, MainCamera};
use bevy::camera::visibility::RenderLayers;
use bevy::camera::Viewport;
use bevy::ecs::system::SystemParam;
use bevy::math::DVec3;
use bevy::prelude::*;

pub struct ViewsPlugin;

impl Plugin for ViewsPlugin {
    fn build(&self, app: &mut App) {
        if crate::world::hole_check() > 0 {
            return;
        }
        // Every mesh spawned without layers of its own is on the world's layer and the flat
        // light's (`FLAT_LAYER`), from its spawn.
        app.register_required_components_with::<Mesh3d, RenderLayers>(world_layers);
        app.add_systems(Update, draw_pictures.in_set(crate::Stage::Camera))
            .add_systems(
                PostUpdate,
                light_flat
                    .before(bevy::camera::visibility::VisibilitySystems::CheckVisibility)
                    .before(bevy::transform::TransformSystems::Propagate),
            );
    }
}

/// The most views the window is split into.
pub const MAX: usize = 4;

/// Whose view an entity is, or belongs to: 0 is player 1's.
#[derive(Component, Clone, Copy, PartialEq, Eq, Debug, Default)]
pub struct ViewId(pub usize);

impl ViewId {
    /// Player 1's.
    pub const FIRST: ViewId = ViewId(0);
}

/// The car a view follows: its place in `Sim::cars`. On the view's 3D camera.
#[derive(Component, Clone, Copy, PartialEq, Eq, Debug, Default)]
pub struct Follows {
    pub car: usize,
}

/// The light a view is drawn in.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Light {
    /// The preset's: the sun with its shadows, under its sky.
    Scene,
    /// The painted midday's sun and ambient light on any preset, from where the sun stands:
    /// no shadows, no atmosphere (`light_flat`).
    Flat,
}

/// On the camera of a view in the scene's light: `world::switch_sky` gives it the sky of the
/// preset, with its exposure and fog.
#[derive(Component)]
pub struct SceneLit;

/// The render layer of the world in flat light: every mesh without layers of its own is on
/// it and on the world's (0). Bevy lights a view with the suns on its layers, and draws
/// shadow maps for it only from those: the scene's sun is not on this one (`SceneSun`).
pub(crate) const FLAT_LAYER: usize = 2;

/// The render layer of what the scene's sun throws a shadow of and no view draws by it: a
/// driver's head in the view from its own eyes. (After the players' own, `eye_layer`.)
pub(crate) const SHADOW_LAYER: usize = 6 + MAX;

/// The scene's sun. (Bevy takes a light's shadow casters by the layers it shares with them.)
#[derive(Component)]
#[require(RenderLayers = RenderLayers::from_layers(&[0, SHADOW_LAYER]))]
pub(crate) struct SceneSun;

/// The layers of a mesh that every view draws.
pub(crate) fn world_layers() -> RenderLayers {
    RenderLayers::from_layers(&[0, FLAT_LAYER])
}

/// The layers of a mesh that of the views in the window only `players`' draw, and every view in
/// flat light. Its shadow in the scene's sun is in all of them. (Nothing is allocated: Bevy keeps
/// the layers under 64 in the component itself.)
pub(crate) fn layers_of(players: impl Iterator<Item = ViewId>) -> RenderLayers {
    let all = RenderLayers::from_layers(&[FLAT_LAYER, SHADOW_LAYER]);
    players.fold(all, |layers, v| layers.with(eye_layer(v)))
}

/// Where a view is drawn.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Place {
    /// The player's part of the window, on every frame (`camera::fit_view`).
    Window,
    /// A picture of its own (`Picture`), redrawn `rate` times a second on the game's clock
    /// (`None`: on every frame), before the window's views. In between it keeps its last
    /// picture, its camera off, so Bevy skips its culling, shadows and drawing.
    Picture { rate: Option<f64> },
}

/// How a view is drawn.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Profile {
    pub light: Light,
    pub place: Place,
}

/// Spawn player `id`'s view of the car it `follows`; with the image it draws into. (A view
/// in a picture is given its size by the node that shows it, one in the window by
/// `camera::fit_view`.)
pub fn spawn_view<'a>(
    commands: &'a mut Commands,
    images: &mut Assets<Image>,
    (id, follows): (ViewId, Follows),
    profile: Profile,
) -> (Handle<Image>, EntityCommands<'a>) {
    let format = bevy::render::render_resource::TextureFormat::Rgba8UnormSrgb;
    let image = images.add(Image::new_target_texture(64, 64, format, None));
    let world = match profile.light {
        Light::Scene => 0,
        Light::Flat => FLAT_LAYER,
    };
    let (own, order) = match profile.place {
        Place::Window => (eye_layer(id), -1),
        Place::Picture { .. } => (picture_layer(id), -2),
    };
    let mut view = commands.spawn((
        (id, follows),
        RenderLayers::from_layers(&[world, own]),
        Camera3d::default(),
        Camera {
            order,
            is_active: profile.place == Place::Window,
            ..default()
        },
        bevy::camera::RenderTarget::Image(image.clone().into()),
    ));
    if let Place::Picture { rate } = profile.place {
        // (Its own MSAA: 4x costs little at a picture's size, and the roads' edges would
        // crawl without it as the map turns.)
        let picture = Picture {
            image: image.clone(),
            rate,
            ..default()
        };
        view.insert((picture, Msaa::Sample4));
    }
    match profile.light {
        // (`ShadowLodOrigin`: from which camera the lamps' shadows take the drawing distances;
        // without it the engine takes the one that draws to the window, the HUD's.)
        Light::Scene => view.insert((
            SceneLit,
            crate::camera::painted_fog(),
            bevy::camera::ShadowLodOrigin,
        )),
        Light::Flat => view.insert(bevy::light::AmbientLight {
            color: crate::world::AMBIENT_COLOUR,
            brightness: crate::world::PAINTED_AMBIENT,
            ..default()
        }),
    };
    (image, view)
}

/// A view in a picture: what its user asks for, and what it last drew.
#[derive(Component, Default)]
pub struct Picture {
    /// From where it looks and through which lens (`None`: off).
    pub show: Option<(Transform, Projection)>,
    image: Handle<Image>,
    rate: Option<f64>,
    /// The last picture (`None`: none since it is on).
    last: Option<Drawn>,
}

impl Picture {
    /// The parts of a HUD node that shows the picture of the view `view` (this one's
    /// entity), drawn at the size the node is laid out at.
    pub fn node(&self, view: Entity) -> (ImageNode, PictureOf) {
        (ImageNode::new(self.image.clone()), PictureOf(view))
    }

    /// What lies where in the picture on show, until the next is drawn (`None`: it is off).
    pub fn shown(&self) -> Option<&Drawn> {
        self.last.as_ref()
    }

    /// Whether it draws at `now` [s] what is seen through `eye` and `lens`: when it is due,
    /// or at once if it is new, `resized` or its lens changed.
    fn draws(&mut self, eye: Mat4, lens: Mat4, resized: bool, now: f64) -> bool {
        let draw = resized
            || self.last.as_ref().is_none_or(|d| {
                // (A thousandth of the period early: frame times jitter about a multiple
                // of it.)
                let due = |r| now - d.at >= (1.0 - 1e-3) / r || now < d.at;
                self.rate.is_none_or(due) || d.lens != lens
            });
        if draw {
            self.last = Some(Drawn {
                at: now,
                origin: crate::origin::get(),
                eye,
                lens,
            });
        }
        draw
    }
}

/// A picture as drawn: when [s], and from the world to it, through render space (its origin
/// then).
pub struct Drawn {
    at: f64,
    origin: [f64; 2],
    eye: Mat4,
    lens: Mat4,
}

impl Drawn {
    /// Where the point `p` of the world is, in parts of the picture from its top left
    /// corner (outside 0..1: beyond its edge; `None`: behind the view).
    pub fn place(&self, p: [f64; 3]) -> Option<Vec2> {
        let [x, z] = [p[0] - self.origin[0], p[2] - self.origin[1]];
        let c = self.lens * self.eye * DVec3::new(x, p[1], z).as_vec3().extend(1.0);
        (c.w > 0.0).then(|| Vec2::new(0.5 + 0.5 * c.x / c.w, 0.5 - 0.5 * c.y / c.w))
    }

    /// The turn of the direction `dir` on the picture, clockwise from up [deg].
    pub fn turn(&self, dir: Vec3) -> f32 {
        let d = self.eye.transform_vector3(dir);
        d.x.atan2(d.y).to_degrees()
    }
}

/// On a HUD node (`Picture::node`): the view whose picture it shows.
#[derive(Component)]
pub struct PictureOf(pub Entity);

/// On a HUD node: shown only while this view is.
#[derive(Component)]
pub struct FrameOf(pub Entity);

/// Draw the views in pictures that are due, each at the size of its node, and show their
/// frames. (Written only on a change: a HUD at rest is not laid out again.)
pub fn draw_pictures(
    time: Res<Time>,
    mut images: ResMut<Assets<Image>>,
    nodes: Query<(&PictureOf, &ComputedNode)>,
    mut frames: Query<(&FrameOf, &mut Node)>,
    mut views: Query<(
        Entity,
        &mut Picture,
        &mut Camera,
        &mut Transform,
        &mut Projection,
    )>,
) {
    for (e, mut view, mut camera, mut at, mut lens) in &mut views {
        let display = match view.show {
            Some(_) => Display::Flex,
            None => Display::None,
        };
        for (_, mut n) in frames.iter_mut().filter(|f| f.0 .0 == e) {
            if n.display != display {
                n.display = display;
            }
        }
        let draw = if let Some((from, mut through)) = view.show.clone() {
            // (A node not laid out yet has no size: the image keeps its own.)
            let want = nodes.iter().find(|n| n.0 .0 == e).map(|n| n.1.size());
            let want = want.map(|s| s.round().as_uvec2());
            let resized = want
                .filter(|s| s.min_element() >= 16)
                .is_some_and(|s| fit_image(&mut images, &view.image, s));
            let size = images.get(&view.image).map_or(Vec2::ONE, |i| i.size_f32());
            through.update(size.x, size.y);
            let (eye, clip) = (from.to_matrix().inverse(), through.get_clip_from_view());
            let draw = view.draws(eye, clip, resized, time.elapsed_secs_f64());
            if draw {
                // (The projection written makes Bevy read the image's size on this frame.)
                (*at, *lens) = (from, through);
            }
            draw
        } else {
            view.last = None;
            false
        };
        if camera.is_active != draw {
            camera.is_active = draw;
        }
    }
}

/// Give a view's image the size it is shown at [physical pixels]; whether it changed.
pub fn fit_image(images: &mut Assets<Image>, image: &Handle<Image>, want: UVec2) -> bool {
    let other = images.get(image).is_some_and(|i| i.size() != want);
    if let Some(mut i) = other.then(|| images.get_mut(image)).flatten() {
        i.resize(bevy::render::render_resource::Extent3d {
            width: want.x,
            height: want.y,
            depth_or_array_layers: 1,
        });
    }
    other
}

/// The sun of the views in flat light.
#[derive(Component)]
pub(crate) struct FlatSun;

/// Keep the flat sun in the scene's sun's direction and colour (at night the moon's direction
/// alone: a picture in flat light is a midday's), at the painted midday's strength and without shadows (`quality` gives every sun the preset's); spawned with the
/// first sun seen.
#[allow(clippy::type_complexity)]
pub(crate) fn light_flat(
    mut commands: Commands,
    suns: Query<(&DirectionalLight, &Transform), With<SceneSun>>,
    mut flat: Query<(&mut DirectionalLight, &mut Transform), (With<FlatSun>, Without<SceneSun>)>,
    dusk: Option<Res<crate::dusk::Dusk>>,
) {
    let Some((sun, at)) = suns.iter().next() else {
        return;
    };
    let Ok((mut light, mut t)) = flat.single_mut() else {
        let light = DirectionalLight {
            illuminance: crate::world::PAINTED_SUN_LUX,
            shadow_maps_enabled: false,
            ..sun.clone()
        };
        commands.spawn((FlatSun, light, *at, RenderLayers::layer(FLAT_LAYER)));
        return;
    };
    let colour = match dusk.is_some_and(|d| d.night() > 0.0) {
        true => crate::world::PAINTED_SUN_COLOUR,
        false => sun.color,
    };
    if light.color != colour || light.shadow_maps_enabled {
        light.color = colour;
        light.shadow_maps_enabled = false;
    }
    t.set_if_neq(*at);
}

/// A view as the run starts it.
pub struct Start {
    pub car: usize,
    pub cam: CamState,
}

/// The views the run starts with, taken by `camera::spawn_views`.
#[derive(Resource)]
pub struct StartViews(pub Vec<Start>);

impl StartViews {
    /// `n` views of car 0 (`--views N`). The first has `cam`; to tell the others from it,
    /// view `k` starts `k` camera modes on (and without `--eye`'s fixed place).
    pub fn of_one_car(n: usize, cam: CamState) -> StartViews {
        let mut mode = cam.mode;
        let others: Vec<Start> = (1..n.clamp(1, MAX))
            .map(|_| {
                mode = mode.next();
                let mut cam = cam.clone();
                cam.mode = mode;
                cam.car_eye = None;
                Start { car: 0, cam }
            })
            .collect();
        let mut all = vec![Start { car: 0, cam }];
        all.extend(others);
        StartViews(all)
    }
}

/// The players' views of the road and the car each follows.
#[derive(SystemParam)]
pub struct Views<'w, 's> {
    q: Query<'w, 's, (&'static ViewId, &'static Follows, &'static CamState), With<MainCamera>>,
}

impl Views<'_, '_> {
    /// Each view with the car it follows.
    pub fn iter(&self) -> impl Iterator<Item = (ViewId, usize)> + '_ {
        self.q.iter().map(|(v, f, _)| (*v, f.car))
    }

    /// The car view `v` follows (`None`: no such view).
    pub fn car(&self, v: ViewId) -> Option<usize> {
        self.iter().find(|(id, _)| *id == v).map(|(_, car)| car)
    }

    /// Whether player `v`'s road camera goes with their car (not `--shots look`'s and
    /// `--eye`'s, which stand still).
    pub fn with_car(&self, v: ViewId) -> bool {
        let mut q = self.q.iter();
        q.any(|(id, _, cam)| *id == v && cam.fixed.is_none() && cam.car_eye.is_none())
    }
}

/// Something a system remembers for each view, at its default until first asked for.
pub struct PerView<T>(Vec<T>);

impl<T> Default for PerView<T> {
    fn default() -> Self {
        PerView(Vec::new())
    }
}

impl<T: Default> PerView<T> {
    pub fn of(&mut self, v: ViewId) -> &mut T {
        if self.0.len() <= v.0 {
            self.0.resize_with(v.0 + 1, T::default);
        }
        &mut self.0[v.0]
    }
}

/// The HUD cameras: each one's viewport is its view's rectangle in the window.
pub type HudCams<'w, 's> = Query<'w, 's, (&'static ViewId, &'static Camera), With<HudCamera>>;

/// View `v`'s HUD camera.
pub fn hud_camera<'a>(cams: &'a HudCams, v: ViewId) -> Option<&'a Camera> {
    cams.iter().find(|(id, _)| **id == v).map(|(_, c)| c)
}

/// The view under the point `at` of the window [physical pixels] (off them all: the first).
pub fn under(cams: &HudCams, at: Vec2) -> ViewId {
    cams.iter()
        .find(|(_, c)| {
            c.physical_viewport_rect().is_some_and(|r| {
                let (min, max) = (r.min.as_vec2(), r.max.as_vec2());
                at.cmpge(min).all() && at.cmplt(max).all()
            })
        })
        .map_or(ViewId::FIRST, |(v, _)| *v)
}

/// The window's point `at` counted from view `v`'s corner, as its HUD is laid out
/// [physical pixels].
pub fn in_view(cams: &HudCams, v: ViewId, at: Vec2) -> Vec2 {
    let corner = hud_camera(cams, v)
        .and_then(|c| c.viewport.as_ref())
        .map_or(Vec2::ZERO, |p| p.physical_position.as_vec2());
    at - corner
}

/// View `k`'s rectangle of `n` in an area of `size` pixels: one the whole, two one above
/// the other (each keeps a wide view of the road), three and four a quarter each, row by
/// row (of three, the last quarter is left empty). They meet without a gap or an overlap
/// whatever the size: the first of two takes the odd pixel.
pub fn rect(size: UVec2, n: usize, k: usize) -> URect {
    let mid = UVec2::new(size.x.div_ceil(2), size.y.div_ceil(2));
    let (cols, rows) = match n {
        0 | 1 => (1, 1),
        2 => (1, 2),
        _ => (2, 2),
    };
    let span = |i: usize, parts: usize, mid: u32, end: u32| match (parts, i) {
        (1, _) => (0, end),
        (_, 0) => (0, mid),
        _ => (mid, end),
    };
    let (x0, x1) = span(k % cols, cols, mid.x, size.x);
    let (y0, y1) = span(k / cols, rows, mid.y, size.y);
    URect::new(x0, y0, x1, y1)
}

/// The pixels view `px` large may be drawn at, of the quality's `cap` shared by views of
/// `all` pixels together, by area.
pub fn share(cap: Option<u64>, px: u64, all: u64) -> Option<u64> {
    cap.map(|c| (c as u128 * px as u128 / all.max(1) as u128) as u64)
}

/// Lay the views out in the window less `below` physical pixels at its foot (the telemetry
/// panel; a window too low for it keeps its whole height): each HUD camera's viewport
/// (`None`: the whole window), which `camera::fit_view` gives the 3D view.
pub fn lay_out(cams: &mut Query<(&ViewId, &mut Camera), With<HudCamera>>, below: u32) {
    let n = cams.iter().count();
    for (v, mut cam) in cams.iter_mut() {
        let want = cam.physical_target_size().and_then(|size| {
            let above =
                (below > 0 && size.y > below + 64).then(|| UVec2::new(size.x, size.y - below));
            let r = rect(above.unwrap_or(size), n, v.0);
            // (No viewport for the whole window, nor for a window too small to split.)
            let whole = above.is_none() && n < 2;
            (!whole && !r.is_empty()).then(|| (r.min, r.size()))
        });
        let have = cam
            .viewport
            .as_ref()
            .map(|p| (p.physical_position, p.physical_size));
        if have != want {
            cam.viewport = want.map(|(p, s)| Viewport {
                physical_position: p,
                physical_size: s,
                ..default()
            });
        }
    }
}

/// The render layer only player `v`'s view of the road sees beside the world's (0): its
/// painted sky. (The others: 1 and 3 to 5 the players' pictures, `picture_layer`; 2 the
/// world in flat light, `FLAT_LAYER`; 10 what only throws a shadow,
/// `SHADOW_LAYER`; 11 the globe, `globe::LAYER`.)
pub fn eye_layer(v: ViewId) -> usize {
    6 + v.0
}

/// The render layer only player `v`'s views in pictures see beside the world's: their
/// painted sky.
pub fn picture_layer(v: ViewId) -> usize {
    match v.0 {
        0 => 1,
        k => 2 + k,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const SIZES: [UVec2; 6] = [
        UVec2::new(1600, 900),
        UVec2::new(1601, 901),
        UVec2::new(1600, 595),
        UVec2::new(1279, 720),
        UVec2::new(3, 5),
        UVec2::new(2, 2),
    ];

    /// Every pixel of the area is one view's, but for the empty quarter of three.
    #[test]
    fn views_tile_the_area_to_the_pixel() {
        for size in SIZES {
            for n in 1..=MAX {
                let r: Vec<URect> = (0..n).map(|k| rect(size, n, k)).collect();
                let area = |r: &URect| r.width() as u64 * r.height() as u64;
                let mut sum: u64 = r.iter().map(area).sum();
                if n == 3 {
                    sum += area(&rect(size, 4, 3));
                }
                assert_eq!(sum, size.x as u64 * size.y as u64, "{size} in {n}");
                for (i, a) in r.iter().enumerate() {
                    assert!(
                        !a.is_empty() && a.max.cmple(size).all(),
                        "{size} in {n}: {a:?}"
                    );
                    for b in &r[i + 1..] {
                        assert!(a.intersect(*b).is_empty(), "{size} in {n}: {a:?} {b:?}");
                    }
                }
            }
        }
    }

    #[test]
    fn views_lie_where_the_players_look_for_them() {
        let s = UVec2::new(1601, 901);
        assert_eq!(rect(s, 1, 0), URect::new(0, 0, 1601, 901));
        assert_eq!(rect(s, 2, 0), URect::new(0, 0, 1601, 451));
        assert_eq!(rect(s, 2, 1), URect::new(0, 451, 1601, 901));
        for n in [3, 4] {
            assert_eq!(rect(s, n, 0), URect::new(0, 0, 801, 451));
            assert_eq!(rect(s, n, 1), URect::new(801, 0, 1601, 451));
            assert_eq!(rect(s, n, 2), URect::new(0, 451, 801, 901));
        }
        assert_eq!(rect(s, 4, 3), URect::new(801, 451, 1601, 901));
    }

    /// Views together draw no more pixels than one view may; one view alone has the whole
    /// cap; without a cap, or under it, none is scaled down.
    #[test]
    fn the_pixel_cap_is_shared_by_area() {
        let px = |s: UVec2| s.x as u64 * s.y as u64;
        let cap = 1280 * 720;
        for size in SIZES {
            for n in 1..=MAX {
                let full: Vec<UVec2> = (0..n).map(|k| rect(size, n, k).size()).collect();
                let all: u64 = full.iter().map(|s| px(*s)).sum();
                let drawn: u64 = full
                    .iter()
                    .map(|s| px(crate::camera::view_size(*s, share(Some(cap), px(*s), all))))
                    .sum();
                assert!(drawn <= cap, "{size} in {n}: {drawn}");
                if all <= cap {
                    assert_eq!(drawn, all, "{size} in {n}: scaled under the cap");
                }
            }
        }
        assert_eq!(share(Some(cap), 1_440_000, 1_440_000), Some(cap));
        assert_eq!(share(None, 10, 20), None);
    }

    /// No layer is two views', the world's (0), the flat light's (`FLAT_LAYER`)
    /// or the globe's.
    #[test]
    fn every_view_has_layers_of_its_own() {
        let mut all = vec![0, FLAT_LAYER, SHADOW_LAYER, crate::globe::LAYER];
        for v in (0..MAX).map(ViewId) {
            all.extend([eye_layer(v), picture_layer(v)]);
        }
        let n = all.len();
        all.sort();
        all.dedup();
        assert_eq!(all.len(), n);
    }

    /// `--views N`: the first view as the run asked, each other one camera mode on.
    #[test]
    fn started_views_differ_by_their_camera_mode() {
        use crate::camera::CamMode;
        let mut cam = CamState::default();
        cam.mode = CamMode::Orbit;
        cam.top_height = 260.0;
        cam.car_eye = Some((Vec3::ZERO, Vec3::X, 60.0));
        let v = StartViews::of_one_car(4, cam).0;
        let modes: Vec<CamMode> = v.iter().map(|s| s.cam.mode).collect();
        assert_eq!(
            modes,
            [
                CamMode::Orbit,
                CamMode::TopDown,
                CamMode::Chase,
                CamMode::Cockpit
            ]
        );
        assert!(v.iter().all(|s| s.car == 0 && s.cam.top_height == 260.0));
        assert!(v[0].cam.car_eye.is_some() && v[1..].iter().all(|s| s.cam.car_eye.is_none()));
        assert_eq!(StartViews::of_one_car(1, CamState::default()).0.len(), 1);
    }

    /// One view has the whole window, and what the telemetry panel leaves of it; two halve
    /// that. A window too low for the panel keeps its height; one too small to split has
    /// no viewport cut from it.
    #[test]
    fn views_are_laid_out_over_the_panel() {
        use bevy::ecs::system::RunSystemOnce;
        let laid = |window: UVec2, n: usize, below: u32| -> Vec<Option<(UVec2, UVec2)>> {
            let mut w = World::new();
            for k in 0..n {
                let mut camera = Camera::default();
                camera.computed.target_info = Some(bevy::camera::RenderTargetInfo {
                    physical_size: window,
                    scale_factor: 1.0,
                });
                w.spawn((HudCamera, ViewId(k), camera));
            }
            // (Twice: with the panel there first, so that what it cut is given back.)
            for b in [300, below] {
                w.run_system_once(
                    move |mut cams: Query<(&ViewId, &mut Camera), With<HudCamera>>| {
                        lay_out(&mut cams, b)
                    },
                )
                .unwrap();
            }
            let mut v: Vec<(usize, Option<(UVec2, UVec2)>)> = w
                .query::<(&ViewId, &Camera)>()
                .iter(&w)
                .map(|(v, c)| {
                    let p = c.viewport.as_ref();
                    (v.0, p.map(|p| (p.physical_position, p.physical_size)))
                })
                .collect();
            v.sort_by_key(|v| v.0);
            v.into_iter().map(|v| v.1).collect()
        };
        let at = |x, y, w, h| Some((UVec2::new(x, y), UVec2::new(w, h)));
        let s = UVec2::new(1601, 901);
        assert_eq!(laid(s, 1, 0), [None]);
        assert_eq!(laid(s, 1, 300), [at(0, 0, 1601, 601)]);
        assert_eq!(laid(s, 2, 0), [at(0, 0, 1601, 451), at(0, 451, 1601, 450)]);
        assert_eq!(
            laid(s, 2, 300),
            [at(0, 0, 1601, 301), at(0, 301, 1601, 300)]
        );
        // Too low for the panel (64 px are kept over it).
        let low = UVec2::new(1600, 364);
        assert_eq!(laid(low, 1, 300), [None]);
        assert_eq!(
            laid(low, 2, 300),
            [at(0, 0, 1600, 182), at(0, 182, 1600, 182)]
        );
        // One pixel high: the second view has nothing.
        let line = UVec2::new(1600, 1);
        assert_eq!(laid(line, 2, 0), [at(0, 0, 1600, 1), None]);
    }

    /// The pointer's view and its place in it: half-open rectangles, off them all the first.
    #[test]
    fn the_pointer_is_in_one_view() {
        use bevy::ecs::system::RunSystemOnce;
        let mut w = World::new();
        let size = UVec2::new(1601, 901);
        for k in 0..3 {
            let r = rect(size, 3, k);
            let camera = Camera {
                viewport: Some(Viewport {
                    physical_position: r.min,
                    physical_size: r.size(),
                    ..default()
                }),
                ..default()
            };
            w.spawn((HudCamera, ViewId(k), camera));
        }
        w.run_system_once(|cams: HudCams| {
            let at = |x: f32, y: f32| {
                let p = Vec2::new(x, y);
                let v = under(&cams, p);
                (v.0, in_view(&cams, v, p))
            };
            assert_eq!(at(800.5, 450.5), (0, Vec2::new(800.5, 450.5)));
            assert_eq!(at(801.0, 10.0), (1, Vec2::new(0.0, 10.0)));
            assert_eq!(at(20.0, 451.0), (2, Vec2::new(20.0, 0.0)));
            assert_eq!(at(1200.0, 700.0).0, 0, "the empty quarter");
        })
        .unwrap();
    }

    /// Another user than the minimap, through the same calls: for each of two players a view
    /// as a mirror's (a perspective lens, the scene's light), one 10 times a second, one on
    /// every frame. Each has its picture at its node's size and its rate, draws at once when
    /// it is new, its node or its lens changes or the clock goes back (a new run of the
    /// virtual clock), and neither draws nor shows its frame while it is off.
    #[test]
    fn any_user_gets_its_picture_at_its_size_and_rate() {
        use bevy::ecs::system::{RunSystemOnce, SystemId};
        let mut w = World::new();
        w.init_resource::<Assets<Image>>();
        w.init_resource::<Messages<bevy::window::WindowResized>>();
        w.init_resource::<Messages<bevy::window::WindowCreated>>();
        w.init_resource::<Messages<bevy::window::WindowScaleFactorChanged>>();
        w.init_resource::<Messages<AssetEvent<Image>>>();
        w.init_resource::<bevy::render::texture::ManualTextureViews>();
        w.insert_resource(Time::<()>::default());
        let lens = |fov: f32| {
            Projection::Perspective(PerspectiveProjection {
                fov: fov.to_radians(),
                ..default()
            })
        };
        let rates = [Some(10.0), None];
        w.run_system_once(move |mut c: Commands, mut images: ResMut<Assets<Image>>| {
            for (k, rate) in rates.into_iter().enumerate() {
                let of = (ViewId(k), Follows { car: k });
                let profile = Profile {
                    light: Light::Scene,
                    place: Place::Picture { rate },
                };
                spawn_view(&mut c, &mut images, of, profile);
            }
        })
        .unwrap();
        let mut mirrors = w.query::<(&ViewId, Entity)>();
        let mut mirrors: Vec<_> = mirrors.iter(&w).map(|(v, e)| (v.0, e)).collect();
        mirrors.sort();
        let mirrors: Vec<Entity> = mirrors.iter().map(|m| m.1).collect();
        let nodes: Vec<Entity> = mirrors
            .iter()
            .map(|&e| {
                let shows = w.get::<Picture>(e).unwrap().node(e);
                w.spawn((FrameOf(e), shows, ComputedNode::default())).id()
            })
            .collect();
        let resize = |w: &mut World, k: usize, x: f32, y: f32| {
            w.get_mut::<ComputedNode>(nodes[k]).unwrap().size = Vec2::new(x, y);
        };
        let show = |w: &mut World, k: usize, what: Option<(Transform, Projection)>| {
            w.get_mut::<Picture>(mirrors[k]).unwrap().show = what;
        };
        for k in 0..2 {
            resize(&mut w, k, 200.0, 50.0 * (k + 1) as f32);
            show(&mut w, k, Some((Transform::default(), lens(40.0))));
        }
        let draw: SystemId = w.register_system(draw_pictures);
        let sizes: SystemId = w.register_system(bevy::render::camera::camera_system);
        // One frame `dt` later: whether mirror `k` drew, at the size of its image then.
        let frame = |w: &mut World, k: usize, dt: f64| {
            w.resource_mut::<Time>()
                .advance_by(std::time::Duration::from_secs_f64(dt));
            w.run_system(draw).unwrap();
            w.run_system(sizes).unwrap();
            let cam = w.get::<Camera>(mirrors[k]).unwrap();
            cam.is_active.then(|| cam.physical_target_size().unwrap())
        };
        assert_eq!(frame(&mut w, 0, 0.0), Some(UVec2::new(200, 50)), "new");
        assert_eq!(frame(&mut w, 1, 0.0), Some(UVec2::new(200, 100)));
        for (k, want) in [(0, 100), (1, 600)] {
            let n = (0..600)
                .filter(|_| frame(&mut w, k, 1.0 / 60.0).is_some())
                .count();
            assert_eq!(n, want, "{:?} a second, in 10 s", rates[k]);
        }
        assert!(frame(&mut w, 0, 1.0).is_some() && frame(&mut w, 0, 0.01).is_none());
        resize(&mut w, 0, 300.0, 60.0);
        assert_eq!(frame(&mut w, 0, 0.01), Some(UVec2::new(300, 60)), "resized");
        assert!(frame(&mut w, 0, 0.01).is_none());
        show(&mut w, 0, Some((Transform::default(), lens(50.0))));
        assert!(frame(&mut w, 0, 0.01).is_some(), "another lens");
        show(&mut w, 0, None);
        assert!(frame(&mut w, 0, 1.0).is_none(), "off");
        let shown = |w: &World, k: usize| w.get::<Node>(nodes[k]).unwrap().display;
        assert_eq!((shown(&w, 0), shown(&w, 1)), (Display::None, Display::Flex));
        show(&mut w, 0, Some((Transform::default(), lens(50.0))));
        assert!(frame(&mut w, 0, 0.01).is_some(), "on again");
        assert_eq!(shown(&w, 0), Display::Flex);
        assert!(frame(&mut w, 0, 0.01).is_none());
        w.insert_resource(Time::<()>::default());
        assert!(frame(&mut w, 0, 0.0).is_some(), "the clock went back");
    }

    /// Points and directions of the world where a lens of either kind draws them.
    #[test]
    fn what_is_drawn_lies_where_it_is_said_to() {
        let at = Transform::from_xyz(5.0, 100.0, 7.0).looking_at(Vec3::new(5.0, 0.0, 7.0), Vec3::X);
        let drawn = |mut lens: Projection| {
            lens.update(200.0, 100.0);
            Drawn {
                at: 0.0,
                origin: [1000.0, -2000.0],
                eye: at.to_matrix().inverse(),
                lens: lens.get_clip_from_view(),
            }
        };
        let world = |p: [f64; 3]| [p[0] + 1000.0, p[1], p[2] - 2000.0];
        let near = |d: &Drawn, p: [f64; 3], x: f32, y: f32| {
            let got = d.place(world(p)).unwrap();
            assert!((got - Vec2::new(x, y)).length() < 1e-5, "{p:?}: {got}");
        };
        // From above, x up and z right; 80 m by 40 m.
        let map = drawn(Projection::Orthographic(OrthographicProjection {
            scaling_mode: bevy::camera::ScalingMode::FixedVertical {
                viewport_height: 40.0,
            },
            ..OrthographicProjection::default_3d()
        }));
        near(&map, [5.0, 0.0, 7.0], 0.5, 0.5);
        near(&map, [25.0, 0.0, 47.0], 1.0, 0.0);
        near(&map, [15.0, 90.0, -13.0], 0.25, 0.25);
        assert!((map.turn(Vec3::X)).abs() < 1e-3);
        assert!((map.turn(Vec3::Z) - 90.0).abs() < 1e-3, "clockwise");
        // A right angle's lens: 100 m away its picture is 200 m high.
        let eye = drawn(Projection::Perspective(PerspectiveProjection {
            fov: std::f32::consts::FRAC_PI_2,
            ..default()
        }));
        near(&eye, [5.0, 0.0, 7.0], 0.5, 0.5);
        near(&eye, [105.0, 0.0, 7.0], 0.5, 0.0);
        near(&eye, [5.0, 0.0, 107.0], 0.75, 0.5);
        assert_eq!(eye.place(world([5.0, 200.0, 7.0])), None, "behind it");
    }

    /// A view in flat light sees the world on the flat light's layer alone, whose sun has
    /// the painted midday's strength and never a shadow, whatever the preset gives the suns;
    /// one in the scene's light sees the world's layer and is marked for the sky. In a
    /// picture neither draws before it is asked to.
    #[test]
    fn a_view_is_drawn_in_its_own_light() {
        use bevy::ecs::system::RunSystemOnce;
        let mut w = World::new();
        w.init_resource::<Assets<Image>>();
        w.run_system_once(|mut c: Commands, mut images: ResMut<Assets<Image>>| {
            for (k, light) in [Light::Scene, Light::Flat].into_iter().enumerate() {
                let place = Place::Picture { rate: None };
                let of = (ViewId(k), Follows::default());
                spawn_view(&mut c, &mut images, of, Profile { light, place });
            }
        })
        .unwrap();
        let mut views = w.query::<(&ViewId, &RenderLayers, &Camera, Has<SceneLit>)>();
        for (id, layers, camera, lit) in views.iter(&w) {
            let flat = id.0 == 1;
            assert_eq!(layers.intersects(&RenderLayers::layer(0)), !flat);
            assert_eq!(layers.intersects(&RenderLayers::layer(FLAT_LAYER)), flat);
            assert!(layers.intersects(&RenderLayers::layer(picture_layer(*id))));
            assert_eq!((lit, camera.is_active), (!flat, false));
        }
        let sun = DirectionalLight {
            illuminance: 130_000.0,
            shadow_maps_enabled: true,
            ..default()
        };
        let at = Transform::default().looking_to(Vec3::new(1.0, -1.0, 0.0), Vec3::Y);
        w.spawn((SceneSun, sun, at));
        w.run_system_once(light_flat).unwrap();
        for mut sun in w.query::<&mut DirectionalLight>().iter_mut(&mut w) {
            sun.shadow_maps_enabled = true;
        }
        w.run_system_once(light_flat).unwrap();
        let mut flat =
            w.query_filtered::<(&DirectionalLight, &Transform, &RenderLayers), With<FlatSun>>();
        let (sun, t, layers) = flat.single(&w).unwrap();
        assert_eq!(sun.illuminance, crate::world::PAINTED_SUN_LUX);
        assert!(!sun.shadow_maps_enabled);
        assert_eq!((t, layers), (&at, &RenderLayers::layer(FLAT_LAYER)));
    }

    #[test]
    fn what_a_view_remembers_is_its_own() {
        let mut m = PerView::<u32>::default();
        *m.of(ViewId(2)) = 7;
        assert_eq!((*m.of(ViewId(0)), *m.of(ViewId(2))), (0, 7));
    }
}

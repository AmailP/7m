//! Cameras: smoothed chase, cockpit (driver's eyes, right-hand seat), mouse orbit, and
//! top-down. One Bevy camera whose transform is driven by the selected mode.
//!
//! While the car reverses, the chase camera turns round to look the way the car goes, or
//! rises to a view from above (`ReverseView`, chosen in the drawer); `ReverseWatch` decides
//! when the car is reversing, from the gear and the motion only.

use crate::car_view::iso_to_transform;
use crate::SimRes;
use bevy::input::mouse::{AccumulatedMouseMotion, AccumulatedMouseScroll};
use bevy::prelude::*;

pub struct CameraPlugin;

impl Plugin for CameraPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<CamState>()
            .add_systems(Startup, spawn_camera)
            .add_systems(
                PostUpdate,
                (fit_view, match_overlay_hdr)
                    .chain()
                    .before(bevy::camera::CameraUpdateSystems),
            )
            .add_systems(Update, update_camera.in_set(crate::Stage::Camera));
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum CamMode {
    #[default]
    Chase,
    Cockpit,
    Orbit,
    TopDown,
}

impl CamMode {
    pub fn next(self) -> Self {
        match self {
            CamMode::Chase => CamMode::Cockpit,
            CamMode::Cockpit => CamMode::Orbit,
            CamMode::Orbit => CamMode::TopDown,
            CamMode::TopDown => CamMode::Chase,
        }
    }
    pub fn label(self) -> &'static str {
        match self {
            CamMode::Chase => "chase",
            CamMode::Cockpit => "cockpit",
            CamMode::Orbit => "orbit",
            CamMode::TopDown => "top-down",
        }
    }
}

/// What the chase camera does while the car reverses (the drawer's "Reverse view").
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum ReverseView {
    /// Swing round the car to look the way it is going.
    #[default]
    Turn,
    /// Rise to a view from straight above, the car's nose at the top of the screen.
    Overhead,
    /// Stay behind the car (as before this option existed).
    Off,
}

impl ReverseView {
    pub const ALL: [ReverseView; 3] = [ReverseView::Turn, ReverseView::Overhead, ReverseView::Off];

    /// The drawer's words.
    pub fn label(self) -> &'static str {
        match self {
            ReverseView::Turn => "turn round",
            ReverseView::Overhead => "overhead",
            ReverseView::Off => "off",
        }
    }

    /// The saved value and `--reverse-view`'s.
    pub fn key(self) -> &'static str {
        match self {
            ReverseView::Turn => "turn",
            ReverseView::Overhead => "overhead",
            ReverseView::Off => "off",
        }
    }

    pub fn parse(s: &str) -> Option<ReverseView> {
        let s = s.trim();
        ReverseView::ALL
            .into_iter()
            .find(|r| r.key().eq_ignore_ascii_case(s))
    }
}

/// What the reverse watch reads of the car: the gear (-1 reverse, 0 neutral) and the
/// forward speed of the body [m/s] (negative going backwards). Live from the sim, in a
/// replay from the recorded channels, so a replay turns the camera where the drive did.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Drive {
    pub gear: i32,
    pub speed: f32,
}

/// Speed [m/s] the car may still be rolling the other way when the gear is chosen: 3 km/h,
/// the owner's figure (a walking pace: R chosen before the car has quite stopped still
/// turns the view, and first chosen before it has quite stopped turns it back).
const ROLLING: f32 = 3.0 / 3.6;
/// How long [s] the gear and speed must hold before the camera turns, either way (the
/// same both ways, as the rules are mirror images): an estimate, long enough that a quick
/// shift through R or first does nothing, short enough that the view has turned before
/// the car has gone a car's length at creeping speed.
const TURN_AFTER: f32 = 0.3;
/// Time [s] the chase camera takes to swing round (or rise above the car): an estimate,
/// quick enough to see where the car goes, slow enough to keep one's bearings.
pub const SWING_S: f32 = 0.7;
/// Height [m] of the overhead reverse view above the car: an estimate that shows about
/// 7 m either way along the car at the chase view's field of view, a parking bay and the
/// cars either side of it. (The top-down camera, `CamMode::TopDown`, is a map: 45 m up,
/// north at the top.)
pub const OVERHEAD_H: f32 = 12.0;
/// How far behind the car [m] the overhead reverse view is centred, so more of the ground
/// the car backs into is on screen than of the ground it leaves: an estimate, about half a
/// car's length.
pub const OVERHEAD_BEHIND: f32 = 2.5;

/// Whether the car is reversing, with a delay and hysteresis so the camera does not flick:
/// it is once reverse is engaged and the car is not going forwards faster than `ROLLING`
/// (backing up, standing, or still creeping forwards), for `TURN_AFTER`; it stops, the
/// mirror image, once a forward gear is engaged and the car is not going backwards faster
/// than `ROLLING`, for the same time. Anything else (neutral, R while still rolling
/// forwards faster, first while still rolling back faster) leaves it as it is. Only R turns
/// the view round, so a car rolling back in first on a hill start is not reversing.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct ReverseWatch {
    pub on: bool,
    held: f32,
}

impl ReverseWatch {
    /// The car wants the reverse view this instant.
    fn reversing(d: Drive) -> bool {
        d.gear < 0 && d.speed <= ROLLING
    }

    /// The car wants the forward view this instant.
    fn forwards(d: Drive) -> bool {
        d.gear > 0 && d.speed >= -ROLLING
    }

    /// Advance by `dt` seconds of the car's time (sim or replay time, so pauses hold it).
    pub fn step(&mut self, d: Drive, dt: f32) -> bool {
        let want = if self.on {
            !Self::forwards(d)
        } else {
            Self::reversing(d)
        };
        if want == self.on {
            self.held = 0.0;
        } else {
            self.held += dt.max(0.0);
            if self.held >= TURN_AFTER {
                self.on = want;
                self.held = 0.0;
            }
        }
        self.on
    }

    /// Start afresh from one instant (the shown car jumped: scrubbing a replay, a reset).
    pub fn settle(&mut self, d: Drive) {
        self.on = Self::reversing(d);
        self.held = 0.0;
    }
}

#[derive(Resource)]
pub struct CamState {
    pub mode: CamMode,
    /// Height of the top-down camera above the car [m].
    pub top_height: f32,
    orbit_yaw: f32,
    orbit_pitch: f32,
    orbit_dist: f32,
    /// Smoothed chase heading (unit, horizontal) and camera position.
    chase_dir: Vec3,
    chase_pos: Vec3,
    /// Chase view's distance from the car as a share of the eased one (1 = not pulled in
    /// past a wall); eased so the view does not jump as the clear length changes.
    chase_pull: f32,
    initialised: bool,
    /// A fixed camera (world eye, world target), for `--shots` `look` shots: placed from
    /// scene data, no easing, no car.
    pub fixed: Option<([f64; 3], [f64; 3])>,
    /// A camera fixed in the car (eye and target in the chassis frame, vertical field of
    /// view in degrees), for `--eye`: a cabin seen from a chosen place.
    pub car_eye: Option<(Vec3, Vec3, f32)>,
    /// What the chase camera does while reversing (the drawer's choice, saved with the
    /// graphics quality in `graphics.json`).
    pub reverse_view: ReverseView,
    /// Save a change of `reverse_view` made in the drawer (not in tool runs, nor when
    /// `--reverse-view` chose it for this run).
    pub save_reverse: bool,
    /// Reversing, and the time of the car it was last stepped at (`None`: settle afresh).
    watch: ReverseWatch,
    watch_t: Option<f64>,
    /// How far the chase camera has turned round and risen overhead (0 .. 1 each), moved
    /// linearly over `SWING_S` so a change of the option while reversing eases too; the
    /// turn already applied to `chase_pos` [rad, signed], and the way round it turns
    /// (+1 or -1, the side with more room, chosen as each swing starts).
    swing_turn: f32,
    swing_over: f32,
    turned: f32,
    side: f32,
    /// The overhead spot was found inside or behind a wall in this reversal: turned round
    /// instead until the car goes forwards again.
    over_fallback: bool,
    /// The live car's teleport / reset count and car generation last seen (a change snaps
    /// the camera instead of easing).
    seen: Option<(u32, u32)>,
}

impl CamState {
    /// Orbit camera angles (radians) and distance [m] (screenshots: `--orbit`).
    pub fn set_orbit(&mut self, yaw: f32, pitch: f32, dist: f32) {
        self.orbit_yaw = yaw;
        self.orbit_pitch = pitch.clamp(-0.05, 1.45);
        self.orbit_dist = dist.clamp(2.5, 3000.0);
    }
}

impl Default for CamState {
    fn default() -> Self {
        CamState {
            mode: CamMode::Chase,
            top_height: 45.0,
            orbit_yaw: 2.4,
            orbit_pitch: 0.35,
            orbit_dist: 6.5,
            chase_dir: Vec3::X,
            chase_pos: Vec3::ZERO,
            chase_pull: 1.0,
            initialised: false,
            fixed: None,
            car_eye: None,
            reverse_view: ReverseView::Turn,
            save_reverse: false,
            watch: ReverseWatch::default(),
            watch_t: None,
            swing_turn: 0.0,
            swing_over: 0.0,
            turned: 0.0,
            side: 1.0,
            over_fallback: false,
            seen: None,
        }
    }
}

#[derive(Component)]
pub struct MainCamera;

impl CamState {
    /// The render origin moved: keep the camera's eased state in place.
    pub fn shift(&mut self, d: Vec3) {
        self.chase_pos += d;
    }

    /// Place the chase camera afresh (no easing from where it was) on the next frame: the
    /// car was moved (`--shots`).
    pub fn snap(&mut self) {
        self.initialised = false;
    }

    /// The drawer: choose the reverse view (saved unless this run is a tool run or chose
    /// it with `--reverse-view`).
    pub fn choose_reverse(&mut self, r: ReverseView) {
        self.reverse_view = r;
        if self.save_reverse {
            crate::quality::save_setting(&crate::quality::file(), "reverse_view", r.key());
        }
    }

    /// The reverse view for this run: `--reverse-view` (this run only), else the saved
    /// choice (not in tool runs), else turn round.
    pub fn reverse_from_args(&mut self, args: &[String], tool_run: bool) {
        let arg = args
            .iter()
            .position(|a| a == "--reverse-view")
            .and_then(|i| args.get(i + 1))
            .and_then(|v| ReverseView::parse(v));
        let saved = if tool_run {
            None
        } else {
            crate::quality::saved_setting(&crate::quality::file(), "reverse_view")
                .and_then(|v| ReverseView::parse(&v))
        };
        self.reverse_view = arg.or(saved).unwrap_or_default();
        self.save_reverse = arg.is_none() && !tool_run;
    }

    /// How far the chase camera is turned round and how far overhead (eased, 0 .. 1 each).
    pub fn reverse_swing(&self) -> (f32, f32) {
        (
            smoothstep(0.0, 1.0, self.swing_turn),
            smoothstep(0.0, 1.0, self.swing_over),
        )
    }

    /// Move the reverse swings one frame towards what the car wants: `on` reversing,
    /// `over_blocked` tells whether the overhead spot is inside or behind a wall (asked
    /// only while the overhead view is wanted), `snap` jumps there.
    fn step_swings(&mut self, on: bool, snap: bool, dt: f32, over_blocked: impl FnOnce() -> bool) {
        if !on {
            self.over_fallback = false;
        } else if self.reverse_view == ReverseView::Overhead && !self.over_fallback {
            self.over_fallback = over_blocked();
        }
        let over = self.reverse_view == ReverseView::Overhead && !self.over_fallback;
        let turn_to = if on && (self.reverse_view == ReverseView::Turn || self.over_fallback) {
            1.0
        } else {
            0.0
        };
        let over_to = if on && over { 1.0 } else { 0.0 };
        let step = |x: f32, to: f32| {
            if snap {
                to
            } else if to > x {
                (x + dt / SWING_S).min(to)
            } else {
                (x - dt / SWING_S).max(to)
            }
        };
        self.swing_turn = step(self.swing_turn, turn_to);
        self.swing_over = step(self.swing_over, over_to);
    }
}

/// When set (screenshot mode), the camera renders into this offscreen image instead of
/// the window, so captures work even when the display is asleep or locked. The second
/// field is the image's scale factor (physical pixels per logical point): 1 on the PC,
/// `TOUCH_SHOT_SCALE` with `--touch`, so the HUD, the touch overlay and egui are laid out
/// in points as on the iPad and drawn at its pixel density.
#[derive(Resource, Clone)]
pub struct OffscreenTarget(pub Handle<Image>, pub f32);

/// The scale factor of a `--touch` screenshot: the iPad Air 11-inch's, 2 pixels a point
/// (Apple's published display scale), so 2360 x 1640 pixels is its 1180 x 820 pt screen.
pub const TOUCH_SHOT_SCALE: f32 = 2.0;

/// The screenshot image's scale factor: `TOUCH_SHOT_SCALE` on the touch layer, 1 on the PC.
pub fn shot_scale(touch: bool) -> f32 {
    if touch {
        TOUCH_SHOT_SCALE
    } else {
        1.0
    }
}

impl OffscreenTarget {
    /// The render target a camera draws into: the image, at its scale factor.
    pub fn target(&self) -> bevy::camera::RenderTarget {
        bevy::camera::RenderTarget::Image(bevy::camera::ImageRenderTarget {
            handle: self.0.clone(),
            scale_factor: self.1,
        })
    }

    /// A capture of the image. It names the same target as the cameras, scale included:
    /// Bevy keys a capture's output by the target, and `Screenshot::image` (scale 1) would
    /// miss cameras drawing at another scale and capture an empty image.
    pub fn screenshot(&self) -> bevy::render::view::screenshot::Screenshot {
        bevy::render::view::screenshot::Screenshot(self.target())
    }
}

/// The 3D view's own image: drawn at the quality's render scale (`quality::Preset::
/// pixel_cap`), shown scaled up to the view's size under the HUD, which (with egui) stays
/// at the window's resolution.
#[derive(Resource, Clone)]
pub struct SceneView(pub Handle<Image>);

/// The camera the Bevy UI HUD is laid out in (over the 3D view's image; its viewport ends
/// above the telemetry panel).
#[derive(Component)]
pub struct HudCamera;

fn spawn_camera(
    mut commands: Commands,
    offscreen: Option<Res<OffscreenTarget>>,
    mut images: ResMut<Assets<Image>>,
) {
    let view = images.add(Image::new_target_texture(
        64,
        64,
        bevy::render::render_resource::TextureFormat::Rgba8UnormSrgb,
        None,
    ));
    commands.insert_resource(SceneView(view.clone()));
    let main = commands
        .spawn((
            MainCamera,
            Camera3d::default(),
            Camera {
                order: -1,
                ..default()
            },
            bevy::camera::RenderTarget::Image(view.clone().into()),
            Projection::Perspective(PerspectiveProjection {
                fov: 60f32.to_radians(),
                near: 0.05,
                far: 100_000.0,
                ..default()
            }),
            Transform::from_xyz(-88.0, 2.5, 0.0).looking_at(Vec3::new(-80.0, 0.5, 0.0), Vec3::Y),
            painted_fog(),
        ))
        .id();
    // (The 3D camera alone has the quality's MSAA, in its own image; the two cameras on
    // the window share one setting, none.)
    if crate::world::hole_check() > 0 {
        // (the hole detector: its flag colours come out as they are)
        commands
            .entity(main)
            .insert(bevy::core_pipeline::tonemapping::Tonemapping::None);
    }
    let mut hud = commands.spawn((
        HudCamera,
        Camera2d,
        Camera {
            order: 0,
            ..default()
        },
        Msaa::Off,
        bevy::core_pipeline::tonemapping::Tonemapping::None,
        IsDefaultUiCamera,
    ));
    if let Some(t) = &offscreen {
        hud.insert(t.target());
    }
    // The 3D view under everything else of the HUD.
    commands.spawn((
        ViewImage,
        Node {
            position_type: PositionType::Absolute,
            width: Val::Percent(100.0),
            height: Val::Percent(100.0),
            ..default()
        },
        ImageNode::new(view),
        GlobalZIndex(i32::MIN),
    ));
    // egui overlay: its own camera over the whole target, drawn after the 3D view (whose
    // viewport ends above the telemetry panel).
    let mut ui = commands.spawn((
        Camera2d,
        Camera {
            order: 1,
            clear_color: ClearColorConfig::None,
            ..default()
        },
        Msaa::Off,
        // (no tone curve of its own: in high dynamic range, beside the 3D view, the 2D
        // camera's default would run one more full-screen pass over the finished picture)
        bevy::core_pipeline::tonemapping::Tonemapping::None,
        bevy_egui::PrimaryEguiContext,
    ));
    if let Some(t) = &offscreen {
        ui.insert(t.target());
    }
}

#[derive(Component)]
struct ViewImage;

/// Keeps the 3D view's image at the HUD viewport's size scaled down to the quality's pixel
/// cap (same aspect). Without a cap (`high`, or a view already within it) the 3D camera
/// draws straight into the window (or the screenshot image) in the HUD's viewport, as
/// before render scaling: no extra pass. The cameras on one target share one MSAA setting.
#[allow(clippy::type_complexity)]
fn fit_view(
    view: Option<Res<SceneView>>,
    offscreen: Option<Res<OffscreenTarget>>,
    mut cams: ParamSet<(
        Query<(&mut Camera, &mut bevy::camera::RenderTarget, Option<&Msaa>), With<MainCamera>>,
        Query<(&mut Camera, &mut Msaa), With<HudCamera>>,
        Query<&mut Msaa, With<bevy_egui::PrimaryEguiContext>>,
    )>,
    mut node: Query<&mut Node, With<ViewImage>>,
    mut images: ResMut<Assets<Image>>,
    mut direct_was: Local<Option<bool>>,
) {
    let Some(view) = view else { return };
    let Ok((hud_vp, full)) = cams
        .p1()
        .single()
        .map(|(c, _)| (c.viewport.clone(), c.physical_viewport_size()))
    else {
        return;
    };
    let Some(full) = full else { return };
    let want = view_size(full, crate::quality::current().pixel_cap());
    let direct = want == full;
    let mut resized = false;
    if !direct && images.get(&view.0).is_some_and(|i| i.size() != want) {
        if let Some(mut img) = images.get_mut(&view.0) {
            img.resize(bevy::render::render_resource::Extent3d {
                width: want.x,
                height: want.y,
                depth_or_array_layers: 1,
            });
            resized = true;
        }
    }
    let msaa = {
        let mut q = cams.p0();
        let Ok((mut cam, mut target, m)) = q.single_mut() else {
            return;
        };
        let m = m.copied().unwrap_or_default();
        let vp = if direct { hud_vp } else { None };
        let key = |v: &Option<bevy::camera::Viewport>| {
            v.as_ref().map(|v| (v.physical_position, v.physical_size))
        };
        if key(&cam.viewport) != key(&vp) {
            cam.viewport = vp;
        }
        if *direct_was != Some(direct) {
            *target = match (direct, &offscreen) {
                (true, Some(t)) => t.target(),
                (true, None) => {
                    bevy::camera::RenderTarget::Window(bevy::window::WindowRef::Primary)
                }
                (false, _) => bevy::camera::RenderTarget::Image(view.0.clone().into()),
            };
            cam.set_changed();
        }
        // (The camera's target size is recomputed only when the camera changes.)
        if resized {
            cam.set_changed();
        }
        m
    };
    let window_msaa = if direct { msaa } else { Msaa::Off };
    {
        let mut q = cams.p1();
        if let Ok((mut cam, mut m)) = q.single_mut() {
            let clear = if direct {
                ClearColorConfig::None
            } else {
                ClearColorConfig::Default
            };
            if *direct_was != Some(direct) {
                cam.clear_color = clear;
            }
            if *m != window_msaa {
                *m = window_msaa;
            }
        }
    }
    for mut m in &mut cams.p2() {
        if *m != window_msaa {
            *m = window_msaa;
        }
    }
    if *direct_was != Some(direct) {
        for mut n in &mut node {
            n.display = if direct { Display::None } else { Display::Flex };
        }
        *direct_was = Some(direct);
    }
}

/// Cameras on one target share their picture only when they agree on high dynamic range
/// (and MSAA, `fit_view`): when the 3D camera draws straight into the window in HDR (the
/// real sky, `sky.rs`), the HUD's and the panels' cameras over it are HDR too, or they keep
/// a picture of their own, never cleared, over a black scene. Otherwise (the 3D view in its
/// own image, or no sky) they stay as they were. Blending is the same either way: an sRGB
/// target blends in linear light as the HDR one does.
#[allow(clippy::type_complexity)]
fn match_overlay_hdr(
    mut commands: Commands,
    view: Option<Res<SceneView>>,
    main: Query<(&bevy::camera::RenderTarget, Has<bevy::camera::Hdr>), With<MainCamera>>,
    overlays: Query<
        (Entity, Has<bevy::camera::Hdr>),
        Or<(With<HudCamera>, With<bevy_egui::PrimaryEguiContext>)>,
    >,
) {
    let (Some(view), Ok((target, hdr))) = (view, main.single()) else {
        return;
    };
    // (direct: anywhere but the 3D view's own image; a screenshot run's target is an
    // image too)
    let own_image = matches!(target, bevy::camera::RenderTarget::Image(t) if t.handle == view.0);
    let want = overlay_hdr(!own_image, hdr);
    for (cam, has) in &overlays {
        if has != want {
            if want {
                commands.entity(cam).insert(bevy::camera::Hdr);
            } else {
                commands.entity(cam).remove::<bevy::camera::Hdr>();
            }
        }
    }
}

/// The painted sky's distance fog, into the horizon's colour (the real sky's atmosphere
/// replaces it: `sky::dress`).
pub fn painted_fog() -> DistanceFog {
    DistanceFog {
        color: Color::srgb(
            crate::world::HORIZON[0],
            crate::world::HORIZON[1],
            crate::world::HORIZON[2],
        ),
        falloff: FogFalloff::Linear {
            start: 160.0,
            end: 520.0,
        },
        ..default()
    }
}

/// `match_overlay_hdr`'s rule: HDR overlays only over a direct HDR 3D view.
fn overlay_hdr(direct: bool, main_hdr: bool) -> bool {
    direct && main_hdr
}

/// The 3D view's size for a viewport of `full` physical pixels and a pixel cap.
pub fn view_size(full: UVec2, cap: Option<u64>) -> UVec2 {
    let full = full.max(UVec2::ONE);
    let px = full.x as u64 * full.y as u64;
    match cap {
        Some(c) if px > c => {
            let k = (c as f64 / px as f64).sqrt();
            UVec2::new(
                ((full.x as f64 * k).floor() as u32).max(1),
                ((full.y as f64 * k).floor() as u32).max(1),
            )
        }
        _ => full,
    }
}

/// Horizontal speed [m/s] below which the chase camera follows the heading, and above
/// which it follows the direction of travel (blended in between).
const TRAVEL_FROM: f32 = 3.5;
const TRAVEL_FULL: f32 = 5.0;

fn smoothstep(e0: f32, e1: f32, x: f32) -> f32 {
    let t = ((x - e0) / (e1 - e0)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

fn yaw_of(d: Vec3) -> f32 {
    d.z.atan2(d.x)
}

fn dir_of(yaw: f32) -> Vec3 {
    Vec3::new(yaw.cos(), 0.0, yaw.sin())
}

fn wrap(a: f32) -> f32 {
    let tau = std::f32::consts::TAU;
    (a + std::f32::consts::PI).rem_euclid(tau) - std::f32::consts::PI
}

/// Where the chase camera wants to look (unit, horizontal): the car's horizontal velocity
/// direction above ~4-5 m/s, the heading `flat_fwd` below that, and back to the heading
/// when the car is travelling backwards (reversing, or a spin past ~90 deg). Blended by
/// angle, so the target moves continuously as speed or slip change.
pub fn chase_target_dir(flat_fwd: Vec3, vel_h: Vec3) -> Vec3 {
    let speed = vel_h.length();
    if !speed.is_finite() || speed < 1e-3 {
        return flat_fwd;
    }
    let beta = wrap(yaw_of(vel_h) - yaw_of(flat_fwd));
    // cos(beta) >= 0.3 (slip up to ~72 deg): full travel; <= -0.3 (beyond ~107 deg): heading.
    let w = smoothstep(TRAVEL_FROM, TRAVEL_FULL, speed) * smoothstep(-0.3, 0.3, beta.cos());
    dir_of(yaw_of(flat_fwd) + w * beta)
}

/// `v` turned about the vertical by `a` [rad], the way `yaw_of` grows.
fn turn(v: Vec3, a: f32) -> Vec3 {
    let (s, c) = a.sin_cos();
    Vec3::new(v.x * c - v.z * s, v.y, v.x * s + v.z * c)
}

/// The chase camera's heading before the reverse turn: `chase_target_dir` going forwards;
/// turned round (`e` = 1) it is the target seen from the car's tail, less the half turn,
/// so the eased heading only ever moves a little and the half turn itself is laid on top
/// by `chase_follow`, always the same way round.
fn base_target(flat_fwd: Vec3, vel_h: Vec3, e: f32) -> Vec3 {
    let ahead = chase_target_dir(flat_fwd, vel_h);
    let behind = chase_target_dir(-flat_fwd, vel_h);
    let dev = wrap(yaw_of(behind) - std::f32::consts::PI - yaw_of(ahead));
    dir_of(yaw_of(ahead) + e * dev)
}

/// One frame of the chase camera before walls are considered: the eased heading and
/// position follow the car, turned round by `e` (0..1, eased) of a half turn about the
/// car's vertical (the way `st.side` says), the position swung round with it at its distance from the car (so it
/// goes round the car and never across it), and kept `0.4` m over the ground (`ground`:
/// the ground height under a point). Returns the direction the camera looks along.
#[allow(clippy::too_many_arguments)]
fn chase_follow(
    st: &mut CamState,
    car_pos: Vec3,
    flat_fwd: Vec3,
    vel_h: Vec3,
    e: f32,
    dt: f32,
    cc: &crate::cars::CarCamera,
    ground: &impl Fn(Vec3) -> f32,
) -> Vec3 {
    // Look along the direction of travel (heading when slow or going backwards), smoothed:
    // body slip shows as the car angled on screen.
    let k_dir = 1.0 - (-dt * 3.0).exp();
    st.chase_dir = ease_dir(st.chase_dir, base_target(flat_fwd, vel_h, e), k_dir);
    let a = st.side * std::f32::consts::PI * e;
    if a != st.turned {
        st.chase_pos = car_pos + turn(st.chase_pos - car_pos, a - st.turned);
        st.turned = a;
    }
    let view = turn(st.chase_dir, a);
    let target = car_pos - view * cc.chase_back + Vec3::Y * cc.chase_up;
    let k_pos = 1.0 - (-dt * 8.0).exp();
    st.chase_pos = st.chase_pos.lerp(target, k_pos);
    st.chase_pos.y = st.chase_pos.y.max(ground(st.chase_pos) + 0.4);
    view
}

/// Turn `cur` towards `target` by the fraction `k` of the angle between them (no
/// shortcut through zero length, so even a 180 deg change turns smoothly).
pub fn ease_dir(cur: Vec3, target: Vec3, k: f32) -> Vec3 {
    let (a, b) = (yaw_of(cur), yaw_of(target));
    if !a.is_finite() || !b.is_finite() {
        return target;
    }
    dir_of(a + wrap(b - a) * k.clamp(0.0, 1.0))
}

/// Ground height under a camera position (kerbs, islands, platform): the level the
/// camera itself is on (a tunnel's floor rather than the hill above it, the valley under a
/// bridge when the camera is below the deck).
fn ground_at(sim: &crate::sim::Sim, p: Vec3) -> f32 {
    let w = crate::origin::to_world(p);
    sim.terrain.height_near(w[0], w[2], w[1]) as f32
}

/// Whether a camera at render-space point `p` would be inside (or within `pad` of) the
/// ground or a wall / building of the scene.
fn blocked(sim: &crate::sim::Sim, p: Vec3, pad: f64) -> bool {
    let w = crate::origin::to_world(p);
    if sim.terrain.height_near(w[0], w[2], w[1]) > w[1] - pad {
        return true;
    }
    let l = &sim.layout;
    let ids: &[u32] = match &l.grid {
        Some(g) => g.query(w[0], w[2]),
        None => &[],
    };
    ids.iter().any(|&i| match l.obstacles[i as usize] {
        crate::layout::Obstacle {
            shape: crate::layout::Shape::Segment { a, b, r, y },
            kind: crate::layout::ObstacleKind::Wall,
            ..
        } => {
            if w[1] < y[0] - pad || w[1] > y[1] + 0.25 + pad {
                return false;
            }
            let (dx, dz) = (b[0] - a[0], b[1] - a[1]);
            let l2 = (dx * dx + dz * dz).max(1e-12);
            let u = (((w[0] - a[0]) * dx + (w[2] - a[1]) * dz) / l2).clamp(0.0, 1.0);
            (w[0] - a[0] - u * dx).hypot(w[2] - a[1] - u * dz) < r + pad
        }
        _ => false,
    })
}

/// How far from `from` towards `to` a camera can go before it meets the ground or a wall
/// (`to`'s distance when the line is clear), checked every 0.2 m; `wall` says whether a
/// point is within the camera's pad of the ground or a wall.
fn clear_reach_by(wall: &impl Fn(Vec3) -> bool, from: Vec3, to: Vec3) -> f32 {
    let d = to - from;
    let len = d.length();
    if len < 1e-3 {
        return len;
    }
    let n = (len / 0.2).ceil() as usize;
    for k in 1..=n {
        let t = len * k as f32 / n as f32;
        if wall(from + d * (t / len)) {
            // (the exact edge inside this step, so the length changes smoothly as the
            // car moves and not in 0.2 m jumps)
            let (mut lo, mut hi) = (len * (k - 1) as f32 / n as f32, t);
            for _ in 0..6 {
                let mid = 0.5 * (lo + hi);
                if wall(from + d * (mid / len)) {
                    hi = mid;
                } else {
                    lo = mid;
                }
            }
            return (lo - 0.15).max(0.0);
        }
    }
    len
}

/// The orbit / chase camera's position: `want`, or if the line from `target` to it runs
/// into the ground or a wall, raised (up to `max_pitch` above the target) until at least
/// 60 % of the distance is clear, else pulled in to the clearest line found.
fn unblocked(sim: &crate::sim::Sim, target: Vec3, want: Vec3, max_pitch: f32) -> Vec3 {
    unblocked_by(&|p| blocked(sim, p, 0.3), target, want, max_pitch)
}

/// `unblocked` with `wall` as in `clear_reach_by`.
fn unblocked_by(wall: &impl Fn(Vec3) -> bool, target: Vec3, want: Vec3, max_pitch: f32) -> Vec3 {
    let off = want - target;
    let dist = off.length();
    if dist < 1e-3 {
        return want;
    }
    let reach = clear_reach_by(wall, target, want);
    if reach >= dist - 1e-3 {
        return want;
    }
    let flat = Vec3::new(off.x, 0.0, off.z);
    let yaw_dir = flat.normalize_or(Vec3::X);
    let pitch0 = (off.y / dist).clamp(-1.0, 1.0).asin();
    let mut best = (reach, off / dist);
    let mut p = pitch0;
    while best.0 < 0.6 * dist && p < max_pitch {
        p = (p + 0.12).min(max_pitch);
        let dir = yaw_dir * p.cos() + Vec3::Y * p.sin();
        let r = clear_reach_by(wall, target, target + dir * dist);
        if r > best.0 + 0.05 {
            best = (r, dir);
        }
    }
    target + best.1 * best.0.max(1.2).min(dist)
}

/// The chase camera for one frame, walls and all: `chase_follow`, then the view pulled in
/// past a wall or a bank between it and the car, then the rise overhead (`e_over`).
/// `ground` is the ground height under a point, `wall` whether a point is within the
/// camera's pad of the ground or a wall. The way round a turn goes is chosen as the swing
/// starts: the side with more room beside the car. On a `snap` the pull-in is set at
/// once. While the swing moves (sideways at up
/// to some 40 m/s) the pull-in past a wall applies at once, not eased, so the view never
/// goes into a wall beside the car.
#[allow(clippy::too_many_arguments)]
fn chase_view(
    st: &mut CamState,
    car_pos: Vec3,
    flat_fwd: Vec3,
    vel_h: Vec3,
    e_turn: f32,
    e_over: f32,
    snap: bool,
    dt: f32,
    cc: &crate::cars::CarCamera,
    ground: impl Fn(Vec3) -> f32,
    wall: impl Fn(Vec3) -> bool,
) -> Transform {
    use std::f32::consts::{FRAC_PI_2, PI};
    let anchor = car_pos + Vec3::Y * cc.chase_look;
    let was = st.turned.abs() / PI;
    if (was == 0.0 || was == 1.0) && e_turn != was {
        // A swing starts: round the side with more room (`side` +1 passes the car's left,
        // -1 its right). At either end a flip changes nothing on screen (0 = -0, pi = -pi).
        let right = turn(flat_fwd, FRAC_PI_2);
        let r = clear_reach_by(&wall, anchor, anchor + right * cc.chase_back);
        let l = clear_reach_by(&wall, anchor, anchor - right * cc.chase_back);
        let side = if r > l + 0.05 {
            -1.0
        } else if l > r + 0.05 {
            1.0
        } else {
            st.side
        };
        if side != st.side {
            st.side = side;
            st.turned = -st.turned;
        }
    }
    let view = chase_follow(st, car_pos, flat_fwd, vel_h, e_turn, dt, cc, &ground);
    // (The eased position stays as it is; only the view is pulled in past a wall or a
    // bank between it and the car.)
    let pos = unblocked_by(&wall, anchor, st.chase_pos, f32::NEG_INFINITY);
    // (Pulled in quickly, let out slowly: no flicker when the clear length hovers about a
    // wall's edge; while the swing moves, pulled in at once, and on a snap (a reset,
    // a teleport, another car or scene) set at once, so the view never starts in a wall.)
    let full = (st.chase_pos - anchor).length().max(1e-3);
    let want = ((pos - anchor).length() / full).clamp(0.0, 1.0);
    let swinging = e_turn > 0.0 && e_turn < 1.0;
    if snap {
        st.chase_pull = want;
    } else if swinging && want < st.chase_pull {
        st.chase_pull = want;
    } else {
        let rate = if want < st.chase_pull { 14.0 } else { 2.5 };
        st.chase_pull += (want - st.chase_pull) * (1.0 - (-dt * rate).exp());
    }
    let pos = anchor + (st.chase_pos - anchor) * st.chase_pull;
    let mut cam =
        Transform::from_translation(pos).looking_at(anchor + view * cc.chase_ahead, Vec3::Y);
    if e_over > 0.0 {
        // Overhead while reversing: up from the chase view to straight above the car,
        // nose at the top of the screen; on the way and at the end in clear sight of the
        // car (pulled in towards it past a wall) and over the ground.
        let above = overhead_spot(car_pos, flat_fwd);
        let down = Transform::from_translation(above).looking_at(above - Vec3::Y, flat_fwd);
        let p = cam.translation.lerp(above, e_over);
        let d = p - anchor;
        let mut p =
            anchor + d.normalize_or_zero() * clear_reach_by(&wall, anchor, p).min(d.length());
        p.y = p.y.max(ground(p) + 0.4);
        cam = Transform {
            translation: p,
            rotation: cam.rotation.slerp(down.rotation, e_over),
            scale: Vec3::ONE,
        };
    }
    cam
}

/// The overhead reverse view's eye: `OVERHEAD_H` over a point `OVERHEAD_BEHIND` behind
/// the car.
fn overhead_spot(car_pos: Vec3, flat_fwd: Vec3) -> Vec3 {
    car_pos - flat_fwd * OVERHEAD_BEHIND + Vec3::Y * OVERHEAD_H
}

/// Whether the overhead spot is inside a wall or behind one as seen from the car.
fn overhead_blocked(wall: &impl Fn(Vec3) -> bool, anchor: Vec3, spot: Vec3) -> bool {
    clear_reach_by(wall, anchor, spot) < (spot - anchor).length() - 1e-3
}

/// The car the cameras follow: the replayed one while paused, else the live one (its
/// chassis in render space, and its velocity).
pub fn shown_car(sim: &crate::sim::Sim, rewind: &crate::telemetry::Rewind) -> (Transform, Vec3) {
    match rewind.shown() {
        Some(v) => (
            Transform {
                translation: v.chassis.p,
                rotation: v.chassis.q,
                scale: Vec3::ONE,
            },
            v.vel,
        ),
        None => {
            let v = sim.car.velocity();
            (
                iso_to_transform(&sim.car.chassis_pose()),
                Vec3::new(v.x as f32, v.y as f32, v.z as f32),
            )
        }
    }
}

fn update_camera(
    time: Res<Time>,
    sim: Res<SimRes>,
    mut st: ResMut<CamState>,
    buttons: Res<ButtonInput<MouseButton>>,
    motion: Res<AccumulatedMouseMotion>,
    scroll: Res<AccumulatedMouseScroll>,
    capture: Res<crate::UiCapture>,
    rewind: Res<crate::telemetry::Rewind>,
    mut q: Query<(&mut Transform, &mut Projection), With<MainCamera>>,
    fog_base: Option<Res<crate::world::FogBase>>,
    mut fog: Query<&mut DistanceFog, With<MainCamera>>,
    offscreen: Option<Res<OffscreenTarget>>,
) {
    let Ok((mut cam, mut proj)) = q.single_mut() else {
        return;
    };
    if st.mode != CamMode::TopDown {
        if let (Some(base), Ok(mut f)) = (fog_base.as_ref(), fog.single_mut()) {
            f.falloff = base.falloff(0.0);
        }
    }
    let dt = time.delta_secs().min(0.1);
    let (car, vel) = shown_car(&sim.0, &rewind);
    let car_pos = car.translation;
    let fwd = car.rotation * Vec3::X;
    let flat_fwd = Vec3::new(fwd.x, 0.0, fwd.z).normalize_or(Vec3::X);
    // Where the cameras sit on this car.
    let cc = sim.0.kind.camera();

    // Reversing: from the gear and speed of the car shown, stepped in its own
    // time (sim or replay time), so a replay turns the camera where the drive did.
    let (drive, car_t) = match rewind.shown() {
        Some(v) => (
            Drive {
                gear: v.ch[crate::rewind::ch::GEAR].round() as i32,
                speed: v.ch[crate::rewind::ch::SPEED] / 3.6,
            },
            rewind.head.t,
        ),
        None => {
            let t = sim.0.car.telemetry();
            (
                Drive {
                    gear: t.gear,
                    speed: t.speed as f32,
                },
                sim.0.car.time(),
            )
        }
    };
    // Re-initialise (no easing) at start and when the shown car jumps: scrubbing, frame
    // steps, entering / leaving replay, a reset, a teleport or another car.
    let seen = (sim.0.resets, sim.0.car_gen);
    let jumped = rewind.shown().is_none() && st.seen.is_some_and(|s| s != seen);
    st.seen = Some(seen);
    let snap = !st.initialised || rewind.snap_camera || jumped;
    match st.watch_t {
        Some(t0) if !snap && car_t >= t0 => {
            st.watch.step(drive, (car_t - t0).min(0.1) as f32);
        }
        _ => st.watch.settle(drive),
    }
    st.watch_t = Some(car_t);
    let wall = |p: Vec3| blocked(&sim.0, p, 0.3);
    let anchor = car_pos + Vec3::Y * cc.chase_look;
    let on = st.watch.on;
    st.step_swings(on, snap, dt, || {
        overhead_blocked(&wall, anchor, overhead_spot(car_pos, flat_fwd))
    });
    let (e_turn, e_over) = st.reverse_swing();
    let vel_h = Vec3::new(vel.x, 0.0, vel.z);
    if snap {
        st.chase_dir = base_target(flat_fwd, vel_h, e_turn);
        st.turned = st.side * std::f32::consts::PI * e_turn;
        st.chase_pos =
            car_pos - turn(st.chase_dir, st.turned) * cc.chase_back + Vec3::Y * cc.chase_up;
        st.initialised = true;
    }

    // Orbit controls are live in every mode so switching to orbit keeps the last view.
    // Mouse over / dragging in the setup drawer does not move the camera, nor does the
    // mouse at all in a screenshot run (its window may be under the pointer).
    let mouse = !capture.pointer && offscreen.is_none();
    if mouse && (buttons.pressed(MouseButton::Left) || buttons.pressed(MouseButton::Right)) {
        st.orbit_yaw -= motion.delta.x * 0.006;
        st.orbit_pitch = (st.orbit_pitch + motion.delta.y * 0.004).clamp(-0.05, 1.45);
    }
    if mouse && scroll.delta.y != 0.0 {
        st.orbit_dist = (st.orbit_dist * (1.0 - scroll.delta.y * 0.08)).clamp(2.5, 60.0);
    }

    if let Some((e, t)) = st.fixed {
        let (e, t) = (
            crate::origin::to_render(e[0], e[1], e[2]),
            crate::origin::to_render(t[0], t[1], t[2]),
        );
        *cam = Transform::from_translation(e).looking_at(t, Vec3::Y);
        if let Projection::Perspective(p) = &mut *proj {
            p.fov = 62f32.to_radians();
        }
        return;
    }
    if let Some((e, t, fov)) = st.car_eye {
        let up = car.rotation * Vec3::Y;
        *cam = Transform::from_translation(car.transform_point(e)).looking_at(car.transform_point(t), up);
        if let Projection::Perspective(p) = &mut *proj {
            p.fov = fov.to_radians();
        }
        return;
    }
    let fov: f32 = match st.mode {
        CamMode::Chase => {
            *cam = chase_view(
                &mut st,
                car_pos,
                flat_fwd,
                vel_h,
                e_turn,
                e_over,
                snap,
                dt,
                &cc,
                |p| ground_at(&sim.0, p),
                wall,
            );
            if e_over > 0.0 {
                if let (Some(base), Ok(mut f)) = (fog_base.as_ref(), fog.single_mut()) {
                    f.falloff = base.falloff(OVERHEAD_H * e_over);
                }
            }
            62.0
        }
        CamMode::Cockpit => {
            // Driver's eyes: the roadster's in the right-hand seat (+Z), inside the helmet
            // (back faces culled); the hatchback's and the city car's in the left-hand seat.
            let eye = car.transform_point(Vec3::from_array(cc.eye));
            let look = car.rotation * Quat::from_rotation_z(-0.08);
            *cam = Transform {
                translation: eye,
                rotation: look * Quat::from_rotation_y(-std::f32::consts::FRAC_PI_2),
                scale: Vec3::ONE,
            };
            75.0
        }
        CamMode::Orbit => {
            let (y, p, d) = (st.orbit_yaw, st.orbit_pitch, st.orbit_dist);
            let offset = Vec3::new(y.cos() * p.cos(), p.sin(), -y.sin() * p.cos()) * d;
            let target = car_pos + Vec3::Y * 0.5;
            let mut pos = target + offset;
            pos.y = pos.y.max(ground_at(&sim.0, pos) + 0.25);
            // Not inside a hill or a retaining wall: raised or pulled in until the line
            // from the car is clear.
            let pos = unblocked(&sim.0, target, pos, 1.45);
            *cam = Transform::from_translation(pos).looking_at(target, Vec3::Y);
            55.0
        }
        CamMode::TopDown => {
            if let (Some(base), Ok(mut f)) = (fog_base.as_ref(), fog.single_mut()) {
                f.falloff = base.falloff(st.top_height);
            }
            let pos = car_pos + Vec3::new(0.0, st.top_height, 0.0);
            *cam = Transform::from_translation(pos).looking_at(car_pos, Vec3::X);
            50.0
        }
    };
    if let Projection::Perspective(p) = &mut *proj {
        p.fov = fov.to_radians();
    }
    // Keep the chase camera warm while in other modes so switching back is smooth.
    if st.mode != CamMode::Chase {
        st.chase_dir = base_target(flat_fwd, flat_fwd, e_turn);
        st.turned = st.side * std::f32::consts::PI * e_turn;
        st.chase_pos =
            car_pos - turn(st.chase_dir, st.turned) * cc.chase_back + Vec3::Y * cc.chase_up;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn overlays_in_hdr_only_over_a_direct_hdr_view() {
        assert!(overlay_hdr(true, true));
        assert!(!overlay_hdr(false, true), "3D view in its own image");
        assert!(!overlay_hdr(true, false), "no sky: as before");
        assert!(!overlay_hdr(false, false));
    }

    fn close(a: Vec3, b: Vec3) -> bool {
        (a - b).length() < 1e-4
    }

    #[test]
    fn touch_screenshots_draw_at_the_ipad_scale() {
        assert_eq!(shot_scale(false), 1.0);
        assert_eq!(shot_scale(true), TOUCH_SHOT_SCALE);
        let h = Handle::<Image>::default();
        for k in [1.0, TOUCH_SHOT_SCALE] {
            match OffscreenTarget(h.clone(), k).target() {
                bevy::camera::RenderTarget::Image(t) => {
                    assert_eq!(t.handle, h);
                    assert_eq!(t.scale_factor, k);
                }
                _ => panic!("not an image target"),
            }
        }
        // (The PC's target is what `Handle::into` gave before: scale 1.)
        let before: bevy::camera::ImageRenderTarget = h.into();
        assert_eq!(before.scale_factor, shot_scale(false));
    }

    #[test]
    fn chase_direction_blend() {
        let fwd = Vec3::X;
        let slip = |deg: f32, v: f32| {
            let d = dir_of(deg.to_radians());
            chase_target_dir(fwd, d * v)
        };
        // Fast, 20 deg slip: looks along the velocity.
        assert!(close(slip(20.0, 15.0), dir_of(20f32.to_radians())));
        assert!(close(slip(-30.0, 15.0), dir_of(-30f32.to_radians())));
        // Slow: heading.
        assert!(close(slip(20.0, 3.0), fwd));
        // Stationary or NaN: heading.
        assert!(close(chase_target_dir(fwd, Vec3::ZERO), fwd));
        assert!(close(chase_target_dir(fwd, Vec3::NAN), fwd));
        // In between: partly.
        let mid = yaw_of(slip(20.0, 4.25)).to_degrees();
        assert!(mid > 5.0 && mid < 15.0, "{mid}");
        // Reversing (velocity behind the car): heading.
        assert!(close(slip(180.0, 4.0), fwd));
        assert!(close(slip(175.0, 15.0), fwd));
        // Continuous in slip angle and speed (no jumps as a spin goes round).
        let mut last = slip(-179.0, 15.0);
        for i in -1790..=1790 {
            let d = slip(i as f32 / 10.0, 15.0);
            assert!(
                (d - last).length() < 0.05,
                "jump at {} deg",
                i as f32 / 10.0
            );
            last = d;
        }
        let mut last = slip(40.0, 0.0);
        for i in 0..=200 {
            let d = slip(40.0, i as f32 * 0.05);
            assert!(
                (d - last).length() < 0.05,
                "jump at {} m/s",
                i as f32 * 0.05
            );
            last = d;
        }
    }

    #[test]
    fn easing_turns_smoothly_even_when_opposite() {
        let d = ease_dir(Vec3::X, -Vec3::X, 0.1);
        assert!((d.length() - 1.0).abs() < 1e-5 && d.y == 0.0);
        assert!((yaw_of(d).abs() - 0.1 * std::f32::consts::PI).abs() < 1e-4);
        // Shortest way round across +-180.
        let a = dir_of(170f32.to_radians());
        let b = dir_of(-170f32.to_radians());
        let d = ease_dir(a, b, 0.5);
        assert!(close(d, -Vec3::X), "{d:?}");
        assert!(close(ease_dir(a, b, 1.0), b));
        assert!(close(ease_dir(a, b, 0.0), a));
    }

    /// `n` frames of the car's time `dt` with the same reading; whether it is reversing.
    fn run(w: &mut ReverseWatch, d: Drive, secs: f32) -> bool {
        let n = (secs * 60.0).round() as usize;
        for _ in 0..n {
            w.step(d, 1.0 / 60.0);
        }
        w.on
    }

    fn drive(gear: i32, speed: f32) -> Drive {
        Drive { gear, speed }
    }

    #[test]
    fn reversing_is_reverse_gear_and_not_going_forwards_after_a_delay() {
        // Backing up: not at once, then on.
        let mut w = ReverseWatch::default();
        assert!(!run(&mut w, drive(-1, -1.0), 0.2));
        assert!(run(&mut w, drive(-1, -1.0), 0.15));
        // Reverse chosen at a standstill: on, throttle or not.
        let mut w = ReverseWatch::default();
        assert!(run(&mut w, drive(-1, 0.0), 0.35));
        // Reverse chosen while still creeping forwards at 2 km/h: on.
        let mut w = ReverseWatch::default();
        assert!(run(&mut w, drive(-1, 2.0 / 3.6), 0.35));
        // ... but not while still going forwards at 5 km/h.
        let mut w = ReverseWatch::default();
        assert!(!run(&mut w, drive(-1, 5.0 / 3.6), 3.0));
        // A quick shift through R (shorter than the delay): no.
        let mut w = ReverseWatch::default();
        assert!(!run(&mut w, drive(-1, 0.0), 0.2));
        assert!(!run(&mut w, drive(1, 0.0), 1.0));
    }

    #[test]
    fn a_hill_start_rolling_back_does_not_turn_the_camera() {
        let mut w = ReverseWatch::default();
        // First gear, rolling back down the slope, then pulling away.
        assert!(!run(&mut w, drive(1, -0.8), 2.0));
        assert!(!run(&mut w, drive(1, -0.4), 1.0));
        // Neutral, rolling back: no either.
        assert!(!run(&mut w, drive(0, -1.5), 2.0));
    }

    #[test]
    fn rocking_at_a_standstill_does_not_flick_the_camera() {
        // In first gear, rocking either way: never turns.
        let mut w = ReverseWatch::default();
        for k in 0..600 {
            let v = if (k / 6) % 2 == 0 { -0.5 } else { 0.5 };
            assert!(!w.step(drive(1, v), 1.0 / 60.0));
        }
        // In reverse, rocking a few cm/s or half a metre a second either way: turned
        // round once, then held without a flicker.
        for amp in [0.05, 0.5] {
            let mut w = ReverseWatch::default();
            assert!(run(&mut w, drive(-1, 0.0), 0.35));
            for k in 0..600 {
                let v = if (k / 6) % 2 == 0 { -amp } else { amp };
                assert!(w.step(drive(-1, v), 1.0 / 60.0));
            }
        }
        // Hovering about 3 km/h forwards in reverse, crossing it every 0.2 s: stays as it
        // was, either way (each side is shorter than its delay).
        for start in [false, true] {
            let mut w = ReverseWatch::default();
            w.on = start;
            for k in 0..600 {
                let v = ROLLING + if (k / 12) % 2 == 0 { -0.1 } else { 0.1 };
                assert_eq!(w.step(drive(-1, v), 1.0 / 60.0), start);
            }
        }
    }

    #[test]
    fn a_forward_gear_turns_the_camera_back_the_mirror_image() {
        let mut w = ReverseWatch::default();
        assert!(run(&mut w, drive(-1, -1.5), 0.5));
        // Stopped in reverse, or in neutral: stays turned round.
        assert!(run(&mut w, drive(-1, 0.0), 2.0));
        assert!(run(&mut w, drive(0, 0.0), 2.0));
        // Rolling forwards in reverse gear, even fast: stays (only first turns it back).
        assert!(run(&mut w, drive(-1, 2.0), 2.0));
        // First gear at a standstill: back after the delay.
        assert!(run(&mut w, drive(1, 0.0), 0.2));
        assert!(!run(&mut w, drive(1, 0.0), 0.15));
        // First chosen while still rolling back at 2 km/h: back.
        let mut w = ReverseWatch::default();
        w.on = true;
        assert!(!run(&mut w, drive(1, -2.0 / 3.6), 0.35));
        // ... but not while still rolling back at 5 km/h.
        let mut w = ReverseWatch::default();
        w.on = true;
        assert!(run(&mut w, drive(1, -5.0 / 3.6), 3.0));
        // Neutral changes nothing, either way, at any speed.
        for on in [false, true] {
            for v in [-3.0, -0.5, 0.0, 0.5, 3.0] {
                let mut w = ReverseWatch::default();
                w.on = on;
                assert_eq!(run(&mut w, drive(0, v), 2.0), on);
            }
        }
        // A paused car (no time passing) changes nothing.
        let mut w = ReverseWatch::default();
        for _ in 0..1000 {
            w.step(drive(-1, -2.0), 0.0);
        }
        assert!(!w.on);
        // Settling takes the instant as it is (a jump in a replay).
        w.settle(drive(-1, -2.0));
        assert!(w.on);
        w.settle(drive(1, -2.0));
        assert!(!w.on);
    }

    /// The chase camera swung round a still car and back, over flat ground and over a
    /// ground that climbs steeply ahead of the car: it goes round the car at its chase
    /// distance (never through the body), stays over the ground, ends looking the other
    /// way, and comes back.
    #[test]
    fn the_swing_goes_round_the_car_and_stays_over_the_ground() {
        let grounds: [fn(Vec3) -> f32; 2] = [|_| 0.0, |p| (0.6 * p.x).max(0.0)];
        for kind in crate::cars::CarKind::ALL {
            let cc = kind.camera();
            for ground in grounds {
                let mut st = CamState::default();
                let car = Vec3::ZERO;
                let fwd = Vec3::X;
                st.chase_dir = fwd;
                st.chase_pos = car - fwd * cc.chase_back + Vec3::Y * cc.chase_up;
                let dt = 1.0 / 60.0;
                let check = |st: &mut CamState, to: f32| {
                    let mut view = fwd;
                    for _ in 0..90 {
                        st.step_swings(to > 0.5, false, dt, || false);
                        let e = st.reverse_swing().0;
                        view = chase_follow(st, car, fwd, Vec3::ZERO, e, dt, &cc, &ground);
                        let p = st.chase_pos;
                        let flat = Vec3::new(p.x, 0.0, p.z).length();
                        assert!(
                            flat > 0.97 * cc.chase_back,
                            "{kind:?}: {flat:.2} m from the car at e {e:.2}"
                        );
                        assert!(p.y >= ground(p) + 0.4 - 1e-4, "{kind:?}: in the ground");
                        assert!(
                            p.y >= cc.chase_up - 1e-3,
                            "{kind:?}: below the chase height"
                        );
                    }
                    view
                };
                let view = check(&mut st, 1.0);
                assert!(close(view, -fwd), "{kind:?}: {view:?}");
                assert!(st.chase_pos.x > 0.97 * cc.chase_back, "{kind:?}: not ahead");
                let view = check(&mut st, 0.0);
                assert!(close(view, fwd), "{kind:?}: {view:?}");
                assert!(
                    st.chase_pos.x < -0.97 * cc.chase_back,
                    "{kind:?}: not behind"
                );
            }
        }
    }

    /// Not reversing (or the option off), the chase camera is what it was before the
    /// reverse view: the same heading and position frame by frame.
    #[test]
    fn no_swing_leaves_the_chase_camera_as_it_was() {
        let cc = crate::cars::CarKind::ALL[0].camera();
        let mut st = CamState::default();
        let (mut dir, mut pos) = (Vec3::X, Vec3::new(-6.0, 2.0, 0.0));
        st.chase_dir = dir;
        st.chase_pos = pos;
        for k in 0..240 {
            let t = k as f32 / 60.0;
            let car = Vec3::new(8.0 * t, 0.0, 0.5 * t * t);
            let fwd = dir_of(0.3 * t);
            let vel = dir_of(0.4 * t) * 8.0;
            let dt = 1.0 / 60.0;
            let view = chase_follow(&mut st, car, fwd, vel, 0.0, dt, &cc, &|_| 0.0);
            // (The chase update as it was written before.)
            dir = ease_dir(dir, chase_target_dir(fwd, vel), 1.0 - (-dt * 3.0).exp());
            let target = car - dir * cc.chase_back + Vec3::Y * cc.chase_up;
            pos = pos.lerp(target, 1.0 - (-dt * 8.0).exp());
            pos.y = pos.y.max(0.4);
            assert!((view - dir).length() < 1e-4 && (st.chase_pos - pos).length() < 1e-3);
        }
    }

    #[test]
    fn reverse_view_is_saved_and_read_with_the_quality() {
        for r in ReverseView::ALL {
            assert_eq!(ReverseView::parse(r.key()), Some(r));
        }
        assert_eq!(
            ReverseView::parse(" Overhead "),
            Some(ReverseView::Overhead)
        );
        assert_eq!(ReverseView::parse("sideways"), None);
        assert_eq!(ReverseView::default(), ReverseView::Turn);
        let dir = std::env::temp_dir().join(format!("m7-revview-{}", std::process::id()));
        let path = dir.join("graphics.json");
        let _ = std::fs::remove_file(&path);
        use crate::quality::{save_setting, saved_setting};
        assert_eq!(saved_setting(&path, "reverse_view"), None);
        save_setting(&path, "quality", "high");
        save_setting(&path, "reverse_view", ReverseView::Overhead.key());
        // Each kept when the other is saved.
        assert_eq!(saved_setting(&path, "quality").as_deref(), Some("high"));
        save_setting(&path, "quality", "low");
        assert_eq!(
            saved_setting(&path, "reverse_view").and_then(|v| ReverseView::parse(&v)),
            Some(ReverseView::Overhead)
        );
        assert_eq!(saved_setting(&path, "quality").as_deref(), Some("low"));
        // A file of an older version (quality only) or a broken one: turn round.
        std::fs::write(&path, "{\"quality\":\"medium\"}\n").unwrap();
        assert_eq!(saved_setting(&path, "reverse_view"), None);
        std::fs::write(&path, "not json").unwrap();
        save_setting(&path, "reverse_view", "off");
        assert_eq!(saved_setting(&path, "reverse_view").as_deref(), Some("off"));
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// A still car at the origin facing +X, the chase camera settled behind it; then
    /// `secs` of frames reversing (`on`) or not, `check` seeing every frame's camera.
    fn drive_frames(
        st: &mut CamState,
        cc: &crate::cars::CarCamera,
        wall: &impl Fn(Vec3) -> bool,
        on: bool,
        secs: f32,
        mut check: impl FnMut(&CamState, Vec3),
    ) {
        let (car, fwd, dt) = (Vec3::ZERO, Vec3::X, 1.0 / 60.0);
        let anchor = car + Vec3::Y * cc.chase_look;
        for _ in 0..(secs * 60.0) as usize {
            st.step_swings(on, false, dt, || {
                overhead_blocked(wall, anchor, overhead_spot(car, fwd))
            });
            let (e_turn, e_over) = st.reverse_swing();
            let cam = chase_view(
                st,
                car,
                fwd,
                Vec3::ZERO,
                e_turn,
                e_over,
                false,
                dt,
                cc,
                |_| 0.0,
                wall,
            );
            check(st, cam.translation);
        }
    }

    fn settled(cc: &crate::cars::CarCamera, view: ReverseView) -> CamState {
        let mut st = CamState {
            reverse_view: view,
            ..Default::default()
        };
        st.chase_dir = Vec3::X;
        st.chase_pos = -Vec3::X * cc.chase_back + Vec3::Y * cc.chase_up;
        st
    }

    /// A house wall 2-4 m beside the car (a village street): the swing goes round the side
    /// away from it, and with walls on both sides it is pulled in at once; the camera is
    /// never in a wall, on any frame, either way round.
    #[test]
    fn the_swing_stays_out_of_walls_beside_the_car() {
        // (the camera's pad, as `blocked` uses it)
        let pad = 0.3;
        for kind in crate::cars::CarKind::ALL {
            let cc = kind.camera();
            for (right, left) in [(Some(2.0), None), (None, Some(3.0)), (Some(2.5), Some(4.0))] {
                let wall = move |p: Vec3| {
                    p.y < pad
                        || right.is_some_and(|z: f32| p.z > z - pad)
                        || left.is_some_and(|z: f32| p.z < -z + pad)
                };
                let inside = |p: Vec3| {
                    right.is_some_and(|z: f32| p.z > z) || left.is_some_and(|z: f32| p.z < -z)
                };
                let mut st = settled(&cc, ReverseView::Turn);
                drive_frames(&mut st, &cc, &wall, false, 0.5, |_, _| {});
                let widest = std::cell::Cell::new(0f32);
                let look = |st: &CamState, p: Vec3| {
                    assert!(
                        !inside(p),
                        "{kind:?} {right:?} {left:?}: in a wall at {p:?}"
                    );
                    if st.swing_turn > 0.3 && st.swing_turn < 0.7 {
                        if p.z.abs() > widest.get().abs() {
                            widest.set(p.z);
                        }
                    }
                };
                drive_frames(&mut st, &cc, &wall, true, 1.5, look);
                let widest = widest.get();
                assert_eq!(st.reverse_swing().0, 1.0);
                // One wall: round the other side, at the full distance.
                if left.is_none() {
                    assert!(widest < -0.9 * cc.chase_back, "{kind:?}: {widest}");
                }
                if right.is_none() {
                    assert!(widest > 0.9 * cc.chase_back, "{kind:?}: {widest}");
                }
                drive_frames(&mut st, &cc, &wall, false, 1.5, look);
                assert_eq!(st.reverse_swing().0, 0.0);
            }
        }
    }

    /// Backing towards a building taller than the overhead view: with the overhead spot
    /// inside it the view turns round instead; with the building further back the rise
    /// stays in front of its face. Never inside it, on any frame.
    #[test]
    fn the_overhead_view_stays_out_of_a_tall_building() {
        let pad = 0.3;
        for kind in crate::cars::CarKind::ALL {
            let cc = kind.camera();
            for face in [-2.0f32, -4.5] {
                let wall = move |p: Vec3| p.y < pad || p.x < face + pad;
                let mut st = settled(&cc, ReverseView::Overhead);
                drive_frames(&mut st, &cc, &wall, false, 1.0, |_, _| {});
                let check = |_: &CamState, p: Vec3| {
                    assert!(p.x > face, "{kind:?} face {face}: inside at {p:?}");
                };
                drive_frames(&mut st, &cc, &wall, true, 1.5, check);
                let (t, o) = st.reverse_swing();
                if face > -OVERHEAD_BEHIND {
                    assert!(t == 1.0 && o == 0.0, "{kind:?}: no fallback ({t}, {o})");
                } else {
                    assert!(t == 0.0 && o == 1.0, "{kind:?}: ({t}, {o})");
                }
                drive_frames(&mut st, &cc, &wall, false, 1.5, check);
                assert_eq!(st.reverse_swing(), (0.0, 0.0));
            }
        }
    }

    /// Changing the option while reversing eases from one view to the other.
    #[test]
    fn changing_the_option_while_reversing_eases() {
        let cc = crate::cars::CarKind::ALL[0].camera();
        let open = |p: Vec3| p.y < 0.3;
        let mut st = settled(&cc, ReverseView::Turn);
        drive_frames(&mut st, &cc, &open, true, 1.5, |_, _| {});
        st.reverse_view = ReverseView::Overhead;
        let mut last: Option<Vec3> = None;
        drive_frames(&mut st, &cc, &open, true, 1.5, |_, p| {
            if let Some(q) = last {
                assert!((p - q).length() < 1.0, "jump {q:?} -> {p:?}");
            }
            last = Some(p);
        });
        assert_eq!(st.reverse_swing(), (0.0, 1.0));
    }

    /// A snap (a reset or teleport) next to a wall, from a fresh camera and from one that
    /// was out in the open: the eye is out of the wall on the first frame, behind the car
    /// and turned round, with the wall behind, beside or in front of the car.
    #[test]
    fn a_snap_beside_a_wall_starts_out_of_it() {
        let pad = 0.3;
        for kind in crate::cars::CarKind::ALL {
            let cc = kind.camera();
            // (wall faces: behind the car, to its right, in front of it)
            let walls: [(Vec3, f32); 3] = [(-Vec3::X, 3.0), (Vec3::Z, 2.0), (Vec3::X, 3.0)];
            for (n, face) in walls {
                let wall = move |p: Vec3| p.y < pad || p.dot(n) > face - pad;
                let inside = |p: Vec3| p.dot(n) > face;
                for e_turn in [0.0, 1.0] {
                    for fresh in [true, false] {
                        let mut st = if fresh {
                            CamState::default()
                        } else {
                            let mut st = settled(&cc, ReverseView::Turn);
                            drive_frames(&mut st, &cc, &|p: Vec3| p.y < pad, false, 1.0, |_, _| {});
                            st
                        };
                        let (car, fwd) = (Vec3::ZERO, Vec3::X);
                        // (as `update_camera` places the camera on a snap)
                        st.chase_dir = base_target(fwd, Vec3::ZERO, e_turn);
                        st.turned = st.side * std::f32::consts::PI * e_turn;
                        st.chase_pos = car - turn(st.chase_dir, st.turned) * cc.chase_back
                            + Vec3::Y * cc.chase_up;
                        let cam = chase_view(
                            &mut st,
                            car,
                            fwd,
                            Vec3::ZERO,
                            e_turn,
                            0.0,
                            true,
                            1.0 / 60.0,
                            &cc,
                            |_| 0.0,
                            wall,
                        );
                        let p = cam.translation;
                        assert!(
                            !inside(p),
                            "{kind:?} wall {n:?} {face} turn {e_turn} fresh {fresh}: {p:?}"
                        );
                    }
                }
            }
        }
    }
}

//! Graphics quality: the presets `low`, `medium` and `high`, chosen with `--quality`, in the
//! setup drawer ("Engine & setups" tab) or automatically (`auto`, the default).
//!
//! `auto` picks a preset from the graphics adapter on start (discrete GPUs and the
//! unified-memory GPUs of recent Macs, which report as integrated on Metal with no PCI
//! vendor id -> `high`; other integrated and software renderers -> `low`; unknown ->
//! `medium`), then a frame-time governor steps it down only when the game cannot hold
//! 60 fps: one frame in ten slower than 55 fps (60 less a margin for the jitter of a 60 Hz
//! display) in two 10 s windows in a row, or in one far below it (under half). It tries
//! one step up again after a quiet while (two minutes with nine frames in ten at 58 fps or
//! better), at most twice per preset; a step up that has to be undone within two windows
//! is not tried again and is saved as this adapter's ceiling for later starts.
//! Single slow frames never count. A toast says when it
//! changes. Choosing a preset by hand turns the governor off. The choice is saved in
//! `graphics.json` next to `controls.json` (`--quality` applies to one run only; `--bench`
//! and `--screenshot` never read or write the file).
//!
//! What a preset sets (`high` is the game's original look):
//!
//! | | low | medium | high |
//! |---|---|---|---|
//! | MSAA | off | 2x | 4x |
//! | sun shadows | off | 2 cascades, 1024, 100 m | 3 cascades, 4096, 650 m, the moon's 140 m (painted sky: 2048, 140 m) |
//! | streamed chunks loaded within | 500 m | 700 m | 900 m |
//! | detail ranges (trees, buildings, props) | x 0.45 | x 0.7 | x 1 |
//! | masonry wall faces, verge grass and posts | none | x 0.7 | 220 m, 160 m |
//! | smoke puffs / skid quads | 40 / 800 | 100 / 2000 | 160 / 3000 |
//!
//! Under the painted sky (web, iPad) the ground (terrain, junction surfaces, paint, water)
//! casts no shadow on any preset and the road surface casts (bridge decks) only on `high`.
//! Under the real sky (`sky.rs`) the terrain, the road and the far field cast on `medium`
//! and `high` (`stream::chunk_casts`): the low sun puts whole slopes and stretches of road
//! in the shade of the hills. The junction surfaces and their paint (the towns' paving)
//! cast on no preset: they lie on the ground they would shade.

use bevy::camera::visibility::RenderLayers;
use bevy::light::CascadeShadowConfigBuilder;
use bevy::prelude::*;
use std::sync::atomic::{AtomicU64, AtomicU8, Ordering};

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Preset {
    Low = 0,
    Medium = 1,
    High = 2,
}

pub use crate::levels::Shadow;

impl Preset {
    pub const ALL: [Preset; 3] = [Preset::Low, Preset::Medium, Preset::High];

    pub fn name(self) -> &'static str {
        match self {
            Preset::Low => "low",
            Preset::Medium => "medium",
            Preset::High => "high",
        }
    }

    pub fn parse(s: &str) -> Option<Preset> {
        Preset::ALL
            .into_iter()
            .find(|p| p.name() == s.trim().to_lowercase())
    }

    fn from_u8(v: u8) -> Preset {
        match v {
            0 => Preset::Low,
            1 => Preset::Medium,
            _ => Preset::High,
        }
    }

    pub fn down(self) -> Option<Preset> {
        match self {
            Preset::High => Some(Preset::Medium),
            Preset::Medium => Some(Preset::Low),
            Preset::Low => None,
        }
    }

    pub fn up(self) -> Option<Preset> {
        match self {
            Preset::Low => Some(Preset::Medium),
            Preset::Medium => Some(Preset::High),
            Preset::High => None,
        }
    }

    /// This level's settings (`levels`, `assets/quality.json`).
    pub fn level(self) -> &'static crate::levels::Level {
        crate::levels::level(self as usize)
    }

    pub fn msaa(self) -> Msaa {
        match self.level().samples {
            4 => Msaa::Sample4,
            // (WebGL2 offers 4x only: the web build has no 2x step.)
            2 if !cfg!(target_arch = "wasm32") => Msaa::Sample2,
            _ => Msaa::Off,
        }
    }

    /// The sun's shadows of this preset under this build's sky (`sky::enabled`).
    pub fn shadow(self) -> Option<Shadow> {
        self.shadow_under(crate::sky::enabled())
    }

    /// The sun's shadows of this preset under the real sky (`real_sky`) or the painted one.
    ///
    /// Under the real sky `high` shades as far as the trees are drawn (650 m; test
    /// `high_shadows_reach_as_far_as_the_trees`), so nothing nearer than the last tree
    /// stands in the sun where a hill, a house or a tree row hides it: past the last cascade
    /// everything is sunlit, with no fade. Its three cascades end at 14, 95 and 650 m, and
    /// with maps of 4096 a texel is 0.85, 5.7 and 39 cm (the cascade's bounding diameter, 35,
    /// 234 and 1594 m at the chase camera's 62 degrees and 16:9, over the map); at 2048 they
    /// would be twice that. Three such maps are 201 MB of depth (`docs/design.md`, "The
    /// ground's shadows").
    ///
    /// The painted sky's midday sun throws short shadows and its ground does not cast
    /// (`stream::chunk_casts`), and the web build has one cascade: there `high` keeps to
    /// 140 m on 2048 texels, which a 650 m reach in one cascade of 2048 would blur to 78 cm
    /// a texel under the car.
    pub fn shadow_under(self, real_sky: bool) -> Option<Shadow> {
        self.level().shadows[!real_sky as usize]
    }

    /// Streamed chunks: loaded within, dropped beyond [m].
    pub fn radii(self) -> (f64, f64) {
        self.level().reach.loaded
    }

    /// The most pixels the 3D views are drawn at together where the player chose no size
    /// (`screen::SceneSize`), each its share by area (`views::share`); scaled up under the full-resolution HUD.
    pub fn pixel_cap(self) -> Option<u64> {
        self.level().pixels
    }

    /// Visibility range of a chunk draw group [m]; `None`: to any distance.
    ///
    /// On `low`, buildings and walls to 200 m (Cefalù's 1 450 town houses: in
    /// the full bake of 2026-12-17 their group took 77 k triangles of the worst view at 350 m,
    /// 46 k at 200 m) and the minor roads' strips to 200 m (56 k of the worst view in the town
    /// bake of 2026-12-19, drawn to any distance), counted as `--bench` counts.
    pub fn range(self, group: u8) -> Option<f32> {
        use crate::{parking_view as p, road_view as r, scenery_view as s};
        let reach = &self.level().reach;
        match group {
            3 | crate::leaves_view::LAYER_LEAVES => Some(reach.trees),
            s::LAYER_PROPS => Some(reach.props),
            p::LAYER_VEHICLES | p::LAYER_VEHICLE_GLASS => Some(reach.parked),
            r::LAYER_VERGE => Some(reach.verges),
            s::LAYER_MASONRY => Some(reach.masonry),
            // (the minor roads' strip where it lies on the earth behind a wall: as far as
            // that earth, drawn with the walls)
            s::LAYER_BUILDINGS | s::LAYER_WALLS | r::LAYER_MINOR_EARTH => Some(reach.buildings),
            r::LAYER_MINOR => reach.minor_roads,
            _ => None,
        }
    }

    /// The setts' pattern (`setts_view`): its size [texels for one 4.8 m period] and how
    /// many samples it is read with along the steepest direction (anisotropic filtering).
    pub fn setts(self) -> (usize, u16) {
        self.level().setts
    }

    pub fn smoke(self) -> usize {
        self.level().smoke
    }

    pub fn skid_quads(self) -> usize {
        self.level().skid_marks
    }

    /// The practice lot, the start flags and boards in their lighter meshes.
    pub fn light_lot(self) -> bool {
        self.level().light_lot
    }

    /// Whether the painted sky is drawn in place of the real one (`sky::set_painted`): on
    /// `low`, for old integrated graphics, whose frame is bound by per-pixel work.
    pub fn painted_sky(self) -> bool {
        self.level().painted_sky
    }
}

/// The preset in force, for code outside the ECS (streaming, effects).
static CURRENT: AtomicU8 = AtomicU8::new(Preset::High as u8);

#[cfg(test)]
thread_local! {
    static HERE: std::cell::Cell<Option<Preset>> = const { std::cell::Cell::new(None) };
}

/// A test's own preset on its thread, until what it returns is dropped.
#[cfg(test)]
pub(crate) fn here(p: Preset) -> impl Drop {
    struct Back;
    impl Drop for Back {
        fn drop(&mut self) {
            HERE.with(|h| h.set(None));
        }
    }
    HERE.with(|h| h.set(Some(p)));
    Back
}

pub fn current() -> Preset {
    #[cfg(test)]
    if let Some(p) = HERE.with(|h| h.get()) {
        return p;
    }
    Preset::from_u8(CURRENT.load(Ordering::Relaxed))
}

/// The automatic first choice from the adapter: device type, backend and PCI vendor id.
pub fn pick(device: &str, backend: &str, vendor: u32) -> Preset {
    // (A recent Mac's GPU shares the memory like an integrated one but is much faster;
    // Metal reports it with vendor id 0, older Macs' integrated GPUs with a PCI id.)
    let unified_mac = backend == "Metal" && vendor == 0;
    match device {
        "DiscreteGpu" => Preset::High,
        "IntegratedGpu" if unified_mac => Preset::High,
        "IntegratedGpu" | "Cpu" | "VirtualGpu" => Preset::Low,
        _ => Preset::Medium,
    }
}

/// A governor decision.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Step {
    Down,
    Up,
}

/// Frame-time governor (pure: fed frame times, answers with a step). It judges 10 s
/// windows by their 90th-percentile frame time, so isolated hitches (a chunk upload, a
/// missed refresh, another program taking the CPU for a moment) never count: only when
/// one frame in ten is slower than 55 fps in two windows running does it step down.
/// Frames marked `skip` (a cut chunk was shown, a preset was applied, the
/// window is unfocused or was resized) are left out.
#[derive(Clone, Debug, Default)]
pub struct Governor {
    window: Vec<f32>,
    window_t: f64,
    slow_windows: u32,
    good_s: f64,
    /// Up-steps tried per preset (index = preset), capped so it cannot oscillate.
    tries_up: [u8; 3],
    /// Windows judged since the last step up (`None`: no step up yet, or it held).
    since_up: Option<u32>,
    /// The lowest preset this machine failed to hold after a step up: never stepped up to
    /// again (this session, and the next ones through `graphics.json`, `Graphics::ceiling`).
    pub ceiling: Option<Preset>,
    /// No decision before this time [s] (after a change or a long frame).
    hold_until: f64,
    /// Median frame time of the last judged window [ms].
    pub median_ms: f32,
}

/// Window length [s] and thresholds (90th-percentile frame rate) of the governor.
pub const GOV_WINDOW: f64 = 10.0;
pub const GOV_SLOW_FPS: f64 = 55.0;
pub const GOV_GOOD_FPS: f64 = 58.0;
pub const GOV_UP_AFTER: f64 = 120.0;
/// A step down within this many judged windows of a step up means the step up failed
/// (two windows: the two slow ones a step down needs).
pub const GOV_FAILED_UP_WINDOWS: u32 = 2;

/// `--bench`: count frames of an unfocused window too (bench windows often are).
pub static BENCH_FOCUS: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

/// Presets applied so far (`--bench`'s frame trace, the governor's skipped frames).
pub static CHANGES: AtomicU64 = AtomicU64::new(0);

/// Good time before a step up [s] (`GOV_UP_AFTER`; `--bench-gov-up S` shortens it to check
/// the step up in a short run), as f64 bits.
pub static UP_AFTER: AtomicU64 = AtomicU64::new(GOV_UP_AFTER.to_bits());

impl Governor {
    /// One frame of `ms` at app time `now` [s] while on `preset`.
    pub fn push(&mut self, ms: f32, now: f64, preset: Preset, skip: bool) -> Option<Step> {
        // Loading pauses and the like say nothing about the steady frame rate.
        if ms > 250.0 {
            self.hold_until = now + 2.0;
            self.window.clear();
            self.window_t = now;
            return None;
        }
        if now < self.hold_until {
            self.window_t = now;
            return None;
        }
        if !skip {
            self.window.push(ms);
        }
        if now - self.window_t < GOV_WINDOW {
            return None;
        }
        let span = now - self.window_t;
        self.window_t = now;
        let mut w = std::mem::take(&mut self.window);
        // (Mostly skipped frames: no verdict. Judged by the time the frames cover, not by
        // their number, so a window at 10 fps is judged too.)
        let judged_s: f64 = w.iter().map(|&ms| f64::from(ms)).sum::<f64>() / 1000.0;
        if w.is_empty() || judged_s < 0.5 * span {
            return None;
        }
        if let Some(n) = self.since_up.as_mut() {
            *n += 1;
        }
        w.sort_by(|a, b| a.total_cmp(b));
        self.median_ms = w[w.len() / 2];
        let p90 = w[(w.len() * 9 / 10).min(w.len() - 1)] as f64;
        let fps90 = 1000.0 / p90;
        if fps90 < GOV_SLOW_FPS {
            self.slow_windows += 1;
            self.good_s = 0.0;
            // (two slow windows running, or one under half the floor: far too slow to wait)
            let far = fps90 < 0.5 * GOV_SLOW_FPS;
            let lower = preset.down().filter(|_| self.slow_windows >= 2 || far);
            if let Some(lower) = lower {
                self.slow_windows = 0;
                self.hold_until = now + 5.0;
                if self.since_up.is_some_and(|n| n <= GOV_FAILED_UP_WINDOWS) {
                    // (the step up failed: no more tries from below, and remember it)
                    self.tries_up[lower as usize] = 2;
                    self.ceiling = Some(self.ceiling.map_or(preset, |c| c.min(preset)));
                }
                self.since_up = None;
                return Some(Step::Down);
            }
        } else {
            self.slow_windows = 0;
            if self.since_up.is_some_and(|n| n > GOV_FAILED_UP_WINDOWS) {
                self.since_up = None;
            }
            if fps90 >= GOV_GOOD_FPS {
                self.good_s += span;
            } else {
                self.good_s = 0.0;
            }
            if self.good_s >= f64::from_bits(UP_AFTER.load(Ordering::Relaxed))
                && preset
                    .up()
                    .is_some_and(|u| self.ceiling.is_none_or(|c| u < c))
                && self.tries_up[preset as usize] < 2
            {
                self.tries_up[preset as usize] += 1;
                self.good_s = 0.0;
                self.hold_until = now + 5.0;
                self.since_up = Some(0);
                return Some(Step::Up);
            }
        }
        None
    }
}

#[derive(Resource)]
pub struct Graphics {
    pub preset: Preset,
    /// What the adapter detection picked (auto).
    pub picked: Option<Preset>,
    /// The governor may change the preset.
    pub auto: bool,
    /// Save changes made in the drawer to `graphics.json`.
    pub persist: bool,
    /// Pick the preset from the adapter on the first frame.
    pub detect: bool,
    gov: Governor,
    applied: Option<Preset>,
    /// The ceiling saved by an earlier run (`ceiling`, `ceiling_adapter` in `graphics.json`):
    /// the preset the governor failed to hold, and the adapter it failed on.
    saved_ceiling: Option<(Preset, String)>,
    /// This run's adapter name (set on detection).
    adapter: Option<String>,
}

impl Graphics {
    pub fn label(&self) -> String {
        format!(
            "{}{}",
            self.preset.name(),
            if self.auto { " (auto)" } else { "" }
        )
    }

    /// The drawer: set a preset by hand (`None`: auto).
    pub fn choose(&mut self, p: Option<Preset>) {
        match p {
            Some(p) => {
                self.preset = p;
                self.auto = false;
                self.detect = false;
            }
            None => {
                self.auto = true;
                self.detect = true;
                self.gov = Governor::default();
            }
        }
        // (a choice in the drawer, auto included, starts afresh)
        self.forget_learned();
        if self.persist {
            save(if self.auto {
                "auto"
            } else {
                self.preset.name()
            });
        }
    }

    /// The ceiling learned goes: another choice of the level or of the scene's size.
    pub fn forget_learned(&mut self) {
        self.gov.ceiling = None;
        self.saved_ceiling = None;
        if self.persist {
            forget_ceiling(&file());
        }
    }
}

/// What a ceiling was learned on, as it is saved: the adapter and the size chosen for the scene
/// (`screen::SceneSize`). One of before `high` had a size of its own names the adapter alone,
/// and is learned again.
fn learned_on(adapter: &str, scene: crate::screen::SceneSize) -> String {
    format!("{adapter}, scene {}", scene.name())
}

/// The view settings chosen in the drawer: the graphics quality (`quality`), the size the scene
/// is drawn at and the full screen (`scene_size`, `full_screen`: `screen`) and the reverse
/// view (`reverse_view`, `camera::ReverseView`).
pub fn file() -> std::path::PathBuf {
    crate::paths::dirs().config.join("graphics.json")
}

/// One saved view setting from `path`.
pub fn saved_setting(path: &std::path::Path, key: &str) -> Option<String> {
    let text = crate::store::read_to_string(path).ok()?;
    let v: serde_json::Value = serde_json::from_str(&text).ok()?;
    v[key].as_str().map(str::to_string)
}

/// Save one view setting to `path`, keeping the others there.
pub fn save_setting(path: &std::path::Path, key: &str, value: &str) {
    let mut v = crate::store::read_to_string(path)
        .ok()
        .and_then(|t| serde_json::from_str::<serde_json::Value>(&t).ok())
        .filter(|v| v.is_object())
        .unwrap_or_else(|| serde_json::json!({}));
    v[key] = serde_json::Value::String(value.to_string());
    if let Some(d) = path.parent() {
        let _ = crate::store::create_dir_all(d);
    }
    if let Err(e) = crate::store::write(path, &(v.to_string() + "\n")) {
        warn!("cannot save {}: {e}", path.display());
    }
}

fn load_saved() -> Option<String> {
    saved_setting(&file(), "quality")
}

/// The governor's saved ceiling in `path`: the preset and the adapter's name.
pub fn saved_ceiling(path: &std::path::Path) -> Option<(Preset, String)> {
    let p = Preset::parse(&saved_setting(path, "ceiling")?)?;
    Some((p, saved_setting(path, "ceiling_adapter")?))
}

/// Save the governor's ceiling for `adapter` in `path`.
pub fn save_ceiling(path: &std::path::Path, p: Preset, adapter: &str) {
    save_setting(path, "ceiling", p.name());
    save_setting(path, "ceiling_adapter", adapter);
}

/// Remove the governor's ceiling from `path` (the other settings stay).
pub fn forget_ceiling(path: &std::path::Path) {
    let Some(mut v) = crate::store::read_to_string(path)
        .ok()
        .and_then(|t| serde_json::from_str::<serde_json::Value>(&t).ok())
    else {
        return;
    };
    let Some(o) = v.as_object_mut() else {
        return;
    };
    let (a, b) = (o.remove("ceiling"), o.remove("ceiling_adapter"));
    if a.is_none() && b.is_none() {
        return;
    }
    if let Err(e) = crate::store::write(path, &(v.to_string() + "\n")) {
        warn!("cannot save {}: {e}", path.display());
    }
}

/// Where auto starts on an adapter: the preset it picked, kept under a ceiling saved for
/// this adapter (`saved`: preset and adapter name; another adapter's ceiling is ignored).
pub fn start_under(picked: Preset, adapter: &str, saved: Option<&(Preset, String)>) -> (Preset, Option<Preset>) {
    match saved {
        Some((c, name)) if name == adapter => {
            let p = if picked >= *c {
                c.down().unwrap_or(Preset::Low)
            } else {
                picked
            };
            (p, Some(*c))
        }
        _ => (picked, None),
    }
}

fn save(q: &str) {
    save_setting(&file(), "quality", q);
}

/// The settings for this run: `--quality` (this run only), else the saved choice (not for
/// `--bench` / `--screenshot`), else auto.
pub fn from_args(args: &[String], tool_run: bool, screenshot: bool) -> Graphics {
    let arg = args
        .iter()
        .position(|a| a == "--quality")
        .and_then(|i| args.get(i + 1).cloned());
    let saved = if tool_run { None } else { load_saved() };
    let want = arg.clone().or(saved).unwrap_or_else(|| "auto".into());
    let fixed = Preset::parse(&want);
    if fixed.is_none() && want != "auto" {
        warn!("--quality must be low, medium, high or auto; using auto");
    }
    Graphics {
        preset: fixed.unwrap_or(Preset::High),
        // Screenshots are single takes: no governor.
        auto: fixed.is_none() && !screenshot,
        persist: arg.is_none() && !tool_run,
        detect: fixed.is_none(),
        gov: Governor::default(),
        applied: None,
        picked: None,
        saved_ceiling: if arg.is_none() && !tool_run && fixed.is_none() {
            saved_ceiling(&file())
        } else {
            None
        },
        adapter: None,
    }
}

pub struct QualityPlugin(pub std::sync::Mutex<Option<Graphics>>);

impl Plugin for QualityPlugin {
    fn build(&self, app: &mut App) {
        let g = self.0.lock().unwrap().take().expect("quality settings");
        CURRENT.store(g.preset as u8, Ordering::Relaxed);
        // (the sky the startup systems spawn: `world::switch_sky` follows later changes)
        crate::sky::set_painted(g.preset.painted_sky());
        app.insert_resource(g)
            .add_systems(Update, (govern, apply, fit_shadows).chain().in_set(crate::Stage::Hud))
            .add_systems(
                PostUpdate,
                shadow_views_3d_only
                    .after(bevy::light::SimulationLightSystems::UpdateDirectionalLightCascades)
                    .before(bevy::light::SimulationLightSystems::UpdateLightFrusta),
            );
    }
}

/// Keep the sun's shadow cascades of the 3D cameras only.
///
/// Bevy builds cascades for every active camera with a projection, the two 2D cameras on
/// the window (the HUD's and egui's) included, and then culls every caster in the scene
/// against each of their frusta, every frame; but it draws shadow maps only for 3D
/// cameras (`bevy_pbr`'s `prepare_lights` takes `With<Camera3d>` views). A 2D camera's
/// cascades are boxes round the render origin (`origin.rs`) as wide as the window is in
/// pixels, read as metres, and hold most of the loaded scene: on the coast road at `high`,
/// noon, `--bench` counted 1,300 shadow draws a frame before this and 199 after (it sums
/// the sun's visible-entity lists of every view: since this change, the 3D views' only),
/// work for nothing. Removing them
/// before the frusta are made (`update_directional_light_frusta`) skips that culling and
/// the extraction of those lists; what is drawn does not change.
///
/// The same holds for a 3D camera whose render layers do not meet the light's (Bevy then
/// gives that view neither the light nor its shadows): the minimap's (`views::FLAT_LAYER`).
fn shadow_views_3d_only(
    cams3d: Query<Option<&RenderLayers>, With<Camera3d>>,
    mut suns: Query<(&mut bevy::light::Cascades, Option<&RenderLayers>)>,
) {
    let base = RenderLayers::default();
    for (mut c, light) in &mut suns {
        let light = light.unwrap_or(&base);
        let keep = |v: &Entity| {
            cams3d
                .get(*v)
                .is_ok_and(|l| l.unwrap_or(&base).intersects(light))
        };
        if c.cascades.keys().any(|v| !keep(v)) {
            c.cascades.retain(|v, _| keep(v));
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn govern(
    time: Res<Time<Real>>,
    mut g: ResMut<Graphics>,
    adapter: Option<Res<bevy::render::renderer::RenderAdapterInfo>>,
    mut ui: ResMut<crate::control::ControlUi>,
    screen: Res<crate::screen::Screen>,
    windows: Query<&Window>,
    mut resized: MessageReader<bevy::window::WindowResized>,
    mut seen: Local<(u64, u64, u32)>,
) {
    let now = time.elapsed_secs_f64();
    if g.detect {
        g.detect = false;
        if let Some(a) = adapter {
            let p = pick(
                &format!("{:?}", a.device_type),
                &format!("{:?}", a.backend),
                a.vendor,
            );
            // (`M7_AUTO_PICK=low|medium|high`: what auto picks, to check a machine's
            // first choice on another one; docs/developing.md.)
            let p = std::env::var("M7_AUTO_PICK")
                .ok()
                .and_then(|v| Preset::parse(&v))
                .unwrap_or(p);
            let (start, ceiling) = start_under(p, &learned_on(&a.name, screen.scene), g.saved_ceiling.as_ref());
            info!(
                "graphics: {} ({:?}, {:?}) -> quality {}{}",
                a.name,
                a.device_type,
                a.backend,
                start.name(),
                ceiling.map_or(String::new(), |c| format!(
                    " (kept under {}, which it could not hold before)",
                    c.name()
                ))
            );
            // (another adapter's ceiling says nothing about this one)
            if g.saved_ceiling.is_some() && ceiling.is_none() && g.persist {
                forget_ceiling(&file());
            }
            g.saved_ceiling = None;
            g.gov.ceiling = ceiling;
            g.adapter = Some(a.name.clone());
            g.preset = start;
            g.picked = Some(p);
        }
    }
    // Frames that say nothing about the steady rate: a cut chunk was shown
    // (this frame or the two before: rendering lags the main thread), a preset was
    // applied, the window is unfocused or was resized.
    let act = crate::stream::ACTIVITY.load(Ordering::Relaxed);
    let chg = CHANGES.load(Ordering::Relaxed);
    let busy = act != seen.0 || chg != seen.1;
    *seen = (act, chg, if busy { 3 } else { seen.2.saturating_sub(1) });
    let unfocused = !BENCH_FOCUS.load(Ordering::Relaxed) && windows.iter().any(|w| !w.focused);
    let skip = seen.2 > 0 || unfocused || resized.read().count() > 0;
    if !g.auto {
        return;
    }
    let ms = time.delta_secs() * 1e3;
    let preset = g.preset;
    let (ceiling, tries_up, since_up) = (g.gov.ceiling, g.gov.tries_up, g.gov.since_up);
    let step = g.gov.push(ms, now, preset, skip);
    if let Some(step) = step {
        let next = match step {
            Step::Down => preset.down(),
            Step::Up => preset.up(),
        };
        // Not below `medium` on an adapter that picked `high` while half the frames still
        // make 60 fps (the slow tenth is then hitches, which `low` does not cure).
        let floor = g.picked == Some(Preset::High)
            && step == Step::Down
            && preset == Preset::Medium
            && g.gov.median_ms < 1000.0 / 60.0;
        if floor {
            info!(
                "graphics quality stays medium (median {:.1} ms: the slow frames are hitches)",
                g.gov.median_ms
            );
            // (no step down, so no failed step up either)
            (g.gov.ceiling, g.gov.tries_up, g.gov.since_up) = (ceiling, tries_up, since_up);
        } else if let Some(p) = next {
            g.preset = p;
            let msg = format!("graphics quality {} -> {} (auto)", preset.name(), p.name());
            info!("{msg}");
            ui.toasts.push((msg, now + 4.0));
        }
    }
    if g.gov.ceiling != ceiling {
        if let (Some(c), Some(name), true) = (g.gov.ceiling, g.adapter.clone(), g.persist) {
            info!("graphics quality {} is not held here: auto stays under it", c.name());
            save_ceiling(&file(), c, &learned_on(&name, screen.scene));
        }
    }
}

/// Make the world match the preset (on start and whenever it changes).
#[allow(clippy::too_many_arguments)]
fn apply(
    mut commands: Commands,
    mut g: ResMut<Graphics>,
    cams: Query<Entity, With<crate::camera::MainCamera>>,
    suns: Query<(), (With<DirectionalLight>, Without<crate::world::SkyFill>)>,
    chunks: Query<(Entity, &crate::stream::ChunkGroup)>,
) {
    let p = g.preset;
    if g.applied == Some(p) {
        return;
    }
    if cams.is_empty() || suns.is_empty() {
        return;
    }
    CURRENT.store(p as u8, Ordering::Relaxed);
    CHANGES.fetch_add(1, Ordering::Relaxed);
    // (before the chunks' styles: what casts depends on the sky)
    crate::sky::set_painted(p.painted_sky());
    for cam in &cams {
        commands.entity(cam).insert(p.msaa());
    }
    for (e, grp) in &chunks {
        crate::stream::style_chunk_entity(&mut commands.entity(e), grp.0, p);
    }
    g.applied = Some(p);
}

/// The shadows of the scene's one sun: the preset's, and once the moon has its place the
/// nearer ones (`moon_reach` in `assets/quality.json`). They change in the frame in which the light does.
pub(crate) fn fit_shadows(
    mut commands: Commands,
    g: Res<Graphics>,
    dusk: Res<crate::dusk::Dusk>,
    mut fitted: Local<Option<(Preset, bool)>>,
    mut suns: Query<(Entity, &mut DirectionalLight), Without<crate::world::SkyFill>>,
    mut shadow_map: ResMut<bevy::light::DirectionalLightShadowMap>,
) {
    let Some(p) = g.applied else { return };
    let moon = dusk.moon();
    if *fitted == Some((p, moon)) || suns.is_empty() {
        return;
    }
    for (e, mut sun) in &mut suns {
        match p.shadow() {
            Some(s) => {
                sun.shadow_maps_enabled = true;
                shadow_map.size = s.size;
                commands.entity(e).insert(
                    CascadeShadowConfigBuilder {
                        // (WebGL2 has one cascade)
                        num_cascades: if cfg!(target_arch = "wasm32") { 1 } else { s.cascades },
                        first_cascade_far_bound: s.first,
                        maximum_distance: s.reach(*dusk),
                        ..default()
                    }
                    .build(),
                );
            }
            None => sun.shadow_maps_enabled = false,
        }
    }
    *fitted = Some((p, moon));
}

#[cfg(test)]
mod tests {
    use super::*;

    /// `high` under the real sky shades everything out to the last tree drawn, and its
    /// cascades end where the texel figures at `shadow_under` say.
    #[test]
    fn high_shadows_reach_as_far_as_the_trees() {
        let s = Preset::High.shadow_under(true).unwrap();
        assert_eq!(Some(s.distance), Preset::High.range(3));
        assert_eq!(s.size, 4096);
        let c = CascadeShadowConfigBuilder {
            num_cascades: s.cascades,
            first_cascade_far_bound: s.first,
            maximum_distance: s.distance,
            ..default()
        }
        .build();
        assert_eq!(c.bounds.len(), 3);
        for (got, want) in c.bounds.iter().zip([14.0, 95.4, 650.0]) {
            assert!((got - want).abs() < 0.1, "{:?}", c.bounds);
        }
        // (the other presets, and `high` under the painted sky, are as they were)
        for real_sky in [true, false] {
            assert_eq!(Preset::Low.shadow_under(real_sky), None);
            let m = Preset::Medium.shadow_under(real_sky).unwrap();
            assert_eq!(
                (m.cascades, m.size, m.first, m.distance),
                (2, 1024, 18.0, 100.0)
            );
        }
        let h = Preset::High.shadow_under(false).unwrap();
        assert_eq!(
            (h.cascades, h.size, h.first, h.distance),
            (3, 2048, 14.0, 140.0)
        );
    }

    /// Once the moon has the sun's place the shadows on `high` are the nearer ones, and with the
    /// sun they are the far ones again; `medium` keeps its own.
    #[test]
    fn the_moon_has_the_nearer_shadows() {
        use crate::dusk::{Dusk, SUN_GONE_DEG};
        use bevy::ecs::system::RunSystemOnce;
        use bevy::light::{CascadeShadowConfig, DirectionalLightShadowMap};
        let mut w = World::new();
        w.insert_resource(Graphics {
            applied: Some(Preset::High),
            ..from_args(&["--quality".into(), "high".into()], true, true)
        });
        w.init_resource::<DirectionalLightShadowMap>();
        let sun = w.spawn(DirectionalLight::default()).id();
        for (sun_deg, reach) in [(40.0, 650.0), (SUN_GONE_DEG, 650.0), (SUN_GONE_DEG - 0.01, 140.0), (-40.0, 140.0)] {
            w.insert_resource(Dusk { sun_deg });
            w.run_system_once(fit_shadows).unwrap();
            let far = *w.get::<CascadeShadowConfig>(sun).unwrap().bounds.last().unwrap();
            assert_eq!(w.resource::<DirectionalLightShadowMap>().size, 4096, "{sun_deg}");
            assert!((far - reach).abs() < 0.1, "{sun_deg}: {far}");
        }
        let m = Preset::Medium.shadow_under(true).unwrap();
        assert_eq!(m.by_moon, m.distance);
    }

    /// `low` draws buildings and walls, and the minor roads' strips, to 200 m; the others draw
    /// those strips to any distance.
    #[test]
    fn low_draws_buildings_and_minor_roads_to_200_m() {
        let of = |p: Preset| [crate::scenery_view::LAYER_BUILDINGS, crate::road_view::LAYER_MINOR].map(|g| p.range(g));
        assert_eq!(of(Preset::Low), [Some(200.0); 2]);
        assert_eq!(of(Preset::Medium), [Some(770.0), None]);
        assert_eq!(of(Preset::High), [Some(1100.0), None]);
    }

    /// `low` is for old integrated graphics: no shadows, no multisampling, and the painted
    /// sky (`sky::set_painted`: no atmosphere, high dynamic range, exposure meter or glow);
    /// `medium` and `high` keep the real sky where it is supported.
    #[test]
    fn low_switches_off_the_shadows_the_samples_and_the_real_sky() {
        assert!(Preset::Low.painted_sky());
        assert_eq!(Preset::Low.msaa(), Msaa::Off);
        for real_sky in [true, false] {
            assert!(Preset::Low.shadow_under(real_sky).is_none());
        }
        for p in [Preset::Medium, Preset::High] {
            assert!(!p.painted_sky());
            assert!(p.shadow_under(true).is_some());
        }
    }

    /// The strip on the earth behind walls: drawn exactly as far as the walls and that
    /// earth (their group), on every preset.
    #[test]
    fn minor_roads_on_the_earth_as_far_as_the_walls() {
        let (e, w) = (
            crate::road_view::LAYER_MINOR_EARTH,
            crate::stream::layer_group(crate::scenery_view::LAYER_WALLS),
        );
        for p in Preset::ALL {
            assert_eq!(p.range(e), p.range(w), "{p:?}");
            assert!(p.range(e).is_some(), "{p:?}");
        }
    }

    #[test]
    fn auto_pick() {
        assert_eq!(pick("IntegratedGpu", "Vulkan", 0x8086), Preset::Low);
        assert_eq!(pick("IntegratedGpu", "Metal", 0x8086), Preset::Low);
        assert_eq!(pick("IntegratedGpu", "Metal", 0), Preset::High);
        assert_eq!(pick("DiscreteGpu", "Vulkan", 0x1002), Preset::High);
        assert_eq!(pick("Cpu", "Vulkan", 0x10005), Preset::Low);
        assert_eq!(pick("Other", "Gl", 0), Preset::Medium);
    }

    fn feed(g: &mut Governor, t: &mut f64, secs: f64, ms: f32, p: Preset) -> Vec<Step> {
        let mut out = Vec::new();
        let end = *t + secs;
        while *t < end {
            *t += ms as f64 / 1000.0;
            out.extend(g.push(ms, *t, p, false));
        }
        out
    }

    #[test]
    fn governor_steps_down_under_load_and_back_up_once_it_is_gone() {
        let mut g = Governor::default();
        let mut t = 0.0;
        // Smooth 60 fps: nothing happens.
        assert!(feed(&mut g, &mut t, 30.0, 16.6, Preset::High).is_empty());
        // 40 fps: one step down after two slow windows.
        let s = feed(&mut g, &mut t, 25.0, 25.0, Preset::High);
        assert_eq!(s, vec![Step::Down]);
        // Load gone: up again only after two quiet minutes.
        assert!(feed(&mut g, &mut t, 100.0, 16.6, Preset::Medium).is_empty());
        let s = feed(&mut g, &mut t, 40.0, 16.6, Preset::Medium);
        assert_eq!(s, vec![Step::Up]);
        // A single loading hitch is ignored.
        assert!(feed(&mut g, &mut t, 0.5, 400.0, Preset::High).is_empty());
        assert!(feed(&mut g, &mut t, 10.0, 16.6, Preset::High).is_empty());
    }

    #[test]
    fn governor_ignores_isolated_hitches() {
        // 120 Hz with a 50 ms frame every second and a 90 ms one every 5 s (what a busy
        // machine's present stalls look like): never a step.
        let mut g = Governor::default();
        let mut t = 0.0;
        let mut n = 0u64;
        while t < 300.0 {
            n += 1;
            let ms = if n % 600 == 0 {
                90.0
            } else if n % 120 == 0 {
                50.0
            } else {
                8.33
            };
            t += ms as f64 / 1000.0;
            assert_eq!(g.push(ms, t, Preset::High, false), None, "at {t:.1} s");
        }
        // Skipped frames do not count even when slow.
        let mut g = Governor::default();
        let mut t = 0.0;
        while t < 60.0 {
            t += 0.04;
            assert_eq!(g.push(40.0, t, Preset::High, true), None);
        }
    }

    #[test]
    fn governor_does_not_oscillate() {
        let mut g = Governor::default();
        let mut t = 0.0;
        let mut ups = 0;
        for _ in 0..10 {
            let s = feed(&mut g, &mut t, 25.0, 25.0, Preset::High);
            assert!(s.iter().all(|s| *s == Step::Down));
            ups += feed(&mut g, &mut t, 130.0, 16.6, Preset::Medium).len();
        }
        assert!(ups <= 2, "{ups}");
    }

    /// A window at 10 fps is judged (the guard counts the frames' time, not their number),
    /// and one that slow, under half the floor, steps down at once.
    #[test]
    fn governor_judges_a_window_at_10_fps_and_steps_down_at_once() {
        let mut g = Governor::default();
        let mut t = 0.0;
        let s = feed(&mut g, &mut t, 10.5, 100.0, Preset::Medium);
        assert_eq!(s, vec![Step::Down]);
        // (between half the floor and the floor: two windows, as before)
        let mut g = Governor::default();
        let mut t = 0.0;
        assert!(feed(&mut g, &mut t, 10.5, 30.0, Preset::Medium).is_empty());
        assert_eq!(feed(&mut g, &mut t, 10.5, 30.0, Preset::Medium), vec![Step::Down]);
    }

    /// A step up that cannot be held ends the tries from the lower preset and sets the
    /// ceiling; a step up that holds does neither.
    #[test]
    fn governor_remembers_a_failed_step_up() {
        let mut g = Governor::default();
        let mut t = 0.0;
        assert_eq!(feed(&mut g, &mut t, 131.0, 10.0, Preset::Low), vec![Step::Up]);
        assert_eq!(feed(&mut g, &mut t, 20.0, 100.0, Preset::Medium), vec![Step::Down]);
        assert_eq!(g.ceiling, Some(Preset::Medium));
        assert!(feed(&mut g, &mut t, 600.0, 10.0, Preset::Low).is_empty());
        // (held: three good windows, then a slow spell much later is load, not a failure)
        let mut g = Governor::default();
        let mut t = 0.0;
        assert_eq!(feed(&mut g, &mut t, 131.0, 10.0, Preset::Low), vec![Step::Up]);
        assert!(feed(&mut g, &mut t, 60.0, 10.0, Preset::Medium).is_empty());
        assert_eq!(feed(&mut g, &mut t, 20.0, 100.0, Preset::Medium), vec![Step::Down]);
        assert_eq!(g.ceiling, None);
        // (and the ceiling stops a step up to it, not below it)
        let mut g = Governor {
            ceiling: Some(Preset::High),
            ..Default::default()
        };
        let mut t = 0.0;
        assert_eq!(feed(&mut g, &mut t, 131.0, 10.0, Preset::Low), vec![Step::Up]);
        assert!(feed(&mut g, &mut t, 300.0, 10.0, Preset::Medium).is_empty());
    }

    /// The saved ceiling: read back, kept for its adapter only, forgotten on a choice in
    /// the drawer, the other settings left in place.
    #[test]
    fn saved_ceiling_is_read_respected_and_forgotten() {
        let dir = std::env::temp_dir().join(format!("m7-ceiling-{}", std::process::id()));
        let path = dir.join("graphics.json");
        let _ = std::fs::remove_dir_all(&dir);
        save_setting(&path, "quality", "auto");
        save_ceiling(&path, Preset::Medium, "Intel HD 630");
        let saved = saved_ceiling(&path);
        assert_eq!(saved, Some((Preset::Medium, "Intel HD 630".to_string())));
        assert_eq!(
            start_under(Preset::Medium, "Intel HD 630", saved.as_ref()),
            (Preset::Low, Some(Preset::Medium))
        );
        assert_eq!(
            start_under(Preset::Low, "Intel HD 630", saved.as_ref()),
            (Preset::Low, Some(Preset::Medium))
        );
        assert_eq!(start_under(Preset::Medium, "another", saved.as_ref()), (Preset::Medium, None));
        let mut g = Graphics {
            persist: false,
            saved_ceiling: saved,
            ..from_args(&[], true, false)
        };
        g.gov.ceiling = Some(Preset::Medium);
        g.choose(Some(Preset::High));
        assert_eq!((g.gov.ceiling, g.saved_ceiling.clone()), (None, None));
        forget_ceiling(&path);
        assert_eq!(saved_ceiling(&path), None);
        assert_eq!(saved_setting(&path, "quality").as_deref(), Some("auto"));
        let _ = std::fs::remove_dir_all(&dir);
    }
}

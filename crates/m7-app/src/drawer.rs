//! Setup drawer: an egui side drawer on the right edge (Tab or the edge handle) where the
//! driver sees and tunes every parameter of the tunables registry, grouped in tabs, plus an
//! Engine / Setups tab, the Controller tab (wheel, pedals, curves) and the Keyboard tab
//! (key bindings, `keymap`). Changes go through the same single apply path as the MCP control
//! channel (`control::apply_changes` -> `Sim::apply_params`).
//!
//! The non-visual part (`DrawerModel`: step/format helpers, pending/debounced rebuild
//! changes, external-change flashes, setup commands) is plain Rust and unit-tested on a
//! headless `Sim`.

use crate::cars::CarKind;
use crate::control::{self, ControlUi, Ctx};
use crate::keymap::{self, Action, KeyMap, Outcome};
use crate::sim::Sim;
use crate::tuning::{self, Group, Tunable};
use crate::wheel::{Func, Source, WheelState};
use crate::{SimRes, UiCapture};
use bevy::prelude::*;
use bevy_egui::{egui, EguiContexts, EguiPrimaryContextPass};
use m7_physics::CarParams;
use serde_json::{json, Value};
use std::path::PathBuf;

/// A rebuild-type change waits this long without further edits before it is applied even
/// if the slider is still held [s].
pub const DEBOUNCE: f64 = 0.4;
/// How long a row flashes after an external (e.g. MCP) change [s].
const FLASH_SECS: f64 = 1.2;
/// How long an error / status line stays [s].
const MSG_SECS: f64 = 6.0;
const WIDTH: f32 = 384.0;
/// Space kept free at the top (FPS line, MCP badge) and bottom (g-g / tyre panel).
const TOP: f32 = 46.0;
const BOTTOM: f32 = 214.0;

pub struct DrawerPlugin;

impl Plugin for DrawerPlugin {
    fn build(&self, app: &mut App) {
        app.add_plugins(bevy_egui::EguiPlugin::default());
        // egui draws through its own overlay camera (spawned with the 3D camera), so the
        // 3D viewport can shrink above the telemetry panel while egui keeps the window.
        app.world_mut()
            .resource_mut::<bevy_egui::EguiGlobalSettings>()
            .auto_create_primary_context = false;
        app.init_resource::<DrawerModel>()
            .add_systems(EguiPrimaryContextPass, drawer_ui);
        // (Native builds only: see `egui_copy`.)
        #[cfg(not(target_arch = "wasm32"))]
        app.add_plugins(crate::egui_copy::EguiCopyPlugin);
    }
}

// ---------------------------------------------------------------------------------------
// Helpers

/// Slider / button step: integers step by 1, otherwise a 1-2-5 step of about 1/200 range.
pub fn step(t: &Tunable) -> f64 {
    if tuning::is_integer(t) {
        return 1.0;
    }
    let x = (t.max - t.min) / 200.0;
    let e = 10f64.powf(x.log10().floor());
    let m = x / e;
    let k = if m < 1.5 {
        1.0
    } else if m < 3.5 {
        2.0
    } else if m < 7.5 {
        5.0
    } else {
        10.0
    };
    k * e
}

/// Decimals needed to show a value at the entry's step.
pub fn decimals(t: &Tunable) -> usize {
    let s = step(t);
    (-(s.log10() + 1e-9).floor()).max(0.0) as usize
}

/// Value with the entry's precision (no unit).
/// Uses up to two more decimals when the value is off the step grid (e.g. 3.136 with a
/// 0.02 step), so the drawer never hides a set value.
pub fn format_value(t: &Tunable, v: f64) -> String {
    let d0 = decimals(t);
    let d = (d0..=d0 + 2)
        .find(|&d| {
            (format!("{:.*}", d, v).parse::<f64>().unwrap_or(v) - v).abs()
                <= 1e-9 * v.abs().max(1.0)
        })
        .unwrap_or(d0 + 2);
    let s = format!("{:.*}", d, v);
    if s.starts_with("-0") && s.trim_start_matches(['-', '0', '.']).is_empty() {
        s[1..].to_string()
    } else {
        s
    }
}

/// Round to the entry's step grid (anchored at 0) and clamp to its range.
#[cfg(test)]
pub fn snap(t: &Tunable, v: f64) -> f64 {
    snap_in(t, v, (t.min, t.max))
}

/// `snap` within a car's range (`tuning::range`).
pub fn snap_in(t: &Tunable, v: f64, range: (f64, f64)) -> f64 {
    let s = step(t);
    let x = (v / s).round() * s;
    // Kill float noise such as 0.30000000000000004.
    let x = format!("{:.*}", decimals(t) + 2, x).parse().unwrap_or(x);
    x.clamp(range.0, range.1)
}

/// One fine step up or down from `v`, snapped (a value between grid points goes to the
/// neighbouring grid point first).
#[cfg(test)]
pub fn nudge(t: &Tunable, v: f64, up: bool) -> f64 {
    nudge_in(t, v, up, (t.min, t.max))
}

/// `nudge` within a car's range.
pub fn nudge_in(t: &Tunable, v: f64, up: bool, range: (f64, f64)) -> f64 {
    let s = step(t);
    let k = v / s;
    let n = if up {
        (k + 1e-6).floor() + 1.0
    } else {
        (k - 1e-6).ceil() - 1.0
    };
    snap_in(t, n * s, range)
}

// ---------------------------------------------------------------------------------------
// Model

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Tab {
    Group(Group),
    Setups,
    Controller,
    Keyboard,
    /// The timed runs' records and the driver's name (`road_board`).
    Records,
}

impl Tab {
    pub fn all() -> Vec<Tab> {
        let mut v: Vec<Tab> = Group::ALL.iter().map(|g| Tab::Group(*g)).collect();
        v.push(Tab::Setups);
        v.push(Tab::Controller);
        v.push(Tab::Keyboard);
        v.push(Tab::Records);
        v
    }

    pub fn key(self) -> &'static str {
        match self {
            Tab::Group(g) => g.key(),
            Tab::Setups => "setups",
            Tab::Controller => "controller",
            Tab::Keyboard => "keyboard",
            Tab::Records => "records",
        }
    }

    pub fn title(self) -> &'static str {
        match self {
            Tab::Group(g) => g.title(),
            Tab::Setups => "Engine & setups",
            Tab::Controller => "Controller",
            Tab::Keyboard => "Keyboard",
            Tab::Records => "Records",
        }
    }

    pub fn from_key(key: &str) -> Option<Tab> {
        Tab::all().into_iter().find(|t| t.key() == key)
    }
}

/// A rebuild-type change held back while the slider is dragged.
#[derive(Clone, Copy, Debug)]
struct Pending {
    idx: usize,
    value: f64,
    last_edit: f64,
}

#[derive(Resource)]
pub struct DrawerModel {
    pub open: bool,
    pub tab: Tab,
    /// Registry index of the row whose description is shown.
    pub selected: Option<usize>,
    pending: Option<Pending>,
    /// (message, until, is_error)
    pub message: Option<(String, f64, bool)>,
    /// Last observed value per registry entry (to spot external changes).
    seen: Vec<f64>,
    pub flash_until: Vec<f64>,
    pub setup_name: String,
    pub setups: Vec<String>,
    setups_loaded: bool,
    pub setups_dir: PathBuf,
    /// The Keyboard tab's key capture.
    pub kb: KeyEdit,
    /// The car the rows were last seen on (`Sim::car_gen`): a new car is not an outside
    /// change, and has its own setups.
    car_gen: u32,
    /// That car (whose setups are listed).
    kind: CarKind,
}

/// The Keyboard tab: a slot waiting for a key, a takeover waiting for its click, the
/// latest message.
#[derive(Default, Debug)]
pub struct KeyEdit {
    /// (action, slot) waiting for a key press.
    pub capture: Option<(Action, usize)>,
    /// (action, slot, key, the action that has the key): bind after a confirming click.
    pub confirm: Option<(Action, usize, keymap::Bind, Action)>,
    /// (text, is_error)
    pub message: Option<(String, bool)>,
    /// The command modifier pressed while a slot waits: the binding is the next key with
    /// it, or the modifier itself when it is let go alone (`capture_keys`).
    pub held_cmd: Option<KeyCode>,
}

impl KeyEdit {
    /// Arm a slot: the next key pressed goes there.
    pub fn start(&mut self, a: Action, slot: usize) {
        self.capture = Some((a, slot));
        self.held_cmd = None;
        self.confirm = None;
        self.message = Some((format!("{}: press a key (Esc cancels)", a.title()), false));
    }

    pub fn cancel(&mut self) {
        self.capture = None;
        self.confirm = None;
        self.message = None;
        self.held_cmd = None;
    }

    /// One frame of keys while a slot waits: the first key pressed, with the command
    /// modifier when it is held (Cmd-R, Ctrl-R); the modifier alone binds itself once it is
    /// let go with no other key. Returns whether `map` changed.
    pub fn capture_keys(&mut self, map: &mut KeyMap, keys: &ButtonInput<KeyCode>) -> bool {
        if self.capture.is_none() {
            return false;
        }
        if let Some(k) = keys
            .get_just_pressed()
            .copied()
            .find(|k| !keymap::is_cmd_key(*k))
        {
            self.held_cmd = None;
            let b = keymap::Bind {
                key: k,
                cmd: keymap::cmd_held(keys),
            };
            return self.key(map, b);
        }
        if let Some(k) = keys
            .get_just_pressed()
            .copied()
            .find(|k| keymap::is_cmd_key(*k))
        {
            self.held_cmd = Some(k);
        } else if let Some(k) = self.held_cmd.filter(|k| keys.just_released(*k)) {
            self.held_cmd = None;
            return self.key(map, keymap::Bind::key(k));
        }
        false
    }

    /// A key pressed while a slot is armed. Esc cancels; a fixed key is refused and the
    /// slot stays armed; a key of another action asks for the confirming click. Returns
    /// whether `map` changed.
    pub fn key(&mut self, map: &mut KeyMap, k: impl Into<keymap::Bind>) -> bool {
        let k = k.into();
        let Some((a, slot)) = self.capture else {
            return false;
        };
        if k.key == KeyCode::Escape {
            self.capture = None;
            self.message = Some(("cancelled".into(), false));
            return false;
        }
        let before = map.clone();
        match map.assign(a, slot, k) {
            Ok(Outcome::Bound) => {
                self.capture = None;
                self.message = Some((Self::bound_note(map, a, k), false));
                *map != before
            }
            Ok(Outcome::Conflict(o)) => {
                self.capture = None;
                self.confirm = Some((a, slot, k, o));
                self.message = Some((
                    format!(
                        "{} is bound to {}: click \"take it\" to move it to {}",
                        keymap::bind_text(k),
                        o.title(),
                        a.title()
                    ),
                    true,
                ));
                false
            }
            Err(r) => {
                // (Fixed or unnamed: the slot waits for another key. The last key of a
                // driving action: nothing to wait for.)
                if matches!(r, keymap::Refusal::LastKey(_)) {
                    self.capture = None;
                }
                self.message = Some((r.message(), true));
                false
            }
        }
    }

    /// The confirming click: the key moves from the other action.
    pub fn take_it(&mut self, map: &mut KeyMap) -> bool {
        let Some((a, slot, k, o)) = self.confirm.take() else {
            return false;
        };
        match map.take_over(a, slot, k) {
            Ok(()) => {
                let note = Self::bound_note(map, a, k);
                let left = if map.count(o) == 0 {
                    format!("; {} has no key now", o.title())
                } else {
                    String::new()
                };
                self.message = Some((format!("{note}{left}"), false));
                true
            }
            Err(r) => {
                self.message = Some((r.message(), true));
                false
            }
        }
    }

    fn bound_note(map: &KeyMap, a: Action, k: keymap::Bind) -> String {
        let mut s = format!("{}: {}", a.title(), map.label(a));
        // (Held driving keys do nothing while replaying anyway.)
        if !k.cmd && keymap::is_replay_key(k.key) && !a.driving() && a != Action::Handbrake {
            s += &format!(
                " ({} works the replay while replaying, not this)",
                keymap::text_label(k.key)
            );
        }
        s
    }
}

impl Default for DrawerModel {
    fn default() -> Self {
        let n = tuning::all().len();
        DrawerModel {
            open: false,
            tab: Tab::Group(Group::TyresRear),
            selected: None,
            pending: None,
            message: None,
            seen: Vec::new(),
            flash_until: vec![f64::NEG_INFINITY; n],
            setup_name: String::new(),
            setups: Vec::new(),
            setups_loaded: false,
            setups_dir: control::default_setups_dir(),
            kb: KeyEdit::default(),
            car_gen: 0,
            kind: CarKind::default(),
        }
    }
}

impl DrawerModel {
    /// Every entry's value on the driven car (another car's own: 0).
    fn current(sim: &Sim) -> Vec<f64> {
        let p = sim.car.params();
        (0..tuning::all().len())
            .map(|i| tuning::value_on(i, sim.kind, p))
            .collect()
    }

    /// Value to show for entry `idx`: the pending value while a rebuild change is held.
    pub fn shown(&self, sim: &Sim, idx: usize) -> f64 {
        match self.pending {
            Some(p) if p.idx == idx => p.value,
            _ => (tuning::all()[idx].get)(sim.car.params()),
        }
    }

    #[cfg(test)]
    pub fn has_pending(&self) -> bool {
        self.pending.is_some()
    }

    fn set_message(&mut self, msg: String, now: f64, error: bool) {
        self.message = Some((msg, now + MSG_SECS, error));
    }

    /// Apply one value now through the shared path. On error the value stays and the
    /// error is shown.
    pub fn commit(&mut self, sim: &mut Sim, idx: usize, value: f64, now: f64) -> bool {
        let t = &tuning::all()[idx];
        let cur = (t.get)(sim.car.params());
        if (cur - value).abs() <= 1e-12 * cur.abs().max(1.0) {
            return true;
        }
        let r = control::apply_changes(sim, &[(t.name, value)]);
        // Our own change: do not flash it.
        self.seen = Self::current(sim);
        match r {
            Ok(_) => {
                if self.message.as_ref().is_some_and(|m| m.2) {
                    self.message = None;
                }
                true
            }
            Err(e) => {
                self.set_message(e, now, true);
                false
            }
        }
    }

    /// A value edit from the UI. Per-step parameters apply at once; rebuild-type ones are
    /// held while `dragging` and applied on release or after `DEBOUNCE` without edits.
    pub fn edit(&mut self, sim: &mut Sim, idx: usize, value: f64, dragging: bool, now: f64) {
        let t = &tuning::all()[idx];
        self.selected = Some(idx);
        if let Some(p) = self.pending {
            if p.idx != idx {
                self.flush(sim, now);
            }
        }
        if t.rebuild && dragging {
            self.pending = Some(Pending {
                idx,
                value,
                last_edit: now,
            });
        } else {
            self.pending = None;
            self.commit(sim, idx, value, now);
        }
    }

    /// Apply the held rebuild change now (slider released).
    pub fn flush(&mut self, sim: &mut Sim, now: f64) {
        if let Some(p) = self.pending.take() {
            self.commit(sim, p.idx, p.value, now);
        }
    }

    /// Once per frame: apply a held change when the pointer is up or it has rested for
    /// `DEBOUNCE`; flash rows changed from outside (MCP, E key, reset).
    pub fn update(&mut self, sim: &mut Sim, now: f64, pointer_down: bool) {
        if self.car_gen != sim.car_gen {
            // Another car: nothing held over, its own rows and setups.
            self.car_gen = sim.car_gen;
            self.kind = sim.kind;
            self.pending = None;
            self.seen = Self::current(sim);
            self.setups_loaded = false;
            if let Tab::Group(g) = self.tab {
                if !tuning::for_car(sim.kind, sim.car.params()).any(|(_, t)| t.group == g) {
                    self.tab = Tab::Setups;
                }
            }
        }
        if let Some(p) = self.pending {
            if !pointer_down || now - p.last_edit >= DEBOUNCE {
                self.flush(sim, now);
            }
        }
        let cur = Self::current(sim);
        if self.seen.len() == cur.len() {
            for (i, (a, b)) in self.seen.iter().zip(&cur).enumerate() {
                if (a - b).abs() > 1e-12 * b.abs().max(1.0) {
                    self.flash_until[i] = now + FLASH_SECS;
                    if self.open {
                        info!(
                            "drawer: {} changed outside the drawer: {} -> {}",
                            tuning::all()[i].name,
                            a,
                            b
                        );
                    }
                }
            }
        }
        self.seen = cur;
    }

    /// Run a control-channel command (engine, setups) on the simulation.
    pub fn command(
        &mut self,
        sim: &mut Sim,
        req: Value,
        now: f64,
        toasts: &mut Vec<String>,
    ) -> Value {
        self.pending = None;
        let mut ctx = Ctx {
            sim,
            setups_dir: &self.setups_dir,
            toasts,
        };
        let r = control::handle(&mut ctx, &req);
        // Changes made here are ours: do not flash every row after a load / reset.
        self.seen = Self::current(sim);
        if r["ok"] == false {
            self.set_message(
                r["error"].as_str().unwrap_or("error").to_string(),
                now,
                true,
            );
        }
        r
    }

    /// The car's saved setups plus its built-in ones (a user file of the same name wins).
    pub fn refresh_setups(&mut self) {
        self.setups = control::setup_names_for(&self.setups_dir, self.kind);
        self.setups_loaded = true;
    }

    /// Switch to car `kind` (the drawer's car row), the same as the next-car key: the new
    /// car stands where the old one was; the choice is saved unless `persist` is off (tool
    /// runs).
    pub fn choose_car(&mut self, sim: &mut Sim, kind: CarKind, persist: bool, now: f64) {
        if sim.kind == kind {
            return;
        }
        let saved = crate::input::choose_car(sim, kind, persist);
        self.update(sim, now, false);
        if let Err(e) = saved {
            self.set_message(e, now, true);
        }
    }
}

// ---------------------------------------------------------------------------------------
// Look

pub(crate) const ACCENT: egui::Color32 = egui::Color32::from_rgb(255, 140, 13);
pub(crate) const YELLOW: egui::Color32 = egui::Color32::from_rgb(255, 217, 51);
pub(crate) const TEXT: egui::Color32 = egui::Color32::from_rgb(242, 242, 247);
pub(crate) const DIM: egui::Color32 = egui::Color32::from_rgb(178, 184, 204);
const REBUILD: egui::Color32 = egui::Color32::from_rgb(110, 170, 255);
const ERROR: egui::Color32 = egui::Color32::from_rgb(255, 90, 70);
pub(crate) const PANEL: egui::Color32 = egui::Color32::from_rgba_premultiplied(12, 14, 23, 242);
pub(crate) const WIDGET: egui::Color32 = egui::Color32::from_rgb(56, 60, 82);

fn setup_style(ctx: &egui::Context) {
    // The HUD's font (Bevy's default Fira Mono) first, egui's fonts as fallback for symbols.
    let mut fonts = egui::FontDefinitions::default();
    fonts.font_data.insert(
        "fira".into(),
        std::sync::Arc::new(egui::FontData::from_static(bevy::text::DEFAULT_FONT_DATA)),
    );
    for fam in [egui::FontFamily::Proportional, egui::FontFamily::Monospace] {
        fonts
            .families
            .entry(fam)
            .or_default()
            .insert(0, "fira".into());
    }
    ctx.set_fonts(fonts);

    let mut style = (*ctx.global_style()).clone();
    style.visuals = egui::Visuals::dark();
    let v = &mut style.visuals;
    v.override_text_color = Some(TEXT);
    v.window_fill = PANEL;
    v.panel_fill = PANEL;
    v.selection.bg_fill = ACCENT.gamma_multiply(0.8);
    v.selection.stroke = egui::Stroke::new(1.0, ACCENT);
    v.widgets.inactive.bg_fill = WIDGET;
    v.widgets.inactive.weak_bg_fill = WIDGET;
    v.widgets.hovered.weak_bg_fill = egui::Color32::from_rgb(78, 84, 110);
    v.widgets.active.weak_bg_fill = egui::Color32::from_rgb(80, 66, 40);
    v.slider_trailing_fill = true;
    style.spacing.item_spacing = egui::vec2(6.0, 3.0);
    style.spacing.button_padding = egui::vec2(6.0, 1.0);
    style.spacing.interact_size.y = 18.0;
    for (ts, size) in [
        (egui::TextStyle::Body, 13.0),
        (egui::TextStyle::Button, 13.0),
        (egui::TextStyle::Monospace, 13.0),
        (egui::TextStyle::Small, 11.0),
        (egui::TextStyle::Heading, 16.0),
    ] {
        style
            .text_styles
            .insert(ts, egui::FontId::new(size, egui::FontFamily::Proportional));
    }
    ctx.set_global_style(style);
}

// ---------------------------------------------------------------------------------------
// UI system

#[allow(clippy::too_many_arguments)]
pub(crate) fn drawer_ui(
    mut contexts: EguiContexts,
    tele: Res<crate::telemetry::Rewind>,
    mut model: ResMut<DrawerModel>,
    mut sim: ResMut<SimRes>,
    mut cui: ResMut<ControlUi>,
    mut cap: ResMut<UiCapture>,
    keys: Res<ButtonInput<KeyCode>>,
    time: Res<Time>,
    mut wheel: ResMut<WheelState>,
    mut ffb: ResMut<crate::ffb::FfbRes>,
    mut gfx: ResMut<crate::quality::Graphics>,
    mut cam: ResMut<crate::camera::CamState>,
    // Read-only inputs go in as one group: a system takes at most 16 inputs.
    (flags, choice, touch): (
        Res<crate::UiFlags>,
        Res<crate::cars::CarChoice>,
        Res<crate::touch_view::TouchMode>,
    ),
    (mut sky_clock, place): (
        Option<ResMut<crate::sky_clock::SkyClock>>,
        Option<Res<crate::sky::Place>>,
    ),
    mut runs: Option<ResMut<crate::course_run::Runs>>,
    mut styled: Local<bool>,
) -> Result {
    let ctx = contexts.ctx_mut()?.clone();
    if !*styled {
        setup_style(&ctx);
        *styled = true;
    }
    let now = time.elapsed_secs_f64();
    // On the touch layer the drawer stays shut (no Tab, F2 or edge handle): the touch menu
    // has the car and scene choices, and the drawer's rows are not made for fingers.
    if touch.enabled {
        model.open = false;
    }
    // The Keyboard tab waiting for a key: the next key pressed is the one (fixed keys are
    // refused there, Esc cancels), and no game key acts on it (`UiCapture`).
    if model.kb.capture.is_some() && (!model.open || model.tab != Tab::Keyboard) {
        model.kb.cancel();
    }
    let capturing = model.kb.capture.is_some();
    if capturing && !flags.frozen && model.kb.capture_keys(&mut wheel.keys, &keys) {
        wheel.mark_dirty(now);
    }
    // (Note mode has the keys.)
    let hotkeys = !ctx.egui_wants_keyboard_input() && !flags.frozen && !capturing && !touch.enabled;
    if keys.just_pressed(KeyCode::Tab) && hotkeys {
        model.open = !model.open;
    }
    if keys.just_pressed(KeyCode::F2) && hotkeys {
        if model.open && model.tab == Tab::Controller {
            model.open = false;
        } else {
            model.open = true;
            model.tab = Tab::Controller;
        }
    }
    let pointer_down = ctx.input(|i| i.pointer.primary_down());
    model.update(&mut sim.0, now, pointer_down);
    if model.message.as_ref().is_some_and(|m| m.1 < now) {
        model.message = None;
    }

    let screen = ctx.content_rect();
    let mut toasts = Vec::new();
    if model.open {
        // Above the HUD's bottom row, which sits above the telemetry panel when it is open.
        let height = if tele.panel_h > 0.0 {
            (screen.height() - TOP - BOTTOM - tele.panel_h).max(150.0)
        } else {
            (screen.height() - TOP - BOTTOM).max(260.0)
        };
        let width = WIDTH.min(screen.width() - 16.0);
        egui::Area::new(egui::Id::new("setup_drawer"))
            .anchor(egui::Align2::RIGHT_TOP, [-8.0, TOP])
            .order(egui::Order::Foreground)
            .show(&ctx, |ui| {
                egui::Frame::new()
                    .fill(PANEL)
                    .corner_radius(10.0)
                    .inner_margin(egui::Margin::same(10))
                    .show(ui, |ui| {
                        ui.set_width(width - 20.0);
                        ui.set_max_width(width - 20.0);
                        ui.set_height(height - 20.0);
                        drawer_contents(
                            ui,
                            &mut model,
                            &mut sim.0,
                            &mut wheel,
                            &mut ffb,
                            &mut gfx,
                            sky_clock.as_deref_mut().zip(place.as_deref()),
                            &mut cam,
                            choice.persist,
                            now,
                            &mut toasts,
                            runs.as_deref_mut(),
                            {
                                let c = &mut *cui;
                                (&c.urls[..], c.code.is_some(), &mut c.card)
                            },
                        );
                    });
            });
    } else if !touch.enabled {
        // Edge handle.
        egui::Area::new(egui::Id::new("setup_handle"))
            .anchor(egui::Align2::RIGHT_CENTER, [0.0, -60.0])
            .order(egui::Order::Foreground)
            .show(&ctx, |ui| {
                egui::Frame::new()
                    .fill(PANEL)
                    .corner_radius(egui::CornerRadius {
                        nw: 8,
                        sw: 8,
                        ne: 0,
                        se: 0,
                    })
                    .inner_margin(egui::Margin::symmetric(4, 8))
                    .show(ui, |ui| {
                        let b = ui.add(
                            egui::Button::new(
                                egui::RichText::new("<\nS\nE\nT\nU\nP")
                                    .color(YELLOW)
                                    .size(12.0),
                            )
                            .frame(false),
                        );
                        if b.on_hover_text("Setup drawer (Tab)").clicked() {
                            model.open = true;
                        }
                    });
            });
    }
    for t in toasts {
        cui.toasts.push((t, now + 4.0));
    }
    // Buttons and sliders keep keyboard focus after a click; drop it so Space (handbrake)
    // and Enter do not press them again. Text fields keep focus while typing.
    if !ctx.egui_wants_keyboard_input() {
        if let Some(id) = ctx.memory(|m| m.focused()) {
            ctx.memory_mut(|m| m.surrender_focus(id));
        }
    }
    cap.pointer = ctx.is_pointer_over_egui() || ctx.egui_is_using_pointer();
    cap.keyboard = ctx.egui_wants_keyboard_input() || model.kb.capture.is_some();
    Ok(())
}

fn drawer_contents(
    ui: &mut egui::Ui,
    model: &mut DrawerModel,
    sim: &mut Sim,
    wheel: &mut WheelState,
    ffb: &mut crate::ffb::FfbRes,
    gfx: &mut crate::quality::Graphics,
    sky: Option<(&mut crate::sky_clock::SkyClock, &crate::sky::Place)>,
    cam: &mut crate::camera::CamState,
    persist_car: bool,
    now: f64,
    toasts: &mut Vec<String>,
    runs: Option<&mut crate::course_run::Runs>,
    tuning: (&[String], bool, &mut bool),
) {
    let def = control::defaults(sim.kind, sim.car.params());
    // Header.
    ui.horizontal(|ui| {
        ui.label(
            egui::RichText::new("SETUP")
                .heading()
                .color(YELLOW)
                .strong(),
        );
        let changed = tuning::for_car(sim.kind, sim.car.params())
            .filter(|(_, t)| control::differs(t, sim.car.params(), def.of(t)))
            .count();
        ui.label(
            egui::RichText::new(format!(
                "{}  |  {}  |  {} changed",
                sim.kind.label(),
                sim.car.params().engine.name,
                changed
            ))
            .color(DIM)
            .small(),
        );
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            if ui.button("close (Tab)").clicked() {
                model.open = false;
                model.kb.cancel();
            }
        });
    });
    // Tabs.
    ui.horizontal_wrapped(|ui| {
        ui.spacing_mut().item_spacing = egui::vec2(4.0, 4.0);
        for tab in Tab::all() {
            // (A tab with nothing this car has is left out: the hatchback 4x4's open
            // differentials have no settings.)
            if let Tab::Group(g) = tab {
                if !tuning::for_car(sim.kind, sim.car.params()).any(|(_, t)| t.group == g) {
                    continue;
                }
            }
            let changed = match tab {
                Tab::Group(g) => tuning::for_car(sim.kind, sim.car.params()).any(|(_, t)| {
                    t.group == g && control::differs(t, sim.car.params(), def.of(t))
                }),
                Tab::Setups | Tab::Controller | Tab::Records => false,
                Tab::Keyboard => !wheel.keys.is_default(),
            };
            let mut text = egui::RichText::new(tab.title()).size(12.0);
            if changed {
                text = text.color(YELLOW);
            }
            if ui.selectable_label(model.tab == tab, text).clicked() {
                model.tab = tab;
                model.selected = None;
                model.kb.cancel();
                if tab == Tab::Setups {
                    model.refresh_setups();
                }
            }
        }
    });
    ui.separator();

    // Footer first (bottom-up) so the scroll area gets the rest.
    let footer_h = 52.0;
    let body_h = (ui.available_height() - footer_h).max(80.0);
    match model.tab {
        Tab::Group(g) => {
            egui::ScrollArea::vertical()
                .id_salt(g.key())
                .max_height(body_h)
                .auto_shrink([false, false])
                .show(ui, |ui| {
                    for (idx, t) in tuning::for_car(sim.kind, &sim.car.params().clone()) {
                        if t.group == g {
                            row(ui, model, sim, idx, t, def.of(t), now);
                        }
                    }
                });
        }
        Tab::Setups => {
            egui::ScrollArea::vertical()
                .id_salt("setups")
                .max_height(body_h)
                .auto_shrink([false, false])
                .show(ui, |ui| {
                    tuning_page_row(ui, tuning);
                    car_row(ui, model, sim, persist_car, now);
                    ui.add_space(6.0);
                    graphics_row(ui, gfx);
                    ui.add_space(6.0);
                    // (only with the real sky: `Place` exists where `sky.rs` runs)
                    if let Some((clock, place)) = sky {
                        sky_row(ui, clock, place);
                        ui.add_space(6.0);
                    }
                    reverse_view_row(ui, cam);
                    ui.add_space(6.0);
                    setups_tab(ui, model, sim, now, toasts);
                });
        }
        Tab::Controller => {
            egui::ScrollArea::vertical()
                .id_salt("controller")
                .max_height(body_h)
                .auto_shrink([false, false])
                .show(ui, |ui| {
                    controller_tab(ui, wheel, ffb, sim, now);
                });
        }
        Tab::Keyboard => {
            egui::ScrollArea::vertical()
                .id_salt("keyboard")
                .max_height(body_h)
                .auto_shrink([false, false])
                .show(ui, |ui| {
                    keyboard_tab(ui, &mut model.kb, wheel, now);
                });
        }
        Tab::Records => {
            egui::ScrollArea::vertical()
                .id_salt("records")
                .max_height(body_h)
                .auto_shrink([false, false])
                .show(ui, |ui| match runs {
                    Some(runs) => crate::road_board::records_tab(ui, runs, sim, toasts),
                    None => {
                        ui.label(egui::RichText::new("No timed runs in this mode.").color(DIM));
                    }
                });
        }
    }
    ui.separator();
    // Description of the hovered / selected row, or the latest message.
    let desc = if model.tab == Tab::Keyboard {
        match &model.kb.message {
            Some((m, err)) => egui::RichText::new(m).color(if *err { ERROR } else { YELLOW }),
            None => egui::RichText::new(format!(
                "Click a key slot, then press the key; x removes the last key of a row. Keys go by their place on the keyboard (US letters shown). Saved in {}.",
                wheel.path.display()
            ))
            .color(DIM),
        }
    } else if model.tab == Tab::Controller {
        match (&wheel.capture, &wheel.message) {
            (Some(c), _) => egui::RichText::new(format!("{}: {}", c.func.title(), c.func.prompt())).color(YELLOW),
            (None, Some((m, err))) => egui::RichText::new(m).color(if *err { ERROR } else { YELLOW }),
            (None, None) => egui::RichText::new(format!(
                "\"bind\" then move the control: the input that moves most is taken, with its rest and full positions. Saved per device in {}.",
                wheel.path.display()
            ))
            .color(DIM),
        }
    } else {
        match &model.message {
        Some((m, _, err)) => egui::RichText::new(m).color(if *err { ERROR } else { YELLOW }),
        None => match model.selected {
            Some(i) => {
                let t = &tuning::all()[i];
                let extra = if t.rebuild { " Rebuilds the car model (brief hitch); applied on slider release." } else { "" };
                egui::RichText::new(format!("{}: {}{extra}", t.name, t.desc)).color(DIM)
            }
            None => egui::RichText::new("Hover a row for its description. Yellow = changed from default, blue tag = rebuilds the car model.").color(DIM),
        },
        }
    };
    ui.add(egui::Label::new(desc.size(11.5)).wrap());
}

fn row(
    ui: &mut egui::Ui,
    model: &mut DrawerModel,
    sim: &mut Sim,
    idx: usize,
    t: &'static Tunable,
    defaults: &CarParams,
    now: f64,
) {
    let def = (t.get)(defaults);
    let range = tuning::range(t, sim.kind);
    let mut v = model.shown(sim, idx);
    let changed = (v - def).abs() > 1e-9 * def.abs().max(1.0);
    let flash = ((model.flash_until[idx] - now) / FLASH_SECS).clamp(0.0, 1.0) as f32;
    let fill = if flash > 0.0 {
        ACCENT.gamma_multiply(0.45 * flash)
    } else {
        egui::Color32::TRANSPARENT
    };
    let pending = model.pending.is_some_and(|p| p.idx == idx);
    let resp = egui::Frame::new().fill(fill).corner_radius(4.0).inner_margin(egui::Margin::symmetric(4, 2)).show(ui, |ui| {
        ui.horizontal(|ui| {
            let mut label = egui::RichText::new(t.label);
            if changed {
                label = label.color(YELLOW);
            }
            ui.label(label).on_hover_text(t.desc);
            if t.rebuild {
                ui.label(egui::RichText::new("rebuild").size(10.0).color(REBUILD))
                    .on_hover_text("Changing this rebuilds the car model (about 100 ms hitch); a slider drag is applied on release.");
            }
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                let unit = if t.unit == "-" { "" } else { t.unit };
                let mut txt = egui::RichText::new(format!("{} {}", format_value(t, v), unit)).monospace();
                txt = if pending { txt.color(REBUILD) } else if changed { txt.color(YELLOW) } else { txt };
                ui.label(txt).on_hover_text(format!("default {} {}, range {} .. {}", format_value(t, def), unit, format_value(t, range.0), format_value(t, range.1)));
            });
        });
        ui.horizontal(|ui| {
            let btn = egui::vec2(20.0, 18.0);
            let reset_w = 22.0;
            let slider_w = ui.available_width() - 2.0 * btn.x - reset_w - 3.0 * ui.spacing().item_spacing.x;
            if ui.add_sized(btn, egui::Button::new("-").fill(WIDGET)).on_hover_text("fine step down").clicked() {
                model.edit(sim, idx, nudge_in(t, v, false, range), false, now);
            }
            ui.spacing_mut().slider_width = slider_w.max(60.0);
            let s = ui.add(egui::Slider::new(&mut v, range.0..=range.1).show_value(false));
            if s.changed() {
                model.edit(sim, idx, snap_in(t, v, range), s.dragged() || s.is_pointer_button_down_on(), now);
            }
            if s.drag_stopped() {
                model.flush(sim, now);
            }
            if ui.add_sized(btn, egui::Button::new("+").fill(WIDGET)).on_hover_text("fine step up").clicked() {
                model.edit(sim, idx, nudge_in(t, v, true, range), false, now);
            }
            let r = ui.add_enabled(changed, egui::Button::new("R").min_size(egui::vec2(reset_w, 18.0)));
            if r.on_hover_text(format!("reset to default ({} {})", format_value(t, def), t.unit)).clicked() {
                model.edit(sim, idx, def, false, now);
            }
        });
    });
    if resp.response.hovered() || ui.rect_contains_pointer(resp.response.rect) {
        model.selected = Some(idx);
    }
}

/// Where setups, controller bindings and the last drive's telemetry are stored, with a
/// button that opens the setups folder in the file manager.
fn files_location(ui: &mut egui::Ui, model: &mut DrawerModel, kind: CarKind, now: f64) {
    let dir = control::car_setups_dir(&model.setups_dir, kind);
    ui.label(egui::RichText::new("Files").color(DIM));
    ui.label(egui::RichText::new(format!("setups ({}): {}", kind.label(), dir.display())).small());
    ui.label(
        egui::RichText::new(format!(
            "controller and key bindings: {}",
            crate::paths::controls_file().display()
        ))
        .small(),
    );
    ui.label(
        egui::RichText::new(format!(
            "last drive: {}",
            crate::paths::telemetry_file().display()
        ))
        .small(),
    );
    // (The web build keeps them in browser storage: no folder to open. iOS has no opener:
    // the Files app shows the folder.)
    if !cfg!(any(target_arch = "wasm32", target_os = "ios"))
        && ui.small_button("Open setups folder").clicked()
    {
        let _ = std::fs::create_dir_all(&dir);
        let opener = if cfg!(target_os = "macos") {
            "open"
        } else if cfg!(windows) {
            "explorer"
        } else {
            "xdg-open"
        };
        if let Err(e) = std::process::Command::new(opener).arg(&dir).spawn() {
            model.set_message(format!("cannot open {}: {e}", dir.display()), now, true);
        }
    }
}

/// The car: one button per car; choosing one puts it where the old one stands (as the
/// next-car key does) and saves the choice (`car.json`). The hatchback 4x4's lever is shown under it.
fn car_row(ui: &mut egui::Ui, model: &mut DrawerModel, sim: &mut Sim, persist: bool, now: f64) {
    ui.label(egui::RichText::new("Car").color(DIM));
    ui.horizontal(|ui| {
        for k in CarKind::ALL {
            if ui
                .selectable_label(sim.kind == k, k.label())
                .on_hover_text("drive this car (where this one stands; saved for the next run)")
                .clicked()
            {
                model.choose_car(sim, k, persist, now);
            }
        }
    });
    if sim.kind.has_transfer() {
        ui.horizontal(|ui| {
            ui.label(egui::RichText::new("4x4 lever").size(12.0));
            let on = sim.car.transfer_engaged();
            if ui.selectable_label(!on, "out (front drive)").clicked() && on {
                sim.toggle_transfer();
            }
            if ui.selectable_label(on, "in (four-wheel drive)").clicked() && !on {
                sim.toggle_transfer();
            }
        });
    }
    // The car's own options (`cars::CarDef::options`: the city car's gear changes, tyres,
    // paint and sunroof; the cup hatchback's tyres, engine and livery), one row each.
    // Saved with the car chosen.
    let mut changed = false;
    for (i, o) in sim.kind.def().options.iter().enumerate() {
        let row = |ui: &mut egui::Ui| {
            ui.label(egui::RichText::new(o.label).size(12.0));
            let cur = crate::cars::options::current(sim, i);
            for (j, (label, hover)) in crate::cars::options::choices(sim, i)
                .into_iter()
                .enumerate()
            {
                let r = ui.selectable_label(cur == Some(j), label);
                let r = match hover {
                    Some(h) => r.on_hover_text(h),
                    None => r,
                };
                if r.clicked() && cur != Some(j) {
                    match crate::cars::options::choose(sim, i, j) {
                        Ok(save) => changed |= save,
                        Err(e) => model.set_message(e, now, true),
                    }
                }
            }
        };
        if o.wrap {
            ui.horizontal_wrapped(row);
        } else {
            ui.horizontal(row);
        }
    }
    if changed && persist {
        if let Err(e) = crate::cars::options::save_now(sim.kind, sim) {
            model.set_message(e, now, true);
        }
    }
}

/// Graphics quality: auto or a fixed preset (see `quality`).
/// The time-of-day row's line: the shown and the real time, and the shown day's sunrise
/// and sunset at the scene (Rome time).
pub fn sky_text(shown: f64, real: f64, place: &crate::sky::Place) -> String {
    use crate::solar::{local_hm, rise_set};
    let hm = |t: f64| {
        let (_, h, m) = local_hm(t);
        format!("{h:02}:{m:02}")
    };
    // (The shown Rome day's UTC midnight: sunrise and sunset in Italy fall inside that UTC
    // day.)
    let (day, ..) = local_hm(shown);
    let (rise, set) = rise_set(day as f64 * 86_400.0, place.lat, place.lon);
    // (sunrise and sunset to the nearest minute, as the almanacs give them)
    let or_none = |t: Option<f64>| t.map(|t| hm(t + 30.0)).unwrap_or_else(|| "none".into());
    format!(
        "shown {} (real {}) · sunrise {} · sunset {}",
        hm(shown),
        hm(real),
        or_none(rise),
        or_none(set)
    )
}

/// A time shift for people: `+2:00 h`.
pub fn shift_label(min: i32) -> String {
    let sign = match min.signum() {
        1 => "+",
        -1 => "-",
        _ => "",
    };
    format!("{sign}{}:{:02} h", min.abs() / 60, min.abs() % 60)
}

/// The drawer's time-of-day row: the time shift (saved), back to now, and when the sun
/// rises and sets on the shown day.
fn sky_row(ui: &mut egui::Ui, clock: &mut crate::sky_clock::SkyClock, place: &crate::sky::Place) {
    use crate::sky_clock::{now_unix, MAX_SHIFT_MIN, SHIFT_STEP_MIN};
    ui.label(egui::RichText::new("Time of day").color(DIM));
    ui.horizontal(|ui| {
        let mut h = f64::from(clock.shift_min) / 60.0;
        let max = f64::from(MAX_SHIFT_MIN) / 60.0;
        let s = ui
            .add(
                egui::Slider::new(&mut h, -max..=max)
                    .step_by(f64::from(SHIFT_STEP_MIN) / 60.0)
                    .show_value(false),
            )
            .on_hover_text("moves the sky's time away from the clock (saved)");
        if s.changed() {
            clock.set_shift((h * 60.0).round() as i32);
        }
        ui.label(shift_label(clock.shift_min));
        if ui.button("now").clicked() {
            clock.set_shift(0);
        }
    });
    if clock.fixed.is_some() {
        ui.label(egui::RichText::new("fixed for this run (--time)").color(DIM));
    }
    let real = now_unix();
    ui.label(egui::RichText::new(sky_text(clock.shown(real), real, place)).color(DIM));
}

fn graphics_row(ui: &mut egui::Ui, gfx: &mut crate::quality::Graphics) {
    use crate::quality::Preset;
    ui.label(egui::RichText::new("Graphics quality").color(DIM));
    ui.horizontal(|ui| {
        let auto = gfx.auto;
        if ui
            .selectable_label(auto, format!("auto ({})", gfx.preset.name()))
            .on_hover_text(
                "picked from the graphics adapter, lowered when the frame rate stays under 55 fps",
            )
            .clicked()
            && !auto
        {
            gfx.choose(None);
        }
        for p in Preset::ALL {
            if ui
                .selectable_label(!auto && gfx.preset == p, p.name())
                .clicked()
                && (auto || gfx.preset != p)
            {
                gfx.choose(Some(p));
            }
        }
    });
}

/// What the chase camera does while reversing (see `camera::ReverseView`).
fn reverse_view_row(ui: &mut egui::Ui, cam: &mut crate::camera::CamState) {
    use crate::camera::ReverseView;
    ui.label(egui::RichText::new("Reverse view").color(DIM));
    ui.horizontal(|ui| {
        for r in ReverseView::ALL {
            let hint = match r {
                ReverseView::Turn => {
                    "the chase camera swings round to look the way the car reverses"
                }
                ReverseView::Overhead => "the chase camera rises above the car while reversing",
                ReverseView::Off => "the chase camera stays behind the car",
            };
            if ui
                .selectable_label(cam.reverse_view == r, r.label())
                .on_hover_text(hint)
                .clicked()
                && cam.reverse_view != r
            {
                cam.choose_reverse(r);
            }
        }
    });
}

/// With the control channel open: the tuning page's addresses, key included, to type on a
/// phone or tablet (`control_web`), labelled, each selectable and with a copy button
/// (`qr::address_rows`). "show QR code"
/// brings back the card with the last one as a QR code (`qr::card_ui`), or the row says
/// that no code could be made.
fn tuning_page_row(ui: &mut egui::Ui, (urls, has_code, card): (&[String], bool, &mut bool)) {
    if urls.is_empty() {
        return;
    }
    ui.horizontal(|ui| {
        ui.label(egui::RichText::new("Tuning page (open in a browser)").color(DIM));
        if !has_code {
            ui.label(egui::RichText::new("(no QR code could be made)").color(DIM));
        } else if !*card && ui.small_button("show QR code").clicked() {
            *card = true;
        }
    });
    // ("in the code": the card's code, when there is one.)
    crate::qr::address_rows(ui, urls, has_code);
    ui.add_space(6.0);
}

fn setups_tab(
    ui: &mut egui::Ui,
    model: &mut DrawerModel,
    sim: &mut Sim,
    now: f64,
    toasts: &mut Vec<String>,
) {
    let kind = sim.kind;
    if !model.setups_loaded || model.kind != kind {
        model.kind = kind;
        model.refresh_setups();
    }
    ui.label(egui::RichText::new("Engine").color(DIM));
    ui.horizontal(|ui| {
        let cur = control::engine_code(&sim.car.params().engine);
        for &(code, text) in kind.engines() {
            if !kind.engine_swap() {
                // One engine: shown, nothing to choose.
                ui.label(egui::RichText::new(text).size(13.0));
                continue;
            }
            if ui.selectable_label(cur == code, text).clicked() && cur != code {
                model.command(
                    sim,
                    json!({"cmd": "set_engine", "engine": code}),
                    now,
                    toasts,
                );
            }
        }
    });
    ui.add_space(6.0);
    if ui
        .button("Reset whole setup to default (keeps engine)")
        .clicked()
    {
        model.command(sim, json!({"cmd": "reset_setup"}), now, toasts);
    }
    ui.add_space(6.0);
    ui.label(egui::RichText::new("Save current setup").color(DIM));
    ui.horizontal(|ui| {
        let te = ui.add(
            egui::TextEdit::singleline(&mut model.setup_name)
                .hint_text("name: a-z 0-9 _ -")
                .desired_width(220.0),
        );
        let enter = te.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
        if ui.button("Save").clicked() || enter {
            let name = model.setup_name.trim().to_string();
            let r = model.command(sim, json!({"cmd": "save_setup", "name": name}), now, toasts);
            if r["ok"] == true {
                model.set_message(
                    format!("saved {}", r["path"].as_str().unwrap_or("")),
                    now,
                    false,
                );
                model.refresh_setups();
            }
        }
    });
    ui.add_space(6.0);
    ui.horizontal(|ui| {
        ui.label(
            egui::RichText::new(format!("Setups ({}, {})", kind.label(), model.setups.len()))
                .color(DIM),
        );
        if ui.small_button("refresh").clicked() {
            model.refresh_setups();
        }
    });
    if model.setups.is_empty() {
        ui.label(egui::RichText::new("none yet").color(DIM).small());
    }
    for name in model.setups.clone() {
        ui.horizontal(|ui| {
            if ui.small_button("Load").clicked() {
                let r = model.command(sim, json!({"cmd": "load_setup", "name": name}), now, toasts);
                if r["ok"] == true {
                    model.set_message(format!("loaded {name}"), now, false);
                }
            }
            ui.label(name.as_str());
            if control::is_builtin_only_for(&model.setups_dir, kind, &name) {
                ui.label(egui::RichText::new("built-in").color(DIM).small());
            }
        });
    }
    ui.add_space(6.0);
    files_location(ui, model, kind, now);
    ui.add_space(6.0);
    ui.label(egui::RichText::new("Changed from default").color(DIM));
    let def = control::defaults(kind, sim.car.params());
    let mut any = false;
    for (idx, t) in tuning::for_car(sim.kind, &sim.car.params().clone()) {
        if !control::differs(t, sim.car.params(), def.of(t)) {
            continue;
        }
        any = true;
        ui.horizontal(|ui| {
            if ui
                .small_button("R")
                .on_hover_text("reset to default")
                .clicked()
            {
                model.edit(sim, idx, (t.get)(def.of(t)), false, now);
            }
            // Name on the first line, values on the second: a long name and its values
            // do not fit on one line of the drawer's width.
            let unit = if t.unit == "-" { "" } else { t.unit };
            ui.vertical(|ui| {
                ui.spacing_mut().item_spacing.y = 0.0;
                ui.add(
                    egui::Label::new(
                        egui::RichText::new(format!("{} / {}", t.group.title(), t.label))
                            .size(12.0),
                    )
                    .truncate(),
                );
                ui.label(
                    egui::RichText::new(format!(
                        "{} -> {} {unit}",
                        format_value(t, (t.get)(def.of(t))),
                        format_value(t, (t.get)(sim.car.params()))
                    ))
                    .monospace()
                    .size(12.0)
                    .color(YELLOW),
                );
            });
        });
        ui.add_space(2.0);
    }
    if !any {
        ui.label(
            egui::RichText::new("nothing: default setup")
                .color(DIM)
                .small(),
        );
    }
}

fn controller_tab(
    ui: &mut egui::Ui,
    w: &mut WheelState,
    ffb: &mut crate::ffb::FfbRes,
    sim: &Sim,
    now: f64,
) {
    let small = |t: String| egui::RichText::new(t).size(12.0);
    ui.label(egui::RichText::new("Devices").color(DIM));
    if w.devices.is_empty() {
        ui.label(small("none detected: plug the wheel in (Linux: see README for permissions), or run with --pad-debug".into()).color(DIM));
    }
    for d in w.devices.clone() {
        let bound = w.profile(&d.name).is_some();
        let guessed = w.profiles.get(&d.name).is_some_and(|p| p.guessed);
        let state = if !d.connected {
            " (disconnected)"
        } else if guessed {
            " [built-in guess]"
        } else if bound {
            " [bound]"
        } else {
            " [gamepad]"
        };
        let mut t = small(format!("{}{state}", d.name));
        if bound && d.connected {
            t = t.color(YELLOW);
        }
        if ui
            .selectable_label(w.ui_device == Some(d.entity), t)
            .clicked()
        {
            w.ui_device = Some(d.entity);
        }
    }
    response_section(ui, w, now);
    // Gamepad stick: flick steering.
    ui.add_space(6.0);
    ui.label(egui::RichText::new("Gamepad stick").color(DIM));
    let mut flick = w.settings.flick_steer;
    if ui
        .checkbox(&mut flick, small("flick steering".into()))
        .on_hover_text("A quick push of the stick to the edge turns the wheel steadily, like a key: a short flick is a small step, a long one a big step, and letting go returns it like a key. Off: the stick is always a plain angle.")
        .changed()
    {
        w.settings.flick_steer = flick;
        w.mark_dirty(now);
    }
    ui.label(
        small(
            "Flicks to the edge steer like key taps; small and slow stick moves stay proportional."
                .into(),
        )
        .color(DIM),
    );
    let dev = w.ui_device.and_then(|e| w.device(e).cloned());
    let leading = w.capture.as_ref().and_then(|c| c.leading());

    // Live raw values.
    if let Some(d) = &dev {
        ui.add_space(4.0);
        ui.label(egui::RichText::new("Raw inputs (move / press anything)").color(DIM));
        let mut vals = d.values.clone();
        vals.sort_by_key(|(s, _)| s.key());
        let mut pressed = Vec::new();
        let mut any_axis = false;
        for (s, v) in &vals {
            let hot = leading.is_some_and(|l| l.0 == d.entity && l.1 == *s);
            match s {
                Source::Axis(_) => {
                    any_axis = true;
                    ui.horizontal(|ui| {
                        let mut name = egui::RichText::new(s.label()).monospace().size(11.5);
                        if hot {
                            name = name.color(ACCENT);
                        }
                        ui.add_sized([96.0, 16.0], egui::Label::new(name).truncate())
                            .on_hover_text(s.key());
                        let bar = egui::ProgressBar::new(((v + 1.0) / 2.0).clamp(0.0, 1.0))
                            .desired_width(ui.available_width() - 4.0)
                            .desired_height(14.0)
                            .text(egui::RichText::new(format!("{v:+.3}")).size(11.0));
                        ui.add(bar.fill(if hot {
                            ACCENT
                        } else {
                            egui::Color32::from_rgb(90, 120, 170)
                        }));
                    });
                }
                Source::Button(_) => {
                    if *v > 0.5 {
                        pressed.push(s.label());
                    }
                }
            }
        }
        if !any_axis {
            ui.label(small("no axis has moved yet".into()).color(DIM));
        }
        ui.label(small(format!(
            "pressed: {}",
            if pressed.is_empty() {
                "-".to_string()
            } else {
                pressed.join(", ")
            }
        )));
    }

    // Bindings of the shown device.
    ui.add_space(6.0);
    let name = dev.as_ref().map(|d| d.name.clone());
    ui.label(
        egui::RichText::new(match &name {
            Some(n) => format!("Bindings: {n}"),
            None => "Bindings".to_string(),
        })
        .color(DIM),
    );
    let capturing = w.capture.as_ref().map(|c| c.func);
    for f in Func::ALL {
        let b = name
            .as_ref()
            .and_then(|n| w.profile(n))
            .and_then(|p| p.get(f))
            .copied();
        ui.horizontal(|ui| {
            ui.label(small(func_title(f)).monospace());
            let live = match (&b, &dev) {
                (Some(b), Some(d)) => {
                    let v = b.value(d.value(b.source), f.bipolar());
                    if f == Func::Steer {
                        format!("{:+.2}", crate::wheel::wheel_to_steer(v, &w.settings))
                    } else if f.analog() {
                        format!("{v:.2}")
                    } else if v > 0.5 {
                        "ON".into()
                    } else {
                        "-".into()
                    }
                }
                _ => String::new(),
            };
            let text = match &b {
                Some(b) => b.source.label(),
                None => "unbound".into(),
            };
            let col = if b.is_some() {
                egui::Color32::from_gray(225)
            } else {
                DIM
            };
            ui.add_sized(
                [110.0, 18.0],
                egui::Label::new(small(text).monospace().color(col)).truncate(),
            )
            .on_hover_text(
                b.map(|b| {
                    format!(
                        "{}  rest {:+.3}  full {:+.3}",
                        b.source.key(),
                        b.rest,
                        b.full
                    )
                })
                .unwrap_or_default(),
            );
            ui.add_sized(
                [40.0, 18.0],
                egui::Label::new(small(live).monospace().color(YELLOW)),
            );
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if b.is_some() && capturing.is_none() {
                    if let Some(d) = &dev {
                        if ui.small_button("x").on_hover_text("unbind").clicked() {
                            w.unbind(d.entity, f, now);
                        }
                    }
                }
                if capturing == Some(f) {
                    if ui
                        .add(egui::Button::new(small("cancel".into()).color(ACCENT)).fill(WIDGET))
                        .clicked()
                    {
                        w.capture = None;
                        w.message = None;
                    }
                } else if ui
                    .add_enabled(
                        capturing.is_none(),
                        egui::Button::new(small("bind".into())).fill(WIDGET),
                    )
                    .clicked()
                {
                    w.start_capture(f, now);
                }
            });
        });
        if let (Some(b), true, Some(n)) = (b, f.analog(), &name) {
            ui.horizontal(|ui| {
                ui.add_space(78.0);
                let mut inv = b.invert;
                let mut dz = b.deadzone;
                let c1 = ui.checkbox(&mut inv, small("invert".into())).changed();
                ui.label(small("deadzone".into()).color(DIM));
                ui.spacing_mut().slider_width = 90.0;
                let c2 = ui
                    .add(egui::Slider::new(&mut dz, 0.0..=0.3).fixed_decimals(2))
                    .changed();
                if c1 || c2 {
                    if let Some(p) = w.profiles.get_mut(n) {
                        if let Some(x) = p.binds[f.idx()].as_mut() {
                            x.invert = inv;
                            x.deadzone = dz;
                        }
                        p.guessed = false;
                    }
                    w.mark_dirty(now);
                }
            });
        }
    }

    // Wheel settings.
    ui.add_space(6.0);
    ui.label(egui::RichText::new("Wheel").color(DIM));
    let mut s = w.settings;
    let mut changed = false;
    ui.spacing_mut().slider_width = 150.0;
    changed |= ui
        .add(
            egui::Slider::new(&mut s.range_deg, 180.0..=1080.0)
                .step_by(10.0)
                .suffix(" deg")
                .text(small("wheel range".into())),
        )
        .on_hover_text(
            "The wheel's hardware rotation, lock to lock, as set in the driver (G29 default 900).",
        )
        .changed();
    changed |= ui
        .add(egui::Slider::new(&mut s.lock_deg, 180.0..=1080.0).step_by(2.0).suffix(" deg").text(small("rotation for full lock".into())))
        .on_hover_text("Wheel rotation, lock to lock, that gives the car's full lock. The car's quick rack is about 1.7 turns (612 deg).")
        .changed();
    changed |= ui
        .add(
            egui::Slider::new(&mut s.brake_gamma, 0.5..=3.0)
                .step_by(0.05)
                .text(small("brake gamma".into())),
        )
        .on_hover_text("Brake pedal curve: 1 linear, above 1 finer control at light pressure.")
        .changed();
    if changed {
        w.settings = s;
        w.mark_dirty(now);
    }
    ui.label(
        small(format!(
            "1:1 steering: {:.0} deg of wheel each way = {:.1} deg at the road wheels (full lock). No input aids with a wheel.",
            s.lock_deg / 2.0,
            sim.shaper.full_lock_deg
        ))
        .color(DIM),
    );
    ffb_section(ui, w, ffb, now);
    ui.horizontal(|ui| {
        if ui.small_button("Save now").clicked() {
            match w.save() {
                Ok(()) => w.message = Some((format!("saved {}", w.path.display()), false)),
                Err(e) => w.message = Some((format!("save failed: {e}"), true)),
            }
        }
        ui.label(small(format!("file: {}", w.path.display())).color(DIM));
    });
}

/// The Keyboard tab: every action with its one or two keys as keycaps, in the help
/// screen's groups. Click a slot and press a key; x removes the row's last key.
fn keyboard_tab(ui: &mut egui::Ui, kb: &mut KeyEdit, w: &mut WheelState, now: f64) {
    let small = |t: String| egui::RichText::new(t).size(12.0);
    ui.label(
        small("Up to two keys per action. Fixed: H and F1 (help), Tab (drawer), the F keys, Esc. While replaying, Space, the arrows, [ ], Home and End work the replay.".into())
            .color(DIM),
    );
    let mut changed = false;
    for (title, actions) in keymap::GROUPS {
        ui.add_space(6.0);
        ui.label(egui::RichText::new(title).color(DIM));
        for &a in actions {
            ui.horizontal(|ui| {
                // (Left-aligned in a fixed column, so the key slots line up.)
                ui.allocate_ui_with_layout(
                    egui::vec2(150.0, 20.0),
                    egui::Layout::left_to_right(egui::Align::Center),
                    |ui| {
                        ui.set_width(150.0);
                        ui.add(egui::Label::new(small(a.title().into()).color(TEXT)).truncate());
                    },
                );
                for slot in 0..keymap::SLOTS {
                    let key = w.keys.binds[a.idx()][slot];
                    // (A second slot is offered once the first has a key.)
                    if slot == 1 && key.is_none() && w.keys.binds[a.idx()][0].is_none() {
                        continue;
                    }
                    let armed = kb.capture == Some((a, slot));
                    let r = key_slot(ui, key, armed);
                    let r = match key {
                        Some(k) => r.on_hover_text(format!(
                            "{} ({}): click, then press another key (with {} for a {}+ key)",
                            keymap::bind_text(k),
                            keymap::bind_name(k).unwrap_or_default(),
                            keymap::cmd_name(),
                            keymap::cmd_name()
                        )),
                        None => r.on_hover_text(format!(
                            "click, then press a key (with {} for a {}+ key)",
                            keymap::cmd_name(),
                            keymap::cmd_name()
                        )),
                    };
                    if r.clicked() {
                        if armed {
                            kb.cancel();
                        } else {
                            kb.start(a, slot);
                        }
                    }
                }
                let n = w.keys.count(a);
                if n > 0 {
                    let last = n - 1;
                    let ok = !(a.driving() && n == 1);
                    let b = ui.add_enabled(ok, egui::Button::new(small("x".into())).fill(WIDGET));
                    let b = if ok {
                        b.on_hover_text(format!(
                            "remove {}",
                            w.keys.binds[a.idx()][last]
                                .map(keymap::bind_text)
                                .unwrap_or_default()
                        ))
                    } else {
                        b.on_disabled_hover_text("a driving control keeps at least one key")
                    };
                    if b.clicked() {
                        match w.keys.clear(a, last) {
                            Ok(()) => {
                                changed = true;
                                kb.message =
                                    Some((format!("{}: {}", a.title(), w.keys.label(a)), false));
                            }
                            Err(r) => kb.message = Some((r.message(), true)),
                        }
                    }
                }
            });
            // A takeover waiting for its click, under its row.
            if let Some((ca, _, k, o)) = kb.confirm {
                if ca == a {
                    ui.horizontal(|ui| {
                        ui.add_space(12.0);
                        ui.label(
                            small(format!("{} is {}'s key.", keymap::bind_text(k), o.title()))
                                .color(YELLOW),
                        );
                        if ui
                            .add(
                                egui::Button::new(small("take it".into()).color(ACCENT))
                                    .fill(WIDGET),
                            )
                            .clicked()
                        {
                            changed |= kb.take_it(&mut w.keys);
                        }
                        if ui.small_button("cancel").clicked() {
                            kb.cancel();
                        }
                    });
                }
            }
        }
    }
    ui.add_space(8.0);
    ui.horizontal(|ui| {
        let at_default = w.keys.is_default();
        if ui
            .add_enabled(
                !at_default,
                egui::Button::new(small("Reset to defaults".into())).fill(WIDGET),
            )
            .clicked()
        {
            w.keys = KeyMap::default();
            kb.cancel();
            kb.message = Some(("keys back to the defaults".into(), false));
            changed = true;
        }
        if at_default {
            ui.label(small("default keys".into()).color(DIM));
        }
    });
    if changed {
        w.mark_dirty(now);
    }
}

/// One key slot of the Keyboard tab: the key as a keycap, "+" when empty, "press a key"
/// while armed.
fn key_slot(ui: &mut egui::Ui, key: Option<keymap::Bind>, armed: bool) -> egui::Response {
    let size = egui::vec2(78.0, 20.0);
    let (rect, r) = ui.allocate_exact_size(size, egui::Sense::click());
    let p = ui.painter();
    let hot = r.hovered();
    if armed {
        p.rect(
            rect,
            4.0,
            ACCENT.gamma_multiply(0.25),
            egui::Stroke::new(1.5, ACCENT),
            egui::StrokeKind::Inside,
        );
        p.text(
            rect.center(),
            egui::Align2::CENTER_CENTER,
            "press a key",
            egui::FontId::proportional(11.5),
            ACCENT,
        );
        return r;
    }
    match key {
        Some(k) => {
            let label = keymap::bind_cap(k);
            let w = crate::help::keycap_width(ui, &label).clamp(20.0, size.x);
            let cap = egui::Rect::from_center_size(rect.center(), egui::vec2(w, 19.0));
            let edge = if hot {
                ACCENT
            } else {
                egui::Color32::from_rgb(92, 98, 128)
            };
            crate::help::paint_keycap(p, cap, &label, edge);
        }
        None => {
            p.rect_stroke(
                rect.shrink(1.0),
                4.0,
                egui::Stroke::new(
                    1.0,
                    if hot {
                        ACCENT
                    } else {
                        egui::Color32::from_rgb(70, 74, 96)
                    },
                ),
                egui::StrokeKind::Inside,
            );
            p.text(
                rect.center(),
                egui::Align2::CENTER_CENTER,
                "+",
                egui::FontId::proportional(13.0),
                if hot { ACCENT } else { DIM },
            );
        }
    }
    r
}

/// Response curves of the device in use (plain gamepad or bound wheel / pedals): `max` and
/// `curve` per control, a curve plot with the live input, and the half / three-quarter values.
fn response_section(ui: &mut egui::Ui, w: &mut WheelState, now: f64) {
    use crate::response::{Control, ResponseSet, Target};
    let small = |t: String| egui::RichText::new(t).size(12.0);
    ui.add_space(6.0);
    ui.label(egui::RichText::new("Response").color(DIM));
    let target = w.response_target();
    let devs = w.driving_devices();
    // Which device is edited (a choice only when a wheel or pedals are bound).
    let mut pick: Option<Target> = None;
    ui.horizontal_wrapped(|ui| {
        ui.label(small("editing:".into()).color(DIM));
        if ui
            .selectable_label(target == Target::Gamepad, small("gamepad".into()))
            .clicked()
        {
            pick = Some(Target::Gamepad);
        }
        for n in &devs {
            let short: String = n.chars().take(30).collect();
            let t = Target::Device(n.clone());
            if ui
                .selectable_label(target == t, small(short).color(YELLOW))
                .on_hover_text(n.as_str())
                .clicked()
            {
                pick = Some(t);
            }
        }
    });
    if let Some(p) = pick {
        w.response_pick = Some(p);
    }
    let target = w.response_target();
    let what = match &target {
        Target::Gamepad => "stick (steering), RT (throttle), LT (brake)".to_string(),
        Target::Device(n) => format!("bound device \"{n}\" (linear unless changed)"),
    };
    ui.label(
        small(format!(
            "Travel (x) to output (y): {what}. The keyboard is not affected."
        ))
        .color(DIM),
    );
    let mut resp = w.response.get(&target);
    let mut changed = false;
    for c in Control::ALL {
        let live = match &target {
            Target::Gamepad => Some(w.live_pad[c.idx()].abs()),
            Target::Device(n) => w.live_wheel[c.idx()]
                .as_ref()
                .filter(|(d, _)| d == n)
                .map(|(_, x)| x.abs()),
        };
        let curve = resp.get_mut(c);
        ui.add_space(4.0);
        ui.horizontal(|ui| {
            curve_plot(ui, *curve, live.map(|x| x.clamp(0.0, 1.0)));
            ui.vertical(|ui| {
                ui.label(egui::RichText::new(c.title()).size(13.0).color(TEXT));
                ui.spacing_mut().slider_width = 110.0;
                let hint = match c {
                    Control::Steer => "Output at full travel. Steering: the largest request (with aids on the slip angle, aids off the lock).",
                    _ => "Output at full travel: caps the pedal.",
                };
                changed |= ui
                    .add(egui::Slider::new(&mut curve.max, crate::response::MAX_MIN..=1.0).step_by(0.01).fixed_decimals(2).text(small("max".into())))
                    .on_hover_text(hint)
                    .changed();
                changed |= ui
                    .add(egui::Slider::new(&mut curve.curve, 0.0..=1.0).step_by(0.01).fixed_decimals(2).text(small("curve".into())))
                    .on_hover_text("Shape: 0 linear, 0.5 the gamepad default, 1 strongly progressive (gentle over most of the travel, the rest at the end).")
                    .changed();
                ui.label(small(format!("half travel = {:.0} %", 100.0 * curve.apply(0.5))).color(YELLOW));
                ui.label(small(format!("three quarters = {:.0} %", 100.0 * curve.apply(0.75))).color(YELLOW));
            });
        });
    }
    ui.horizontal(|ui| {
        let at_default = resp == ResponseSet::default_for(&target);
        if ui
            .add_enabled(
                !at_default,
                egui::Button::new(small("reset to defaults".into())).fill(WIDGET),
            )
            .clicked()
        {
            w.response.reset(&target);
            w.mark_dirty(now);
            changed = false;
        }
        let d = match target {
            Target::Gamepad => "default: curve 0.50, max 1.00",
            Target::Device(_) => "default: linear, max 1.00",
        };
        ui.label(small(d.into()).color(DIM));
    });
    if changed {
        w.response.set(&target, resp);
        w.mark_dirty(now);
    }
}

/// About 120 x 120 px curves plot: axes 0..1, a faint linear diagonal, the curve, and a dot at
/// the current travel and output.
fn curve_plot(ui: &mut egui::Ui, c: crate::response::Curve, live: Option<f64>) {
    let (rect, _) = ui.allocate_exact_size(egui::vec2(120.0, 120.0), egui::Sense::hover());
    let p = ui.painter_at(rect);
    p.rect_filled(rect, 3.0, egui::Color32::from_gray(24));
    let r = rect.shrink(6.0);
    let at = |x: f64, y: f64| {
        egui::pos2(
            r.left() + x as f32 * r.width(),
            r.bottom() - y as f32 * r.height(),
        )
    };
    let grid = egui::Stroke::new(1.0, egui::Color32::from_gray(44));
    for i in 1..4 {
        let t = i as f64 / 4.0;
        p.line_segment([at(t, 0.0), at(t, 1.0)], grid);
        p.line_segment([at(0.0, t), at(1.0, t)], grid);
    }
    let axis = egui::Stroke::new(1.0, egui::Color32::from_gray(110));
    p.line_segment([at(0.0, 0.0), at(1.0, 0.0)], axis);
    p.line_segment([at(0.0, 0.0), at(0.0, 1.0)], axis);
    p.line_segment(
        [at(0.0, 0.0), at(1.0, 1.0)],
        egui::Stroke::new(1.0, egui::Color32::from_gray(70)),
    );
    let pts: Vec<egui::Pos2> = (0..=60)
        .map(|i| i as f64 / 60.0)
        .map(|x| at(x, c.apply(x)))
        .collect();
    p.add(egui::Shape::line(pts, egui::Stroke::new(2.0, ACCENT)));
    if let Some(x) = live {
        let q = at(x, c.apply(x));
        let guide = egui::Stroke::new(1.0, egui::Color32::from_rgba_unmultiplied(255, 217, 51, 70));
        p.line_segment([at(x, 0.0), q], guide);
        p.line_segment([at(0.0, c.apply(x)), q], guide);
        p.circle_filled(q, 4.0, YELLOW);
    }
}

/// Centred bar for a −1..1 value.
fn centred_bar(ui: &mut egui::Ui, v: f32, width: f32) {
    let (rect, _) = ui.allocate_exact_size(egui::vec2(width, 12.0), egui::Sense::hover());
    let p = ui.painter();
    p.rect_filled(rect, 3.0, egui::Color32::from_gray(30));
    let c = rect.center();
    let x = c.x + v.clamp(-1.0, 1.0) * rect.width() / 2.0;
    let r = egui::Rect::from_min_max(
        egui::pos2(c.x.min(x), rect.top()),
        egui::pos2(c.x.max(x), rect.bottom()),
    );
    p.rect_filled(r, 2.0, ACCENT);
    p.line_segment(
        [egui::pos2(c.x, rect.top()), egui::pos2(c.x, rect.bottom())],
        egui::Stroke::new(1.0, DIM),
    );
}

fn ffb_section(ui: &mut egui::Ui, w: &mut WheelState, ffb: &mut crate::ffb::FfbRes, now: f64) {
    let small = |t: &str| egui::RichText::new(t.to_string()).size(12.0);
    ui.add_space(6.0);
    ui.label(egui::RichText::new("Force feedback").color(DIM));
    if ffb.ffb.is_none() && !ffb.demo {
        ui.label(small("off for this run (--no-ffb or screenshot mode)").color(DIM));
        return;
    }
    let Some((key, desc)) = ffb.status.device.clone() else {
        let why = ffb
            .status
            .last_error
            .clone()
            .unwrap_or_else(|| "looking for a Logitech G29 / G27 / G25 / DFGT / DFP".into());
        ui.label(small(&format!("no FFB wheel: {why}")).color(DIM));
        return;
    };
    ui.label(small(&format!(
        "{desc}  |  writes {}  errors {}",
        ffb.status.writes, ffb.status.write_errors
    )));
    let mut s = *w.ffb.entry(key.clone()).or_default();
    let before = s;
    ui.horizontal(|ui| {
        if ui
            .add(egui::Button::new(small("Test direction")).fill(WIDGET))
            .on_hover_text("Plays a small pull LEFT, then RIGHT (0.3 s each, 20 %)")
            .clicked()
        {
            ffb.play_test();
        }
        ui.add_enabled(
            s.confirmed,
            egui::Checkbox::new(&mut s.enabled, small("enabled")),
        )
        .on_disabled_hover_text("Run the direction test and confirm it first");
        ui.checkbox(&mut s.invert, small("invert"));
    });
    if ffb.awaiting_confirm {
        ui.label(small("Did the wheel pull LEFT, then RIGHT?").color(YELLOW));
        ui.horizontal(|ui| {
            if ui
                .add(egui::Button::new(small("felt left then right")).fill(WIDGET))
                .clicked()
            {
                s.confirmed = true;
                s.enabled = true;
                ffb.awaiting_confirm = false;
                w.message = Some(("force feedback on (direction confirmed)".into(), false));
            }
            if ui
                .add(egui::Button::new(small("reversed")).fill(WIDGET))
                .clicked()
            {
                s.invert = !s.invert;
                s.confirmed = false;
                s.enabled = false;
                ffb.awaiting_confirm = false;
                w.message = Some((
                    "direction flipped: press Test direction again to check".into(),
                    false,
                ));
            }
            if ui.small_button("felt nothing").clicked() {
                ffb.awaiting_confirm = false;
                w.message = Some((
                    "no pull felt: check the wheel's power supply and the log (FFB: ...)".into(),
                    true,
                ));
            }
        });
    } else if !s.confirmed {
        ui.label(small("Off until the direction test is confirmed.").color(DIM));
    }
    ui.spacing_mut().slider_width = 150.0;
    ui.add(
        egui::Slider::new(&mut s.strength, 0.0..=1.0)
            .step_by(0.05)
            .fixed_decimals(2)
            .text(small("strength")),
    )
    .on_hover_text("Overall force, 0-100 %");
    ui.add(egui::Slider::new(&mut s.gain, 0.05..=1.0).step_by(0.01).fixed_decimals(2).text(small("torque gain")))
        .on_hover_text("Motor force = steering torque [Nm] x gain / 2.1 Nm, then a soft clip. The car's steering torque is several Nm; the G29 gives 2.1.");
    ui.add(
        egui::Slider::new(&mut s.damping, 0.0..=0.3)
            .step_by(0.01)
            .fixed_decimals(2)
            .text(small("damping")),
    )
    .on_hover_text("Resists fast wheel movement");
    ui.add(
        egui::Slider::new(&mut s.min_force, 0.0..=0.2)
            .step_by(0.01)
            .fixed_decimals(2)
            .text(small("min force")),
    )
    .on_hover_text("Motor deadband compensation");
    ui.add(egui::Slider::new(&mut s.slide_rumble, 0.0..=crate::ffb::RUMBLE_MAX).step_by(0.01).fixed_decimals(2).text(small("slide rumble")))
        .on_hover_text(
            "Vibration (25-35 Hz) added to the steering force while the REAR tyres slide: mean rear slip angle over 7 deg, \
             or rear wheelspin / lock-up over 25 % slip. Grows with the slide up to this amplitude (fraction of full motor \
             force). It stands in for what a real driver feels through the seat; it is not a steering force and does not \
             change the car. 0 = off.",
        );
    ui.horizontal(|ui| {
        ui.label(small(if ffb.status.testing { "test" } else { "force" }).color(DIM));
        centred_bar(ui, ffb.status.force, ui.available_width() - 60.0);
        ui.label(small(&format!("{:+.2}", ffb.status.force)).monospace());
    });
    if s != before {
        if s.invert != before.invert {
            // A new direction must be confirmed again.
            s.confirmed = s.confirmed && before.invert == s.invert;
        }
        if !s.confirmed {
            s.enabled = false;
        }
        w.ffb.insert(key, s);
        w.mark_dirty(now);
    }
}

/// A function's title in the Controller tab, padded to the longest title so the rows'
/// live values and buttons line up (the labels are monospace).
fn func_title(f: Func) -> String {
    let w = Func::ALL
        .iter()
        .map(|f| f.title().chars().count())
        .max()
        .unwrap_or(0);
    format!("{:<w$}", f.title())
}

#[cfg(test)]
mod sky_tests {
    use super::*;
    use crate::solar::unix_from_local;

    #[test]
    fn sky_row_text() {
        let place = crate::sky::Place {
            lat: 38.01,
            lon: 14.24,
        };
        assert_eq!(
            sky_text(
                unix_from_local(2026, 12, 17, 16, 46),
                unix_from_local(2026, 12, 17, 14, 46),
                &place
            ),
            "shown 16:46 (real 14:46) · sunrise 07:13 · sunset 16:45"
        );
        assert_eq!(shift_label(120), "+2:00 h");
        assert_eq!(shift_label(-45), "-0:45 h");
        assert_eq!(shift_label(0), "0:00 h");
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The Controller tab's rows line up: every function's title padded to one width, as
    /// long as the longest ("Car's own control"), the title itself unchanged.
    #[test]
    fn controller_titles_line_up() {
        let longest = Func::ALL.iter().map(|f| f.title().chars().count()).max().unwrap();
        assert_eq!(longest, "Car's own control".len());
        for f in Func::ALL {
            let t = func_title(f);
            assert_eq!(t.chars().count(), longest, "{f:?}: {t:?}");
            assert_eq!(t.trim_end(), f.title());
        }
    }

    #[test]
    fn tabs_cover_registry_once() {
        let mut count = vec![0; tuning::registry().len()];
        for tab in Tab::all() {
            if let Tab::Group(g) = tab {
                for (i, t) in tuning::registry().iter().enumerate() {
                    if t.group == g {
                        count[i] += 1;
                    }
                }
            }
            assert_eq!(Tab::from_key(tab.key()), Some(tab));
        }
        assert!(count.iter().all(|&c| c == 1));
        assert_eq!(Tab::all().len(), Group::ALL.len() + 4);
        assert_eq!(Tab::from_key("keyboard"), Some(Tab::Keyboard));
        assert_eq!(Tab::from_key("records"), Some(Tab::Records));
    }

    #[test]
    fn step_format_snap() {
        let f = |n| tuning::find(n).unwrap();
        assert_eq!(step(f("front.arb_rate")), 500.0); // 80000/200 = 400 -> 500
        assert_eq!(step(f("lsd.preload")), 2.0);
        assert_eq!(step(f("frame.n_flex")), 1.0);
        assert!((step(f("tyre.rear.grip_lat")) - 0.005).abs() < 1e-12); // 1.4/200 = 0.007 -> 0.005
        assert_eq!(decimals(f("tyre.rear.grip_lat")), 3);
        assert_eq!(decimals(f("front.arb_rate")), 0);
        assert_eq!(format_value(f("tyre.rear.grip_lat"), 1.36), "1.360");
        assert_eq!(format_value(f("tyre.rear.grip_lat"), 1.3649), "1.3649");
        assert_eq!(format_value(f("driveline.ratio_1"), 3.136), "3.136");
        assert_eq!(format_value(f("brakes.bias"), 0.62006764), "0.62007");
        assert_eq!(format_value(f("front.toe_in_deg"), -0.000001), "0.0000");
        assert_eq!(snap(f("tyre.rear.grip_lat"), 1.2349), 1.235);
        assert_eq!(snap(f("tyre.rear.grip_lat"), 9.0), 2.2);
        assert_eq!(nudge(f("lsd.preload"), 30.0, true), 32.0);
        assert_eq!(nudge(f("lsd.preload"), 31.0, true), 32.0);
        assert_eq!(nudge(f("lsd.preload"), 31.0, false), 30.0);
        assert_eq!(nudge(f("lsd.preload"), 0.0, false), 0.0);
        for t in tuning::registry() {
            let s = step(t);
            assert!(
                s > 0.0 && (t.max - t.min) / s >= 10.0 && (t.max - t.min) / s <= 400.0,
                "{} step {s}",
                t.name
            );
            let d = (t.get)(&CarParams::roadster());
            assert!(nudge(t, d, true) > d || d >= t.max, "{}", t.name);
            assert!(nudge(t, d, false) < d || d <= t.min, "{}", t.name);
        }
    }

    #[test]
    fn keyboard_capture_flow() {
        use bevy::prelude::KeyCode as K;
        let mut kb = KeyEdit::default();
        let mut m = KeyMap::default();
        // Nothing armed: keys are ignored.
        assert!(!kb.key(&mut m, K::KeyX));
        // Esc cancels and binds nothing.
        kb.start(Action::Camera, 1);
        assert!(!kb.key(&mut m, K::Escape));
        assert!(kb.capture.is_none());
        assert_eq!(m, KeyMap::default());
        // A fixed key is refused with a message; the slot still waits.
        kb.start(Action::Camera, 1);
        for k in [K::KeyH, K::F1, K::F3, K::F12, K::Tab] {
            assert!(!kb.key(&mut m, k));
            assert!(kb
                .message
                .as_ref()
                .is_some_and(|x| x.1 && x.0.contains("fixed")));
            assert_eq!(kb.capture, Some((Action::Camera, 1)));
        }
        // A free key binds.
        assert!(kb.key(&mut m, K::KeyZ));
        assert_eq!(
            m.keys(Action::Camera).collect::<Vec<_>>(),
            [K::KeyC, K::KeyZ]
        );
        assert!(kb.capture.is_none());
        // Another action's key: says whose, waits for the click.
        kb.start(Action::Camera, 1);
        assert!(!kb.key(&mut m, K::KeyB));
        assert_eq!(
            kb.confirm,
            Some((Action::Camera, 1, K::KeyB.into(), Action::Body))
        );
        assert!(kb
            .message
            .as_ref()
            .is_some_and(|x| x.0.contains("body view")));
        assert_eq!(m.keys(Action::Body).collect::<Vec<_>>(), [K::KeyB]);
        assert!(kb.take_it(&mut m));
        assert_eq!(
            m.keys(Action::Camera).collect::<Vec<_>>(),
            [K::KeyC, K::KeyB]
        );
        assert_eq!(m.count(Action::Body), 0);
        assert!(kb
            .message
            .as_ref()
            .is_some_and(|x| x.0.contains("no key now")));
        // The last key of a driving control cannot be taken.
        m.clear(Action::Brake, 1).unwrap();
        kb.start(Action::Pause, 0);
        assert!(!kb.key(&mut m, K::ArrowDown));
        assert!(kb.capture.is_none() && kb.confirm.is_none());
        assert_eq!(m.keys(Action::Brake).collect::<Vec<_>>(), [K::ArrowDown]);
        // A replay key on a one-shot action: bound, with a word about replaying.
        kb.start(Action::Pause, 1);
        assert!(kb.key(&mut m, K::Home));
        assert!(kb.message.as_ref().is_some_and(|x| x.0.contains("replay")));
    }

    /// The capture with the command modifier: the next key with it (Cmd-U / Ctrl-U), and
    /// the modifier itself when it is let go alone.
    #[test]
    fn keyboard_capture_with_the_command_modifier() {
        use bevy::prelude::{ButtonInput, KeyCode as K};
        let cmd = keymap::cmd_keys()[0];
        let mut kb = KeyEdit::default();
        let mut m = KeyMap::default();
        let mut keys = ButtonInput::<K>::default();
        kb.start(Action::Camera, 1);
        keys.press(cmd);
        assert!(!kb.capture_keys(&mut m, &keys), "the modifier alone waits");
        assert_eq!(kb.capture, Some((Action::Camera, 1)));
        keys.clear();
        keys.press(K::KeyU);
        assert!(kb.capture_keys(&mut m, &keys));
        assert_eq!(
            m.binds[Action::Camera.idx()],
            [Some(K::KeyC.into()), Some(keymap::Bind::cmd(K::KeyU))]
        );
        assert!(kb.capture.is_none());
        // The modifier pressed and let go alone: it is the key.
        keys.release_all();
        keys.clear();
        kb.start(Action::Body, 1);
        keys.press(cmd);
        assert!(!kb.capture_keys(&mut m, &keys));
        keys.clear();
        keys.release(cmd);
        assert!(kb.capture_keys(&mut m, &keys));
        assert_eq!(m.binds[Action::Body.idx()][1], Some(cmd.into()));
    }

    /// The rows an outside change flashes on car `kind` (`change`: through the MCP path).
    fn flashed_after(kind: CarKind, change: (&str, f64)) -> Vec<usize> {
        let mut sim = Sim::new();
        sim.set_car(kind);
        let mut m = DrawerModel {
            setups_dir: std::env::temp_dir().join(format!("m7-drawer-own-{}", std::process::id())),
            ..Default::default()
        };
        m.update(&mut sim, 0.0, false);
        m.update(&mut sim, 1.0, false);
        control::apply_changes(&mut sim, &[change]).unwrap();
        m.update(&mut sim, 2.0, false);
        (0..tuning::all().len())
            .filter(|&i| m.flash_until[i] > 2.0)
            .collect()
    }

    #[test]
    fn an_outside_change_flashes_only_the_driven_cars_rows() {
        let pressure = |i: usize| tuning::is_pressure(&tuning::all()[i]);
        // On the cup hatchback: its own front pressure, never the city car's of that name.
        let kind = CarKind::CupHatchback;
        let flashed = flashed_after(kind, ("tyre.front.pressure", 1.2));
        let p = kind.params();
        let own: Vec<usize> = tuning::for_car(kind, &p).map(|(i, _)| i).collect();
        let front = tuning::for_car(kind, &p)
            .find(|(_, t)| t.name == "tyre.front.pressure")
            .unwrap()
            .0;
        assert!(flashed.contains(&front), "{flashed:?}");
        // (Of the cars' own rows, after the common ones, only the cup's: the common ones
        // its pressure moves, such as the radial rates, flash as before.)
        let common = tuning::registry().len();
        assert!(
            flashed
                .iter()
                .filter(|&&i| i >= common)
                .all(|i| own.contains(i)),
            "{flashed:?}: another car's own row flashed"
        );
        assert_eq!(
            flashed.iter().filter(|&&i| pressure(i)).count(),
            1,
            "{flashed:?}"
        );
        // On the roadster (no pressures of its own): a radial rate flashes no pressure row.
        let flashed = flashed_after(
            CarKind::Roadster,
            ("tyre.front.radial_stiffness", 150_000.0),
        );
        assert!(
            flashed.contains(&idx("tyre.front.radial_stiffness")),
            "{flashed:?}"
        );
        assert!(!flashed.iter().any(|&i| pressure(i)), "{flashed:?}");
    }

    fn idx(name: &str) -> usize {
        tuning::registry()
            .iter()
            .position(|t| t.name == name)
            .unwrap()
    }

    /// The car row goes through the shared `input::choose_car`, as O does: the same car
    /// does nothing; another is built where the old one stands and the drawer follows it.
    #[test]
    fn car_row_switches_cars() {
        let mut sim = Sim::new();
        let mut m = DrawerModel::default();
        m.update(&mut sim, 0.0, false);
        let (gen, (p, _)) = (sim.car_gen, sim.layout.spawn);
        sim.teleport([p[0] + 30.0, p[1]], 0.0);
        m.choose_car(&mut sim, CarKind::Roadster, false, 1.0);
        assert_eq!(sim.car_gen, gen, "the same car is left alone");
        assert!(sim.car.chassis_pose().translation.x - p[0] > 20.0);
        m.choose_car(&mut sim, CarKind::CityCar, false, 2.0);
        assert_eq!((sim.kind, m.kind), (CarKind::CityCar, CarKind::CityCar));
        assert_eq!(m.car_gen, sim.car_gen);
        assert!((sim.car.chassis_pose().translation.x - (p[0] + 30.0)).abs() < 1e-6);
        assert!(m.message.is_none());
    }

    #[test]
    fn apply_debounce_flash_and_errors() {
        let mut sim = Sim::new();
        let mut m = DrawerModel {
            setups_dir: std::env::temp_dir().join(format!("m7-drawer-test-{}", std::process::id())),
            ..Default::default()
        };
        let get = |sim: &Sim, n: &str| (tuning::find(n).unwrap().get)(sim.car.params());
        m.update(&mut sim, 0.0, false);

        // Per-step parameter: applied live even while dragging.
        m.edit(&mut sim, idx("lsd.preload"), 60.0, true, 0.1);
        assert_eq!(get(&sim, "lsd.preload"), 60.0);
        assert!(!m.has_pending());

        // Rebuild parameter while dragging: held, shown, not applied.
        let cam = idx("front.camber_deg");
        m.edit(&mut sim, cam, -2.6, true, 0.2);
        assert!(m.has_pending());
        assert_eq!(get(&sim, "front.camber_deg"), -1.7);
        assert_eq!(m.shown(&sim, cam), -2.6);
        m.edit(&mut sim, cam, -2.2, true, 0.3);
        m.update(&mut sim, 0.35, true); // still held, too soon
        assert_eq!(get(&sim, "front.camber_deg"), -1.7);
        m.update(&mut sim, 0.3 + DEBOUNCE + 0.01, true); // rested: debounced apply
        assert!(!m.has_pending());
        assert!((get(&sim, "front.camber_deg") + 2.2).abs() < 1e-12);

        // Release applies at once.
        m.edit(&mut sim, cam, -2.5, true, 1.0);
        m.update(&mut sim, 1.05, false);
        assert!((get(&sim, "front.camber_deg") + 2.5).abs() < 1e-12);
        // Own changes do not flash.
        assert!(m.flash_until.iter().all(|&f| f < 1.05));

        // Rejected change (cross-field check): value stays, error shown.
        m.edit(
            &mut sim,
            idx("driveline.launch_bite_rpm"),
            3100.0,
            false,
            2.0,
        );
        assert_eq!(get(&sim, "driveline.launch_bite_rpm"), 1300.0);
        assert!(m
            .message
            .as_ref()
            .is_some_and(|x| x.2 && x.0.contains("launch")));

        // External change (MCP path) flashes its row.
        control::apply_changes(&mut sim, &[("front.arb_rate", 9000.0)]).unwrap();
        m.update(&mut sim, 3.0, false);
        assert!(m.flash_until[idx("front.arb_rate")] > 3.0);
        assert!(m.flash_until[idx("lsd.preload")] < 3.0);

        // Setup commands: save, reset, load.
        let mut toasts = Vec::new();
        m.setup_name = "drawer_t".into();
        assert_eq!(
            m.command(
                &mut sim,
                json!({"cmd": "save_setup", "name": "drawer_t"}),
                4.0,
                &mut toasts
            )["ok"],
            true
        );
        m.refresh_setups();
        assert_eq!(
            m.setups,
            vec![
                "drawer_t".to_string(),
                "drift".to_string(),
                "road".to_string()
            ]
        );
        m.command(&mut sim, json!({"cmd": "reset_setup"}), 4.1, &mut toasts);
        assert_eq!(get(&sim, "front.arb_rate"), 4000.0);
        m.command(
            &mut sim,
            json!({"cmd": "load_setup", "name": "drawer_t"}),
            4.2,
            &mut toasts,
        );
        assert_eq!(get(&sim, "front.arb_rate"), 9000.0);
        assert_eq!(get(&sim, "lsd.preload"), 60.0);
        m.update(&mut sim, 4.3, false);
        assert!(
            m.flash_until.iter().all(|&f| f < 4.3),
            "own load does not flash"
        );
        let _ = std::fs::remove_dir_all(&m.setups_dir);
    }
}

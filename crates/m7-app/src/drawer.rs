//! Setup drawer: an egui side drawer on the right edge (Tab or the edge handle) where the
//! driver sees and tunes every parameter of the tunables registry, grouped in tabs, plus an
//! Engine / Setups tab, the Controller tab (gamepad, wheel, pedals) and the Keyboard tab
//! (key bindings, `keymap`). Changes go through the same single apply path as the MCP control
//! channel (`setups::apply_changes` -> `SimCar::apply_params`).
//!
//! The non-visual part (`DrawerModel`: step/format helpers, pending/debounced rebuild
//! changes, external-change flashes, setup commands) is plain Rust and unit-tested on a
//! headless `Sim`.

use crate::cars::CarKind;
use crate::control::{self, ControlUi, Ctx};
use crate::controls::bindings;
use crate::controls::figures::{FigureGroup, Shown, CONTROLLER, GROUPS};
use crate::controls::function::{Function, KEYBOARD_GROUPS};
use crate::controls::keymap::{self, KeyMap, Outcome};
use crate::controls::settings;
use crate::controls::wheel_functions::Func;
use crate::gamepad_page;
use crate::setups;
use crate::sim::Sim;
use crate::toasts::Toasts;
use crate::tuning::{self, Group, Tunable};
use crate::wheel::{Source, WheelState};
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
/// Space kept free at the top (FPS line, MCP badge) and bottom (the clock and the
/// inclinometer: 16 + 180 + 2 x 10 px, and a little air).
const TOP: f32 = 46.0;
const BOTTOM: f32 = 224.0;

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

/// What a row's steps go by: the least and the most of its value (a car may narrow them,
/// `tuning::range`), and whether it steps by whole numbers.
type Span = (f64, f64, bool);

fn span(t: &Tunable) -> Span {
    (t.min, t.max, tuning::is_integer(t))
}

/// Figure `i` of a group. A power the game has as a whole number steps by whole ones.
fn figure_span(g: &dyn FigureGroup, i: usize) -> Span {
    let f = g.rows()[i];
    (f.min, f.max, f.unit == "exponent" && g.game_value(i).fract() == 0.0)
}

/// Slider / button step: integers step by 1, otherwise a 1-2-5 step of about 1/200 range.
fn step(t: Span) -> f64 {
    let (min, max, whole) = t;
    if whole {
        return 1.0;
    }
    let x = (max - min) / 200.0;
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
fn decimals(t: Span) -> usize {
    let s = step(t);
    (-(s.log10() + 1e-9).floor()).max(0.0) as usize
}

/// Value with the entry's precision (no unit).
/// Uses up to two more decimals when the value is off the step grid (e.g. 3.136 with a
/// 0.02 step), so the drawer never hides a set value.
fn format_value(t: Span, v: f64) -> String {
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
fn snap(t: Span, v: f64) -> f64 {
    snap_in(t, v, (t.0, t.1))
}

/// `snap` within a car's range (`tuning::range`).
fn snap_in(t: Span, v: f64, range: (f64, f64)) -> f64 {
    let s = step(t);
    let x = (v / s).round() * s;
    // Kill float noise such as 0.30000000000000004.
    let x = format!("{:.*}", decimals(t) + 2, x).parse().unwrap_or(x);
    x.clamp(range.0, range.1)
}

/// One fine step up or down from `v`, snapped (a value between grid points goes to the
/// neighbouring grid point first).
#[cfg(test)]
fn nudge(t: Span, v: f64, up: bool) -> f64 {
    nudge_in(t, v, up, (t.0, t.1))
}

/// `nudge` within a car's range.
fn nudge_in(t: Span, v: f64, up: bool, range: (f64, f64)) -> f64 {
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
    /// Opens the records pane (`records_pane`): no body of its own.
    Records,
    /// Opens the course map (`course_map`): no body of its own.
    CourseMap,
}

impl Tab {
    pub fn all() -> Vec<Tab> {
        let mut v: Vec<Tab> = Group::ALL.iter().map(|g| Tab::Group(*g)).collect();
        v.push(Tab::Setups);
        v.push(Tab::Controller);
        v.push(Tab::Keyboard);
        v.push(Tab::Records);
        v.push(Tab::CourseMap);
        v
    }

    pub fn key(self) -> &'static str {
        match self {
            Tab::Group(g) => g.key(),
            Tab::Setups => "setups",
            Tab::Controller => "controller",
            Tab::Keyboard => "keyboard",
            Tab::Records => "records",
            Tab::CourseMap => "course_map",
        }
    }

    pub fn title(self) -> &'static str {
        match self {
            Tab::Group(g) => g.title(),
            Tab::Setups => "Engine & setups",
            Tab::Controller => "Controller",
            Tab::Keyboard => "Keyboard",
            Tab::Records => "Records",
            Tab::CourseMap => "Course map",
        }
    }

    pub fn from_key(key: &str) -> Option<Tab> {
        Tab::all().into_iter().find(|t| t.key() == key)
    }

    /// The groups of figures it shows, wherever in it.
    fn figure_groups(self) -> impl Iterator<Item = &'static dyn FigureGroup> {
        GROUPS.iter().copied().filter(move |g| match g.shown() {
            Shown::KeyboardTab => self == Tab::Keyboard,
            Shown::ControllerTab | Shown::GamepadPage | Shown::Player => self == Tab::Controller,
        })
    }
}

impl DrawerModel {
    /// Opens the drawer on a group of figures by its key (`controller_feel`): its tab, with
    /// the group and its parts open and in view. `false`: no group has that key.
    pub fn show_group(&mut self, key: &str) -> bool {
        let Some(g) = GROUPS.iter().find(|g| g.key() == key) else {
            return false;
        };
        let tabs = [Tab::Keyboard, Tab::Controller];
        if let Some(tab) = tabs.into_iter().find(|t| t.figure_groups().any(|o| o.key() == key)) {
            self.tab = tab;
        }
        self.open = true;
        self.shown_group = Some((g.key(), true));
        true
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
    /// The figure under the pointer, its group and its place there, told in the footer.
    figure: Option<(&'static dyn FigureGroup, usize)>,
    /// Why the last change of a figure was not taken, told there until the next press.
    refused: Option<String>,
    /// A group of figures asked for at the start (`--drawer <group>`, `show_group`): it and
    /// its parts start open, and it is scrolled to once (`true` until then).
    shown_group: Option<(&'static str, bool)>,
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
    /// The car the rows were last seen on (`SimCar::car_gen`): a new car is not an outside
    /// change, and has its own setups.
    car_gen: u32,
    /// That car (whose setups are listed).
    kind: CarKind,
    /// The Records entry was chosen: the records pane opens (`records_pane`) and the
    /// drawer closes.
    pub records_asked: bool,
    /// The Course map entry was chosen: the map opens and the drawer closes.
    map_asked: bool,
}

/// The Keyboard tab: a slot waiting for a key, a takeover waiting for its click, the
/// latest message.
#[derive(Default, Debug)]
pub struct KeyEdit {
    /// (function, slot) waiting for a key press.
    pub capture: Option<(Function, usize)>,
    /// (function, slot, key, the function that has the key): bind after a confirming click.
    pub confirm: Option<(Function, usize, keymap::Bind, Function)>,
    /// (text, is_error)
    pub message: Option<(String, bool)>,
    /// The command modifier pressed while a slot waits: the binding is the next key with
    /// it, or the modifier itself when it is let go alone (`capture_keys`).
    pub held_cmd: Option<KeyCode>,
}

impl KeyEdit {
    /// Arm a slot: the next key pressed goes there.
    pub fn start(&mut self, a: Function, slot: usize) {
        self.capture = Some((a, slot));
        self.held_cmd = None;
        self.confirm = None;
        self.message = Some((
            format!(
                "{}: press a key ({} cancels)",
                a.def().title,
                keymap::fixed_first(Function::Back)
            ),
            false,
        ));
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
        if bindings::keyboard()
            .fixed(Function::Back)
            .iter()
            .any(|b| b.key == k.key)
        {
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
                        o.def().title,
                        a.def().title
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
                    format!("; {} has no key now", o.def().title)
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

    /// The keys just changed written to the player's keyboard file, at once; a tool run saves
    /// nothing. What keeps them from it is the tab's message.
    fn save(&mut self, map: &KeyMap, persist: bool) {
        if persist {
            self.save_under(&crate::paths::dirs().config, map);
        }
    }

    /// `save`, under the folder `config`. A refused file that is replaced is kept aside, and the
    /// message says where.
    fn save_under(&mut self, config: &std::path::Path, map: &KeyMap) {
        match settings::save_keys(config, map) {
            Ok(None) => {}
            Ok(Some(to)) => {
                let done = self.message.take().map(|m| m.0 + "; ").unwrap_or_default();
                let to = to.display();
                let said = format!("{done}saved; your file with a mistake in it is kept as {to}");
                self.message = Some((said, false));
            }
            Err(e) => {
                let said = format!("the keys hold for this run only, not saved: {e}");
                self.message = Some((said, true));
            }
        }
    }

    fn bound_note(map: &KeyMap, a: Function, k: keymap::Bind) -> String {
        let mut s = format!("{}: {}", a.def().title, map.label(a));
        // (Held driving keys do nothing while replaying anyway.)
        if !k.cmd && keymap::is_replay_key(k.key) && !a.driving() && a != Function::Handbrake {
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
            figure: None,
            refused: None,
            shown_group: None,
            pending: None,
            message: None,
            seen: Vec::new(),
            flash_until: vec![f64::NEG_INFINITY; n],
            setup_name: String::new(),
            setups: Vec::new(),
            setups_loaded: false,
            setups_dir: crate::paths::setups_dir(),
            kb: KeyEdit::default(),
            car_gen: 0,
            kind: CarKind::default(),
            records_asked: false,
            map_asked: false,
        }
    }
}

impl DrawerModel {
    /// Every entry's value on the driven car (another car's own: 0).
    fn current(sim: &Sim) -> Vec<f64> {
        let p = sim.cars[0].car.params();
        (0..tuning::all().len())
            .map(|i| tuning::value_on(i, sim.cars[0].kind, p))
            .collect()
    }

    /// Value to show for entry `idx`: the pending value while a rebuild change is held.
    pub fn shown(&self, sim: &Sim, idx: usize) -> f64 {
        match self.pending {
            Some(p) if p.idx == idx => p.value,
            _ => (tuning::all()[idx].get)(sim.cars[0].car.params()),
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
        let cur = (t.get)(sim.cars[0].car.params());
        if (cur - value).abs() <= 1e-12 * cur.abs().max(1.0) {
            return true;
        }
        let r = setups::apply_changes(sim, &[(t.name, value)]);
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
        if self.car_gen != sim.cars[0].car_gen {
            // Another car: nothing held over, its own rows and setups.
            self.car_gen = sim.cars[0].car_gen;
            self.kind = sim.cars[0].kind;
            self.pending = None;
            self.seen = Self::current(sim);
            self.setups_loaded = false;
            if let Tab::Group(g) = self.tab {
                if !tuning::for_car(sim.cars[0].kind, sim.cars[0].car.params())
                    .any(|(_, t)| t.group == g)
                {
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
        self.setups = setups::setup_names_for(&self.setups_dir, self.kind);
        self.setups_loaded = true;
    }

    /// Switch to car `kind` (the drawer's car row), the same as the next-car key: the new
    /// car stands where the old one was; the choice is saved unless `persist` is off (tool
    /// runs).
    pub fn choose_car(&mut self, sim: &mut Sim, kind: CarKind, persist: bool, now: f64) {
        if sim.cars[0].kind == kind {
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

pub(crate) fn setup_style(ctx: &egui::Context) {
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
    plots: Res<crate::telemetry::Panel>,
    mut model: ResMut<DrawerModel>,
    mut sim: ResMut<SimRes>,
    (mut cui, mut on_screen): (ResMut<ControlUi>, ResMut<Toasts>),
    mut cap: ResMut<UiCapture>,
    keys: Res<ButtonInput<KeyCode>>,
    time: Res<Time>,
    mut wheel: ResMut<WheelState>,
    mut ffb: ResMut<crate::ffb::FfbRes>,
    (mut gfx, mut screen_choice): (
        ResMut<crate::quality::Graphics>,
        ResMut<crate::screen::Screen>,
    ),
    mut reverse: ResMut<crate::camera::ReverseSetting>,
    // Read-only inputs go in as one group: a system takes at most 16 inputs.
    // (The course map is asked for by the drawer's entry.)
    (flags, choice, touch, mut course_map): (
        Res<crate::UiFlags>,
        Res<crate::cars::CarChoice>,
        Res<crate::touch_view::TouchMode>,
        Option<ResMut<crate::course_map::CourseMap>>,
    ),
    (sky_clock, place, mut pane, quit): (
        Option<Res<crate::sky_clock::SkyClock>>,
        Option<Res<crate::sky::Place>>,
        ResMut<crate::records_pane::RecordsPane>,
        Res<crate::esc::QuitCard>,
    ),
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
        model.kb.save(&wheel.keys, choice.persist);
    }
    // (Note mode has the keys.)
    // (The records pane and the quit card have every key while open: no drawer over them.)
    let covered = pane.is_open() || quit.open;
    if covered {
        model.open = false;
    }
    let hotkeys = !ctx.egui_wants_keyboard_input()
        && !flags.frozen
        && !capturing
        && !touch.enabled
        && !covered;
    let fixed = |f: Function| bindings::keyboard().fixed_pressed(&keys, f);
    if fixed(Function::Drawer) && hotkeys {
        model.open = !model.open;
    }
    if fixed(Function::ControllerTab) && hotkeys {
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
        let height = if plots.height > 0.0 {
            (screen.height() - TOP - BOTTOM - plots.height).max(150.0)
        } else {
            (screen.height() - TOP - BOTTOM).max(260.0)
        };
        let page = model.tab == Tab::Controller && gamepad_page::shown(&wheel);
        let width = if page { gamepad_page::WIDTH } else { WIDTH };
        let width = width.min(screen.width() - 16.0);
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
                            (&mut gfx, &mut screen_choice),
                            sky_clock.as_deref().zip(place.as_deref()),
                            &mut reverse,
                            choice.persist,
                            now,
                            &mut toasts,
                            {
                                let c = &mut *cui;
                                (&c.urls[..], c.code.is_some(), &mut c.card)
                            },
                        );
                    });
            });
    } else if !touch.enabled && !course_map.as_ref().is_some_and(|m| m.open) {
        // Edge handle. (The course map has the view to itself.)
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
                        if b.on_hover_text(format!(
                            "Setup drawer ({})",
                            keymap::fixed_label(Function::Drawer)
                        ))
                        .clicked()
                        {
                            model.open = true;
                        }
                    });
            });
    }
    for t in toasts {
        on_screen.shown.push((t, now + 4.0));
    }
    if std::mem::take(&mut model.records_asked) {
        model.open = false;
        pane.asked = true;
    }
    if std::mem::take(&mut model.map_asked) {
        model.open = false;
        if let Some(map) = &mut course_map {
            map.asked = true;
        }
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
    (gfx, screen): (&mut crate::quality::Graphics, &mut crate::screen::Screen),
    sky: Option<(&crate::sky_clock::SkyClock, &crate::sky::Place)>,
    reverse: &mut crate::camera::ReverseSetting,
    persist_car: bool,
    now: f64,
    toasts: &mut Vec<String>,
    tuning: (&[String], bool, &mut bool),
) {
    let def = setups::defaults(sim.cars[0].kind, sim.cars[0].car.params());
    // Header.
    ui.horizontal(|ui| {
        ui.label(
            egui::RichText::new("SETUP")
                .heading()
                .color(YELLOW)
                .strong(),
        );
        let changed = tuning::for_car(sim.cars[0].kind, sim.cars[0].car.params())
            .filter(|(_, t)| setups::differs(t, sim.cars[0].car.params(), def.of(t)))
            .count();
        ui.label(
            egui::RichText::new(format!(
                "{}  |  {}  |  {} changed",
                sim.cars[0].kind.label(),
                sim.cars[0].car.params().engine.name,
                changed
            ))
            .color(DIM)
            .small(),
        );
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            if ui
                .button(format!("close ({})", keymap::fixed_label(Function::Drawer)))
                .clicked()
            {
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
                if !tuning::for_car(sim.cars[0].kind, sim.cars[0].car.params())
                    .any(|(_, t)| t.group == g)
                {
                    continue;
                }
            }
            let changed = match tab {
                Tab::Group(g) => {
                    tuning::for_car(sim.cars[0].kind, sim.cars[0].car.params()).any(|(_, t)| {
                        t.group == g && setups::differs(t, sim.cars[0].car.params(), def.of(t))
                    })
                }
                Tab::Setups | Tab::Records | Tab::CourseMap => false,
                Tab::Controller | Tab::Keyboard => {
                    let set = sim.cars[0].controller.hands().settings();
                    let keys = tab == Tab::Keyboard && !wheel.keys.is_default();
                    keys || tab.figure_groups().any(|g| (0..g.rows().len()).any(|i| own(g, set, i)))
                }
            };
            let mut text = egui::RichText::new(tab.title()).size(12.0);
            if changed {
                text = text.color(YELLOW);
            }
            if ui.selectable_label(model.tab == tab, text).clicked() {
                // (Records open in their own pane, over the game.)
                if tab == Tab::Records {
                    model.records_asked = true;
                    continue;
                }
                if tab == Tab::CourseMap {
                    model.map_asked = true;
                    continue;
                }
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
    model.figure = None;
    if ui.input(|i| i.pointer.any_pressed()) {
        model.refused = None;
    }
    match model.tab {
        Tab::Group(g) => {
            egui::ScrollArea::vertical()
                .id_salt(g.key())
                .max_height(body_h)
                .auto_shrink([false, false])
                .show(ui, |ui| {
                    for (idx, t) in
                        tuning::for_car(sim.cars[0].kind, &sim.cars[0].car.params().clone())
                    {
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
                    screen_rows(ui, screen, gfx);
                    ui.add_space(6.0);
                    // (only with the real sky: `Place` exists where `sky.rs` runs)
                    if let Some((clock, place)) = sky {
                        sky_row(ui, clock, place);
                        ui.add_space(6.0);
                    }
                    reverse_view_row(ui, reverse);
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
                    controller_tab(ui, model, wheel, ffb, sim, now, (persist_car, &mut *toasts));
                    ui.add_space(6.0);
                    // What is the player's and not a device's (the players and their layouts will
                    // join it).
                    ui.label(egui::RichText::new("Player").color(DIM));
                    figure_groups(ui, Shown::Player, model, sim, persist_car, toasts);
                    ui.add_space(6.0);
                    figure_groups(ui, Shown::ControllerTab, model, sim, persist_car, toasts);
                });
        }
        Tab::Keyboard => {
            egui::ScrollArea::vertical()
                .id_salt("keyboard")
                .max_height(body_h)
                .auto_shrink([false, false])
                .show(ui, |ui| {
                    // The feel first: it is what is tuned while driving; the keys follow.
                    figure_groups(ui, Shown::KeyboardTab, model, sim, persist_car, toasts);
                    ui.add_space(6.0);
                    keyboard_tab(ui, &mut model.kb, &mut wheel.keys, persist_car);
                });
        }
        // (Opened over the game: the drawer does not show them.)
        Tab::Records | Tab::CourseMap => {}
    }
    ui.separator();
    // Description of the hovered / selected row, or the latest message.
    // (A figure's comes while no key slot waits for its key or for a yes, and no control for
    // its binding; it goes before the last binding's message, which stays until the next.)
    let waits = match model.tab {
        Tab::Keyboard => model.kb.capture.is_some() || model.kb.confirm.is_some(),
        Tab::Controller => wheel.capture.is_some(),
        _ => true,
    };
    let desc = if let (false, Some(why)) = (waits, &model.refused) {
        egui::RichText::new(why).color(ERROR)
    } else if let (false, Some((g, i))) = (waits, model.figure) {
        let f = g.rows()[i];
        egui::RichText::new(format!("{}: {}", f.path, f.description)).color(DIM)
    } else if model.tab == Tab::Keyboard {
        match &model.kb.message {
            Some((m, err)) => egui::RichText::new(m).color(if *err { ERROR } else { YELLOW }),
            None => egui::RichText::new(
                "Click a key slot, then press the key; x removes the last key of a row. Keys go by their place on the keyboard (US letters shown). Saved in controls/keyboard.json.",
            )
            .color(DIM),
        }
    } else if model.tab == Tab::Controller {
        match (&wheel.capture, &wheel.message) {
            (Some(c), _) => egui::RichText::new(format!("{}: {}", c.func.title(), c.func.prompt())).color(YELLOW),
            (None, Some((m, err))) => egui::RichText::new(m).color(if *err { ERROR } else { YELLOW }),
            (None, None) if pad_shown(wheel) => egui::RichText::new(
                "A gamepad drives by its built-in map, listed under Bindings; its buttons cannot be changed yet.",
            )
            .color(DIM),
            (None, None) if gamepad_page::shown(wheel) && !wheel.devices.is_empty() => {
                egui::RichText::new("Hover a value for its description. Yellow = changed from default.").color(DIM)
            }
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
    let foot = ui.add(egui::Label::new(desc.size(11.5)).wrap());
    if matches!(model.tab, Tab::Keyboard | Tab::Controller) {
        // (Where the files are: under the pointer, not in the line.)
        let mut files = wheel.path.display().to_string();
        for g in model.tab.figure_groups() {
            files += &format!("\n{}", g.file(&crate::paths::dirs().config).display());
        }
        foot.on_hover_text(files);
    }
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
    let flash = ((model.flash_until[idx] - now) / FLASH_SECS).clamp(0.0, 1.0) as f32;
    let look = RowLook {
        label: t.label,
        hover: t.desc,
        unit: t.unit,
        value: model.shown(sim, idx),
        default: (t.get)(defaults),
        range: tuning::range(t, sim.cars[0].kind),
        rebuild: t.rebuild,
        pending: model.pending.is_some_and(|p| p.idx == idx),
        fill: if flash > 0.0 {
            ACCENT.gamma_multiply(0.45 * flash)
        } else {
            egui::Color32::TRANSPARENT
        },
        note: None,
    };
    let done = value_row(ui, span(t), &look);
    if let Some((v, dragging)) = done.set {
        model.edit(sim, idx, v, dragging, now);
    }
    if done.released {
        model.flush(sim, now);
    }
    if done.hovered {
        model.selected = Some(idx);
    }
}

/// How a value's row looks (`value_row`).
#[derive(Default)]
struct RowLook<'a> {
    label: &'a str,
    hover: &'a str,
    unit: &'a str,
    value: f64,
    default: f64,
    range: (f64, f64),
    /// Tagged as rebuilding the car model.
    rebuild: bool,
    /// Shown but not applied yet.
    pending: bool,
    fill: egui::Color32,
    /// A line under the slider; the default is then written beside a changed value.
    note: Option<String>,
}

/// What was done on a row in this frame.
struct RowDone {
    /// The value set, and whether the slider is still held.
    set: Option<(f64, bool)>,
    /// The slider was let go.
    released: bool,
    hovered: bool,
}

/// Draws a value's row: its name and value, the slider with its fine steps, the reset. It
/// changes nothing itself.
fn value_row(ui: &mut egui::Ui, t: Span, look: &RowLook) -> RowDone {
    let &RowLook { default: def, range, .. } = look;
    let unit = if look.unit == "-" { "" } else { look.unit };
    let mut v = look.value;
    let changed = (v - def).abs() > 1e-9 * def.abs().max(1.0);
    let mut done = RowDone { set: None, released: false, hovered: false };
    let resp = egui::Frame::new().fill(look.fill).corner_radius(4.0).inner_margin(egui::Margin::symmetric(4, 2)).show(ui, |ui| {
        ui.horizontal(|ui| {
            let mut label = egui::RichText::new(look.label);
            if changed {
                label = label.color(YELLOW);
            }
            ui.label(label).on_hover_text(look.hover);
            if look.rebuild {
                ui.label(egui::RichText::new("rebuild").size(10.0).color(REBUILD))
                    .on_hover_text("Changing this rebuilds the car model (about 100 ms hitch); a slider drag is applied on release.");
            }
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                let mut txt = format!("{} {}", format_value(t, v), unit);
                if look.note.is_some() && changed {
                    txt = format!("(game {}) {txt}", format_value(t, def));
                }
                let mut txt = egui::RichText::new(txt).monospace();
                txt = if look.pending { txt.color(REBUILD) } else if changed { txt.color(YELLOW) } else { txt };
                ui.label(txt).on_hover_text(format!("default {} {}, range {} .. {}", format_value(t, def), unit, format_value(t, range.0), format_value(t, range.1)));
            });
        });
        ui.horizontal(|ui| {
            let btn = egui::vec2(20.0, 18.0);
            let reset_w = 22.0;
            let slider_w = ui.available_width() - 2.0 * btn.x - reset_w - 3.0 * ui.spacing().item_spacing.x;
            if ui.add_sized(btn, egui::Button::new("-").fill(WIDGET)).on_hover_text("fine step down").clicked() {
                done.set = Some((nudge_in(t, v, false, range), false));
            }
            ui.spacing_mut().slider_width = slider_w.max(60.0);
            let s = ui.add(egui::Slider::new(&mut v, range.0..=range.1).show_value(false));
            if s.changed() {
                done.set = Some((snap_in(t, v, range), s.dragged() || s.is_pointer_button_down_on()));
            }
            done.released = s.drag_stopped();
            if ui.add_sized(btn, egui::Button::new("+").fill(WIDGET)).on_hover_text("fine step up").clicked() {
                done.set = Some((nudge_in(t, v, true, range), false));
            }
            let r = ui.add_enabled(changed, egui::Button::new("R").min_size(egui::vec2(reset_w, 18.0)));
            if r.on_hover_text(format!("reset to default ({} {})", format_value(t, def), look.unit)).clicked() {
                done.set = Some((def, false));
            }
        });
        if let Some(note) = &look.note {
            ui.label(egui::RichText::new(note).size(10.5).color(DIM));
        }
    });
    done.hovered = resp.response.hovered() || ui.rect_contains_pointer(resp.response.rect);
    done
}

/// Whether figure `i` of a group is the player's own in `set`, not the game's.
fn own(g: &dyn FigureGroup, set: &crate::controls::settings::Settings, i: usize) -> bool {
    g.value(set, i) != g.game_value(i)
}

/// The groups of figures that belong at `at`: at the top of the Keyboard tab open, elsewhere
/// each under a header, shut until it is opened.
fn figure_groups(
    ui: &mut egui::Ui,
    at: Shown,
    model: &mut DrawerModel,
    sim: &mut Sim,
    persist: bool,
    toasts: &mut Vec<String>,
) {
    for &g in GROUPS.iter().filter(|g| g.shown() == at) {
        if at == Shown::KeyboardTab {
            ui.add_space(6.0);
            figure_group(ui, g, true, model, sim, persist, toasts);
        } else {
            // (Its title yellow, as its tab's, while a figure in it is the player's own; it
            // then starts open, as its parts do.)
            let set = sim.cars[0].controller.hands().settings();
            let changed = (0..g.rows().len()).any(|i| own(g, set, i));
            let mut title = egui::RichText::new(g.title());
            if changed {
                title = title.color(YELLOW);
            }
            let asked = model.shown_group.is_some_and(|s| s.0 == g.key());
            let header = egui::CollapsingHeader::new(title)
                .id_salt(g.key())
                .default_open(changed || asked)
                .show(ui, |ui| figure_group(ui, g, false, model, sim, persist, toasts));
            if asked && model.shown_group.is_some_and(|s| s.1) {
                header.header_response.scroll_to_me(Some(egui::Align::TOP));
                model.shown_group = Some((g.key(), false));
            }
        }
    }
}

/// A group's figures in `set` back to the game's, the player's file moved aside with `persist`.
fn reset_group(
    g: &dyn FigureGroup,
    set: &mut crate::controls::settings::Settings,
    persist: bool,
    toasts: &mut Vec<String>,
) {
    // (Not without the copy: the figures now in use would be saved over the file.)
    let aside = if persist {
        g.move_aside(&crate::paths::dirs().config)
    } else {
        Ok(None)
    };
    match aside {
        Ok(to) => {
            g.reset(set);
            toasts.extend(
                to.map(|to| format!("{}: reset; yours is kept as {}", g.title(), to.display())),
            );
        }
        Err(e) => toasts.push(format!("{}: not reset: {e}", g.title())),
    }
}

/// The figures of a kind of device or of the aids, a row each: a change is in the hands of
/// every car at once, and saved with the player's files a moment later
/// (`input::save_figures_on_change`). The reset of all moves the player's file aside, unless
/// `persist` is off (tool runs). `titled`: under its own title (a header has it already).
fn figure_group(
    ui: &mut egui::Ui,
    g: &'static dyn FigureGroup,
    titled: bool,
    model: &mut DrawerModel,
    sim: &mut Sim,
    persist: bool,
    toasts: &mut Vec<String>,
) {
    let mut set = *sim.cars[0].controller.hands().settings();
    let before = set;
    ui.horizontal(|ui| {
        if titled {
            ui.label(egui::RichText::new(g.title()).color(DIM));
        }
        let reset = ui.small_button("reset all to the game's");
        if reset.on_hover_text("your file is kept beside, under another name").clicked() {
            reset_group(g, &mut set, persist, toasts);
        }
    });
    // A foldable part for each of the group's (`FigureGroup::parts`). A part with a figure of
    // the player's own starts open, and every part of a group asked for at the start.
    let rows: Vec<_> = g.rows().into_iter().enumerate().collect();
    let asked = model.shown_group.is_some_and(|s| s.0 == g.key());
    for figures in rows.chunk_by(|a, b| a.1.part() == b.1.part()) {
        let name = figures[0].1.part();
        let title = g.parts().iter().find(|p| p.0 == name).map_or(name, |p| p.1);
        egui::CollapsingHeader::new(title)
            .id_salt((g.key(), name))
            .default_open(asked || figures.iter().any(|&(i, _)| own(g, &set, i)))
            .show(ui, |ui| {
                for &(i, f) in figures {
                    let look = RowLook {
                        label: f.label,
                        hover: f.description,
                        unit: "",
                        value: g.value(&set, i),
                        default: g.game_value(i),
                        range: (f.min, f.max),
                        note: Some(format!("{}, {} to {}", f.unit, f.min, f.max)),
                        ..Default::default()
                    };
                    let done = value_row(ui, figure_span(g, i), &look);
                    if let Some((v, _)) = done.set {
                        model.refused = g.set(&mut set, &[(i, v)]).err();
                    }
                    if done.hovered {
                        model.figure = Some((g, i));
                    }
                }
            });
    }
    if set != before {
        sim.set_settings(set);
    }
}

/// Where setups, controller bindings, keys and the last drive's telemetry are stored, with a
/// button that opens the setups folder in the file manager.
fn files_location(ui: &mut egui::Ui, model: &mut DrawerModel, kind: CarKind, now: f64) {
    let dir = setups::car_setups_dir(&model.setups_dir, kind);
    ui.label(egui::RichText::new("Files").color(DIM));
    ui.label(egui::RichText::new(format!("setups ({}): {}", kind.label(), dir.display())).small());
    ui.label(
        egui::RichText::new(format!(
            "controller bindings: {}",
            crate::paths::controls_file().display()
        ))
        .small(),
    );
    ui.label(
        egui::RichText::new(format!(
            "keys: {}",
            crate::paths::keyboard_file(&crate::paths::dirs().config).display()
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
/// next-car key does) and saves the choice (`car.json`). A 4x4 lever is shown under it.
fn car_row(ui: &mut egui::Ui, model: &mut DrawerModel, sim: &mut Sim, persist: bool, now: f64) {
    use crate::transfer_lever as lever;
    ui.label(egui::RichText::new("Car").color(DIM));
    ui.horizontal(|ui| {
        for k in CarKind::all() {
            if ui
                .selectable_label(sim.cars[0].kind == k, k.label())
                .on_hover_text("drive this car (where this one stands; saved for the next run)")
                .clicked()
            {
                model.choose_car(sim, k, persist, now);
            }
        }
    });
    if sim.cars[0].kind.has_transfer() {
        ui.horizontal(|ui| {
            ui.label(egui::RichText::new("4x4 lever").size(12.0));
            let places: Vec<_> = lever::places(&sim.cars[0]).collect();
            for place in places {
                let on = sim.cars[0].car.transfer_place() == place;
                if ui.selectable_label(on, lever::name(&sim.cars[0], place)).clicked() && !on {
                    if let Err(e) = lever::ask(&mut sim.cars[0], place) {
                        model.set_message(e, now, true);
                    }
                }
            }
        });
    }
    // The car's own options (`cars::options`), one row each.
    // Saved with the car chosen.
    let mut changed = false;
    for (i, o) in sim.cars[0].kind.options().iter().enumerate() {
        let row = |ui: &mut egui::Ui| {
            ui.label(egui::RichText::new(&o.label).size(12.0));
            let cur = crate::cars::options::current(&sim.cars[0], i);
            for (j, (label, hover)) in crate::cars::options::choices(&sim.cars[0], i)
                .into_iter()
                .enumerate()
            {
                let r = ui.selectable_label(cur == Some(j), label);
                let r = match hover {
                    Some(h) => r.on_hover_text(h),
                    None => r,
                };
                if r.clicked() && cur != Some(j) {
                    match crate::cars::options::choose(&mut sim.cars[0], i, j) {
                        Ok(save) => changed |= save,
                        Err(e) => model.set_message(e, now, true),
                    }
                }
            }
        };
        // (Many colours: over as many lines as they take.)
        if o.does == crate::cars::options::Role::Paint {
            ui.horizontal_wrapped(row);
        } else {
            ui.horizontal(row);
        }
    }
    if changed && persist {
        if let Err(e) = crate::cars::options::save_now(sim.cars[0].kind, &sim.cars[0]) {
            model.set_message(e, now, true);
        }
    }
}

/// Graphics quality: auto or a fixed preset (see `quality`).
/// The time-of-day row's line: the shown and the real time (the shown date too when the
/// HUD's clock has moved it off today), and the shown day's sunrise and sunset at the scene
/// (Rome time), where a set of bricks says where that is.
pub fn sky_text(shown: f64, real: f64, place: &crate::sky::Place) -> String {
    use crate::solar::{local_hm, rise_set};
    let hm = |t: f64| {
        let (_, h, m) = local_hm(t);
        format!("{h:02}:{m:02}")
    };
    // (The shown Rome day's UTC midnight: sunrise and sunset in Italy fall inside that UTC
    // day.)
    let (day, ..) = local_hm(shown);
    // (sunrise and sunset to the nearest minute, as the almanacs give them)
    let or_none = |t: Option<f64>| t.map(|t| hm(t + 30.0)).unwrap_or_else(|| "none".into());
    let (rise, set) = rise_set(day as f64 * 86_400.0, place.lat, place.lon);
    let date = if day != local_hm(real).0 {
        let (d, y) = crate::instruments::date_words(day);
        format!("{d} {y} ")
    } else {
        String::new()
    };
    let sun = match place.is_known() {
        true => format!("sunrise {} · sunset {}", or_none(rise), or_none(set)),
        false => "no scene bricks read: nothing says where this is".into(),
    };
    format!("shown {date}{} (real {}) · {sun}", hm(shown), hm(real))
}

/// The drawer's time-of-day row: the shown time and when the sun rises and sets on the
/// shown day (the time and the date are set on the HUD's clock).
fn sky_row(ui: &mut egui::Ui, clock: &crate::sky_clock::SkyClock, place: &crate::sky::Place) {
    use crate::sky_clock::now_unix;
    ui.label(egui::RichText::new("Time of day").color(DIM));
    let real = now_unix();
    ui.label(egui::RichText::new(sky_text(clock.shown(real), real, place)).color(DIM));
    ui.label(
        egui::RichText::new(if clock.fixed.is_some() {
            "fixed for this run (--time); moved on the clock, bottom right"
        } else {
            "set on the clock, bottom right: its hands, its date, H D M and NOW"
        })
        .color(DIM),
    );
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

/// How large the scene is drawn, and the window over the whole screen (see `screen`).
fn screen_rows(
    ui: &mut egui::Ui,
    screen: &mut crate::screen::Screen,
    gfx: &mut crate::quality::Graphics,
) {
    use crate::screen::{SceneSize, CAN_FILL};
    ui.label(egui::RichText::new("Scene drawn at most at (lines)").color(DIM));
    ui.horizontal_wrapped(|ui| {
        for s in SceneSize::ALL {
            // (auto says the quality's: a 16:9 picture's lines)
            let text = match (s, gfx.preset.pixel_cap()) {
                (SceneSize::Auto, Some(px)) => {
                    format!("auto ({:.0})", (px as f64 * 9.0 / 16.0).sqrt())
                }
                _ => s.name(),
            };
            let hint = match s {
                SceneSize::Auto => "as the graphics quality says",
                SceneSize::Lines(_) => {
                    "a larger window shows the scene enlarged, under sharp instruments; \
                     fewer lines, more frames a second"
                }
                SceneSize::Full => "every pixel of the window: the heaviest on a large screen",
            };
            if ui
                .selectable_label(screen.scene == s, text)
                .on_hover_text(hint)
                .clicked()
                && screen.scene != s
            {
                screen.choose_scene(s);
                gfx.forget_learned();
            }
        }
    });
    if !CAN_FILL {
        return;
    }
    ui.add_space(6.0);
    let key = keymap::fixed_label(Function::FullScreen);
    ui.label(egui::RichText::new(format!("Window ({key})")).color(DIM));
    ui.horizontal(|ui| {
        for (full, text) in [(false, "window"), (true, "full screen")] {
            if ui.selectable_label(screen.full == full, text).clicked() && screen.full != full {
                screen.choose_full(full);
            }
        }
    });
}

/// What the chase camera does while reversing (see `camera::ReverseView`).
fn reverse_view_row(ui: &mut egui::Ui, reverse: &mut crate::camera::ReverseSetting) {
    use crate::camera::ReverseView;
    ui.label(egui::RichText::new("Reverse view").color(DIM));
    ui.horizontal(|ui| {
        for r in ReverseView::ALL {
            let hint = match r {
                ReverseView::Turn => {
                    "the chase camera swings round to look the way the car reverses; \
                     in the cockpit the driver looks back"
                }
                ReverseView::Overhead => {
                    "the chase camera rises above the car while reversing; \
                     in the cockpit the driver looks back"
                }
                ReverseView::Off => {
                    "the chase camera stays behind the car, the cockpit's driver looks ahead"
                }
            };
            if ui
                .selectable_label(reverse.view == r, r.label())
                .on_hover_text(hint)
                .clicked()
                && reverse.view != r
            {
                reverse.choose(r);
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
    let kind = sim.cars[0].kind;
    if !model.setups_loaded || model.kind != kind {
        model.kind = kind;
        model.refresh_setups();
    }
    ui.label(egui::RichText::new("Engine").color(DIM));
    ui.horizontal(|ui| {
        let cur = setups::engine_code(&sim.cars[0].car.params().engine).to_string();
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
            if setups::is_builtin_only_for(&model.setups_dir, kind, &name) {
                ui.label(egui::RichText::new("built-in").color(DIM).small());
            }
        });
    }
    ui.add_space(6.0);
    files_location(ui, model, kind, now);
    ui.add_space(6.0);
    ui.label(egui::RichText::new("Changed from default").color(DIM));
    let def = setups::defaults(kind, sim.cars[0].car.params());
    let mut any = false;
    for (idx, t) in tuning::for_car(sim.cars[0].kind, &sim.cars[0].car.params().clone()) {
        if !setups::differs(t, sim.cars[0].car.params(), def.of(t)) {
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
                        format_value(span(t), (t.get)(def.of(t))),
                        format_value(span(t), (t.get)(sim.cars[0].car.params()))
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
    model: &mut DrawerModel,
    w: &mut WheelState,
    ffb: &mut crate::ffb::FfbRes,
    sim: &mut Sim,
    now: f64,
    (persist, toasts): (bool, &mut Vec<String>),
) {
    // The gamepad's page asked for by its key (`show_group`): its device is chosen.
    let page = CONTROLLER.key();
    if model.shown_group == Some((page, true)) {
        let pad = w.devices.iter().find(|d| w.shows_the_pad_map(&d.name));
        w.ui_device = pad.map(|d| d.entity);
        model.shown_group = Some((page, false));
    }
    ui.horizontal_wrapped(|ui| devices_row(ui, w));
    if gamepad_page::shown(w) {
        let done = gamepad_page::page(ui, w, sim);
        model.figure = done.hovered.or(model.figure);
        if let Some(changed) = done.changed {
            model.refused = changed.err();
        }
        if done.reset {
            let mut set = *sim.cars[0].controller.hands().settings();
            reset_group(&CONTROLLER, &mut set, persist, toasts);
            sim.set_settings(set);
        }
    } else {
        response_section(ui, w, now);
    }
    // (The page alone, asked for while only a wheel is there: no device's rows to bind.)
    if w.ui_device.is_some() || w.devices.is_empty() {
        device_section(ui, w, ffb, sim, now);
    }
}

/// The devices to choose from, the gamepad's page among them also while none is connected.
fn devices_row(ui: &mut egui::Ui, w: &mut WheelState) {
    let small = |t: String| egui::RichText::new(t).size(12.0);
    ui.label(egui::RichText::new("Devices").color(DIM));
    if !w.devices.iter().any(|d| w.shows_the_pad_map(&d.name)) {
        let none = ui.selectable_label(w.ui_device.is_none(), small("gamepad".into()));
        if none.on_hover_text("none connected").clicked() {
            w.ui_device = None;
        }
    }
    for d in w.devices.clone() {
        let bound = w.profile(&d.name).is_some();
        let guessed = w.profiles.get(&d.name).is_some_and(|p| p.guessed);
        let state = if !d.connected {
            " (disconnected)"
        } else if guessed {
            " [built-in bindings]"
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
}

/// The chosen device: its live values, its bindings and the wheel's settings.
fn device_section(
    ui: &mut egui::Ui,
    w: &mut WheelState,
    ffb: &mut crate::ffb::FfbRes,
    sim: &Sim,
    now: f64,
) {
    let small = |t: String| egui::RichText::new(t).size(12.0);
    if w.devices.is_empty() {
        ui.label(small("none detected: plug the wheel in (Linux: see README for permissions), or run with --pad-debug".into()).color(DIM));
    }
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
    // A gamepad to the reader (`WheelState::shows_the_pad_map`): its rows are the built-in
    // map the game drives by, and not to be bound one by one (a single binding would make
    // it a bound device, and the rest of the map would be gone). A wheel keeps its rows.
    let plain = name.as_ref().is_some_and(|n| w.shows_the_pad_map(n));
    // (A wheel under a name the game does not know as one: its rows on request, device by
    // device.)
    let id = ui.id().with(("bind as a wheel", &name));
    let mut as_wheel = ui.data(|d| d.get_temp::<bool>(id).unwrap_or(false));
    if name.as_ref().is_some_and(|n| w.profile(n).is_none()) && !plain {
        // (Named like a wheel and not bound yet: `wheel::pick_pad` lets it drive by the
        // gamepad's map while no gamepad is there.)
        let note = "not bound yet: read as a gamepad while no gamepad is connected";
        ui.label(small(note.into()).color(DIM));
    }
    if let (true, Some(d)) = (plain, &dev) {
        pad_map_rows(ui, d);
        let text = small("this is a wheel: bind its controls".into());
        ui.checkbox(&mut as_wheel, text)
            .on_hover_text("With a control bound the device is no gamepad any more: only what you bind works.");
        ui.data_mut(|d| d.insert_temp(id, as_wheel));
    }
    // (While a control waits to be bound its rows stay, for their cancel.)
    let rows = !plain || as_wheel || capturing.is_some();
    for f in Func::ALL.into_iter().filter(|_| rows) {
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
    let d_pad = !cfg!(target_arch = "wasm32");
    if rows && d_pad && name.as_ref().is_some_and(|n| w.profile(n).is_some()) {
        let text = "d-pad, where it is not bound: as a gamepad's (start run, restart run, car's own control, minimap)";
        ui.label(small(text.into()).color(DIM));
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
        .on_hover_text("Wheel rotation, lock to lock, that gives the car's full lock. A quick rack is about 1.7 turns (612 deg); a G29 starts at 900, all of its travel.")
        .changed();
    changed |= ui
        .add(
            egui::Slider::new(&mut s.brake_gamma, 0.5..=3.0)
                .step_by(0.05)
                .text(small("brake gamma".into())),
        )
        .on_hover_text("Brake pedal curve: 1 linear, above 1 finer control at light pressure, below 1 more brake at light pressure. The response curve below comes after it.")
        .changed();
    if changed {
        w.set_own_settings(s);
        w.mark_dirty(now);
    }
    ui.label(
        small(format!(
            "1:1 steering: {:.0} deg of wheel each way = {:.1} deg at the road wheels (full lock). No input aids with a wheel.",
            s.lock_deg / 2.0,
            sim.cars[0].car.info().full_lock_deg.abs()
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

/// The keys no layout can have, as the game's keyboard file has them: what each is fixed for,
/// those kept free, and those that work the replay.
fn fixed_note() -> String {
    let keyboard = bindings::keyboard();
    let has_keys = |f: &Function| !keyboard.fixed(*f).is_empty();
    let always = Function::ALL
        .into_iter()
        .filter(|f| f.acts_always() && has_keys(f))
        .filter(|f| *f != Function::FullScreen || crate::screen::CAN_FILL);
    let always: Vec<String> = always
        .map(|f| format!("{} ({})", keymap::fixed_label(f), f.def().title))
        .collect();
    let kept: Vec<&str> = keyboard.reserved().collect();
    let mut replay: Vec<String> = Vec::new();
    for f in Function::ALL.into_iter().filter(|f| f.is_the_replays()) {
        for k in keyboard.fixed(f) {
            let name = keymap::bind_text(*k);
            if !replay.contains(&name) {
                replay.push(name);
            }
        }
    }
    format!(
        "One key per action in each layout. Fixed: {}; kept free: {}. While replaying, {} work the replay.",
        always.join(", "),
        kept.join(", "),
        replay.join(", ")
    )
}

/// A layout's name as the head of its column: with a capital.
fn column_head(layout: &str) -> String {
    let mut letters = layout.chars();
    let first = letters.next().into_iter().flat_map(char::to_uppercase);
    first.chain(letters).collect()
}

/// The width of the Keyboard tab's column of names.
const NAMES_W: f32 = 150.0;
/// The size of a key slot there.
const SLOT: egui::Vec2 = egui::vec2(78.0, 20.0);

/// The Keyboard tab: every action the keyboard offers with its key in each layout as keycaps, in
/// the help screen's groups; a column for each layout, under its name. Click a slot and press a
/// key; x removes the row's last key. A change is saved at once, unless `persist` is off (tool
/// runs).
fn keyboard_tab(ui: &mut egui::Ui, kb: &mut KeyEdit, map: &mut KeyMap, persist: bool) {
    let small = |t: String| egui::RichText::new(t).size(12.0);
    ui.label(small(fixed_note()).color(DIM));
    let mut changed = false;
    ui.add_space(6.0);
    ui.horizontal(|ui| {
        ui.allocate_exact_size(egui::vec2(NAMES_W, SLOT.y), egui::Sense::hover());
        for layout in map.layouts() {
            let head = small(column_head(&layout.name)).color(YELLOW);
            ui.add_sized(SLOT, egui::Label::new(head));
        }
    });
    for (title, functions) in KEYBOARD_GROUPS {
        ui.add_space(6.0);
        ui.label(egui::RichText::new(title).color(DIM));
        for &a in functions {
            ui.horizontal(|ui| {
                // (Left-aligned in a fixed column, so the key slots line up.)
                ui.allocate_ui_with_layout(
                    egui::vec2(NAMES_W, SLOT.y),
                    egui::Layout::left_to_right(egui::Align::Center),
                    |ui| {
                        ui.set_width(NAMES_W);
                        ui.add(
                            egui::Label::new(small(a.def().title.into()).color(TEXT)).truncate(),
                        );
                    },
                );
                for (slot, key) in map.binds(a).into_iter().enumerate() {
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
                if let Some(last) = map.last(a) {
                    let ok = !(a.driving() && map.count(a) == 1);
                    let b = ui.add_enabled(ok, egui::Button::new(small("x".into())).fill(WIDGET));
                    let b = if ok {
                        b.on_hover_text(format!(
                            "remove {}",
                            map.binds(a)[last]
                                .map(keymap::bind_text)
                                .unwrap_or_default()
                        ))
                    } else {
                        b.on_disabled_hover_text("a driving control keeps at least one key")
                    };
                    if b.clicked() {
                        match map.clear(a, last) {
                            Ok(()) => {
                                changed = true;
                                kb.message =
                                    Some((format!("{}: {}", a.def().title, map.label(a)), false));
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
                            small(format!(
                                "{} is {}'s key.",
                                keymap::bind_text(k),
                                o.def().title
                            ))
                            .color(YELLOW),
                        );
                        if ui
                            .add(
                                egui::Button::new(small("take it".into()).color(ACCENT))
                                    .fill(WIDGET),
                            )
                            .clicked()
                        {
                            changed |= kb.take_it(map);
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
        let at_default = map.is_default();
        if ui
            .add_enabled(
                !at_default,
                egui::Button::new(small("Reset to defaults".into())).fill(WIDGET),
            )
            .clicked()
        {
            *map = KeyMap::default();
            kb.cancel();
            kb.message = Some(("keys back to the defaults".into(), false));
            changed = true;
        }
        if at_default {
            ui.label(small("default keys".into()).color(DIM));
        }
    });
    if changed {
        kb.save(map, persist);
    }
}

/// One key slot of the Keyboard tab: the key as a keycap, "+" when empty, "press a key"
/// while armed.
fn key_slot(ui: &mut egui::Ui, key: Option<keymap::Bind>, armed: bool) -> egui::Response {
    let size = SLOT;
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

/// Response curves of a bound wheel or pedals (nothing without one): `max` and `curve` per control,
/// a curve plot with the live input, and the half / three-quarter values.
fn response_section(ui: &mut egui::Ui, w: &mut WheelState, now: f64) {
    use crate::controls::shaping::curve::{Control, Response};
    let small = |t: String| egui::RichText::new(t).size(12.0);
    let Some(target) = w.response_target() else {
        return;
    };
    ui.add_space(6.0);
    ui.label(egui::RichText::new("Response of the wheel and pedals").color(DIM));
    ui.horizontal_wrapped(|ui| {
        ui.label(small("editing:".into()).color(DIM));
        for n in w.driving_devices() {
            let short: String = n.chars().take(30).collect();
            let label = ui.selectable_label(target == n, small(short).color(YELLOW));
            if label.on_hover_text(n.as_str()).clicked() {
                w.response_pick = Some(n);
            }
        }
    });
    let target = w.response_target().unwrap_or(target);
    ui.label(
        small(format!(
            "Travel (x) to output (y): bound device \"{target}\". The keyboard and the gamepad are \
             not affected."
        ))
        .color(DIM),
    );
    let mut resp = w.response.device(&target);
    let mut changed = false;
    for c in Control::ALL {
        let live = w.live_wheel[c.idx()].as_ref();
        let live = live.filter(|(d, _)| *d == target).map(|(_, x)| x.abs());
        let curve = resp.get_mut(c);
        ui.add_space(4.0);
        ui.horizontal(|ui| {
            curve_plot(ui, *curve, live.map(|x| x.clamp(0.0, 1.0)));
            ui.vertical(|ui| {
                ui.label(egui::RichText::new(c.title()).size(13.0).color(TEXT));
                ui.spacing_mut().slider_width = 110.0;
                let hint = match c {
                    Control::Steer => "Output at full travel. Steering: the largest share of full lock.",
                    _ => "Output at full travel: caps the pedal.",
                };
                changed |= ui
                    .add(egui::Slider::new(&mut curve.max, crate::controls::shaping::curve::MAX_MIN..=1.0).step_by(0.01).fixed_decimals(2).text(small("max".into())))
                    .on_hover_text(hint)
                    .changed();
                changed |= ui
                    .add(egui::Slider::new(&mut curve.curve, 0.0..=1.0).step_by(0.01).fixed_decimals(2).text(small("curve".into())))
                    .on_hover_text("Shape: 0 linear, 0.5 progressive, 1 strongly progressive (gentle over most of the travel, the rest at the end).")
                    .changed();
                ui.label(small(format!("half travel = {:.0} %", 100.0 * curve.apply(0.5))).color(YELLOW));
                ui.label(small(format!("three quarters = {:.0} %", 100.0 * curve.apply(0.75))).color(YELLOW));
            });
        });
    }
    ui.horizontal(|ui| {
        let default = w.response.default_for(&target);
        let at_default = resp == default;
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
        let d = if default == Response::LINEAR {
            "default: linear, max 1.00".into()
        } else {
            // (Each has the whole output: steering, throttle, brake.)
            let [s, t, b] = default.curves.map(|c| c.curve);
            format!("default: curves {s:.2}, {t:.2}, {b:.2}")
        };
        ui.label(small(d).color(DIM));
    });
    if changed {
        w.response.set(&target, resp);
        w.mark_dirty(now);
    }
}

/// About 120 x 120 px curves plot: axes 0..1, a faint linear diagonal, the curve, and a dot at
/// the current travel and output.
fn curve_plot(ui: &mut egui::Ui, c: crate::controls::shaping::curve::Curve, live: Option<f64>) {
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

/// A bar filled from the left to `share` (0..1).
fn share_bar(ui: &mut egui::Ui, share: f32, width: f32, colour: egui::Color32) {
    let (rect, _) = ui.allocate_exact_size(egui::vec2(width.max(20.0), 12.0), egui::Sense::hover());
    let p = ui.painter();
    p.rect_filled(rect, 3.0, egui::Color32::from_gray(30));
    let mut r = rect;
    r.set_right(rect.left() + rect.width() * share.clamp(0.0, 1.0));
    p.rect_filled(r, 3.0, colour);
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
    let mut s = *w.force_of(&key);
    let before = s;
    let mut on = s.enabled;
    if ui
        .checkbox(&mut on, egui::RichText::new("force feedback on").size(14.0))
        .changed()
    {
        s.switch(on);
    }
    if let Some(why) = w.no_force_because(&key).filter(|_| s.enabled && !ffb.demo) {
        ui.label(small(why).color(YELLOW));
    }
    ui.horizontal(|ui| {
        ui.label(small("pulls the wrong way?").color(DIM));
        if ui
            .add(egui::Button::new(small("Test direction")).fill(WIDGET))
            .on_hover_text(format!(
                "Pulls the wheel LEFT, then RIGHT ({}). A free rim turns some 40 degrees each way.",
                crate::ffb::test_words()
            ))
            .clicked()
        {
            ffb.play_test();
        }
        let mut invert = s.invert;
        if ui.checkbox(&mut invert, small("invert")).changed() {
            s.reverse();
            // (The question was about the direction before.)
            ffb.awaiting_confirm = false;
        }
    });
    if ffb.awaiting_confirm && ffb.test_running() {
        ui.label(small("Testing: a pull LEFT, then a pull RIGHT ...").color(YELLOW));
        ui.ctx().request_repaint();
    } else if ffb.awaiting_confirm {
        ui.label(small("Did the wheel pull LEFT, then RIGHT?").color(YELLOW));
        ui.horizontal(|ui| {
            if ui
                .add(egui::Button::new(small("felt left then right")).fill(WIDGET))
                .clicked()
            {
                s.confirmed = true;
                ffb.awaiting_confirm = false;
                w.message = Some(("the direction is right".into(), false));
            }
            if ui
                .add(egui::Button::new(small("reversed")).fill(WIDGET))
                .clicked()
            {
                s.reverse();
                ffb.awaiting_confirm = false;
                w.message = Some((
                    "direction turned round and saved: Test direction again to check".into(),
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
    }
    ui.spacing_mut().slider_width = 150.0;
    let peak = ffb.status.peak_nm;
    // (Every slider here clamps and rounds only what is edited: a saved value the slider
    // would show rounded stays as it is, and is not saved again by just being drawn.)
    let edits = egui::SliderClamping::Edits;
    ui.add(
        egui::Slider::new(&mut s.strength, 0.0..=crate::ffb::STRENGTH_MAX)
            .logarithmic(true)
            .smallest_positive(0.005)
            .clamping(edits)
            .min_decimals(3)
            .max_decimals(4)
            .text(small("strength")),
    )
    .on_hover_text(format!(
        "The car's steering-column torque, scaled for this wheel: motor force = torque x strength / \
         {peak} Nm (the wheel's peak torque). 1.00 is the car's torque 1:1, as far as the wheel can \
         give it; lower values fit the car's larger torques into the wheel's range."
    ));
    ui.add(
        egui::Slider::new(&mut s.limit, crate::ffb::LIMIT_MIN..=crate::ffb::LIMIT_MAX)
            .clamping(edits)
            .min_decimals(2)
            .max_decimals(3)
            .text(small("force limit")),
    )
    .on_hover_text(format!(
        "The most the wheel is ever asked for while driving, as a fraction of its motor. The soft \
         limit starts at {:.0} % of it and approaches it smoothly. (Aids and damping come on top, \
         under the {:.0} % cap.)",
        crate::ffb::SOFT_KNEE * 100.0,
        crate::ffb::HARD_CAP * 100.0
    ));
    let scale = if s.strength > 0.0 && peak > 0.0 {
        format!(
            "1 Nm at the car = {:.1} % of the motor; soft limit from {:.0} Nm, limit {:.0} %",
            100.0 * s.strength / peak,
            crate::ffb::SOFT_KNEE * s.limit * peak / s.strength,
            100.0 * s.limit
        )
    } else {
        "strength 0: no steering force".into()
    };
    ui.label(small(&scale).color(DIM));
    ui.horizontal(|ui| {
        let warn = ffb.clip_share > crate::ffb::CLIP_WARN;
        let colour = if warn { YELLOW } else { DIM };
        let hover = format!(
            "Share of the last {:.0} s in which the car asked for more than the wheel's linear range \
             ({:.0} % of the motor, {:.0} % of the force limit), so the soft limit was shaping the \
             force and detail was lost. A little in hard corners is normal; if it stays high, lower \
             the strength or raise the force limit.",
            crate::ffb::CLIP_WINDOW_S,
            crate::ffb::SOFT_KNEE * s.limit * 100.0,
            crate::ffb::SOFT_KNEE * 100.0
        );
        ui.label(small("clipping").color(DIM)).on_hover_text(&hover);
        share_bar(
            ui,
            ffb.clip_share,
            ui.available_width() - 150.0,
            if warn { YELLOW } else { ACCENT },
        );
        ui.label(
            small(&format!(
                "{:>3.0} % of the last {:.0} s",
                ffb.clip_share * 100.0,
                crate::ffb::CLIP_WINDOW_S
            ))
            .color(colour)
            .monospace(),
        )
        .on_hover_text(format!(
            "{hover}\nNow the car asks for {:+.2} of the motor.",
            ffb.demand
        ));
    });
    ui.label(
        egui::RichText::new("Shaping")
            .size(12.0)
            .strong()
            .color(DIM),
    );
    ui.label(
        small(&format!(
            "soft limit: linear to {:.0} % of the force limit, then easing towards it; cap {:.0} %",
            crate::ffb::SOFT_KNEE * 100.0,
            crate::ffb::HARD_CAP * 100.0
        ))
        .color(DIM),
    )
    .on_hover_text(
        "Fixed shape. Forces above the knee are compressed smoothly rather than cut flat, so a \
         change near the limit can still be felt. The cap is the most ever sent, aids included.",
    );
    ui.add(
        egui::Slider::new(&mut s.damping, 0.0..=crate::ffb::DAMPING_MAX)
            .clamping(edits)
            .min_decimals(3)
            .max_decimals(4)
            .text(small("damping")),
    )
    .on_hover_text(
        "Resists fast wheel movement: a force against the wheel's speed, in motor fraction per rad/s. \
         It stands in for the friction of a real steering column, which the steering model lacks.",
    );
    ui.add(
        egui::Slider::new(&mut s.min_force, 0.0..=crate::ffb::MIN_FORCE_MAX)
            .clamping(edits)
            .min_decimals(2)
            .max_decimals(3)
            .text(small("min force")),
    )
    .on_hover_text(
        "Lifts small forces past the motor's deadband, where a geared wheel would give nothing. \
         0 = off.",
    );
    ui.label(
        small(&format!(
            "slew limit {:.0} full scales / s; steering torque filtered at {:.0} Hz",
            crate::ffb::SLEW,
            crate::sim::FFB_CUTOFF_HZ
        ))
        .color(DIM),
    )
    .on_hover_text(
        "Fixed. The force changes at most this fast (no knocks from a sudden change), and the \
         car's torque is smoothed above 35 Hz, where the physics' steps would be felt as buzz.",
    );
    ui.label(
        egui::RichText::new("Aids (not physics)")
            .size(12.0)
            .strong()
            .color(DIM),
    );
    ui.horizontal(|ui| {
        ui.checkbox(&mut s.centring_on, small("standstill centring"))
            .on_hover_text(
                "Aid: standstill centring (the tyre model gives no usable torque below walking \
                 pace). A gentle spring with friction that fades out by 3 m/s.",
            );
        ui.add_enabled(
            s.centring_on,
            egui::Slider::new(&mut s.centring, 0.0..=crate::ffb::CENTRING_MAX)
                .clamping(edits)
                .min_decimals(2)
                .max_decimals(3),
        )
        .on_hover_text("Spring at full lock, fraction of the motor.");
    });
    ui.horizontal(|ui| {
        ui.checkbox(&mut s.rumble_on, small("slide rumble")).on_hover_text(
            "Aid: a vibration (25-35 Hz) added while the REAR tyres slide: mean rear slip angle over \
             7 deg, or rear wheelspin / lock-up over 25 % slip. It stands in for what a real driver \
             feels through the seat; it is not a steering force and does not change the car.",
        );
        ui.add_enabled(
            s.rumble_on,
            egui::Slider::new(&mut s.slide_rumble, 0.0..=crate::ffb::RUMBLE_MAX)
                .clamping(edits)
                .min_decimals(2)
                .max_decimals(3),
        )
        .on_hover_text("Peak amplitude, fraction of the motor; grows with the slide up to this.");
    });
    ui.horizontal(|ui| {
        ui.label(small(if ffb.status.testing { "test" } else { "force" }).color(DIM));
        centred_bar(ui, ffb.status.force, ui.available_width() - 60.0);
        ui.label(small(&format!("{:+.2}", ffb.status.force)).monospace());
    });
    if s != before {
        w.ffb.insert(key, s);
        w.mark_dirty(now);
    }
}

/// Whether the device shown in the Controller tab is listed by the gamepad's built-in map.
fn pad_shown(w: &WheelState) -> bool {
    let shown = w.ui_device.and_then(|e| w.device(e));
    shown.is_some_and(|d| w.shows_the_pad_map(&d.name))
}

/// The built-in map of a plain gamepad (`gamepad::PAD_MAP`), a row for each function with its
/// inputs and whether one of them is on; then the wheel's functions it has no input for.
fn pad_map_rows(ui: &mut egui::Ui, d: &crate::wheel::Device) {
    use crate::gamepad::{PadIn, MAP_PAD, PAD_GLOBE, PAD_MAP};
    let small = |t: String| egui::RichText::new(t).size(12.0);
    let row = |ui: &mut egui::Ui, title: &str, inputs: String, live: &str| {
        ui.horizontal(|ui| {
            ui.add_sized([118.0, 18.0], egui::Label::new(small(title.into()).monospace()).truncate());
            ui.add_sized([150.0, 18.0], egui::Label::new(small(inputs).monospace()).truncate());
            ui.label(small(live.into()).monospace().color(YELLOW));
        });
    };
    ui.label(small("built in: a gamepad's buttons can be changed once bindings are read from files".into()).color(DIM));
    // (A row for each function of `map`; those listed.)
    let list = |ui: &mut egui::Ui, map: &'static [(PadIn, Function)]| {
        let mut seen: Vec<Function> = Vec::new();
        for &(_, f) in map {
            if seen.contains(&f) {
                continue;
            }
            seen.push(f);
            let of_f = || map.iter().filter(move |(_, g)| *g == f).map(|(i, _)| *i);
            let inputs = of_f().map(|i| i.label()).collect::<Vec<_>>().join(", ");
            let on = of_f().any(|i| d.value(i.source()).is_some_and(|v| i.on(v)));
            row(ui, f.def().title, inputs, if on { "ON" } else { "-" });
        }
        seen
    };
    let seen = list(ui, &PAD_MAP);
    for f in Func::ALL {
        let g = Function::from(f);
        if !seen.contains(&g) && !PAD_GLOBE.iter().any(|(_, on)| *on == g) {
            row(ui, f.title(), "not on a gamepad".into(), "");
        }
    }
    ui.label(small("on the globe:".into()).color(DIM));
    list(ui, &PAD_GLOBE);
    ui.label(small("on the course map:".into()).color(DIM));
    list(ui, &MAP_PAD);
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
        // Moved to another day by the HUD's clock: the shown date is named.
        assert!(sky_text(
            unix_from_local(2027, 6, 21, 14, 46),
            unix_from_local(2026, 12, 17, 14, 46),
            &place
        )
        .starts_with("shown 21 JUN 2027 14:46 (real 14:46)"));
        // No place known: no sunrise of one.
        let t = unix_from_local(2026, 12, 17, 14, 46);
        assert_eq!(
            sky_text(t, t, &crate::sky::Place::default()),
            "shown 14:46 (real 14:46) · no scene bricks read: nothing says where this is"
        );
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
        assert_eq!(Tab::all().len(), Group::ALL.len() + 5);
        assert_eq!(Tab::from_key("keyboard"), Some(Tab::Keyboard));
        assert_eq!(Tab::from_key("records"), Some(Tab::Records));
    }

    #[test]
    fn step_format_snap() {
        let f = |n| span(tuning::find(n).unwrap());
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
        // The keyboard's powers step by whole numbers.
        for g in GROUPS {
            for (i, f) in g.rows().into_iter().enumerate() {
                let whole = f.unit == "exponent" && g.shown() == Shown::KeyboardTab;
                assert_eq!(figure_span(*g, i).2, whole, "{}", g.name(i));
                let v = g.game_value(i);
                let shown: f64 = format_value(figure_span(*g, i), v).parse().unwrap();
                assert!((shown - v).abs() < 1e-9, "{}: {v} shown as {shown}", g.name(i));
            }
        }
        for t in tuning::registry() {
            let s = step(span(t));
            assert!(
                s > 0.0 && (t.max - t.min) / s >= 10.0 && (t.max - t.min) / s <= 400.0,
                "{} step {s}",
                t.name
            );
            let d = (t.get)(&crate::cars::CarKind::Scheggia.params());
            assert!(nudge(span(t), d, true) > d || d >= t.max, "{}", t.name);
            assert!(nudge(span(t), d, false) < d || d <= t.min, "{}", t.name);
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
        kb.start(Function::Camera, 1);
        assert!(!kb.key(&mut m, K::Escape));
        assert!(kb.capture.is_none());
        assert_eq!(m, KeyMap::default());
        // A fixed key is refused with a message; the slot still waits.
        kb.start(Function::Camera, 1);
        for k in [K::KeyH, K::F1, K::F3, K::F12, K::Tab] {
            assert!(!kb.key(&mut m, k));
            assert!(kb
                .message
                .as_ref()
                .is_some_and(|x| x.1 && x.0.contains("fixed")));
            assert_eq!(kb.capture, Some((Function::Camera, 1)));
        }
        // A free key binds.
        assert!(kb.key(&mut m, K::KeyZ));
        assert_eq!(
            m.keys(Function::Camera).collect::<Vec<_>>(),
            [K::KeyC, K::KeyZ]
        );
        assert!(kb.capture.is_none());
        // Another action's key: says whose, waits for the click.
        kb.start(Function::Camera, 1);
        assert!(!kb.key(&mut m, K::KeyB));
        assert_eq!(
            kb.confirm,
            Some((Function::Camera, 1, K::KeyB.into(), Function::Body))
        );
        assert!(kb
            .message
            .as_ref()
            .is_some_and(|x| x.0.contains("body view")));
        assert_eq!(m.keys(Function::Body).collect::<Vec<_>>(), [K::KeyB]);
        assert!(kb.take_it(&mut m));
        assert_eq!(
            m.keys(Function::Camera).collect::<Vec<_>>(),
            [K::KeyC, K::KeyB]
        );
        assert_eq!(m.count(Function::Body), 0);
        assert!(kb
            .message
            .as_ref()
            .is_some_and(|x| x.0.contains("no key now")));
        // The last key of a driving control cannot be taken.
        m.clear(Function::Brake, 1).unwrap();
        kb.start(Function::Pause, 0);
        assert!(!kb.key(&mut m, K::ArrowDown));
        assert!(kb.capture.is_none() && kb.confirm.is_none());
        assert_eq!(m.keys(Function::Brake).collect::<Vec<_>>(), [K::ArrowDown]);
        // A replay key on a one-shot action: bound, with a word about replaying.
        kb.start(Function::Pause, 1);
        assert!(kb.key(&mut m, K::Home));
        assert!(kb.message.as_ref().is_some_and(|x| x.0.contains("replay")));
    }

    /// The tab's words come from the keyboard's file: the fixed keys with what they do, those
    /// kept free, the replay's; and each column has its layout's name.
    #[test]
    fn the_keyboard_tabs_words_are_the_files() {
        let said = fixed_note();
        for part in [
            "H or F1 (help)",
            "Tab (setup drawer)",
            "Esc (quit)",
            "kept free: F4-F10, F13-F35.",
            "Home, End work the replay",
        ] {
            assert!(said.contains(part), "{part}: {said}");
        }
        let map = KeyMap::default();
        let heads = map.layouts().each_ref().map(|l| column_head(&l.name));
        assert_eq!(heads, ["Arrows", "Letters"]);
        assert_eq!(column_head(""), "");
    }

    /// The tab gives a key to the layout of the slot that was clicked, the other one empty or
    /// not.
    #[test]
    fn a_key_goes_to_the_column_it_was_given_in() {
        use bevy::prelude::KeyCode as K;
        let (mut kb, mut m) = (KeyEdit::default(), KeyMap::default());
        m.clear(Function::Camera, 0).unwrap();
        assert_eq!(m.last(Function::Camera), None);
        kb.start(Function::Camera, 1);
        assert!(kb.key(&mut m, K::KeyZ));
        assert_eq!(m.binds(Function::Camera), [None, Some(K::KeyZ.into())]);
        assert_eq!(m.last(Function::Camera), Some(1));
        // Its own key in the other column: it moves there.
        kb.start(Function::Camera, 0);
        assert!(kb.key(&mut m, K::KeyZ));
        assert_eq!(m.binds(Function::Camera), [Some(K::KeyZ.into()), None]);
        assert_eq!(m.last(Function::Camera), Some(0));
        kb.start(Function::Camera, 0);
        assert!(!kb.key(&mut m, K::KeyZ), "there already: nothing to save");
        // A key of the globe's for the screenshot: refused as any fixed key, the slot waits.
        kb.start(Function::Screenshot, 0);
        assert!(!kb.key(&mut m, K::Home));
        let said = kb.message.as_ref().unwrap();
        let words = "Home is the globe's, and \"screenshot + notes\" works there too";
        assert_eq!(*said, (words.to_string(), true));
        assert_eq!(kb.capture, Some((Function::Screenshot, 0)));
    }

    /// A key changed in the tab is in the player's file at once, and is what the next run starts
    /// on. A file with a mistake in it that is replaced is kept, and the tab says where.
    #[test]
    fn a_changed_key_reaches_the_file() {
        use bevy::prelude::KeyCode as K;
        let dir = std::env::temp_dir().join(format!("m7-tab-keys-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let (mut kb, mut m) = (KeyEdit::default(), KeyMap::default());
        kb.start(Function::Camera, 1);
        assert!(kb.key(&mut m, K::KeyZ));
        kb.save_under(&dir, &m);
        assert_eq!(settings::player_keys(&dir), m);
        assert!(kb.message.as_ref().is_some_and(|x| !x.0.contains("saved")));

        std::fs::write(crate::paths::keyboard_file(&dir), "broken").unwrap();
        kb.start(Function::Camera, 0);
        assert!(kb.key(&mut m, K::Digit1));
        kb.save_under(&dir, &m);
        assert_eq!(settings::player_keys(&dir), m);
        let said = kb.message.as_ref().unwrap();
        assert!(!said.1 && said.0.contains("before-reset"), "{said:?}");
        let _ = std::fs::remove_dir_all(&dir);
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
        kb.start(Function::Camera, 1);
        keys.press(cmd);
        assert!(!kb.capture_keys(&mut m, &keys), "the modifier alone waits");
        assert_eq!(kb.capture, Some((Function::Camera, 1)));
        keys.clear();
        keys.press(K::KeyU);
        assert!(kb.capture_keys(&mut m, &keys));
        assert_eq!(
            m.binds(Function::Camera),
            [Some(K::KeyC.into()), Some(keymap::Bind::cmd(K::KeyU))]
        );
        assert!(kb.capture.is_none());
        // The modifier pressed and let go alone: it is the key.
        keys.release_all();
        keys.clear();
        kb.start(Function::Body, 1);
        keys.press(cmd);
        assert!(!kb.capture_keys(&mut m, &keys));
        keys.clear();
        keys.release(cmd);
        assert!(kb.capture_keys(&mut m, &keys));
        assert_eq!(m.binds(Function::Body)[1], Some(cmd.into()));
    }

    /// The rows an outside change flashes on car `kind` (`change`: through the MCP path).
    fn flashed_after(kind: CarKind, change: (&str, f64)) -> Vec<usize> {
        let mut sim = Sim::new();
        sim.set_car(0, kind);
        let mut m = DrawerModel {
            setups_dir: std::env::temp_dir().join(format!("m7-drawer-own-{}", std::process::id())),
            ..Default::default()
        };
        m.update(&mut sim, 0.0, false);
        m.update(&mut sim, 1.0, false);
        setups::apply_changes(&mut sim, &[change]).unwrap();
        m.update(&mut sim, 2.0, false);
        (0..tuning::all().len())
            .filter(|&i| m.flash_until[i] > 2.0)
            .collect()
    }

    #[test]
    fn an_outside_change_flashes_only_the_driven_cars_rows() {
        let pressure = |i: usize| tuning::is_pressure(&tuning::all()[i]);
        // On the cup hatchback: its own front pressure, never the city car's of that name.
        let kind = CarKind::Peperina;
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
            CarKind::Scheggia,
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
        let (gen, (p, _)) = (sim.cars[0].car_gen, sim.layout.spawn);
        sim.teleport(0, [p[0] + 30.0, p[1]], 0.0);
        m.choose_car(&mut sim, CarKind::Scheggia, false, 1.0);
        assert_eq!(sim.cars[0].car_gen, gen, "the same car is left alone");
        assert!(sim.cars[0].car.chassis_pose().translation.x - p[0] > 20.0);
        m.choose_car(&mut sim, CarKind::Piera, false, 2.0);
        assert_eq!(
            (sim.cars[0].kind, m.kind),
            (CarKind::Piera, CarKind::Piera)
        );
        assert_eq!(m.car_gen, sim.cars[0].car_gen);
        assert!((sim.cars[0].car.chassis_pose().translation.x - (p[0] + 30.0)).abs() < 1e-6);
        assert!(m.message.is_none());
    }

    #[test]
    fn apply_debounce_flash_and_errors() {
        let mut sim = Sim::new();
        let mut m = DrawerModel {
            setups_dir: std::env::temp_dir().join(format!("m7-drawer-test-{}", std::process::id())),
            ..Default::default()
        };
        let get = |sim: &Sim, n: &str| (tuning::find(n).unwrap().get)(sim.cars[0].car.params());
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
        setups::apply_changes(&mut sim, &[("front.arb_rate", 9000.0)]).unwrap();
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

#[cfg(test)]
mod keyboard_feel_tests {
    use super::*;
    use crate::controls::figures::find;
    use crate::controls::settings::Settings;

    /// The groups at each of `at` drawn three times on a sim with the figures `to`: it changes
    /// nothing and says nothing.
    fn drawn(at: &[Shown], to: &[(&str, f64)]) {
        let mut sim = Sim::new();
        let mut set = *sim.cars[0].controller.hands().settings();
        for &(name, x) in to {
            let (g, i) = find(name).unwrap();
            g.set(&mut set, &[(i, x)]).unwrap();
        }
        sim.set_settings(set);
        let (mut model, mut toasts) = (DrawerModel::default(), Vec::new());
        let ctx = egui::Context::default();
        // (Every header open, so what is folded is drawn too.)
        ctx.memory_mut(|m| m.set_everything_is_visible(true));
        for _ in 0..3 {
            let _ = ctx.run_ui(egui::RawInput::default(), |ui| {
                for &at in at {
                    figure_groups(ui, at, &mut model, &mut sim, false, &mut toasts);
                }
            });
        }
        assert_eq!(sim.cars[0].controller.hands().settings(), &set);
        assert!(toasts.is_empty() && model.figure.is_none() && model.refused.is_none());
    }

    /// The rows are drawn (the steering's, open for its changed figures), and drawing changes
    /// nothing.
    #[test]
    fn drawing_does_not_change_the_figures() {
        let to = [("keyboard.steer.reach_halves_at", 61.234567), ("keyboard.steer.reach_sharpness", 2.5)];
        drawn(&[Shown::KeyboardTab], &to);
    }

    /// The same for the Controller tab's groups: the aids' and the wheel's. (The gamepad's: `gamepad_page`.)
    #[test]
    fn drawing_does_not_change_the_controller_tabs_figures() {
        let to = [
            ("wheel.handbrake.pull_speed", 7.654321),
            ("aids.traction.acts_above_slip", 0.1234567),
        ];
        drawn(&[Shown::Player, Shown::ControllerTab], &to);
    }

    /// The page asked for by its key chooses the gamepad, also beside a wheel, and leaves later
    /// choices alone; its reset puts the figures back, and with nothing to be saved touches no file.
    #[test]
    fn the_gamepads_page_is_opened_and_reset() {
        let mut sim = Sim::new();
        let mut w = WheelState::load(std::env::temp_dir().join("m7-page-test-none.json"));
        let mut world = World::new();
        let (wheel, pad) = (world.spawn_empty().id(), world.spawn_empty().id());
        w.connect(
            wheel,
            "G29 Driving Force Racing Wheel",
            Some(0x046d),
            Some(0xc24f),
        );
        w.connect(pad, "Plain Pad", None, None);
        w.ui_device = Some(wheel);
        assert!(!gamepad_page::shown(&w));
        let (mut model, mut toasts) = (DrawerModel::default(), Vec::new());
        let mut ffb = crate::ffb::FfbRes::default();
        let ctx = egui::Context::default();
        let mut draw = |model: &mut DrawerModel, w: &mut WheelState| {
            let _ = ctx.run_ui(egui::RawInput::default(), |ui| {
                controller_tab(ui, model, w, &mut ffb, &mut sim, 0.0, (false, &mut toasts));
            });
        };
        assert!(model.show_group("controller_feel") && model.tab == Tab::Controller);
        draw(&mut model, &mut w);
        assert_eq!(w.ui_device, Some(pad));
        w.ui_device = Some(wheel);
        draw(&mut model, &mut w);
        assert_eq!(w.ui_device, Some(wheel));

        let mut set = Settings::fixture();
        let (g, i) = find("controller.steering.least").unwrap();
        g.set(&mut set, &[(i, 40.0)]).unwrap();
        reset_group(g, &mut set, false, &mut toasts);
        assert_eq!(g.value(&set, i), g.game_value(i));
        assert!(toasts.is_empty(), "{toasts:?}");
    }
}

#[cfg(test)]
mod ffb_section_tests {
    use super::*;

    /// Drawing the Controller tab's force-feedback section changes nothing that was not
    /// edited: unusual saved values stay to the bit and nothing is marked to be saved.
    #[test]
    fn drawing_does_not_rewrite_the_settings() {
        // (A file that does not exist: nothing is read, and nothing is written by drawing.)
        let mut w = WheelState::load(std::env::temp_dir().join("m7-ffb-section-test-none.json"));
        let saved = crate::ffb::FfbSettings {
            enabled: true,
            confirmed: true,
            strength: 0.0164,
            limit: 0.437,
            damping: 0.0165,
            min_force: 0.0137,
            centring: 0.084,
            slide_rumble: 0.1234,
            ..Default::default()
        };
        let zero = crate::ffb::FfbSettings {
            strength: 0.0,
            ..saved
        };
        for s in [saved, zero] {
            w.ffb.insert("demo".into(), s);
            let mut res = crate::ffb::FfbRes::default();
            res.demo = true;
            res.status.device = Some(("demo".into(), "Demo FFB wheel".into()));
            res.status.peak_nm = crate::ffb::G29_PEAK_NM;
            let ctx = egui::Context::default();
            for _ in 0..3 {
                let _ = ctx.run_ui(egui::RawInput::default(), |ui| {
                    ffb_section(ui, &mut w, &mut res, 0.0);
                });
            }
            assert_eq!(w.ffb["demo"], s);
            assert!(w.dirty_at.is_none(), "nothing to save");
        }
    }
}

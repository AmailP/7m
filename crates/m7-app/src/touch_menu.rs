//! The touch menu (egui): car, scene, the timed run's start, replay, the 4x4 lever, the traction aid, the engine,
//! the engine sound, neutral, back to the start, help, resume. Opened by the touch layer's
//! Menu button; it pauses the game while it is open (only a pause it made is let go when
//! it closes). On the touch layer the setup drawer is hidden and this is the way to these
//! choices; on the PC it is not built.
//!
//! Also the replay bar: while the game is paused on the touch layer (the replay), play /
//! pause, a slider over the recording, the three play speeds and Exit, along the bottom of
//! the screen. It stands in for the PC's telemetry panel, which stays closed there.

use crate::cars::CarKind;
use crate::drawer::{ACCENT, DIM, PANEL, TEXT, WIDGET, YELLOW};
use crate::scene::SceneId;
use crate::sim::Sim;
use crate::touch::{Button, TouchLayout};
use crate::touch_view::{TouchFrameRes, TouchMode};
use crate::{SimRes, UiCapture, UiFlags};
use bevy::prelude::*;
use bevy_egui::{egui, EguiContexts, EguiPrimaryContextPass};
use std::path::{Path, PathBuf};

/// A row of the menu.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MenuItem {
    Car(CarKind),
    Scene(SceneId),
    /// The globe of the world scene, as its key.
    Globe,
    /// The timed run's start (`course_run::StartAsk`), only while one is possible
    /// (`course_run::start_pressed`: stopped in a start box).
    StartRun,
    /// The replay of the last minutes (the game stays paused).
    Replay,
    /// The records pane (`records_pane`): the challenges and their halls of fame.
    Records,
    /// The 4x4 lever's next place (`transfer_lever::step`).
    FourByFour,
    TractionAid,
    /// The next engine (only on a car with two), as the engine key.
    Engine,
    /// The engine sound off or on, as the engine-sound key.
    Sound,
    /// Neutral, as the neutral key.
    Neutral,
    BackToStart,
    Help,
    Resume,
}

/// The menu's rows for car `kind`: the cars (all of them), the scenes that can be loaded,
/// the globe (not in a browser),
/// the run's start (only when `can_start`), replay, the records, the 4x4 lever (only on a car that has
/// one), the traction aid, the engine (only on a car with two), the engine sound, neutral,
/// back to the start, help, resume.
pub fn menu_items(
    kind: CarKind,
    available: impl Fn(SceneId) -> bool,
    can_start: bool,
) -> Vec<MenuItem> {
    let mut v: Vec<MenuItem> = CarKind::all().map(MenuItem::Car).collect();
    v.extend(
        SceneId::ALL
            .into_iter()
            .filter(|s| available(*s))
            .map(MenuItem::Scene),
    );
    v.push(MenuItem::Globe);
    if can_start {
        v.push(MenuItem::StartRun);
    }
    v.push(MenuItem::Replay);
    v.push(MenuItem::Records);
    if kind.has_transfer() {
        v.push(MenuItem::FourByFour);
    }
    v.push(MenuItem::TractionAid);
    if kind.engine_swap() {
        v.push(MenuItem::Engine);
    }
    v.extend([
        MenuItem::Sound,
        MenuItem::Neutral,
        MenuItem::BackToStart,
        MenuItem::Help,
        MenuItem::Resume,
    ]);
    v
}

/// What the menu does after an item.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MenuOutcome {
    /// The menu stays open (a toggle).
    Stay,
    /// The menu closes and the game runs.
    Resume,
    /// The menu closes, the game stays paused: the replay.
    Replay,
    /// The menu closes and the help shows.
    Help,
    /// The menu closes and the records pane opens (with its own pause).
    Records,
}

/// Does `item` to the sim (the choice of car saved unless `persist` is off; an engine a
/// car keeps saved by `cars::options::save_on_change`)
/// or to the engine sound (`audio`, absent without an audio device) and says what the menu
/// does next. On an error the caller shows it and the menu stays: a scene that cannot be
/// loaded, or one picked during a timed run (`course_run::scene_held`, by `runs`), changes
/// nothing; a car whose choice cannot be saved is changed all the same.
pub fn activate(
    item: MenuItem,
    sim: &mut Sim,
    runs: &crate::course_run::Runs,
    persist: bool,
    audio: Option<&mut crate::audio::EngineAudio>,
) -> Result<MenuOutcome, String> {
    Ok(match item {
        MenuItem::Car(k) => {
            // (Only the save can fail: the car is changed all the same, and the menu stays
            // open on it so the error is seen.)
            crate::input::choose_car(sim, k, persist).inspect_err(|e| warn!("{e}"))?;
            MenuOutcome::Resume
        }
        MenuItem::Scene(id) => {
            crate::input::choose_scene(sim, runs, id)?;
            MenuOutcome::Resume
        }
        // (The globe and the start are asked for by `pick`.)
        MenuItem::Globe | MenuItem::StartRun => MenuOutcome::Resume,
        MenuItem::Replay => MenuOutcome::Replay,
        // (The pane is opened by the menu's system and makes its own pause.)
        MenuItem::Records => MenuOutcome::Records,
        MenuItem::FourByFour => {
            if let Some(said) = crate::transfer_lever::step(&mut sim.cars[0]) {
                return Err(said);
            }
            MenuOutcome::Stay
        }
        MenuItem::TractionAid => {
            sim.aids.traction = !sim.aids.traction;
            MenuOutcome::Stay
        }
        MenuItem::Engine => {
            crate::input::next_engine(sim);
            MenuOutcome::Stay
        }
        MenuItem::Sound => {
            crate::input::engine_sound(audio);
            MenuOutcome::Stay
        }
        MenuItem::Neutral => {
            // (Taken on the first tick after the menu lets the game run.)
            sim.cars[0].queue_neutral();
            MenuOutcome::Resume
        }
        MenuItem::BackToStart => {
            crate::input::back_to_start(sim);
            MenuOutcome::Resume
        }
        MenuItem::Help => MenuOutcome::Help,
        MenuItem::Resume => MenuOutcome::Resume,
    })
}

/// A row picked: `activate`, and for the run's start the start asked for (`start`, taken
/// by `course_run` once the game runs again, which opens "Who's driving?").
pub fn pick(
    item: MenuItem,
    sim: &mut Sim,
    runs: &crate::course_run::Runs,
    persist: bool,
    audio: Option<&mut crate::audio::EngineAudio>,
    (start, globe): (&mut crate::course_run::StartAsk, &mut crate::globe::Ask),
) -> Result<MenuOutcome, String> {
    if item == MenuItem::Globe {
        globe.open(runs)?;
    }
    let out = activate(item, sim, runs, persist, audio)?;
    if item == MenuItem::StartRun {
        start.0 = true;
    }
    Ok(out)
}

/// The name of the engine fitted, as the car's engine list gives it (`CarKind::engines`;
/// the engine's own name if it is not in the list).
pub fn engine_label(sim: &Sim) -> &str {
    let e = &sim.cars[0].car.params().engine;
    sim.cars[0]
        .kind
        .engines()
        .iter()
        .find(|(code, _)| *code == e.id)
        .map_or(e.name.as_str(), |(_, label)| *label)
}

/// The menu: open or not, the row a controller has selected, and whether the pause is the
/// menu's own.
#[derive(Resource, Default)]
pub struct TouchMenu {
    pub open: bool,
    pub sel: usize,
    paused_by_menu: bool,
    /// A controller has moved the selection since the menu opened: only then is it drawn
    /// (a touch player sees no second highlight).
    nav_used: bool,
}

/// The row the selection starts on: the current car's.
pub fn start_row(items: &[MenuItem], kind: CarKind) -> usize {
    items
        .iter()
        .position(|i| *i == MenuItem::Car(kind))
        .unwrap_or(0)
}

impl TouchMenu {
    /// Opens the menu and pauses the game, if it is not paused already (a replay).
    pub fn open(&mut self, flags: &mut UiFlags) {
        if self.open {
            return;
        }
        self.open = true;
        self.sel = 0;
        self.nav_used = false;
        self.paused_by_menu = !flags.paused;
        flags.paused = true;
    }

    /// Closes the menu (B, the Menu button): the game runs again only if the menu paused it.
    pub fn close(&mut self, flags: &mut UiFlags) {
        if !self.open {
            return;
        }
        self.open = false;
        if self.paused_by_menu {
            flags.paused = false;
        }
        self.paused_by_menu = false;
    }

    /// After an item: `Resume` closes and runs the game (a replay too), `Replay` closes and
    /// keeps the pause, `Help` closes as `close` does and shows the help, `Stay` stays.
    pub fn finish(&mut self, out: MenuOutcome, flags: &mut UiFlags) {
        match out {
            MenuOutcome::Stay => {}
            MenuOutcome::Resume => {
                self.open = false;
                self.paused_by_menu = false;
                flags.paused = false;
            }
            MenuOutcome::Replay => {
                self.open = false;
                self.paused_by_menu = false;
                flags.paused = true;
            }
            MenuOutcome::Help => {
                self.close(flags);
                flags.help = true;
            }
            MenuOutcome::Records => self.close(flags),
        }
    }

    /// Moves the selection `dir` rows in a list of `len`, clamped (no wrap).
    /// A `dir` other than 0 is a controller's move: from then on the selection is drawn.
    pub fn nav(&mut self, len: usize, dir: i32) {
        let last = len.saturating_sub(1) as i64;
        self.sel = (self.sel as i64 + dir as i64).clamp(0, last) as usize;
        self.nav_used |= dir != 0;
    }

    /// The row to outline: the selection, once a controller has moved it since opening.
    pub fn outline(&self) -> Option<usize> {
        self.nav_used.then_some(self.sel)
    }

    /// The game's pause is the open menu's own (the player had not paused or replayed).
    pub fn pause_is_ours(&self) -> bool {
        self.open && self.paused_by_menu
    }
}

/// The pause is only the touch layer's own, the help picture's or the menu's: no replay
/// was asked for, so the replay's marks (REPLAY tag, replayed-input panel) stay hidden.
/// False on the PC, where neither ever pauses.
pub fn ui_pause_only(help: Option<&TouchHelp>, menu: Option<&TouchMenu>) -> bool {
    help.is_some_and(|h| h.pause_is_ours()) || menu.is_some_and(|m| m.pause_is_ours())
}

/// A controller's buttons for the menu this frame (any connected controller): Menu
/// (Start), the d-pad up and down, A (South) and B (East), each just pressed.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct PadMenu {
    pub menu: bool,
    pub up: bool,
    pub down: bool,
    pub select: bool,
    pub back: bool,
}

impl PadMenu {
    pub fn read<'a>(pads: impl IntoIterator<Item = &'a Gamepad>) -> Self {
        let mut m = Self::default();
        for p in pads {
            m.menu |= p.just_pressed(GamepadButton::Start);
            m.up |= p.just_pressed(GamepadButton::DPadUp);
            m.down |= p.just_pressed(GamepadButton::DPadDown);
            m.select |= p.just_pressed(GamepadButton::South);
            m.back |= p.just_pressed(GamepadButton::East);
        }
        m
    }
}

/// The menu stays shut (neither opened nor drawn) in note mode and under the cards that
/// hold the game's pause, the records pane and the quit card, as it does under "Who's
/// driving?" (`menu_toggle`'s caller): the pause has one holder at a time over the drive,
/// and closing a card never leaves the game running behind a menu opened on it.
pub fn menu_shut(frozen: bool, pane: bool, quit: bool) -> bool {
    frozen || pane || quit
}

/// Whether the menu opens or closes this frame: on the touch Menu button, or on the
/// controller's Menu button unless the help shows (the controller's A or B close the help).
pub fn menu_toggle(touch_menu: bool, pad_menu: bool, help: bool) -> bool {
    touch_menu || (pad_menu && !help)
}

/// The controller in a menu open since an earlier frame: B closes it, the d-pad moves the
/// selection (outlined from then on), A picks the selected row. Returns the row to
/// activate, which the caller does as it does a tapped one.
pub fn pad_nav(
    menu: &mut TouchMenu,
    flags: &mut UiFlags,
    pad: PadMenu,
    len: usize,
) -> Option<usize> {
    if !menu.open {
        return None;
    }
    if pad.back {
        menu.close(flags);
        return None;
    }
    if pad.up {
        menu.nav(len, -1);
    }
    if pad.down {
        menu.nav(len, 1);
    }
    pad.select.then_some(menu.sel)
}

/// The menu on the touch layer (only there: on the PC the drawer has these choices).
/// Needs `TouchPlugin` first, which decides whether the touch layer is on.
pub struct TouchMenuPlugin;

impl Plugin for TouchMenuPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<TouchMenu>()
            .init_resource::<TouchHelp>();
        let enabled = app
            .world()
            .get_resource::<TouchMode>()
            .expect("TouchPlugin before TouchMenuPlugin")
            .enabled;
        if enabled {
            app.add_systems(
                EguiPrimaryContextPass,
                (touch_menu_ui, touch_help_ui, replay_bar_ui)
                    .chain()
                    .after(crate::drawer::drawer_ui)
                    // (The menu's Records row: the pane opens, and pauses, in the frame the
                    // menu lets go of its pause.)
                    .before(crate::records_pane::records_pane_ui),
            )
            .add_systems(
                Update,
                help_state
                    .in_set(crate::Stage::Input)
                    .after(crate::input::act),
            );
        }
    }
}

/// Card width [pt]: the plan's figure (builder's call), room for a scene name at the
/// text size in one row and two car names side by side.
const CARD_W: f32 = 560.0;
/// Row height [pt]: Apple's minimum touch target (Human Interface Guidelines, 44 pt).
const ROW_H: f32 = 44.0;
/// Item text [pt]. Estimate: readable at arm's length on an 11-inch screen, as the plan
/// asks (larger than the drawer's 12-14 pt).
const TEXT_PT: f32 = 20.0;
/// Section label text [pt]. Estimate, a step below the items.
const LABEL_PT: f32 = 15.0;
/// Gap between rows [pt]. Estimate: enough that a finger between two rows is not on both.
const GAP: f32 = 8.0;
/// Width of the outline on the controller's selected row [pt]. Estimate, plainly visible.
const SEL_STROKE: f32 = 3.0;
/// Fill of the current car and scene: the drawer's widget colour, lighter (the look).
const CURRENT: egui::Color32 = egui::Color32::from_rgb(92, 98, 132);
/// How long an error toast stays [s]: as long as the next-scene key's.
const TOAST_S: f64 = 6.0;

/// Opens the menu on the touch Menu button or a controller's Menu button and draws it
/// while it is open: a card in the middle of the screen, the rows at least 44 pt tall,
/// nothing that needs a hover. A controller works it too (`pad_nav`): its pick goes the
/// way a tap does.
#[allow(clippy::too_many_arguments)]
pub fn touch_menu_ui(
    mut contexts: EguiContexts,
    mut menu: ResMut<TouchMenu>,
    mut flags: ResMut<UiFlags>,
    mut sim: ResMut<SimRes>,
    touch: Res<TouchFrameRes>,
    mut cui: ResMut<crate::control::ControlUi>,
    choice: Res<crate::cars::CarChoice>,
    time: Res<Time>,
    mut cap: ResMut<UiCapture>,
    tele: Res<crate::telemetry::Rewind>,
    pads: Query<&Gamepad>,
    mut scenes: Local<Vec<SceneId>>,
    // (Absent without an audio device.)
    mut audio: Option<ResMut<crate::audio::EngineAudio>>,
    prompt: Res<crate::name_prompt::NamePrompt>,
    (runs, mut start, mut globe, mut pane, quit): (
        Res<crate::course_run::Runs>,
        ResMut<crate::course_run::StartAsk>,
        ResMut<crate::globe::Ask>,
        ResMut<crate::records_pane::RecordsPane>,
        Option<Res<crate::esc::QuitCard>>,
    ),
) -> Result {
    if menu_shut(flags.frozen, pane.is_open(), quit.is_some_and(|q| q.open)) {
        return Ok(());
    }
    // (The start row only where a start would open the prompt.)
    let can_start = crate::course_run::start_pressed(&runs).is_some();
    let pad = PadMenu::read(&pads);
    // (A controller works a menu that was open before this frame, not the one its Menu
    // button has just opened.)
    let was_open = menu.open;
    // ("Who's driving?" has the buttons while it is open: the Menu button does nothing.)
    if menu_toggle(touch.0.menu, pad.menu, flags.help) && !prompt.is_open() {
        if menu.open {
            menu.close(&mut flags);
        } else {
            menu.open(&mut flags);
            // The scenes that are here, looked up once per opening (a file check).
            *scenes = SceneId::ALL.into_iter().filter(|s| s.available()).collect();
            let items = menu_items(sim.0.cars[0].kind, |s| scenes.contains(&s), can_start);
            menu.sel = start_row(&items, sim.0.cars[0].kind);
        }
    }
    if !menu.open {
        return Ok(());
    }
    let ctx = contexts.ctx_mut()?.clone();
    let items = menu_items(sim.0.cars[0].kind, |s| scenes.contains(&s), can_start);
    let n = items.len();
    menu.nav(n, 0);
    let pad_pick = if was_open {
        pad_nav(&mut menu, &mut flags, pad, n)
    } else {
        None
    };
    if !menu.open {
        // (B closed it.)
        return Ok(());
    }
    let screen = ctx.content_rect();
    // Above the telemetry panel while it is open (its plots are drawn over egui).
    let free = screen.height() - tele.panel_h;
    let mut picked = None;
    egui::Area::new(egui::Id::new("touch_menu"))
        .anchor(egui::Align2::CENTER_CENTER, [0.0, -tele.panel_h / 2.0])
        .order(egui::Order::Foreground)
        .show(&ctx, |ui| {
            // (Corner radius and margin: the look, a little rounder and roomier than the
            // drawer's 10 pt.)
            egui::Frame::new()
                .fill(PANEL)
                .corner_radius(12.0)
                .inner_margin(egui::Margin::same(16))
                .show(ui, |ui| {
                    // The card's width less its two margins, 8 pt of screen kept either
                    // side on a narrow window (estimate).
                    let w = CARD_W.min(screen.width() - 16.0) - 32.0;
                    ui.set_width(w);
                    // As tall as the rows, up to the free height (the card's margins and
                    // 32 pt of road kept clear): the minimum keeps the area from staying at
                    // its first-frame size.
                    let h = (free - 64.0).max(ROW_H * 3.0);
                    egui::ScrollArea::vertical()
                        .max_height(h)
                        .min_scrolled_height(h)
                        .show(ui, |ui| {
                            let sound = audio.as_ref().is_some_and(|a| !a.muted);
                            picked = menu_rows(ui, &items, menu.outline(), &sim.0, sound, w);
                        });
                });
        });
    if let Some(i) = picked.or(pad_pick) {
        menu.sel = i;
        let persist = choice.persist;
        match pick(
            items[i],
            &mut sim.0,
            &runs,
            persist,
            audio.as_deref_mut(),
            (&mut start, &mut globe),
        ) {
            Ok(out) => {
                if out == MenuOutcome::Records {
                    pane.asked = true;
                }
                menu.finish(out, &mut flags)
            }
            Err(e) => cui.toast(e, time.elapsed_secs_f64() + TOAST_S),
        }
    }
    cap.pointer |= ctx.is_pointer_over_egui() || ctx.egui_is_using_pointer();
    Ok(())
}

/// The rows (`sound`: the engine sound is on); returns the index of the one tapped.
fn menu_rows(
    ui: &mut egui::Ui,
    items: &[MenuItem],
    sel: Option<usize>,
    sim: &Sim,
    sound: bool,
    w: f32,
) -> Option<usize> {
    let mut picked = None;
    ui.spacing_mut().item_spacing = egui::vec2(GAP, GAP);
    ui.label(
        egui::RichText::new("MENU")
            .size(TEXT_PT)
            .color(YELLOW)
            .strong(),
    );
    let label = |ui: &mut egui::Ui, t: &str| {
        ui.add_space(GAP / 2.0);
        ui.label(egui::RichText::new(t).size(LABEL_PT).color(DIM));
    };
    let mut button = |ui: &mut egui::Ui, i: usize, text: String, on: bool, width: f32| {
        // Every row framed (a target to see, no hover needed); the current car and scene
        // filled lighter, in yellow.
        let (fill, colour) = if on {
            (CURRENT, YELLOW)
        } else {
            (WIDGET, TEXT)
        };
        let b = egui::Button::new(egui::RichText::new(text).size(TEXT_PT).color(colour))
            .selected(on)
            .frame(true)
            .frame_when_inactive(true)
            .min_size(egui::vec2(width, ROW_H))
            .fill(fill);
        let b = if Some(i) == sel {
            b.stroke(egui::Stroke::new(SEL_STROKE, ACCENT))
        } else {
            b
        };
        if ui.add(b).clicked() {
            picked = Some(i);
        }
    };
    // Cars two to a row, the current one marked.
    label(ui, "Car");
    let cars: Vec<(usize, CarKind)> = items
        .iter()
        .enumerate()
        .filter_map(|(i, it)| match it {
            MenuItem::Car(k) => Some((i, *k)),
            _ => None,
        })
        .collect();
    let half = (w - GAP) / 2.0;
    for pair in cars.chunks(2) {
        ui.horizontal(|ui| {
            for &(i, k) in pair {
                button(ui, i, k.label().to_string(), sim.cars[0].kind == k, half);
            }
        });
    }
    label(ui, "Scene");
    for (i, it) in items.iter().enumerate() {
        if let MenuItem::Scene(s) = it {
            button(ui, i, s.label().to_string(), sim.scene == *s, w);
        } else if *it == MenuItem::Globe {
            button(ui, i, "Globe: choose a place".to_string(), false, w);
        }
    }
    label(ui, "Drive");
    let on_off = |b: bool| if b { "ON" } else { "OFF" };
    for (i, it) in items.iter().enumerate() {
        let text = match it {
            MenuItem::Car(_) | MenuItem::Scene(_) | MenuItem::Globe => continue,
            MenuItem::StartRun => "Start the run".to_string(),
            MenuItem::Replay => "Replay".to_string(),
            MenuItem::Records => "Records".to_string(),
            MenuItem::FourByFour => crate::transfer_lever::menu_line(&sim.cars[0]),
            MenuItem::TractionAid => {
                format!("Traction aid: {}", on_off(sim.aids.traction))
            }
            MenuItem::Engine => format!("Engine: {}", engine_label(sim)),
            MenuItem::Sound => format!("Sound: {}", on_off(sound)),
            MenuItem::Neutral => "Neutral".to_string(),
            MenuItem::BackToStart => "Back to the start".to_string(),
            MenuItem::Help => "Help".to_string(),
            MenuItem::Resume => "Resume".to_string(),
        };
        button(ui, i, text, false, w);
    }
    picked
}

/// The replay bar shows on the touch layer while replaying, unless the menu or the help
/// picture is over it.
pub fn replay_bar_shows(touch: bool, replaying: bool, menu_open: bool, help: bool) -> bool {
    touch && replaying && !menu_open && !help
}

/// This frame's decision, from the resources: `replay_bar_shows`, and the game paused by
/// something other than the menu or the help alone (in the frame either closes, the replay
/// is still active until the next frame's recording step ends it).
pub fn replay_bar_wanted(
    touch: bool,
    rw: &crate::telemetry::Rewind,
    menu: &TouchMenu,
    help: &TouchHelp,
    flags: &UiFlags,
) -> bool {
    !flags.frozen
        && flags.paused
        && !ui_pause_only(Some(help), Some(menu))
        && replay_bar_shows(touch, rw.active, menu.open, flags.help)
}

/// The bar's time: the cursor relative to the pause point [s].
pub fn time_label(rel: f64) -> String {
    format!("{rel:+.1} s")
}

/// Height of the bar's buttons and slider [pt]: the bar's 64 pt less 8 pt above and below
/// (`touch::REPLAY_BAR_H`), above Apple's 44 pt minimum.
const BAR_ITEM_H: f32 = 48.0;
/// Width of the play / pause button [pt]. Estimate: "Pause" at the menu's text size with
/// room either side.
const BAR_PLAY_W: f32 = 80.0;
/// Width of each speed button [pt]. Estimate: "0.25x" at the text size.
const BAR_SPEED_W: f32 = 64.0;
/// Width of the Exit button [pt]. Estimate, as the play button.
const BAR_EXIT_W: f32 = 80.0;
/// Width of the time label [pt]. Estimate: "-300.0 s" (the five-minute recording) in the
/// monospace text at the text size.
const BAR_TIME_W: f32 = 104.0;
/// Height of the slider's rail [pt]. Estimate, plainly visible.
const BAR_RAIL_H: f32 = 8.0;

/// The replay bar on the touch layer (`touch::replay_bar`): play / pause, the time, a slider
/// over the recording (the cursor moves while it is dragged), the play speeds and Exit,
/// which resumes the game. Touches on it do not drive: the game is paused, and a pause lets
/// touches reach only the corner buttons (`touch::gate`).
pub fn replay_bar_ui(
    mut contexts: EguiContexts,
    mode: Res<TouchMode>,
    menu: Res<TouchMenu>,
    touch_help: Res<TouchHelp>,
    mut flags: ResMut<UiFlags>,
    mut rw: ResMut<crate::telemetry::Rewind>,
    mut cap: ResMut<UiCapture>,
    prompt: Res<crate::name_prompt::NamePrompt>,
) -> Result {
    // (Not under "Who's driving?": its pause is no replay, and Exit would run the game
    // with the prompt still open.)
    if !replay_bar_wanted(mode.enabled, &rw, &menu, &touch_help, &flags) || prompt.is_open() {
        return Ok(());
    }
    use crate::rewind::SPEEDS;
    use crate::telemetry::Act;
    let ctx = contexts.ctx_mut()?.clone();
    let bar = crate::touch::replay_bar(&mode.layout, mode.insets);
    // The frame's margin, as above and below the items.
    let margin = (crate::touch::REPLAY_BAR_H - BAR_ITEM_H) / 2.0;
    let mut acts = Vec::new();
    let mut exit = false;
    egui::Area::new(egui::Id::new("touch_replay_bar"))
        .fixed_pos(egui::pos2(bar.min.x, bar.min.y))
        .order(egui::Order::Foreground)
        // (There at once, with the replay: no fade.)
        .fade_in(false)
        .show(&ctx, |ui| {
            egui::Frame::new()
                .fill(PANEL)
                .corner_radius(12.0)
                .inner_margin(egui::Margin::same(margin as i8))
                .show(ui, |ui| {
                    let inner =
                        egui::vec2(bar.width(), bar.height()) - 2.0 * egui::Vec2::splat(margin);
                    ui.set_min_size(inner);
                    ui.set_max_size(inner);
                    ui.spacing_mut().item_spacing.x = GAP;
                    ui.spacing_mut().interact_size.y = BAR_ITEM_H;
                    ui.spacing_mut().slider_rail_height = BAR_RAIL_H;
                    let rest = BAR_PLAY_W
                        + BAR_TIME_W
                        + BAR_SPEED_W * SPEEDS.len() as f32
                        + BAR_EXIT_W
                        + GAP * (SPEEDS.len() as f32 + 3.0);
                    ui.spacing_mut().slider_width = (inner.x - rest).max(MIN_SLIDER_W);
                    let text =
                        |t: String, c: egui::Color32| egui::RichText::new(t).size(TEXT_PT).color(c);
                    ui.horizontal_centered(|ui| {
                        let span = rw.ring.span();
                        let play = if rw.head.playing { "Pause" } else { "Play" };
                        let b = egui::Button::new(text(play.into(), TEXT))
                            .min_size(egui::vec2(BAR_PLAY_W, BAR_ITEM_H))
                            .fill(WIDGET);
                        if ui.add_enabled(span.is_some(), b).clicked() {
                            acts.push(Act::Toggle);
                        }
                        let (r, _) = ui.allocate_exact_size(
                            egui::vec2(BAR_TIME_W, BAR_ITEM_H),
                            egui::Sense::hover(),
                        );
                        ui.painter().text(
                            r.center(),
                            egui::Align2::CENTER_CENTER,
                            time_label(rw.cursor_rel()),
                            egui::FontId::monospace(TEXT_PT),
                            TEXT,
                        );
                        if let Some((t0, t1)) = span {
                            let mut t = rw.head.t;
                            let s = egui::Slider::new(&mut t, t0..=t1)
                                .show_value(false)
                                .trailing_fill(true);
                            if ui.add(s).changed() {
                                acts.push(Act::Seek(t));
                            }
                        } else {
                            let (r, _) = ui.allocate_exact_size(
                                egui::vec2(ui.spacing().slider_width, BAR_ITEM_H),
                                egui::Sense::hover(),
                            );
                            ui.painter().text(
                                r.center(),
                                egui::Align2::CENTER_CENTER,
                                "nothing recorded",
                                egui::FontId::proportional(LABEL_PT),
                                DIM,
                            );
                        }
                        for (i, sp) in SPEEDS.iter().enumerate() {
                            let on = rw.head.speed_idx == i;
                            let b = egui::Button::new(text(
                                format!("{sp}x"),
                                if on { YELLOW } else { TEXT },
                            ))
                            .selected(on)
                            .min_size(egui::vec2(BAR_SPEED_W, BAR_ITEM_H))
                            .fill(if on { CURRENT } else { WIDGET });
                            if ui.add(b).clicked() {
                                acts.push(Act::Speed(i));
                            }
                        }
                        let b = egui::Button::new(text("Exit".into(), YELLOW))
                            .min_size(egui::vec2(BAR_EXIT_W, BAR_ITEM_H))
                            .fill(WIDGET);
                        // (pressed once: the live car waits for its ground)
                        if ui.add_enabled(!rw.leaving(), b).clicked() {
                            exit = true;
                        }
                    });
                });
        });
    for a in acts {
        rw.apply(a);
    }
    if exit {
        flags.paused = false;
    }
    cap.pointer |= ctx.is_pointer_over_egui() || ctx.egui_is_using_pointer();
    Ok(())
}

// ---------------------------------------------------------------------------------------
// The touch help picture

/// A label for each touch control, on the control's rect: what it does, in a few words
/// (the ROOF button's by car `kind`: what its own control is).
pub fn help_labels(l: &TouchLayout, kind: CarKind) -> Vec<(Rect, &'static str)> {
    let mut v = vec![
        (l.steer, "steer: thumb down, slide sideways"),
        (l.throttle, "throttle"),
        (l.brake, "brake"),
        (l.shift_up, "shift up"),
        (l.shift_down, "shift down"),
        (l.handbrake, "handbrake (hold)"),
    ];
    v.extend(l.all_buttons().map(|(b, r)| {
        let t = match b {
            Button::Menu => "menu: car, scene, replay",
            Button::Help => "this help",
            Button::Camera => "camera",
            Button::Reset => "reset the car",
            Button::Pause => "pause / replay",
            Button::Roof if crate::cars::has_sunroof(kind) => "roof open / close",
            Button::Roof => "4x4 lever",
        };
        (r, t)
    }));
    v
}

/// The touch layer's own small file: whether the help picture has been seen (it shows by
/// itself on the first start only).
pub fn touch_file() -> PathBuf {
    crate::paths::dirs().config.join("touch.json")
}

/// Whether the help picture has been closed once (no file, or one that cannot be read:
/// not seen, so it shows once more).
pub fn load_help_seen(path: &Path) -> bool {
    crate::store::read_to_string(path)
        .ok()
        .and_then(|t| serde_json::from_str::<serde_json::Value>(&t).ok())
        .and_then(|v| v["help_seen"].as_bool())
        .unwrap_or(false)
}

/// Notes that the help picture has been seen.
pub fn save_help_seen(path: &Path) -> Result<(), String> {
    if let Some(dir) = path.parent() {
        crate::store::create_dir_all(dir).map_err(|e| format!("{}: {e}", dir.display()))?;
    }
    let text = serde_json::json!({ "help_seen": true }).to_string() + "\n";
    crate::store::write(path, &text).map_err(|e| format!("{}: {e}", path.display()))
}

/// The pause under the help: `help` shows, the game `paused`, and whether that pause is the
/// help's own (`ours`). Help shown on a running game pauses it (its own pause); help gone
/// ends only its own pause (one the player made stays); otherwise nothing changes.
/// Returns (paused, ours).
pub fn help_pause(help: bool, paused: bool, ours: bool) -> (bool, bool) {
    if help && !paused {
        (true, true)
    } else if !help && ours {
        (false, false)
    } else {
        (paused, ours)
    }
}

/// The help picture's state on the touch layer: whether the pause is its own, and whether
/// this is the first start's picture (closing it notes it as seen).
#[derive(Resource, Default)]
pub struct TouchHelp {
    ours: bool,
    first: bool,
    /// The help showed last frame.
    was: bool,
}

impl TouchHelp {
    /// `first`: the help shows because this is the first start (`touch.json`).
    pub fn first_start(first: bool) -> Self {
        Self { first, ..default() }
    }

    /// The game's pause is the help picture's own (the player did not pause).
    pub fn pause_is_ours(&self) -> bool {
        self.ours
    }

    /// Applies `help_pause` to the flags.
    pub fn apply(&mut self, flags: &mut UiFlags) {
        let (paused, ours) = help_pause(flags.help, flags.paused, self.ours);
        if flags.paused != paused {
            flags.paused = paused;
        }
        self.ours = ours;
    }
}

/// Each frame on the touch layer, after the input (which opens and closes the help by H,
/// F1 and the Help button) and before the physics: the game paused while the help shows,
/// and the first start's picture noted as seen when it closes (not in tool runs).
pub fn help_state(
    mut flags: ResMut<UiFlags>,
    mut help: ResMut<TouchHelp>,
    choice: Res<crate::cars::CarChoice>,
) {
    if flags.frozen {
        return;
    }
    if !flags.help && help.was && help.first {
        help.first = false;
        if choice.persist {
            if let Err(e) = save_help_seen(&touch_file()) {
                warn!("{e}");
            }
        }
    }
    help.was = flags.help;
    help.apply(&mut flags);
}

/// Label text [pt]. Estimate: readable at arm's length on an 11-inch screen, between the
/// menu's 15 pt section labels and its 20 pt items.
const HELP_LABEL_PT: f32 = 16.0;
/// Padding inside a label [pt]. Estimate.
const HELP_PAD: egui::Vec2 = egui::vec2(10.0, 6.0);
/// First row of the corner buttons' labels below the buttons, and the step between rows
/// [pt]. Estimates: clear of the buttons, a label's height (16 pt text plus padding, 31 pt)
/// and a gap.
const HELP_ROW0: f32 = 30.0;
const HELP_ROW_STEP: f32 = 40.0;
/// Gap between the pedal column and the labels left of it [pt]. Estimate, as `HELP_PAD.x`
/// plus a little: the line to the control shows.
const HELP_SIDE_GAP: f32 = 16.0;
/// Width of the outline round each control [pt]. Estimate, plainly visible.
const HELP_OUTLINE: f32 = 2.0;
/// Distance of the credits block from the screen edges and the pedal column [pt]: the
/// pedals' edge distance (`touch::EDGE`).
const HELP_EDGE: f32 = crate::touch::EDGE;
/// Credits text [pt]: the PC help card's.
const CREDITS_PT: f32 = 10.5;
/// The scrim's darkness (alpha of 255): the PC help card's.
const HELP_SCRIM: u8 = 120;
/// Corner radius of the labels and panels [pt]: the look (estimate).
const HELP_RADIUS: f32 = 8.0;
/// The title's size and letter spacing [pt]: the look, as the PC card's "CONTROLS".
const HELP_TITLE_PT: f32 = 15.0;
const HELP_TITLE_SPACING: f32 = 3.0;
/// Gap between the title and the closing line [pt]: the PC card's row spacing.
const HELP_TITLE_GAP: f32 = 4.0;

/// The help on the touch layer: the controls stay on screen under a dim scrim, each
/// labelled where it is, with "tap anywhere to close"; a tap closes it. With a controller
/// in use (the overlay hidden after a pad was used) it shows the controller's card instead,
/// which B or A closes as well. The scene credits are on both.
pub fn touch_help_ui(
    mut contexts: EguiContexts,
    mut flags: ResMut<UiFlags>,
    mut mode: ResMut<TouchMode>,
    menu: Res<TouchMenu>,
    pads: Query<&Gamepad>,
    wheel: Res<crate::wheel::WheelState>,
    mut cap: ResMut<UiCapture>,
    mut shown: Local<bool>,
    sim: Res<SimRes>,
) -> Result {
    if !flags.help || flags.frozen || menu.open {
        *shown = false;
        return Ok(());
    }
    let ctx = contexts.ctx_mut()?.clone();
    let screen = ctx.content_rect();
    let pad_card = !mode.visible && !pads.is_empty();
    if !pad_card && !mode.visible {
        // (Keys in use, no controller: the picture shows the controls it names.)
        mode.visible = true;
    }
    // (Only a help already up: the A that picked the menu's Help row this frame does not
    // close it again.)
    let pad = PadMenu::read(&pads);
    let mut close = *shown && (pad.select || pad.back);

    // The scrim (the PC help's dimming), and a tap on it anywhere closes. (A widget, not
    // "any click": the release of the tap that opened the help, on the menu's Help row, is
    // not a click on it.)
    egui::Area::new(egui::Id::new("touch_help_scrim"))
        .order(egui::Order::Middle)
        .fixed_pos(screen.min)
        .show(&ctx, |ui| {
            ui.painter()
                .rect_filled(screen, 0.0, egui::Color32::from_black_alpha(HELP_SCRIM));
            close |= ui.allocate_rect(screen, egui::Sense::click()).clicked();
        });

    if pad_card {
        pad_card_ui(&ctx, &wheel.keys);
    } else {
        labels_ui(&ctx, &mode, sim.0.cars[0].kind);
    }
    if close {
        flags.help = false;
    }
    *shown = flags.help;
    cap.pointer = true;
    Ok(())
}

/// The labels over the controls, the closing line and the credits.
fn labels_ui(ctx: &egui::Context, mode: &TouchMode, kind: CarKind) {
    let p = ctx.layer_painter(egui::LayerId::new(
        egui::Order::Foreground,
        egui::Id::new("touch_help_labels"),
    ));
    let er = |r: Rect| {
        egui::Rect::from_min_max(egui::pos2(r.min.x, r.min.y), egui::pos2(r.max.x, r.max.y))
    };
    let pill = |at: egui::Pos2, align: egui::Align2, t: &str| {
        let g = p.layout_no_wrap(
            t.to_string(),
            egui::FontId::proportional(HELP_LABEL_PT),
            TEXT,
        );
        let r = align.anchor_size(at, g.size() + 2.0 * HELP_PAD);
        p.rect(
            r,
            HELP_RADIUS,
            PANEL,
            egui::Stroke::new(1.0, ACCENT),
            egui::StrokeKind::Inside,
        );
        p.galley(r.min + HELP_PAD, g, TEXT);
    };
    let l = &mode.layout;
    let mid = l.screen.x / 2.0;
    let mut left = Vec::new();
    let mut right = Vec::new();
    // (handbrake, shift up, shift down)
    let mut column = [""; 3];
    for (r, t) in help_labels(l, kind) {
        p.rect_stroke(
            er(r),
            HELP_RADIUS,
            egui::Stroke::new(HELP_OUTLINE, ACCENT),
            egui::StrokeKind::Inside,
        );
        if l.buttons.iter().any(|(_, b)| *b == r) {
            if r.center().x < mid {
                left.push((r, t));
            } else {
                right.push((r, t));
            }
        } else if Some(r) == l.roof {
            // (Left of it, level with its top edge: clear of the brake's own label and of
            // the HUD's centre panel, which the help's pause lifts.)
            pill(
                egui::pos2(r.min.x - HELP_SIDE_GAP, r.min.y),
                egui::Align2::RIGHT_CENTER,
                t,
            );
        } else if r == l.handbrake {
            column[0] = t;
        } else if r == l.shift_up {
            column[1] = t;
        } else if r == l.shift_down {
            column[2] = t;
        } else {
            pill(er(r).center(), egui::Align2::CENTER_CENTER, t);
        }
    }
    // The handbrake's and the shift buttons' labels left of the pedal column, one row each
    // round the gap between the handbrake and the shift buttons, so they do not cover the
    // buttons' own text: straight lines to the handbrake and the down button, and the up
    // button's line along that gap and down to it.
    let x = l.shift_down.min.x - HELP_SIDE_GAP;
    let gap = (l.handbrake.max.y + l.shift_up.min.y) / 2.0;
    let rows = [gap - HELP_ROW_STEP, gap, gap + HELP_ROW_STEP];
    let stroke = egui::Stroke::new(HELP_OUTLINE, ACCENT);
    p.line_segment(
        [
            egui::pos2(x, rows[0]),
            egui::pos2(l.handbrake.min.x, rows[0]),
        ],
        stroke,
    );
    p.line(
        vec![
            egui::pos2(x, rows[1]),
            egui::pos2(l.shift_up.center().x, rows[1]),
            egui::pos2(l.shift_up.center().x, l.shift_up.min.y),
        ],
        stroke,
    );
    p.line_segment(
        [
            egui::pos2(x, rows[2]),
            egui::pos2(l.shift_down.min.x, rows[2]),
        ],
        stroke,
    );
    for (y, t) in rows.into_iter().zip(column) {
        pill(egui::pos2(x, y), egui::Align2::RIGHT_CENTER, t);
    }
    // The corner buttons' labels in rows below them, each on a line down from its button:
    // the button nearest the middle on the first row, so no line crosses a label.
    left.sort_by(|a, b| b.0.center().x.total_cmp(&a.0.center().x));
    right.sort_by(|a, b| a.0.center().x.total_cmp(&b.0.center().x));
    for (side, align) in [
        (&left, egui::Align2::LEFT_CENTER),
        (&right, egui::Align2::RIGHT_CENTER),
    ] {
        for (i, (r, t)) in side.iter().enumerate() {
            let x = r.center().x;
            let y = r.max.y + HELP_ROW0 + i as f32 * HELP_ROW_STEP;
            p.line_segment(
                [egui::pos2(x, r.max.y), egui::pos2(x, y)],
                egui::Stroke::new(HELP_OUTLINE, ACCENT),
            );
            pill(egui::pos2(x, y), align, t);
        }
    }
    // The title and how to close, between the two button clusters, level with the first
    // rows of their labels (below the HUD's top bar and replay banner).
    let top = l.buttons.iter().map(|(_, r)| r.max.y).fold(0.0, f32::max)
        + HELP_ROW0
        + HELP_ROW_STEP / 2.0;
    let x0 = left.iter().map(|(r, _)| r.max.x).fold(0.0, f32::max);
    let x1 = right
        .iter()
        .map(|(r, _)| r.min.x)
        .fold(l.screen.x, f32::min);
    let c = egui::pos2((x0 + x1) / 2.0, top);
    let title = p.layout_job(crate::help::spaced(
        "TOUCH CONTROLS",
        HELP_TITLE_PT,
        YELLOW,
        HELP_TITLE_SPACING,
    ));
    let close = p.layout_no_wrap(
        "tap anywhere to close".to_string(),
        egui::FontId::proportional(HELP_LABEL_PT),
        TEXT,
    );
    let w = title.size().x.max(close.size().x);
    let h = title.size().y + HELP_TITLE_GAP + close.size().y;
    let r = egui::Align2::CENTER_CENTER.anchor_size(c, egui::vec2(w, h) + 2.0 * HELP_PAD);
    p.rect_filled(r, HELP_RADIUS, PANEL);
    p.galley(
        egui::pos2(c.x - title.size().x / 2.0, r.min.y + HELP_PAD.y),
        title.clone(),
        YELLOW,
    );
    p.galley(
        egui::pos2(
            c.x - close.size().x / 2.0,
            r.min.y + HELP_PAD.y + title.size().y + HELP_TITLE_GAP,
        ),
        close,
        TEXT,
    );
    // The scene credits (required attribution), bottom left, clear of the pedal column.
    let left_x = mode.insets.left + HELP_EDGE;
    let width = (l.brake.min.x - HELP_EDGE - left_x).max(crate::touch::MIN_TARGET);
    let g = p.layout(
        crate::about::credits(),
        egui::FontId::proportional(CREDITS_PT),
        DIM,
        width - 2.0 * HELP_PAD.x,
    );
    let bottom = l.screen.y - mode.insets.bottom - HELP_EDGE;
    let r = egui::Rect::from_min_max(
        egui::pos2(left_x, bottom - g.size().y - 2.0 * HELP_PAD.y),
        egui::pos2(left_x + width, bottom),
    );
    p.rect_filled(r, HELP_RADIUS, PANEL);
    p.galley(r.min + HELP_PAD, g, DIM);
}

/// The controller card's width [pt]: the PC card's 112 pt key column and the Menu row's
/// text at the card's 13.5 pt, rounded up (measured on a render; estimate).
const PAD_CARD_W: f32 = 580.0;

/// The controller's card (`help::IOS_PAD`), centred, in the PC help card's look.
fn pad_card_ui(ctx: &egui::Context, map: &crate::keymap::KeyMap) {
    use crate::help::{Item, EDGE};
    egui::Area::new(egui::Id::new("touch_help_pad"))
        .order(egui::Order::Foreground)
        .anchor(egui::Align2::CENTER_CENTER, egui::Vec2::ZERO)
        .interactable(false)
        .show(ctx, |ui| {
            egui::Frame::new()
                .fill(crate::help::PANEL)
                .stroke(egui::Stroke::new(1.0, EDGE))
                .corner_radius(14.0)
                .inner_margin(egui::Margin::symmetric(26, 20))
                .show(ui, |ui| {
                    ui.set_width(PAD_CARD_W);
                    ui.spacing_mut().item_spacing = egui::vec2(6.0, 4.0);
                    ui.horizontal(|ui| {
                        ui.label(egui::RichText::new("7m").size(26.0).color(ACCENT).strong());
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            ui.label(egui::RichText::new("or tap to close").size(12.0).color(DIM));
                            crate::help::keys(
                                ui,
                                // (Right to left: "B / A".)
                                &[Item::Cap("A".into()), Item::Or, Item::Cap("B".into())],
                            );
                        });
                    });
                    ui.add_space(10.0);
                    crate::help::section(ui, &crate::help::IOS_PAD, map);
                    ui.add_space(14.0);
                    ui.label(egui::RichText::new(crate::about::credits()).size(CREDITS_PT).color(DIM));
                });
        });
}

/// The slider's least width [pt]: a target as wide as Apple's minimum (on a window too
/// narrow for the bar, below about 900 pt, it is short).
const MIN_SLIDER_W: f32 = crate::touch::MIN_TARGET;

#[cfg(test)]
mod tests {
    use super::*;
    use crate::cars::CarKind;
    use crate::scene::SceneId;
    use crate::sim::Sim;

    /// `activate` with no timed run.
    fn activate(
        item: MenuItem,
        sim: &mut Sim,
        persist: bool,
        audio: Option<&mut crate::audio::EngineAudio>,
    ) -> Result<MenuOutcome, String> {
        let runs = crate::course_run::Runs::for_tests();
        super::activate(item, sim, &runs, persist, audio)
    }

    fn flags(paused: bool) -> UiFlags {
        UiFlags {
            help: false,
            paused,
            autodrive: false,
            frozen: false,
            waiting: false,
        }
    }

    #[test]
    fn four_by_four_only_on_the_4x4() {
        assert!(menu_items(CarKind::Camoscio, |_| true, false).contains(&MenuItem::FourByFour));
        assert!(!menu_items(CarKind::Scheggia, |_| true, false).contains(&MenuItem::FourByFour));
    }

    #[test]
    fn items_in_order() {
        let items = menu_items(CarKind::Camoscio, |_| true, false);
        let mut want: Vec<MenuItem> = CarKind::ALL.into_iter().map(MenuItem::Car).collect();
        want.extend(SceneId::ALL.into_iter().map(MenuItem::Scene));
        want.extend([
            MenuItem::Globe,
            MenuItem::Replay,
            MenuItem::Records,
            MenuItem::FourByFour,
            MenuItem::TractionAid,
            MenuItem::Sound,
            MenuItem::Neutral,
            MenuItem::BackToStart,
            MenuItem::Help,
            MenuItem::Resume,
        ]);
        assert_eq!(items, want);
        // A car with two engines: the engine row after the traction aid.
        let items = menu_items(CarKind::Peperina, |_| true, false);
        let aid = items
            .iter()
            .position(|i| *i == MenuItem::TractionAid)
            .unwrap();
        assert_eq!(
            items[aid..aid + 4],
            [
                MenuItem::TractionAid,
                MenuItem::Engine,
                MenuItem::Sound,
                MenuItem::Neutral
            ]
        );
    }

    /// "Start the run" is listed only while a start is possible (`course_run::start_pressed`:
    /// stopped in a start box), first of the driving rows; picking it closes the menu,
    /// lets the game run and asks for the start (`StartAsk`), which nothing else does.
    #[test]
    fn start_run_row_only_when_a_start_is_possible() {
        use crate::course_run::StartAsk;
        for k in CarKind::ALL {
            let yes = menu_items(k, |_| true, true);
            let no = menu_items(k, |_| true, false);
            assert!(yes.contains(&MenuItem::StartRun), "{k:?}");
            assert!(!no.contains(&MenuItem::StartRun), "{k:?}");
            let at = yes.iter().position(|i| *i == MenuItem::StartRun).unwrap();
            assert_eq!(yes[at + 1], MenuItem::Replay, "first of the driving rows");
            let mut rest = yes.clone();
            rest.remove(at);
            assert_eq!(rest, no, "{k:?}: the other rows as they were");
        }
        let mut sim = Sim::new();
        let runs = crate::course_run::Runs::for_tests();
        let (mut ask, mut globe) = (StartAsk::default(), crate::globe::Ask::default());
        let out = pick(MenuItem::StartRun, &mut sim, &runs, false, None, (&mut ask, &mut globe));
        assert_eq!(out, Ok(MenuOutcome::Resume));
        assert!(ask.0, "the start asked for");
        let mut m = TouchMenu::default();
        let mut f = flags(false);
        m.open(&mut f);
        m.finish(out.unwrap(), &mut f);
        assert!(!m.open && !f.paused, "closed, the game running");
        assert_eq!(globe, Default::default());
        assert_eq!(pick(MenuItem::Globe, &mut sim, &runs, false, None, (&mut ask, &mut globe)), Ok(MenuOutcome::Resume));
        assert_ne!(globe, Default::default(), "the globe asked for");
        let mut ask = StartAsk::default();
        for item in [MenuItem::Resume, MenuItem::BackToStart, MenuItem::Replay] {
            pick(item, &mut sim, &runs, false, None, (&mut ask, &mut globe)).unwrap();
        }
        assert!(!ask.0, "only its own row asks");
    }

    #[test]
    fn engine_row_only_on_two_engine_cars() {
        for k in CarKind::ALL {
            let has = menu_items(k, |_| true, false).contains(&MenuItem::Engine);
            assert_eq!(has, k.engines().len() > 1, "{k:?}");
        }
        assert!(menu_items(CarKind::Scheggia, |_| true, false).contains(&MenuItem::Engine));
        assert!(!menu_items(CarKind::Piera, |_| true, false).contains(&MenuItem::Engine));
    }

    /// The engine row swaps the engine as the engine key does, and stays; its text names
    /// the engine fitted.
    #[test]
    fn engine_row_swaps_and_stays() {
        let mut sim = Sim::new();
        sim.set_car(0, CarKind::Peperina);
        assert_eq!(engine_label(&sim), "1.6 cup / 130 bhp");
        assert_eq!(
            activate(MenuItem::Engine, &mut sim, false, None),
            Ok(MenuOutcome::Stay)
        );
        assert_eq!(sim.cars[0].car.params().engine.id, "1.6f");
        assert_eq!(engine_label(&sim), "1.6 free intake / 168 bhp");
        let mut sim = Sim::new();
        assert_eq!(engine_label(&sim), "2.0 l / 180 bhp");
        activate(MenuItem::Engine, &mut sim, false, None).unwrap();
        assert_eq!(sim.cars[0].car.params().engine.id, "1.6");
        assert_eq!(engine_label(&sim), "1.6 l / 135 bhp");
    }

    /// The sound row turns the engine sound off and on as the sound key does, and stays
    /// (no audio device: nothing, and no error).
    #[test]
    fn sound_row_toggles_and_stays() {
        let mut sim = Sim::new();
        let mut a = crate::audio::EngineAudio {
            params: Default::default(),
            muted: false,
        };
        assert_eq!(
            activate(MenuItem::Sound, &mut sim, false, Some(&mut a)),
            Ok(MenuOutcome::Stay)
        );
        assert!(a.muted);
        activate(MenuItem::Sound, &mut sim, false, Some(&mut a)).unwrap();
        assert!(!a.muted);
        assert_eq!(
            activate(MenuItem::Sound, &mut sim, false, None),
            Ok(MenuOutcome::Stay)
        );
    }

    /// The neutral row takes neutral as the neutral key does, and resumes the game.
    #[test]
    fn neutral_row_takes_neutral_and_resumes() {
        let mut sim = Sim::new();
        assert_eq!(sim.cars[0].car.gear(), 1);
        assert_eq!(
            activate(MenuItem::Neutral, &mut sim, false, None),
            Ok(MenuOutcome::Resume)
        );
        for _ in 0..200 {
            sim.tick(&Default::default());
        }
        assert_eq!(sim.cars[0].car.gear(), 0);
    }

    #[test]
    fn unavailable_scenes_are_not_listed() {
        let items = menu_items(CarKind::Scheggia, |s| s == SceneId::Lot, false);
        let scenes: Vec<_> = items
            .iter()
            .filter(|i| matches!(i, MenuItem::Scene(_)))
            .collect();
        assert_eq!(scenes, [&MenuItem::Scene(SceneId::Lot)]);
    }

    /// Over the quit card, as over the records pane and in note mode, the menu stays shut:
    /// Esc's card, then the controller's Menu button, then Esc again leaves the game paused
    /// by nobody and running, the menu never opened behind the card.
    #[test]
    fn the_menu_stays_shut_under_the_cards() {
        assert!(!menu_shut(false, false, false));
        assert!(menu_shut(true, false, false), "note mode");
        assert!(menu_shut(false, true, false), "records pane");
        assert!(menu_shut(false, false, true), "quit card");
        let mut f = flags(false);
        let mut quit = crate::esc::QuitCard::default();
        let mut menu = TouchMenu::default();
        quit.open(&mut f);
        // (the Menu button this frame: refused while the card is open)
        if !menu_shut(f.frozen, false, quit.open) && menu_toggle(false, true, f.help) {
            menu.open(&mut f);
        }
        assert!(!menu.open);
        quit.close(&mut f);
        assert!(
            !f.paused,
            "the card's pause given back, no menu left holding it"
        );
    }

    #[test]
    fn opening_pauses_and_closing_resumes_only_its_own_pause() {
        let mut m = TouchMenu::default();
        let mut f = flags(false);
        m.open(&mut f);
        assert!(m.open && f.paused);
        m.close(&mut f);
        assert!(!m.open && !f.paused);
        // Already paused (replaying) before the menu: closing leaves the pause.
        let mut f = flags(true);
        m.open(&mut f);
        assert!(m.open && f.paused);
        m.close(&mut f);
        assert!(!m.open && f.paused);
    }

    #[test]
    fn only_the_menus_own_pause_hides_the_replay() {
        let mut m = TouchMenu::default();
        let h = TouchHelp::default();
        assert!(!ui_pause_only(Some(&h), Some(&m)), "closed, running");
        assert!(!ui_pause_only(None, None), "the PC");
        // Opened while driving: the pause is the menu's.
        let mut f = flags(false);
        m.open(&mut f);
        assert!(m.pause_is_ours() && ui_pause_only(Some(&h), Some(&m)));
        // Replay picked: a replay was asked for, the marks show.
        m.finish(MenuOutcome::Replay, &mut f);
        assert!(!m.pause_is_ours() && !ui_pause_only(Some(&h), Some(&m)));
        // Opened over a replay: the pause is not the menu's, the marks stay.
        m.open(&mut f);
        assert!(m.open && !ui_pause_only(Some(&h), Some(&m)));
        m.close(&mut f);
        // The help picture's own pause counts too.
        let mut f = flags(false);
        f.help = true;
        let mut h = TouchHelp::default();
        h.apply(&mut f);
        assert!(ui_pause_only(Some(&h), None));
    }

    #[test]
    fn replay_keeps_the_pause() {
        let mut m = TouchMenu::default();
        let mut f = flags(false);
        m.open(&mut f);
        m.finish(MenuOutcome::Replay, &mut f);
        assert!(!m.open && f.paused);
    }

    #[test]
    fn resume_ends_any_pause() {
        let mut m = TouchMenu::default();
        let mut f = flags(true);
        m.open(&mut f);
        m.finish(MenuOutcome::Resume, &mut f);
        assert!(!m.open && !f.paused);
    }

    #[test]
    fn stay_keeps_the_menu() {
        let mut m = TouchMenu::default();
        let mut f = flags(false);
        m.open(&mut f);
        m.finish(MenuOutcome::Stay, &mut f);
        assert!(m.open && f.paused);
    }

    #[test]
    fn help_closes_the_menu_and_shows_help() {
        let mut sim = Sim::new();
        let out = activate(MenuItem::Help, &mut sim, false, None);
        assert_eq!(out, Ok(MenuOutcome::Help));
        let mut m = TouchMenu::default();
        let mut f = flags(false);
        m.open(&mut f);
        m.finish(MenuOutcome::Help, &mut f);
        assert!(!m.open && f.help);
        // The menu lets its pause go; the help takes one of its own (`help_pause`, applied
        // before the physics of the next frame), so the game stays paused under the help.
        let mut h = TouchHelp::default();
        h.apply(&mut f);
        assert!(f.paused && h.ours);
        // Closed (a tap): the help's pause ends.
        f.help = false;
        h.apply(&mut f);
        assert!(!f.paused && !h.ours);
    }

    /// The iPad Air 11-inch in landscape [pt] (Apple's published screen size).
    const IPAD: Vec2 = Vec2::new(1180.0, 820.0);

    #[test]
    fn every_control_has_a_label() {
        use crate::touch::{layout, IPAD_LANDSCAPE_INSETS};
        let l = layout(IPAD, IPAD_LANDSCAPE_INSETS, true);
        let labels = help_labels(&l, CarKind::Piera);
        assert_eq!(labels.len(), 12);
        assert!(labels.contains(&(l.roof.unwrap(), "roof open / close")));
        // The hatchback 4x4's ROOF button is its lever.
        let lever = help_labels(&l, CarKind::Camoscio);
        assert!(lever.contains(&(l.roof.unwrap(), "4x4 lever")));
        // Without its own control, no ROOF label.
        let no_roof = help_labels(
            &layout(IPAD, IPAD_LANDSCAPE_INSETS, false),
            CarKind::Scheggia,
        );
        assert_eq!(no_roof.len(), 11);
        let screen = Rect::new(0.0, 0.0, IPAD.x, IPAD.y);
        for (r, t) in &labels {
            assert!(!t.is_empty());
            assert!(r.width() > 0.0 && r.height() > 0.0, "{t}");
            assert!(
                screen.contains(r.min) && screen.contains(r.max),
                "{t}: {r:?}"
            );
        }
        // One per control, on the control.
        assert!(labels.contains(&(l.steer, "steer: thumb down, slide sideways")));
        assert!(labels.contains(&(l.throttle, "throttle")));
        assert!(labels.contains(&(l.handbrake, "handbrake (hold)")));
        for (_, r) in l.all_buttons() {
            assert_eq!(labels.iter().filter(|(x, _)| *x == r).count(), 1);
        }
    }

    #[test]
    fn column_labels_sit_beside_their_controls() {
        use crate::touch::{layout, IPAD_LANDSCAPE_INSETS};
        let l = layout(IPAD, IPAD_LANDSCAPE_INSETS, true);
        // (As `labels_ui` places them.)
        let gap = (l.handbrake.max.y + l.shift_up.min.y) / 2.0;
        let x = l.shift_down.min.x - HELP_SIDE_GAP;
        // The handbrake's and the down button's rows run straight into them; the up
        // button's row runs in the gap above it, between it and the handbrake.
        let inside = |r: Rect, y: f32| y > r.min.y && y < r.max.y;
        assert!(inside(l.handbrake, gap - HELP_ROW_STEP));
        assert!(inside(l.shift_down, gap + HELP_ROW_STEP));
        assert!(gap > l.handbrake.max.y && gap < l.shift_up.min.y);
        // Left of the column, clear of the steering area, and the rows a label's height
        // (31 pt) apart.
        assert!(x < l.handbrake.min.x && x > l.steer.max.x);
        // The ROOF button's label left of it on its top edge, a label's height (31 pt)
        // clear of the lowest column row.
        let roof = l.roof.unwrap();
        assert!(roof.min.y - (gap + HELP_ROW_STEP) >= HELP_ROW_STEP);
        assert!(roof.min.x - HELP_SIDE_GAP > l.steer.max.x);
        assert!(HELP_ROW_STEP >= HELP_LABEL_PT + 2.0 * HELP_PAD.y + 4.0);
    }

    #[test]
    fn help_seen_round_trip() {
        let dir = std::env::temp_dir().join(format!("m7-help-seen-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("touch.json");
        assert!(!load_help_seen(&path), "no file: not seen");
        save_help_seen(&path).unwrap();
        assert!(load_help_seen(&path));
        assert_eq!(
            std::fs::read_to_string(&path).unwrap().trim(),
            r#"{"help_seen":true}"#
        );
        // Unreadable: not seen (the picture shows once more).
        std::fs::write(&path, "nonsense").unwrap();
        assert!(!load_help_seen(&path));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn help_state_pauses_and_ends_the_first_start() {
        use bevy::ecs::system::RunSystemOnce;
        let mut w = World::new();
        w.insert_resource(flags(false));
        w.insert_resource(TouchHelp::first_start(true));
        // (A tool run: nothing is saved.)
        w.insert_resource(crate::cars::CarChoice { persist: false });
        w.resource_mut::<UiFlags>().help = true;
        w.run_system_once(help_state).unwrap();
        assert!(w.resource::<UiFlags>().paused, "help pauses");
        assert!(w.resource::<TouchHelp>().first);
        w.resource_mut::<UiFlags>().help = false;
        w.run_system_once(help_state).unwrap();
        assert!(!w.resource::<UiFlags>().paused, "its pause ends with it");
        assert!(
            !w.resource::<TouchHelp>().first,
            "the first picture is done"
        );
    }

    #[test]
    fn help_pauses_and_resumes_only_its_own_pause() {
        assert_eq!(help_pause(true, false, false), (true, true));
        assert_eq!(help_pause(false, true, true), (false, false));
        assert_eq!(help_pause(false, true, false), (true, false)); // player's own pause stays
                                                                   // Help over a pause the player made: kept, not taken over.
        assert_eq!(help_pause(true, true, false), (true, false));
        // Help still up and paused by it: nothing changes.
        assert_eq!(help_pause(true, true, true), (true, true));
        assert_eq!(help_pause(false, false, false), (false, false));
    }

    #[test]
    fn car_from_menu_changes_car_and_resumes() {
        let mut sim = Sim::new();
        let out = activate(MenuItem::Car(CarKind::Piera), &mut sim, false, None);
        assert_eq!(out, Ok(MenuOutcome::Resume));
        assert_eq!(sim.cars[0].kind, CarKind::Piera);
    }

    #[test]
    fn scene_error_stays_an_error() {
        // An unbaked scene: `set_scene` refuses and nothing changes.
        let Some(id) = SceneId::ALL.into_iter().find(|s| !s.available()) else {
            eprintln!("every scene is baked here: the error path is not reachable");
            return;
        };
        let mut sim = Sim::new();
        let out = activate(MenuItem::Scene(id), &mut sim, false, None);
        assert!(out.is_err());
        assert_eq!(sim.scene, SceneId::Lot);
    }

    #[test]
    fn scene_from_menu_resumes() {
        let mut sim = Sim::new();
        let out = activate(MenuItem::Scene(SceneId::Lot), &mut sim, false, None);
        assert_eq!(out, Ok(MenuOutcome::Resume));
        assert_eq!(sim.scene, SceneId::Lot);
    }

    /// A scene row during a timed run: an error with the way out in the menu's own words (no
    /// key on the touch layer), so the menu stays; the scene is as it was. Back to the
    /// start ends the run, and the row changes the scene again.
    #[test]
    fn scene_from_menu_waits_for_a_timed_run() {
        use crate::course_run::{arm_here, held_text, step, Held};
        let mut sim = Sim::new();
        let (p, yaw) = crate::challenges::lot_start("yard").unwrap();
        sim.teleport(0, p, yaw);
        sim.tick(&Default::default());
        let mut runs = crate::course_run::Runs::for_tests();
        runs.back_key = None;
        arm_here(&mut runs, &mut sim);
        let gen = sim.scene_gen;
        let item = MenuItem::Scene(SceneId::Lot);
        let out = super::activate(item, &mut sim, &runs, false, None);
        assert_eq!(out, Err(held_text(&runs, Held::Run)));
        assert_eq!(sim.scene_gen, gen);
        super::activate(MenuItem::BackToStart, &mut sim, &runs, false, None).unwrap();
        sim.tick(&Default::default());
        step(&mut runs, &mut sim, false);
        let out = super::activate(item, &mut sim, &runs, false, None);
        assert_eq!(out, Ok(MenuOutcome::Resume));
        assert_ne!(sim.scene_gen, gen);
    }

    #[test]
    fn traction_aid_toggles_and_stays() {
        let mut sim = Sim::new();
        let was = sim.aids.traction;
        assert_eq!(
            activate(MenuItem::TractionAid, &mut sim, false, None),
            Ok(MenuOutcome::Stay)
        );
        assert_eq!(sim.aids.traction, !was);
    }

    /// With a low range: its three places, and at speed the reason in place of the menu's outcome.
    #[test]
    fn four_by_four_steps_a_low_range_and_tells() {
        let mut sim = crate::transfer_lever::tests::low_range_sim();
        for _ in 0..3 {
            assert_eq!(activate(MenuItem::FourByFour, &mut sim, false, None), Ok(MenuOutcome::Stay));
        }
        sim.cars[0].car.set_transfer(true);
        sim.cars[0].car.set_motion(m7_physics::nalgebra::Vector3::new(5.0, 0.0, 0.0), m7_physics::nalgebra::Vector3::zeros());
        assert!(activate(MenuItem::FourByFour, &mut sim, false, None).unwrap_err().contains("back to 2WD"));
        assert!(!sim.cars[0].car.transfer_engaged());
    }

    #[test]
    fn four_by_four_moves_the_lever_and_stays() {
        let mut sim = Sim::new();
        sim.set_car(0, CarKind::Camoscio);
        let was = sim.cars[0].car.transfer_engaged();
        assert_eq!(
            activate(MenuItem::FourByFour, &mut sim, false, None),
            Ok(MenuOutcome::Stay)
        );
        assert_eq!(sim.cars[0].car.transfer_engaged(), !was);
    }

    #[test]
    fn back_to_start_resumes() {
        let mut sim = Sim::new();
        let (p, yaw) = sim.layout.spawn;
        sim.teleport(0, [p[0] + 30.0, p[1] - 20.0], yaw + 1.0);
        assert_eq!(
            activate(MenuItem::BackToStart, &mut sim, false, None),
            Ok(MenuOutcome::Resume)
        );
        let t = sim.cars[0].car.chassis_pose().translation;
        assert!((t.x - p[0]).hypot(t.z - p[1]) < 0.5);
    }

    /// As the O key: a car picked in the menu stands where the old one stood; Back to the
    /// start goes to the start chosen with `--at` (`Sim::reset_to_start`), not to the
    /// scene's own start.
    #[test]
    fn menu_car_change_in_place_and_back_to_the_chosen_start() {
        let mut sim = Sim::new();
        sim.set_start(0, "-60,12,90").unwrap();
        let at = |sim: &Sim| {
            let t = sim.cars[0].car.chassis_pose().translation;
            (t.x + 60.0).hypot(t.z - 12.0)
        };
        assert!(at(&sim) < 0.3, "{}", at(&sim));
        for kind in [CarKind::Piera, CarKind::Peperina, CarKind::Scheggia] {
            sim.teleport(0, [10.0, -20.0], 0.0);
            activate(MenuItem::Car(kind), &mut sim, false, None).unwrap();
            assert_eq!(sim.cars[0].kind, kind);
            let t = sim.cars[0].car.chassis_pose().translation;
            assert!((t.x - 10.0).hypot(t.z + 20.0) < 1e-6, "{kind:?}: {t:?}");
        }
        sim.teleport(0, [10.0, -20.0], 0.0);
        activate(MenuItem::BackToStart, &mut sim, false, None).unwrap();
        assert!(at(&sim) < 0.3, "{}", at(&sim));
    }

    #[test]
    fn replay_and_resume_items() {
        let mut sim = Sim::new();
        assert_eq!(
            activate(MenuItem::Replay, &mut sim, false, None),
            Ok(MenuOutcome::Replay)
        );
        assert_eq!(
            activate(MenuItem::Resume, &mut sim, false, None),
            Ok(MenuOutcome::Resume)
        );
    }

    #[test]
    fn selection_starts_on_the_current_car() {
        for k in CarKind::ALL {
            let items = menu_items(k, |_| true, false);
            assert_eq!(items[start_row(&items, k)], MenuItem::Car(k));
        }
    }

    #[test]
    fn outline_only_after_controller_navigation() {
        let mut m = TouchMenu::default();
        let mut f = flags(false);
        m.open(&mut f);
        m.sel = 2;
        assert_eq!(m.outline(), None, "no outline after opening");
        // (The UI's own clamp each frame is not a move.)
        m.nav(10, 0);
        assert_eq!(m.outline(), None);
        m.nav(10, 1);
        assert_eq!(m.outline(), Some(3));
        // Closed and opened again: hidden until the next move.
        m.close(&mut f);
        m.open(&mut f);
        assert_eq!(m.outline(), None);
    }

    #[test]
    fn replay_bar_only_while_replaying_on_touch_with_nothing_over_it() {
        // (touch layer, replaying, menu open, help) -> shows
        assert!(replay_bar_shows(true, true, false, false));
        assert!(
            !replay_bar_shows(false, true, false, false),
            "never on the PC"
        );
        assert!(
            !replay_bar_shows(true, false, false, false),
            "not while driving"
        );
        assert!(
            !replay_bar_shows(true, true, true, false),
            "the menu covers it"
        );
        assert!(
            !replay_bar_shows(true, true, false, true),
            "the help covers it"
        );
    }

    #[test]
    fn replay_bar_stays_hidden_in_the_frame_the_menu_or_help_closes() {
        let mut rw = crate::telemetry::Rewind::default();
        let mut f = flags(false);
        // The menu opens and pauses; the next frame's recording step starts the replay.
        let mut menu = TouchMenu::default();
        let help = TouchHelp::default();
        menu.open(&mut f);
        rw.enter(true);
        assert!(
            !replay_bar_wanted(true, &rw, &menu, &help, &f),
            "menu over it"
        );
        // The menu closes: the replay is still active this frame.
        menu.close(&mut f);
        assert!(rw.active);
        assert!(
            !replay_bar_wanted(true, &rw, &menu, &help, &f),
            "menu closing"
        );
        rw.active = false;

        // The help opens and pauses; the replay starts; the help closes.
        let mut help = TouchHelp::default();
        f.help = true;
        help.apply(&mut f);
        assert!(f.paused);
        rw.enter(true);
        f.help = false;
        assert!(
            !replay_bar_wanted(true, &rw, &menu, &help, &f),
            "help closing"
        );
        help.apply(&mut f);
        assert!(!replay_bar_wanted(true, &rw, &menu, &help, &f));
        rw.active = false;

        // A replay the player asked for (PAUSE): the bar shows.
        let help = TouchHelp::default();
        let mut f = flags(true);
        rw.enter(true);
        assert!(replay_bar_wanted(true, &rw, &menu, &help, &f));
        // The help over the replay and closed again: it shows once more.
        let mut help = help;
        f.help = true;
        help.apply(&mut f);
        assert!(!replay_bar_wanted(true, &rw, &menu, &help, &f));
        f.help = false;
        assert!(replay_bar_wanted(true, &rw, &menu, &help, &f));
        // Never on the PC.
        assert!(!replay_bar_wanted(false, &rw, &menu, &help, &f));
    }

    #[test]
    fn replay_bar_time_label() {
        assert_eq!(time_label(-3.04), "-3.0 s");
        assert_eq!(time_label(0.0), "+0.0 s");
        assert_eq!(time_label(-299.96), "-300.0 s");
    }

    #[test]
    fn nav_clamps() {
        let mut m = TouchMenu::default();
        m.nav(5, -1);
        assert_eq!(m.sel, 0);
        m.sel = 4;
        m.nav(5, 1);
        assert_eq!(m.sel, 4);
        m.nav(5, -1);
        assert_eq!(m.sel, 3);
        // A shorter list (another car) pulls the selection in.
        m.nav(2, 0);
        assert_eq!(m.sel, 1);
    }

    fn pressed(bs: &[GamepadButton]) -> Gamepad {
        let mut p = Gamepad::default();
        for b in bs {
            p.digital_mut().press(*b);
        }
        p
    }

    #[test]
    fn pad_menu_reads_any_controller() {
        let a = pressed(&[GamepadButton::DPadDown, GamepadButton::South]);
        let b = pressed(&[
            GamepadButton::Start,
            GamepadButton::East,
            GamepadButton::DPadUp,
        ]);
        assert_eq!(
            PadMenu::read([&a]),
            PadMenu {
                down: true,
                select: true,
                ..default()
            }
        );
        assert_eq!(
            PadMenu::read([&a, &b]),
            PadMenu {
                menu: true,
                up: true,
                down: true,
                select: true,
                back: true,
            }
        );
        assert_eq!(PadMenu::read([]), PadMenu::default());
    }

    #[test]
    fn controller_menu_button_toggles_unless_help_shows() {
        // (touch Menu, controller Menu, help shows)
        assert!(menu_toggle(true, false, false));
        assert!(menu_toggle(false, true, false));
        assert!(!menu_toggle(false, false, false));
        assert!(!menu_toggle(false, true, true), "the help is closed first");
    }

    #[test]
    fn controller_moves_the_selection_and_outlines_it() {
        let mut m = TouchMenu::default();
        let mut f = flags(false);
        m.open(&mut f);
        m.sel = 2;
        let down = PadMenu {
            down: true,
            ..default()
        };
        assert_eq!(pad_nav(&mut m, &mut f, down, 10), None);
        assert_eq!((m.sel, m.outline()), (3, Some(3)));
        let up = PadMenu {
            up: true,
            ..default()
        };
        pad_nav(&mut m, &mut f, up, 10);
        pad_nav(&mut m, &mut f, up, 10);
        assert_eq!(m.outline(), Some(1));
        // Clamped at the ends, as a tap list is.
        for _ in 0..5 {
            pad_nav(&mut m, &mut f, up, 10);
        }
        assert_eq!(m.sel, 0);
    }

    #[test]
    fn controller_a_picks_the_selected_row() {
        let mut m = TouchMenu::default();
        let mut f = flags(false);
        m.open(&mut f);
        m.sel = 4;
        let a = PadMenu {
            select: true,
            ..default()
        };
        assert_eq!(pad_nav(&mut m, &mut f, a, 10), Some(4));
        assert!(m.open, "the caller activates it, as a tapped row");
        // A after a move picks the row moved to.
        let both = PadMenu {
            down: true,
            select: true,
            ..default()
        };
        assert_eq!(pad_nav(&mut m, &mut f, both, 10), Some(5));
    }

    #[test]
    fn controller_b_closes_and_ends_only_the_menus_pause() {
        let b = PadMenu {
            back: true,
            select: true,
            ..default()
        };
        let mut m = TouchMenu::default();
        let mut f = flags(false);
        m.open(&mut f);
        assert_eq!(pad_nav(&mut m, &mut f, b, 10), None, "B wins over A");
        assert!(!m.open && !f.paused);
        // Opened over a replay: the replay's pause stays.
        let mut f = flags(true);
        m.open(&mut f);
        pad_nav(&mut m, &mut f, b, 10);
        assert!(!m.open && f.paused);
    }

    #[test]
    fn controller_does_nothing_to_a_closed_menu() {
        let mut m = TouchMenu::default();
        let mut f = flags(false);
        let all = PadMenu {
            menu: false,
            up: true,
            down: true,
            select: true,
            back: true,
        };
        assert_eq!(pad_nav(&mut m, &mut f, all, 10), None);
        assert!(!m.open && !f.paused);
        assert_eq!((m.sel, m.outline()), (0, None));
    }
}

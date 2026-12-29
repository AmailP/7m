//! "Who's driving?": the name a timed run is started under. Opened by the start
//! (`course_run::StartAsk`, with the car stopped in a start box); the game is paused while
//! it is open (only a pause it made is let go when it closes) and it takes every key and
//! button: Esc does not quit, letters are not shortcuts, nothing drives.
//!
//! Typed on a keyboard (a text field, focused from its second frame on so the key that
//! opened it is not typed: on the web the focused field brings up the device keyboard),
//! picked with a controller's d-pad or a wheel (`Picker`: up and down step a letter, left
//! and right move), or tapped on the touch layer's grid. Enter, A, the wheel's start button
//! or OK confirm the name shown; Esc, B or KEEP keep the last one. The run is then armed
//! under it (`course_run::answer`, through `course_run::arm`: the challenge cones fade in
//! after the name is chosen), and in game runs the name is kept in `driver.json` for the
//! next prompt.

use crate::controls::driver::read_keyboard;
use crate::controls::players::players;
use crate::controls::Function;
use crate::courses::Place;
use crate::drawer::{ACCENT, DIM, PANEL, TEXT, WIDGET};
use crate::keymap::{fixed_first, fixed_typed};
use crate::wheel::{Func, WheelInput};
use crate::{UiCapture, UiFlags};
use bevy::prelude::*;
use bevy_egui::{egui, EguiContexts, EguiPrimaryContextPass};
use std::path::{Path, PathBuf};

/// The longest name [characters]. Design choice, assumed: long enough for a first name or
/// a short nickname, short enough for the best lines and the lap list.
pub const NAME_MAX: usize = 12;
/// Shown for no name.
pub const NO_NAME: &str = "—";
/// The picker's letters, in order (up steps forward, wrapping).
pub const LETTERS: &str = " ABCDEFGHIJKLMNOPQRSTUVWXYZ0123456789-.";

/// One step of the d-pad or wheel picker.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Pick {
    Up,
    Down,
    Left,
    Right,
    Confirm,
    Keep,
}

/// A name edited a character at a time (controller, wheel).
#[derive(Clone, Debug, PartialEq)]
pub struct Picker {
    chars: Vec<char>,
    /// The character up and down change.
    pub cursor: usize,
}

impl Picker {
    /// The name's characters (at most `NAME_MAX`; an empty name: one space), the cursor on
    /// the last, so a Confirm right away keeps it.
    pub fn new(name: &str) -> Picker {
        let mut chars: Vec<char> = name.chars().take(NAME_MAX).collect();
        if chars.is_empty() {
            chars.push(' ');
        }
        let cursor = chars.len() - 1;
        Picker { chars, cursor }
    }

    pub fn apply(&mut self, p: Pick) {
        match p {
            Pick::Up | Pick::Down => {
                let n = LETTERS.chars().count();
                let i = letter_index(self.chars[self.cursor]);
                let j = if p == Pick::Up {
                    (i + 1) % n
                } else {
                    (i + n - 1) % n
                };
                self.chars[self.cursor] = LETTERS.chars().nth(j).unwrap_or(' ');
            }
            Pick::Right => {
                if self.cursor + 1 < self.chars.len() {
                    self.cursor += 1;
                } else if self.chars.len() < NAME_MAX {
                    self.chars.push(' ');
                    self.cursor += 1;
                }
            }
            Pick::Left => self.cursor = self.cursor.saturating_sub(1),
            Pick::Confirm | Pick::Keep => {}
        }
    }

    /// The name, without the spaces at either end.
    pub fn text(&self) -> String {
        self.chars
            .iter()
            .collect::<String>()
            .trim_matches(' ')
            .to_string()
    }

    /// Where the cursor is in `text()` [characters] (past its end on a trailing space).
    fn text_cursor(&self) -> usize {
        let lead = self.chars.iter().take_while(|c| **c == ' ').count();
        self.cursor
            .saturating_sub(lead)
            .min(self.text().chars().count())
    }
}

/// A character's place in `LETTERS`: itself, else its ASCII uppercase, else the space.
fn letter_index(c: char) -> usize {
    LETTERS
        .chars()
        .position(|l| l == c)
        .or_else(|| LETTERS.chars().position(|l| l == c.to_ascii_uppercase()))
        .unwrap_or(0)
}

/// A name as it is shown and saved: one line (control characters such as newlines and
/// tabs removed), runs of spaces as one, no spaces at either end, at most `NAME_MAX`
/// characters (not bytes). Nothing left: no name.
pub fn clean_name(s: &str) -> Option<String> {
    let mut out = String::new();
    let mut space = false;
    for c in s.chars() {
        if c.is_control() {
            continue;
        }
        if c.is_whitespace() {
            space = true;
            continue;
        }
        if space && !out.is_empty() {
            out.push(' ');
        }
        space = false;
        out.push(c);
    }
    let cut: String = out.chars().take(NAME_MAX).collect();
    let cut = cut.trim_end();
    (!cut.is_empty()).then(|| cut.to_string())
}

/// The prompt while it is open.
#[derive(Debug)]
struct PromptState {
    place: Place,
    /// The name it opened on (Keep's answer).
    last: Option<String>,
    /// The name as shown (the text field's).
    text: String,
    /// The d-pad's and wheel's picker, and the text it last left (typed since: rebuilt).
    picker: Picker,
    synced: String,
    /// The picker was used last (its letter is shown selected).
    picked: bool,
    /// UI frames since it opened (`tick`).
    frames: u32,
    /// The start key was held as it opened and has not been let go since
    /// (`note_start_key`): no input meanwhile.
    start_held: bool,
    /// Picks from the wheel, taken by the prompt's own system (`take_queued`).
    queued: Vec<Pick>,
}

/// "Who's driving?": open or not, and whether the game's pause is its own.
#[derive(Resource, Default)]
pub struct NamePrompt {
    state: Option<PromptState>,
    paused_by_prompt: bool,
    /// Save the name chosen (`driver.json`; game runs, not tool runs).
    persist: bool,
}

impl NamePrompt {
    /// Opens on `last` for a run in `place` and pauses the game, if it is not paused
    /// already (a replay). Already open: nothing.
    pub fn open(&mut self, place: Place, last: Option<String>, flags: &mut UiFlags) {
        if self.state.is_some() {
            return;
        }
        let text = last.clone().unwrap_or_default();
        self.state = Some(PromptState {
            place,
            last,
            picker: Picker::new(&text),
            synced: text.clone(),
            text,
            picked: false,
            frames: 0,
            start_held: false,
            queued: Vec::new(),
        });
        self.paused_by_prompt = flags.card_takes();
    }

    pub fn is_open(&self) -> bool {
        self.state.is_some()
    }

    /// The game's pause is the open prompt's own (no replay was on).
    pub fn pause_is_ours(&self) -> bool {
        self.is_open() && self.paused_by_prompt
    }

    /// Input counts from the second UI frame on, and once a start key held as it opened
    /// is let go (`note_start_key`): the key or button that opened the prompt, and its
    /// repeats, are not a letter or an answer.
    pub fn accepts_input(&self) -> bool {
        self.state
            .as_ref()
            .is_some_and(|s| s.frames >= 1 && !s.start_held)
    }

    /// Whether the start key is held this UI frame (the prompt's system reads it before
    /// `tick`): held as the prompt opens, the prompt takes no input until it is let go
    /// once, so the keyboard's repeat of the held Y types nothing.
    pub fn note_start_key(&mut self, held: bool) {
        if let Some(s) = &mut self.state {
            s.start_held = if s.frames == 0 {
                held
            } else {
                s.start_held && held
            };
        }
    }

    /// One UI frame went by.
    pub fn tick(&mut self) {
        if let Some(s) = &mut self.state {
            s.frames = s.frames.saturating_add(1);
        }
    }

    pub fn place(&self) -> Option<Place> {
        self.state.as_ref().map(|s| s.place)
    }

    /// The name as shown.
    pub fn text(&self) -> Option<&str> {
        self.state.as_ref().map(|s| s.text.as_str())
    }

    /// The name as typed (the touch grid; tests).
    pub fn set_text(&mut self, t: &str) {
        if let Some(s) = &mut self.state {
            s.text = t.to_string();
            s.picked = false;
        }
    }

    /// The name Keep gives.
    pub fn last(&self) -> Option<&str> {
        self.state.as_ref().and_then(|s| s.last.as_deref())
    }

    /// A pick (controller, wheel). Confirm and Keep close the prompt and give the name to
    /// arm under: the text cleaned (`clean_name`), or the last name unchanged. Nothing on
    /// the frame it opened, or closed.
    pub fn pick(&mut self, p: Pick, flags: &mut UiFlags) -> Option<Option<String>> {
        if !self.accepts_input() {
            return None;
        }
        let s = self.state.as_mut()?;
        match p {
            Pick::Confirm => {
                let name = clean_name(&s.text);
                Some(self.close(name, flags))
            }
            Pick::Keep => {
                let name = s.last.clone();
                Some(self.close(name, flags))
            }
            _ => {
                if s.text != s.synced {
                    s.picker = Picker::new(&s.text);
                }
                s.picker.apply(p);
                s.text = s.picker.text();
                s.synced = s.text.clone();
                s.picked = true;
                None
            }
        }
    }

    /// Enter on the text `typed`: closes with it cleaned (`clean_name`). Nothing on the
    /// frame it opened, or closed.
    pub fn submit(&mut self, typed: &str, flags: &mut UiFlags) -> Option<Option<String>> {
        if !self.accepts_input() {
            return None;
        }
        self.state.as_mut()?.text = typed.to_string();
        self.pick(Pick::Confirm, flags)
    }

    /// Picks for the prompt's own system to take (the wheel's, read in `input`).
    pub fn queue(&mut self, picks: impl IntoIterator<Item = Pick>) {
        if let Some(s) = &mut self.state {
            s.queued.extend(picks);
        }
    }

    /// The queued picks, in order, up to the one that closes the prompt (its answer).
    pub fn take_queued(&mut self, flags: &mut UiFlags) -> Option<Option<String>> {
        let picks = std::mem::take(&mut self.state.as_mut()?.queued);
        for p in picks {
            if let Some(a) = self.pick(p, flags) {
                return Some(a);
            }
        }
        None
    }

    /// Closed with `name`: the game runs again only if the prompt paused it.
    fn close(&mut self, name: Option<String>, flags: &mut UiFlags) -> Option<String> {
        self.state = None;
        flags.card_lets_go(self.paused_by_prompt);
        self.paused_by_prompt = false;
        name
    }
}

const PAD_PICKS: [(GamepadButton, Pick); 6] = [
    (GamepadButton::DPadUp, Pick::Up),
    (GamepadButton::DPadDown, Pick::Down),
    (GamepadButton::DPadLeft, Pick::Left),
    (GamepadButton::DPadRight, Pick::Right),
    (GamepadButton::South, Pick::Confirm),
    (GamepadButton::East, Pick::Keep),
];

/// A controller's picks this frame: the d-pad's four ways, A (South) Confirm, B (East)
/// Keep.
pub fn pad_picks(pad: &Gamepad) -> Vec<Pick> {
    PAD_PICKS
        .into_iter()
        .filter(|(b, _)| pad.just_pressed(*b))
        .map(|(_, p)| p)
        .collect()
}

/// Steering past this (of full lock, either way) moves the cursor once. Design choice,
/// assumed: half lock is a deliberate turn, well clear of a wheel resting off centre; as
/// the right stick's shift threshold (60 %, `input`), a little lower for a wheel's
/// longer travel.
const STEER_PICK: f64 = 0.5;
/// ... and is re-armed under this. Design choice, assumed: half the threshold, as the
/// right stick's 30 % under 60 % (`input`), so a wheel held near the threshold does not
/// step twice.
const STEER_REARM: f64 = 0.25;

/// A bound wheel's picks this frame: shift up Up, shift down Down, steering past
/// `STEER_PICK` Right or Left once (re-armed under `STEER_REARM`; `steer_held` keeps
/// which way it is held, 0 for none), the start button (`Func::StartRun`) Confirm; its d-pad as
/// a controller's, but for a direction that is one of those three buttons. No
/// Keep: Confirm on the name unchanged keeps it.
pub fn wheel_picks(wi: &WheelInput, steer_held: &mut i8) -> Vec<Pick> {
    let mut v = Vec::new();
    if wi.pressed[Func::ShiftUp.idx()] {
        v.push(Pick::Up);
    }
    if wi.pressed[Func::ShiftDown.idx()] {
        v.push(Pick::Down);
    }
    if let Some(s) = wi.steer {
        if *steer_held == 0 && s.abs() > STEER_PICK {
            *steer_held = if s > 0.0 { 1 } else { -1 };
            v.push(if s > 0.0 { Pick::Right } else { Pick::Left });
        } else if s.abs() < STEER_REARM {
            *steer_held = 0;
        }
    }
    if wi.pressed[Func::StartRun.idx()] {
        v.push(Pick::Confirm);
    }
    let picks = [Func::ShiftUp, Func::ShiftDown, Func::StartRun].map(Function::from);
    let now = |b| wi.dpad.on(b, |f| picks.contains(&f)) == Some(true);
    v.extend(PAD_PICKS.into_iter().filter(|(b, _)| now(*b)).map(|(_, p)| p));
    v
}

/// The last name, kept between game runs: the one driver's name of the game, the coast
/// road's records' too (`road_records::load_driver`; the records pane sets it).
pub fn file() -> PathBuf {
    crate::paths::dirs().config.join("driver.json")
}

/// The name in `path` (`{"driver": "Anna"}`; `{"name": "Anna"}` as this prompt wrote it
/// before the coast road's records shared the file), cleaned; none for
/// `{"driver": null}`, the records' placeholder "Player", a missing or unreadable file,
/// or a name that is not text.
pub fn load_last(path: &Path) -> Option<String> {
    let t = crate::store::read_to_string(path).ok()?;
    let v: serde_json::Value = serde_json::from_str(&t).ok()?;
    let name = v.get("driver").or_else(|| v.get("name"))?;
    // (The records' placeholder is no name: `course_run::prompt_name`.)
    clean_name(name.as_str()?).filter(|n| n != crate::road_records::DEFAULT_DRIVER)
}

/// Writes `{"driver": "Anna"}`, or `{"driver": null}` for no name.
pub fn save_last(path: &Path, name: Option<&str>) -> Result<(), String> {
    if let Some(d) = path.parent() {
        let _ = crate::store::create_dir_all(d);
    }
    let text = serde_json::to_string_pretty(&serde_json::json!({ "driver": name }))
        .map_err(|e| e.to_string())?;
    crate::store::write(path, &text).map_err(|e| format!("cannot save {}: {e}", path.display()))
}

/// The prompt: its state and its UI (after the drawer, so it has the keyboard and the
/// pointer over the drawer's).
pub struct NamePromptPlugin {
    /// Save the name chosen (game runs; not tool runs).
    pub persist: bool,
}

impl Plugin for NamePromptPlugin {
    fn build(&self, app: &mut App) {
        app.insert_resource(NamePrompt {
            persist: self.persist,
            ..Default::default()
        })
        .add_systems(
            EguiPrimaryContextPass,
            name_prompt_ui.after(crate::drawer::drawer_ui),
        );
    }
}

/// The card's width on the PC [pt]. Design choice, assumed: room for twelve characters
/// of the name at `NAME_SIZE` and the hint line at the body size.
const CARD_W: f32 = 380.0;
/// The name's text size [pt]. Design choice, assumed: twice the drawer's body text, to
/// read from the driving seat.
const NAME_SIZE: f32 = 26.0;
/// A grid key's side [pt]: Apple's 44 pt minimum for a touch target, and 4 pt more.
const KEY: f32 = 48.0;
/// The grid's keys per row. Design choice, assumed: ten, as a phone keyboard's top row;
/// 10 x 48 pt and the gaps fit an iPhone in landscape (812 pt) with room either side.
const KEYS_PER_ROW: usize = 10;
/// The grid's keys: A–Z, 0–9, the space, then delete.
const GRID: &str = "ABCDEFGHIJKLMNOPQRSTUVWXYZ0123456789 ";
/// (In words: no font the game has draws the erase-to-the-left sign.)
const DELETE: &str = "DEL";

/// The prompt's frame: the keys, the controller and the queued wheel picks, the card in
/// the middle of the screen (the car is stopped), and the answer, which arms the run.
#[allow(clippy::too_many_arguments)]
fn name_prompt_ui(
    mut contexts: EguiContexts,
    mut prompt: ResMut<NamePrompt>,
    mut runs: ResMut<crate::course_run::Runs>,
    mut flags: ResMut<UiFlags>,
    mut cap: ResMut<UiCapture>,
    pads: Query<(Entity, &Gamepad)>,
    wheel: Res<crate::wheel::WheelState>,
    touch: Option<Res<crate::touch_view::TouchMode>>,
    keys: Res<ButtonInput<KeyCode>>,
) -> Result {
    if !prompt.is_open() {
        return Ok(());
    }
    // (A start key held on: its repeats are not letters, `note_start_key`.)
    // (Player 1's: the prompt is for the driver of the one car.)
    let given = read_keyboard(&wheel.keys, players(), &keys, false);
    prompt.note_start_key(given.seat(1).held.contains(Function::StartRun));
    // Every key and the pointer are the prompt's: no drawer, telemetry, camera or
    // screenshot key acts while it is open.
    cap.keyboard = true;
    cap.pointer = true;
    let ctx = contexts.ctx_mut()?.clone();
    let on_touch = touch.is_some_and(|t| t.enabled);
    // Note mode (the player's notes, `notes`): the card drawn as it stands, for the picture
    // and its pins, taking no key, controller or click (its field would take the note's
    // focus: the name is drawn as letters).
    if flags.frozen {
        card(&ctx, &mut prompt, &mut flags, on_touch, true, true);
        return Ok(());
    }
    let first = !prompt.accepts_input();
    let mut answer = None;
    // The controller (not a bound wheel: its picks come queued from `input`).
    if !first {
        for (_, pad) in pads.iter().filter(|(e, _)| !wheel.is_bound(*e)) {
            for p in pad_picks(pad) {
                answer = answer.or(prompt.pick(p, &mut flags));
            }
        }
        answer = answer.or(prompt.take_queued(&mut flags));
    }
    if answer.is_none() {
        answer = card(&ctx, &mut prompt, &mut flags, on_touch, first, false);
    }
    prompt.tick();
    if let Some(name) = answer {
        let persist = prompt.persist;
        if crate::course_run::answer(&mut runs, name.clone()) && persist {
            // (The driver's name as `answer` left it: whole when confirmed as offered.)
            let kept = name.is_some().then(|| runs.driver.clone());
            if let Err(e) = save_last(&file(), kept.as_deref()) {
                warn!("{e}");
            }
        }
    }
    Ok(())
}

/// Draws the card; Enter or Esc (from the second frame), OK or KEEP give the answer.
/// `still`: drawn only (note mode), as on the first frame, and nothing on it takes a click.
fn card(
    ctx: &egui::Context,
    prompt: &mut NamePrompt,
    flags: &mut UiFlags,
    on_touch: bool,
    first: bool,
    still: bool,
) -> Option<Option<String>> {
    let screen = ctx.content_rect();
    // Clicks anywhere else land here, not on the drawer's handle or the telemetry panel.
    egui::Area::new(egui::Id::new("name_prompt_catcher"))
        .order(egui::Order::Tooltip)
        .fixed_pos(screen.min)
        .interactable(!still)
        .show(ctx, |ui| {
            ui.allocate_rect(screen, egui::Sense::click());
        });
    let last = prompt.last().unwrap_or(NO_NAME).to_string();
    let place = prompt.place().map_or("", |p| p.label());
    let field_id = egui::Id::new("name_prompt_field");
    let mut tapped: Option<&str> = None;
    let mut ok = false;
    let mut keep = false;
    let grid_w = KEYS_PER_ROW as f32 * (KEY + 6.0) - 6.0;
    let w = if on_touch { grid_w } else { CARD_W }.min(screen.width() - 48.0);
    egui::Area::new(egui::Id::new("name_prompt"))
        .anchor(egui::Align2::CENTER_CENTER, [0.0, 0.0])
        .order(egui::Order::Debug)
        .interactable(!still)
        .show(ctx, |ui| {
            egui::Frame::new()
                .fill(PANEL)
                .corner_radius(12.0)
                .inner_margin(egui::Margin::same(16))
                .show(ui, |ui| {
                    ui.set_width(w);
                    ui.vertical_centered(|ui| {
                        ui.label(egui::RichText::new("Who's driving?").size(20.0).color(TEXT));
                        ui.label(egui::RichText::new(place).color(ACCENT));
                        ui.add_space(8.0);
                        let st = prompt.state.as_mut().expect("open");
                        if on_touch || first {
                            // The name as letters, the picker's outlined (the touch layer;
                            // and everywhere on the first frame, so the key that opened
                            // the prompt is not typed into a field).
                            letters(ui, st, on_touch && !first);
                        } else {
                            let r = ui.add(
                                egui::TextEdit::singleline(&mut st.text)
                                    .id(field_id)
                                    .char_limit(NAME_MAX)
                                    .font(egui::FontId::proportional(NAME_SIZE))
                                    .horizontal_align(egui::Align::Center)
                                    .desired_width(w - 16.0),
                            );
                            if r.changed() {
                                st.picked = false;
                            }
                            r.request_focus();
                            if st.picked {
                                select_pick(ctx, field_id, st);
                            }
                        }
                        ui.add_space(6.0);
                        let hint = hint(on_touch, &last);
                        ui.label(egui::RichText::new(hint).size(11.0).color(DIM));
                        if on_touch {
                            ui.add_space(10.0);
                            grid(ui, &mut tapped, &mut ok, &mut keep);
                        }
                    });
                });
        });
    if first {
        return None;
    }
    if let Some(t) = tapped {
        let mut text = prompt.text()?.to_string();
        if t == DELETE {
            text.pop();
        } else if text.chars().count() < NAME_MAX {
            text.push_str(t);
        }
        prompt.set_text(&text);
    }
    let (enter, esc) = ctx.input(|i| {
        (
            fixed_typed(i, Function::Accept),
            fixed_typed(i, Function::Back),
        )
    });
    if keep || (esc && !on_touch) {
        return prompt.pick(Pick::Keep, flags);
    }
    if ok || (enter && !on_touch) {
        let typed = prompt.text()?.to_string();
        return prompt.submit(&typed, flags);
    }
    None
}

/// The name as a row of letter boxes, the picker's outlined when `cursor`.
fn letters(ui: &mut egui::Ui, st: &PromptState, cursor: bool) {
    let shown: Vec<char> = st.text.chars().collect();
    let at = (cursor && st.picked).then(|| {
        if st.text == st.synced {
            st.picker.text_cursor()
        } else {
            shown.len()
        }
    });
    let n = shown.len().max(1) + usize::from(at.is_some_and(|a| a >= shown.len()));
    let cell = egui::vec2(NAME_SIZE * 0.8, NAME_SIZE * 1.4);
    let (rect, _) =
        ui.allocate_exact_size(egui::vec2(cell.x * n as f32, cell.y), egui::Sense::hover());
    let p = ui.painter();
    if shown.is_empty() && at.is_none() {
        p.text(
            rect.center(),
            egui::Align2::CENTER_CENTER,
            NO_NAME,
            egui::FontId::proportional(NAME_SIZE),
            DIM,
        );
        return;
    }
    for i in 0..n {
        let r = egui::Rect::from_min_size(rect.min + egui::vec2(cell.x * i as f32, 0.0), cell);
        if let Some(c) = shown.get(i) {
            p.text(
                r.center(),
                egui::Align2::CENTER_CENTER,
                c.to_string(),
                egui::FontId::proportional(NAME_SIZE),
                TEXT,
            );
        }
        if at == Some(i) {
            p.rect_stroke(
                r.shrink(1.0),
                4.0,
                egui::Stroke::new(2.0, ACCENT),
                egui::StrokeKind::Inside,
            );
        }
    }
}

/// The text field's selection on the picker's letter (the controller's edit shown).
fn select_pick(ctx: &egui::Context, id: egui::Id, st: &PromptState) {
    use egui::text::{CCursor, CCursorRange};
    let Some(mut state) = egui::TextEdit::load_state(ctx, id) else {
        return;
    };
    let len = st.text.chars().count();
    let i = st.picker.text_cursor().min(len);
    let j = (i + 1).min(len);
    state
        .cursor
        .set_char_range(Some(CCursorRange::two(CCursor::new(i), CCursor::new(j))));
    state.store(ctx, id);
}

/// The touch layer's keys: A–Z, 0–9, space and delete in rows, then KEEP and OK.
/// The line under the name: on the touch layer, what the keys under it do (a pad, if one
/// is held, still answers A and B, but the card names what is on the screen); elsewhere the
/// keyboard's and the pad's keys.
fn hint(on_touch: bool, last: &str) -> String {
    if on_touch {
        format!("Tap the letters · OK: this name · KEEP: {last}")
    } else {
        let (ok, keep) = (fixed_first(Function::Accept), fixed_first(Function::Back));
        format!("{ok} or A: OK · {keep} or B: keep {last} · d-pad: letters")
    }
}

fn grid(ui: &mut egui::Ui, tapped: &mut Option<&'static str>, ok: &mut bool, keep: &mut bool) {
    let keys: Vec<&'static str> = GRID
        .char_indices()
        .map(|(i, c)| &GRID[i..i + c.len_utf8()])
        .chain([DELETE])
        .collect();
    let key = |ui: &mut egui::Ui, label: &str, w: f32| {
        let text = if label == " " { "space" } else { label };
        ui.add_sized(
            [w, KEY],
            egui::Button::new(egui::RichText::new(text).size(18.0).color(TEXT)).fill(WIDGET),
        )
        .clicked()
    };
    ui.spacing_mut().item_spacing = egui::vec2(6.0, 6.0);
    for row in keys.chunks(KEYS_PER_ROW) {
        ui.horizontal(|ui| {
            for k in row {
                // (The space fills the last row's three free places.)
                let w = if *k == " " { 3.0 * KEY + 12.0 } else { KEY };
                if key(ui, k, w) {
                    *tapped = Some(k);
                }
            }
        });
    }
    ui.add_space(6.0);
    ui.horizontal(|ui| {
        let w = 0.5 * (KEYS_PER_ROW as f32 * (KEY + 6.0) - 12.0);
        *keep |= key(ui, "KEEP", w);
        *ok |= key(ui, "OK", w);
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::courses::Place;
    use crate::UiFlags;

    #[test]
    fn the_touch_hint_names_the_keys_on_the_screen() {
        let h = hint(true, "Anna");
        assert!(h.contains("OK") && h.contains("KEEP: Anna"), "{h}");
        assert!(
            !h.contains("A:") && !h.contains("B:") && !h.contains("d-pad"),
            "{h}"
        );
        let h = hint(false, "Anna");
        assert!(
            h.contains("Enter or A: OK") && h.contains("Esc or B: keep Anna"),
            "{h}"
        );
    }

    fn flags() -> UiFlags {
        UiFlags {
            help: false,
            paused: false,
            autodrive: false,
            frozen: false,
            waiting: false,
        }
    }

    #[test]
    fn picker_starts_on_the_last_name_and_confirm_keeps_it() {
        let p = Picker::new("Anna");
        assert_eq!(p.text(), "Anna");
        assert_eq!(p.cursor, 3);
        let e = Picker::new("");
        assert_eq!((e.text().as_str(), e.cursor), ("", 0), "an empty name");
        // Confirmed at once through the prompt: the name as it was.
        let mut f = flags();
        let mut n = NamePrompt::default();
        n.open(Place::Yard, Some("Anna".into()), &mut f);
        n.tick();
        assert_eq!(n.pick(Pick::Confirm, &mut f), Some(Some("Anna".into())));
    }

    #[test]
    fn picker_letters_wrap() {
        let mut p = Picker::new("");
        p.apply(Pick::Up);
        assert_eq!(p.text(), "A");
        p.apply(Pick::Down);
        assert_eq!(p.text(), "");
        p.apply(Pick::Down);
        assert_eq!(p.text(), ".");
        let mut q = Picker::new("an");
        q.apply(Pick::Up);
        assert_eq!(q.text(), "aO");
        // A character not in the list counts as its uppercase, else as the space.
        let mut r = Picker::new("é");
        r.apply(Pick::Up);
        assert_eq!(r.text(), "A");
    }

    #[test]
    fn picker_moves_within_twelve() {
        let mut p = Picker::new("ABCDEFGHIJKL");
        p.apply(Pick::Right);
        p.apply(Pick::Up);
        assert_eq!(p.text().chars().count(), 12);
        assert_eq!(p.text(), "ABCDEFGHIJKM");
        for _ in 0..20 {
            p.apply(Pick::Left);
        }
        assert_eq!(p.cursor, 0);
        let mut q = Picker::new("AB");
        q.apply(Pick::Right);
        q.apply(Pick::Up);
        assert_eq!(q.text(), "ABA");
    }

    #[test]
    fn clean_name_is_one_line_of_at_most_twelve() {
        assert_eq!(
            clean_name("  Annabelle-Marie  ").as_deref(),
            Some("Annabelle-Ma")
        );
        assert_eq!(clean_name("An\nna\tB").as_deref(), Some("AnnaB"));
        assert_eq!(clean_name("a   b").as_deref(), Some("a b"));
        assert_eq!(
            clean_name("Zoë🙂ééééééééééé").map(|s| s.chars().count()),
            Some(12)
        );
        assert_eq!(clean_name(" \n "), None);
        assert_eq!(
            clean_name("\"Ann\"  O'Hara").as_deref(),
            Some("\"Ann\" O'Hara")
        );
        assert_eq!(clean_name("abcdefghijk lm").as_deref(), Some("abcdefghijk"));
    }

    #[test]
    fn the_prompt_pauses_and_gives_the_pause_back() {
        let mut f = flags();
        let mut p = NamePrompt::default();
        p.open(Place::Yard, Some("Anna".into()), &mut f);
        assert!(f.paused && p.pause_is_ours());
        p.tick();
        assert_eq!(p.pick(Pick::Confirm, &mut f), Some(Some("Anna".into())));
        assert!(!f.paused && !p.is_open());
        f.paused = true; // a replay was on
        p.open(Place::Yard, None, &mut f);
        assert!(p.is_open() && !p.pause_is_ours());
        p.tick();
        assert_eq!(p.pick(Pick::Keep, &mut f), Some(None));
        assert!(f.paused, "the replay's pause stays");
        // Opened while the live car waits for its ground after a replay: its own pause,
        // let go only when the wait is over too.
        f.waiting = true;
        p.open(Place::Yard, None, &mut f);
        assert!(p.pause_is_ours());
        p.tick();
        p.pick(Pick::Keep, &mut f);
        assert!(f.paused, "the wait still holds it");
        p.open(Place::Yard, None, &mut f);
        f.waiting = false;
        p.tick();
        p.pick(Pick::Keep, &mut f);
        assert!(!f.paused);
    }

    #[test]
    fn the_prompt_ignores_input_on_its_first_frame() {
        let mut f = flags();
        let mut p = NamePrompt::default();
        p.open(Place::Circuit, Some("Anna".into()), &mut f);
        assert!(!p.accepts_input());
        assert_eq!(p.pick(Pick::Down, &mut f), None);
        assert_eq!(p.submit("Y", &mut f), None, "the Y that opened it");
        assert!(p.is_open());
        p.tick();
        assert!(p.accepts_input());
        assert_eq!(
            p.pick(Pick::Confirm, &mut f),
            Some(Some("Anna".into())),
            "the D-pad down that opened it changed nothing"
        );
    }

    /// The start key held on as the prompt opens (the keyboard repeating Y): no input, no
    /// text field, until the key is let go once; after that the prompt works as usual. A
    /// prompt opened with the key not held (d-pad, menu, a quick tap) is not held back.
    #[test]
    fn a_held_start_key_types_nothing_until_let_go() {
        let mut f = flags();
        let mut p = NamePrompt::default();
        p.open(Place::Yard, Some("Anna".into()), &mut f);
        p.note_start_key(true);
        p.tick();
        for _ in 0..30 {
            p.note_start_key(true);
            assert!(!p.accepts_input(), "still held");
            assert_eq!(p.submit("Annay", &mut f), None, "a repeated y");
            assert_eq!(p.pick(Pick::Up, &mut f), None);
            p.tick();
        }
        assert_eq!(p.text(), Some("Anna"), "nothing typed");
        p.note_start_key(false);
        assert!(p.accepts_input(), "let go");
        // Pressed again later: an ordinary key (it no longer holds the prompt back).
        p.note_start_key(true);
        assert!(p.accepts_input());
        assert_eq!(p.pick(Pick::Confirm, &mut f), Some(Some("Anna".into())));
        // Opened without the key held: from the second frame, as before.
        let mut p = NamePrompt::default();
        p.open(Place::Yard, None, &mut f);
        p.note_start_key(false);
        p.tick();
        p.note_start_key(true);
        assert!(p.accepts_input());
    }

    #[test]
    fn keep_gives_the_last_name_unchanged() {
        let mut f = flags();
        let mut p = NamePrompt::default();
        p.open(Place::Yard, Some("Anna".into()), &mut f);
        p.tick();
        assert_eq!(p.pick(Pick::Up, &mut f), None, "a letter changed");
        assert_eq!(p.text(), Some("AnnB"));
        assert_eq!(p.pick(Pick::Keep, &mut f), Some(Some("Anna".into())));
        assert!(!p.is_open());
        // Closed: nothing more.
        assert_eq!(p.pick(Pick::Confirm, &mut f), None);
        assert_eq!(p.submit("Ben", &mut f), None);
    }

    #[test]
    fn enter_submits_the_cleaned_text() {
        let mut f = flags();
        let mut p = NamePrompt::default();
        p.open(Place::Yard, Some("Anna".into()), &mut f);
        p.tick();
        assert_eq!(p.submit("  Ben\n", &mut f), Some(Some("Ben".into())));
        assert!(!p.is_open() && !f.paused);
        p.open(Place::Yard, Some("Ben".into()), &mut f);
        p.tick();
        assert_eq!(p.submit("   ", &mut f), Some(None));
        assert!(!p.is_open());
    }

    #[test]
    fn pad_picks_edit_what_was_typed() {
        let mut f = flags();
        let mut p = NamePrompt::default();
        p.open(Place::Yard, Some("Anna".into()), &mut f);
        p.tick();
        p.set_text("Bo");
        p.pick(Pick::Right, &mut f);
        p.pick(Pick::Up, &mut f);
        assert_eq!(p.text(), Some("BoA"));
        // Queued picks (the wheel's) are taken in order.
        p.queue([Pick::Up, Pick::Confirm]);
        assert_eq!(p.take_queued(&mut f), Some(Some("BoB".into())));
        assert!(!p.is_open());
    }

    #[test]
    fn the_last_name_round_trips() {
        let dir = std::env::temp_dir().join(format!("m7-driver-{}", std::process::id()));
        let path = dir.join("driver.json");
        let _ = std::fs::remove_dir_all(&dir);
        assert_eq!(load_last(&path), None, "a missing file");
        save_last(&path, Some("Anna")).unwrap();
        assert_eq!(load_last(&path).as_deref(), Some("Anna"));
        save_last(&path, None).unwrap();
        assert_eq!(load_last(&path), None);
        // Odd text in the file comes back cleaned; an unreadable file is no name.
        std::fs::write(&path, r#"{"name": "  Zoë\n Line\tTwo and more "}"#).unwrap();
        assert_eq!(load_last(&path).as_deref(), Some("Zoë LineTwo"));
        std::fs::write(&path, "not json").unwrap();
        assert_eq!(load_last(&path), None);
        std::fs::write(&path, r#"{"name": 42}"#).unwrap();
        assert_eq!(load_last(&path), None);
        // The records' placeholder is no name to the prompt.
        std::fs::write(&path, r#"{"driver": "Player"}"#).unwrap();
        assert_eq!(load_last(&path), None);
        // The coast road's records read the same file, the same name.
        save_last(&path, Some("Anna")).unwrap();
        let t = std::fs::read_to_string(&path).unwrap();
        assert!(t.contains(r#""driver": "Anna""#), "{t}");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn wheel_steering_moves_once_per_push() {
        use crate::wheel::{Func, WheelInput};
        let mut held = 0i8;
        let steer = |s: f64| WheelInput {
            steer: Some(s),
            ..Default::default()
        };
        assert_eq!(wheel_picks(&steer(0.6), &mut held), vec![Pick::Right]);
        assert_eq!(wheel_picks(&steer(0.6), &mut held), vec![]);
        assert_eq!(wheel_picks(&steer(0.4), &mut held), vec![], "not re-armed");
        assert_eq!(wheel_picks(&steer(0.1), &mut held), vec![]);
        assert_eq!(wheel_picks(&steer(-0.7), &mut held), vec![Pick::Left]);
        let mut wi = WheelInput::default();
        wi.pressed[Func::ShiftUp.idx()] = true;
        assert_eq!(wheel_picks(&wi, &mut held), vec![Pick::Up]);
        let mut wi = WheelInput::default();
        wi.pressed[Func::ShiftDown.idx()] = true;
        assert_eq!(wheel_picks(&wi, &mut held), vec![Pick::Down]);
        let mut wi = WheelInput::default();
        wi.pressed[Func::StartRun.idx()] = true;
        assert_eq!(wheel_picks(&wi, &mut held), vec![Pick::Confirm]);
        // The D-pad as a controller's; bound to the start it is the start alone.
        use crate::wheel::{Binding, Source, WheelState};
        let mut w = WheelState::default();
        let e = Entity::from_raw_u32(3).unwrap();
        w.connect(e, "W", None, None);
        let down = Source::Button(GamepadButton::DPadDown);
        let bind = |w: &mut WheelState, f| w.bind(e, f, Binding::new(down, 0.0, 1.0, f), 0.0);
        bind(&mut w, Func::Camera);
        w.raw(e, down, 1.0, 0.0);
        assert_eq!(wheel_picks(&w.poll(), &mut held), vec![Pick::Down]);
        assert_eq!(wheel_picks(&w.poll(), &mut held), vec![], "held: once");
        bind(&mut w, Func::StartRun);
        w.raw(e, down, 0.0, 0.0);
        w.poll();
        w.raw(e, down, 1.0, 0.0);
        assert_eq!(wheel_picks(&w.poll(), &mut held), vec![Pick::Confirm]);
        // (The run's restart is not a pick.)
        let mut wi = WheelInput::default();
        wi.pressed[Func::RestartRun.idx()] = true;
        assert_eq!(wheel_picks(&wi, &mut held), vec![]);
    }

    /// The characters the prompt draws are in the game's egui fonts (the HUD's Fira Mono
    /// first, egui's own after it, as `drawer` sets them up): no empty boxes. (Only the
    /// proportional family has the dash and the dot, so the prompt draws in it.)
    #[test]
    fn the_prompt_s_characters_are_in_the_fonts() {
        let ctx = egui::Context::default();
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
        let _ = ctx.run_ui(Default::default(), |_| {});
        let text = format!("{NO_NAME}{DELETE}·Who's driving?{LETTERS}{GRID}");
        for font in [
            egui::FontId::proportional(NAME_SIZE),
            egui::FontId::proportional(11.0),
        ] {
            for c in text.chars() {
                assert!(
                    ctx.fonts_mut(|f| f.has_glyph(&font, c)),
                    "{c:?} in {font:?}"
                );
            }
        }
    }

    #[test]
    fn pad_buttons_are_picks() {
        use bevy::input::gamepad::{Gamepad, GamepadButton};
        let mut pad = Gamepad::default();
        assert!(pad_picks(&pad).is_empty());
        for (b, want) in [
            (GamepadButton::DPadUp, Pick::Up),
            (GamepadButton::DPadDown, Pick::Down),
            (GamepadButton::DPadLeft, Pick::Left),
            (GamepadButton::DPadRight, Pick::Right),
            (GamepadButton::South, Pick::Confirm),
            (GamepadButton::East, Pick::Keep),
        ] {
            pad.digital_mut().press(b);
            assert_eq!(pad_picks(&pad), vec![want], "{b:?}");
            pad.digital_mut().reset_all();
        }
    }
}

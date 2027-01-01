//! The records pane: a large card over the game, opened from the drawer's Records entry
//! or the touch menu's Records row. On the left the challenges (`road_board::row`: one
//! rule for every row, a Go on each); on the right the chosen one's hall of fame by car or
//! by driver and the chosen line's splits (`road_board::hall_of_fame`).
//!
//! While it is open the game is paused (only a pause it made is let go when it closes)
//! and it has every key and button, as "Who's driving?" has them: nothing drives, Esc does
//! not quit. Mouse and touch: click a row, a line, Go, the By car / By driver switch, or
//! Close, or a ghost in the header. Keyboard and controller: up and down move in the side
//! that has the focus, left and right move the focus between the sides, Enter or A on a
//! challenge is its Go, Space or Y switches by car / by driver; up from the top of either
//! side reaches the header's Ghost row, where left and right (or Enter, A) choose and down
//! goes back; Esc or B closes it (`esc`, the one rule for Esc). Go closes the pane: the car
//! stands in the box and the game runs.

use crate::controls::{bindings, Function};
use crate::controls::keymap::fixed_first;
use crate::name_prompt::Pick;
use crate::road_board;
use crate::{UiCapture, UiFlags};
use bevy::prelude::*;
use bevy_egui::{egui, EguiContexts, EguiPrimaryContextPass};

/// The side of the pane the keys and the controller act on.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Side {
    #[default]
    Challenges,
    Fame,
    /// The header's Ghost row (`ghost::Choice`), reached from the top of either side.
    Ghost,
}

#[derive(Resource, Default)]
pub struct RecordsPane {
    open: bool,
    paused_by_pane: bool,
    /// The challenge chosen, by its id (none: the default row, `road_board::default_row`).
    pub chosen: Option<String>,
    /// The hall of fame's line chosen.
    pub line: usize,
    pub by_driver: bool,
    pub side: Side,
    /// The side the Ghost row was reached from: down goes back there.
    below: Side,
    /// The frame it opened in has passed (the key or button that opened it is not taken
    /// for a pick).
    settled: bool,
    /// Asked to open (the drawer's Records entry, the touch menu, `--drawer records`):
    /// it opens in its own system, which has the pause.
    pub asked: bool,
    /// Why the last Go was refused, under the table (the HUD's toasts are behind the pane),
    /// until the next key, button or click on something in it, or until it closes.
    said: Option<String>,
}

impl RecordsPane {
    /// Opens on the challenge the car stands at, and pauses the game if it is not paused.
    pub fn open(&mut self, flags: &mut UiFlags) {
        if self.open {
            return;
        }
        self.open = true;
        self.chosen = None;
        self.line = 0;
        self.side = Side::Challenges;
        self.below = Side::Challenges;
        self.settled = false;
        self.said = None;
        self.paused_by_pane = flags.card_takes();
    }

    pub fn close(&mut self, flags: &mut UiFlags) {
        if !self.open {
            return;
        }
        self.open = false;
        self.said = None;
        flags.card_lets_go(self.paused_by_pane);
        self.paused_by_pane = false;
    }

    pub fn is_open(&self) -> bool {
        self.open
    }

    /// The game's pause is the pane's own (no replay was on).
    pub fn pause_is_ours(&self) -> bool {
        self.open && self.paused_by_pane
    }

    /// One step of the keys or the controller over `rows` challenges and `lines` lines,
    /// `ghost` the ghost chosen; `Some(i)`: challenge `i`'s Go.
    pub fn apply(
        &mut self,
        p: Pick,
        sel: &mut usize,
        rows: usize,
        lines: usize,
        ghost: &mut crate::ghost::Choice,
    ) -> Option<usize> {
        use crate::ghost::Choice;
        self.said = None;
        let at = Choice::ALL.iter().position(|c| c == ghost).unwrap_or(0);
        match (p, self.side) {
            (Pick::Up, Side::Challenges) if *sel == 0 => self.to_ghost(),
            (Pick::Up, Side::Challenges) => {
                *sel -= 1;
                self.line = 0;
            }
            (Pick::Down, Side::Challenges) => {
                *sel = (*sel + 1).min(rows.saturating_sub(1));
                self.line = 0;
            }
            (Pick::Up, Side::Fame) if self.line == 0 => self.to_ghost(),
            (Pick::Up, Side::Fame) => self.line -= 1,
            (Pick::Down, Side::Fame) => self.line = (self.line + 1).min(lines.saturating_sub(1)),
            (Pick::Up, Side::Ghost) => {}
            (Pick::Down, Side::Ghost) => self.side = self.below,
            (Pick::Left, Side::Ghost) => *ghost = Choice::ALL[at.saturating_sub(1)],
            (Pick::Right, Side::Ghost) => *ghost = Choice::ALL[(at + 1).min(Choice::ALL.len() - 1)],
            (Pick::Confirm, Side::Ghost) => *ghost = Choice::ALL[(at + 1) % Choice::ALL.len()],
            (Pick::Left, _) => self.side = Side::Challenges,
            (Pick::Right, _) => self.side = Side::Fame,
            (Pick::Confirm, Side::Challenges) => return Some(*sel),
            (Pick::Confirm, Side::Fame) | (Pick::Keep, _) => {}
        }
        None
    }

    fn to_ghost(&mut self) {
        self.below = self.side;
        self.side = Side::Ghost;
    }
}

pub struct RecordsPanePlugin;

impl Plugin for RecordsPanePlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<RecordsPane>().add_systems(
            EguiPrimaryContextPass,
            records_pane_ui.after(crate::drawer::drawer_ui),
        );
    }
}

/// The share of the window the pane covers. Design choice, assumed: most of it, a
/// margin of the game left round it so it reads as over the game.
const COVER: f32 = 0.9;
/// The room kept under the challenges' table for a refused Go's reason [pt]: two lines of
/// the pane's text and the gap above them (an estimate).
const SAID_H: f32 = 44.0;

#[allow(clippy::too_many_arguments)]
pub(crate) fn records_pane_ui(
    mut contexts: EguiContexts,
    mut pane: ResMut<RecordsPane>,
    mut flags: ResMut<UiFlags>,
    mut cap: ResMut<UiCapture>,
    mut sim: ResMut<crate::SimRes>,
    mut runs: Option<ResMut<crate::course_run::Runs>>,
    pads: Query<&Gamepad>,
    keys: Res<ButtonInput<KeyCode>>,
    mut cui: ResMut<crate::toasts::Toasts>,
    time: Res<Time>,
    (prompt, quit): (
        Res<crate::name_prompt::NamePrompt>,
        Res<crate::esc::QuitCard>,
    ),
) -> Result {
    // (Not over another card that holds the pause, "Who's driving?" or the quit card: the
    // pause is one card's at a time, so closing one never lets the game run under another.)
    if std::mem::take(&mut pane.asked) && !prompt.is_open() && !quit.open {
        pane.open(&mut flags);
    }
    if !pane.open {
        return Ok(());
    }
    cap.keyboard = true;
    cap.pointer = true;
    // Note mode (the player's notes, `notes`): drawn as it stands, for the picture and its
    // pins, taking no key, controller or click.
    let still = flags.frozen;
    let Some(runs) = runs.as_deref_mut() else {
        pane.close(&mut flags);
        return Ok(());
    };
    let ctx = contexts.ctx_mut()?.clone();
    let sim = &mut sim.0;
    let list = crate::challenge_list::list();
    if list.is_empty() {
        pane.close(&mut flags);
        return Ok(());
    }
    let car = sim.cars[0].kind;
    let rows: Vec<road_board::Row> = list
        .iter()
        .map(|e| road_board::row(e, runs, car.key()))
        .collect();
    // (Go greyed, with its words, where the challenge has no run: `course_run::go_refused`.)
    let refused: Vec<Option<String>> = list
        .iter()
        .map(|e| crate::course_run::go_refused(runs, sim, e))
        .collect();
    let mut sel = pane
        .chosen
        .as_ref()
        .and_then(|id| list.iter().position(|e| &e.id == id))
        .unwrap_or_else(|| road_board::default_row(&list, sim));
    let lines = road_board::fame(&list[sel], runs, pane.by_driver).len();

    // The keys and the controller (from the frame after the one it opened in).
    let mut picks: Vec<Pick> = Vec::new();
    let mut close = false;
    let mut toggle = false;
    // A button focused by Tab (the drawer's key) or a click keeps no focus: the arrows,
    // Enter, Space and Esc stay the pane's. The driver's field keeps it while typing.
    if !still && !ctx.text_edit_focused() {
        if let Some(id) = ctx.memory(|m| m.focused()) {
            ctx.memory_mut(|m| m.surrender_focus(id));
        }
    }
    if !still && pane.settled && !ctx.text_edit_focused() {
        let fixed = |f: Function| bindings::keyboard().fixed_pressed(&keys, f);
        for (f, p) in [
            (Function::Up, Pick::Up),
            (Function::Down, Pick::Down),
            (Function::Left, Pick::Left),
            (Function::Right, Pick::Right),
            (Function::Accept, Pick::Confirm),
        ] {
            if fixed(f) {
                picks.push(p);
            }
        }
        toggle |= fixed(Function::SwitchTable);
    }
    if !still && pane.settled {
        for pad in &pads {
            // (B closes it: `esc`, as Esc does.)
            picks.extend(crate::name_prompt::pad_picks(pad));
            toggle |= pad.just_pressed(GamepadButton::North);
        }
    }
    pane.settled = true;
    let mut go = None;
    let mut ghost = runs.ghost;
    for p in picks {
        if let Some(i) = pane.apply(p, &mut sel, list.len(), lines, &mut ghost) {
            go = Some(i);
        }
    }
    if toggle {
        pane.by_driver = !pane.by_driver;
        pane.line = 0;
        pane.said = None;
    }

    // The game dimmed behind it.
    let screen = ctx.content_rect();
    egui::Area::new(egui::Id::new("records_backdrop"))
        .order(egui::Order::Middle)
        .fixed_pos(screen.min)
        .interactable(!still)
        .show(&ctx, |ui| {
            ui.painter()
                .rect_filled(screen, 0.0, egui::Color32::from_black_alpha(150));
            ui.allocate_rect(screen, egui::Sense::click());
        });
    let size = screen.size() * COVER;
    let mut toasts = Vec::new();
    let mut pick_row = None;
    let mut pick_line = None;
    let mut set_driver = None;
    egui::Area::new(egui::Id::new("records_pane"))
        .anchor(egui::Align2::CENTER_CENTER, [0.0, 0.0])
        .order(egui::Order::Foreground)
        .interactable(!still)
        .show(&ctx, |ui| {
            egui::Frame::new()
                // (Opaque: the drawer's colour without its 5 % of the game showing
                // through, which the dials' white figures, under the whole pane, made
                // readable.)
                .fill(egui::Color32::from_rgb(12, 14, 23))
                .corner_radius(12.0)
                .inner_margin(egui::Margin::same(16))
                .show(ui, |ui| {
                    ui.set_width(size.x - 32.0);
                    ui.set_height(size.y - 32.0);
                    ui.horizontal(|ui| {
                        ui.label(
                            egui::RichText::new("RECORDS")
                                .color(crate::drawer::YELLOW)
                                .strong()
                                .size(18.0),
                        );
                        ui.add_space(24.0);
                        road_board::driver(ui, runs, &mut toasts);
                        ui.add_space(24.0);
                        if let Some(c) = road_board::ghost_row(ui, ghost, pane.side == Side::Ghost)
                        {
                            ghost = c;
                        }
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            if ui
                                .button(format!("Close ({} / B)", fixed_first(Function::Back)))
                                .clicked()
                            {
                                close = true;
                            }
                        });
                    });
                    ui.separator();
                    let left_w = (size.x - 32.0) * 0.44;
                    ui.horizontal_top(|ui| {
                        ui.vertical(|ui| {
                            ui.set_width(left_w);
                            ui.label(
                                egui::RichText::new("CHALLENGES")
                                    .color(crate::drawer::DIM)
                                    .small(),
                            );
                            let foot = if pane.said.is_some() { SAID_H } else { 0.0 };
                            egui::ScrollArea::vertical()
                                .id_salt("records_left")
                                .max_height(ui.available_height() - foot)
                                .show(ui, |ui| {
                                    let (p, g) = road_board::challenge_table(
                                        ui,
                                        &list,
                                        &rows,
                                        &refused,
                                        sel,
                                        pane.side == Side::Challenges,
                                        car,
                                    );
                                    pick_row = p;
                                    go = go.or(g);
                                });
                            if let Some(why) = &pane.said {
                                ui.add_space(6.0);
                                ui.label(egui::RichText::new(why).color(crate::drawer::ACCENT));
                            }
                        });
                        ui.separator();
                        ui.vertical(|ui| {
                            egui::ScrollArea::vertical()
                                .id_salt("records_right")
                                .show(ui, |ui| {
                                    let (p, t) = road_board::hall_of_fame(
                                        ui,
                                        runs,
                                        &list[sel],
                                        pane.by_driver,
                                        pane.line,
                                        pane.side == Side::Fame,
                                        car.key(),
                                    );
                                    pick_line = p;
                                    set_driver = t;
                                });
                        });
                    });
                });
        });
    if still {
        return Ok(());
    }
    if ghost != runs.ghost || pick_row.is_some() || pick_line.is_some() || set_driver.is_some() {
        pane.said = None;
    }
    if ghost != runs.ghost {
        runs.ghost = ghost;
        if runs.persist {
            ghost.save();
        }
    }
    if let Some(i) = pick_row {
        sel = i;
        pane.line = 0;
        pane.side = Side::Challenges;
    }
    if let Some(i) = pick_line {
        pane.line = i;
        pane.side = Side::Fame;
    }
    if let Some(d) = set_driver {
        pane.by_driver = d;
        pane.line = 0;
    }
    pane.chosen = Some(list[sel].id.clone());
    if let Some(i) = go {
        let e = &list[i];
        // (Refused: the pane stays open and says why itself, `RecordsPane::said`.)
        if go_from_pane(&mut pane, &mut flags, runs, sim, e).is_ok() {
            toasts.push(format!("{}: in its start box", e.name));
        }
    }
    let now = time.elapsed_secs_f64();
    for t in toasts {
        cui.shown.push((t, now + 4.0));
    }
    if close {
        pane.close(&mut flags);
    }
    Ok(())
}

/// Go from the pane: the car to the challenge's box (`course_run::go`), the pane closed,
/// and the game run from there, also when a replay was on under the pane (its frames are
/// of where the car was): the pane's pause and the player's end. The live car's wait for
/// its ground, if it is in one, still holds the pause: the car runs from the box once its
/// ground is there (`UiFlags::waiting`). A Go refused leaves the pane open, saying why
/// (`RecordsPane::said`).
pub fn go_from_pane(
    pane: &mut RecordsPane,
    flags: &mut UiFlags,
    runs: &mut crate::course_run::Runs,
    sim: &mut crate::sim::Sim,
    e: &crate::challenge_list::Entry,
) -> Result<(), String> {
    if let Err(why) = crate::course_run::go(runs, sim, e) {
        pane.said = Some(why.clone());
        return Err(why);
    }
    pane.close(flags);
    if !flags.waiting {
        flags.paused = false;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The pane pauses the game it opened over and lets go only of its own pause.
    #[test]
    fn the_pane_pauses_only_what_it_paused() {
        let mut flags = UiFlags {
            help: false,
            paused: false,
            autodrive: false,
            frozen: false,
            waiting: false,
        };
        let mut pane = RecordsPane::default();
        pane.open(&mut flags);
        assert!(pane.is_open() && flags.paused);
        pane.close(&mut flags);
        assert!(!flags.paused);
        flags.paused = true;
        pane.open(&mut flags);
        pane.close(&mut flags);
        assert!(flags.paused, "paused before it opened: still paused");
    }

    /// Keys and controller: up and down on the focused side, left and right between the
    /// sides, Confirm on a challenge is its Go, never past the ends.
    #[test]
    fn picks_move_through_the_pane() {
        let mut pane = RecordsPane::default();
        let mut sel = 0;
        let mut g = crate::ghost::Choice::Own;
        let mut apply =
            |pane: &mut RecordsPane, p, sel: &mut usize| pane.apply(p, sel, 4, 3, &mut g);
        assert_eq!(apply(&mut pane, Pick::Down, &mut sel), None);
        assert_eq!(apply(&mut pane, Pick::Up, &mut sel), None);
        assert_eq!(sel, 0);
        for _ in 0..6 {
            apply(&mut pane, Pick::Down, &mut sel);
        }
        assert_eq!(sel, 3);
        assert_eq!(apply(&mut pane, Pick::Confirm, &mut sel), Some(3));
        apply(&mut pane, Pick::Right, &mut sel);
        assert_eq!(pane.side, Side::Fame);
        for _ in 0..5 {
            apply(&mut pane, Pick::Down, &mut sel);
        }
        assert_eq!(pane.line, 2);
        assert_eq!(sel, 3, "the challenge stays while the lines move");
        assert_eq!(apply(&mut pane, Pick::Confirm, &mut sel), None);
        apply(&mut pane, Pick::Left, &mut sel);
        apply(&mut pane, Pick::Up, &mut sel);
        assert_eq!((sel, pane.line), (2, 0), "a new challenge: its first line");
    }

    /// Go itself, in the lot: the car in the yard's box and the pane closed; the game runs,
    /// also from a replay's pause, but not while the live car waits for its ground.
    #[test]
    fn go_runs_the_game_unless_the_wait_holds_it() {
        let yard = crate::challenge_list::list()
            .iter()
            .find(|e| e.id == "yard")
            .cloned()
            .expect("the yard in the list");
        let mut runs = crate::course_run::Runs::for_tests();
        let mut sim = crate::sim::Sim::new();
        crate::course_run::step(&mut runs, &mut sim, false);
        let mut flags = UiFlags {
            help: false,
            paused: false,
            autodrive: false,
            frozen: false,
            waiting: false,
        };
        let mut pane = RecordsPane::default();
        // From the drive, and from a replay under the pane: the game runs from the box.
        for replay in [false, true] {
            flags.paused = replay;
            pane.open(&mut flags);
            go_from_pane(&mut pane, &mut flags, &mut runs, &mut sim, &yard).unwrap();
            assert!(!pane.is_open() && !flags.paused, "replay {replay}");
        }
        // In the wait for the ground: the wait keeps the pause.
        flags.paused = true;
        flags.waiting = true;
        pane.open(&mut flags);
        go_from_pane(&mut pane, &mut flags, &mut runs, &mut sim, &yard).unwrap();
        assert!(!pane.is_open() && flags.paused, "the wait's");
    }

    /// A Go refused (to another scene, during a timed run): the pane stays open and paused
    /// and says why, until the next key; a Go that is made closes it.
    #[test]
    fn a_refused_go_is_said_in_the_pane() {
        use crate::course_run::{held_text, Held};
        use crate::courses::{Entrant, Run};
        let list = crate::challenge_list::list();
        let entry = |id: &str| list.iter().find(|e| e.id == id).expect("in the list");
        let mut runs = crate::course_run::Runs::for_tests();
        let mut sim = crate::sim::Sim::new();
        crate::course_run::step(&mut runs, &mut sim, false);
        runs.run = Some((0, Run::armed(&runs.courses[0], Entrant::default())));
        let mut flags = UiFlags {
            help: false,
            paused: false,
            autodrive: false,
            frozen: false,
            waiting: false,
        };
        let mut pane = RecordsPane::default();
        pane.open(&mut flags);
        let why = held_text(&runs, Held::Run);
        let out = go_from_pane(&mut pane, &mut flags, &mut runs, &mut sim, entry("coast"));
        assert_eq!(out, Err(why.clone()));
        assert!(pane.is_open() && flags.paused);
        assert_eq!(pane.said, Some(why));
        let (mut sel, mut g) = (0, crate::ghost::Choice::Own);
        pane.apply(Pick::Down, &mut sel, list.len(), 0, &mut g);
        assert_eq!(pane.said, None, "the next key");
        go_from_pane(&mut pane, &mut flags, &mut runs, &mut sim, entry("coast")).unwrap_err();
        go_from_pane(&mut pane, &mut flags, &mut runs, &mut sim, entry("yard")).unwrap();
        assert!(!pane.is_open() && !flags.paused);
        assert_eq!(pane.said, None);
    }

    #[test]
    fn the_ghost_row_is_reached_from_the_top_of_either_side() {
        use crate::ghost::Choice;
        let mut pane = RecordsPane::default();
        let (mut sel, mut g) = (0, Choice::Own);
        // Up from the first challenge: the header's Ghost row; left, right and Enter choose.
        pane.apply(Pick::Up, &mut sel, 4, 3, &mut g);
        assert_eq!(pane.side, Side::Ghost);
        pane.apply(Pick::Left, &mut sel, 4, 3, &mut g);
        assert_eq!(g, Choice::None);
        pane.apply(Pick::Left, &mut sel, 4, 3, &mut g);
        assert_eq!(g, Choice::None, "no further left");
        for _ in 0..4 {
            pane.apply(Pick::Right, &mut sel, 4, 3, &mut g);
        }
        assert_eq!(g, Choice::Place, "no further right");
        assert_eq!(
            pane.apply(Pick::Confirm, &mut sel, 4, 3, &mut g),
            None,
            "no Go"
        );
        assert_eq!(g, Choice::None, "Enter goes round");
        // Down: back to the side it came from, the challenge as it was.
        pane.apply(Pick::Down, &mut sel, 4, 3, &mut g);
        assert_eq!((pane.side, sel), (Side::Challenges, 0));
        // From the first line of the hall of fame, and back there.
        pane.apply(Pick::Right, &mut sel, 4, 3, &mut g);
        pane.apply(Pick::Up, &mut sel, 4, 3, &mut g);
        assert_eq!(pane.side, Side::Ghost);
        pane.apply(Pick::Down, &mut sel, 4, 3, &mut g);
        assert_eq!(pane.side, Side::Fame);
    }
}

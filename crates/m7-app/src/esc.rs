//! Esc, in one place: it closes what is open on top, and only with nothing open does it
//! ask to quit ("Quit 7m?": Enter quits, Esc stays). What can be open is one stack,
//! `Layer::STACK`, topmost first; the first layer open is the one Esc acts on.
//!
//! Some layers keep Esc as their own word (`Layer::owns_esc`): a text field being typed
//! in (Esc leaves the field), the notes screen, "Who's driving?" (Esc keeps the last
//! name), the Keyboard tab waiting for a key (Esc cancels) and the try card (Esc or Enter
//! dismisses it). While one of them is on top this rule
//! does nothing; they act on it themselves.
//!
//! A controller's B closes the layers that hold the game and take its buttons (the quit
//! card, the records pane, the course map), the same way, and never asks to quit: in driving B is a
//! shift (the touch menu's B is the menu's own back button). In a browser tab, and on
//! iOS, nothing quits (`help::can_quit`): Esc only closes.
//!
//! Hidden runs, `--selftest`, `--screenshot` and the control channel's quit never press
//! Esc, so they never meet the card.

use crate::controls::{bindings, Function};
use crate::controls::keymap::fixed_first;
use crate::UiFlags;
use bevy::prelude::*;
use bevy_egui::{egui, EguiContexts, EguiPrimaryContextPass};

/// What can be open over the game, in the order Esc reaches it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Layer {
    QuitCard,
    Typing,
    Notes,
    Globe,
    Prompt,
    KeyCapture,
    TryCard,
    Records,
    TouchMenu,
    Help,
    Drawer,
    CourseMap,
}

impl Layer {
    /// Topmost first.
    pub const STACK: [Layer; 12] = [
        Layer::QuitCard,
        Layer::Typing,
        Layer::Notes,
        // (it hides everything below)
        Layer::Globe,
        Layer::Prompt,
        Layer::KeyCapture,
        Layer::TryCard,
        Layer::Records,
        Layer::TouchMenu,
        Layer::Help,
        Layer::Drawer,
        Layer::CourseMap,
    ];

    /// The layers for which Esc is a word of their own.
    pub fn owns_esc(self) -> bool {
        matches!(
            self,
            Layer::Typing | Layer::Notes | Layer::Prompt | Layer::KeyCapture | Layer::TryCard
        )
    }

    /// The layers B closes: those that pause the game and take the controller's buttons.
    pub fn closed_by_b(self) -> bool {
        matches!(self, Layer::QuitCard | Layer::Records | Layer::CourseMap)
    }
}

/// Which layers are open this frame.
pub type Open = [bool; Layer::STACK.len()];

/// The layer on top: the first open one in the stack.
pub fn top(open: &Open) -> Option<Layer> {
    Layer::STACK
        .into_iter()
        .zip(open)
        .find(|(_, o)| **o)
        .map(|(l, _)| l)
}

/// What Esc (`back`: false) or B (`back`: true) does.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Does {
    Nothing,
    Close(Layer),
    AskQuit,
}

pub fn on_press(open: &Open, back: bool, can_quit: bool) -> Does {
    match top(open) {
        Some(l) if back => {
            if l.closed_by_b() {
                Does::Close(l)
            } else {
                Does::Nothing
            }
        }
        Some(l) if l.owns_esc() => Does::Nothing,
        Some(l) => Does::Close(l),
        None if back || !can_quit => Does::Nothing,
        None => Does::AskQuit,
    }
}

/// The quit card: open, and whether the pause is its own.
#[derive(Resource, Default)]
pub struct QuitCard {
    pub open: bool,
    paused_by_card: bool,
}

impl QuitCard {
    pub fn open(&mut self, flags: &mut UiFlags) {
        if !self.open {
            self.open = true;
            self.paused_by_card = flags.card_takes();
        }
    }

    pub fn close(&mut self, flags: &mut UiFlags) {
        if self.open {
            self.open = false;
            flags.card_lets_go(self.paused_by_card);
            self.paused_by_card = false;
        }
    }
}

/// A pause that is a card's own, with no replay asked for: "Who's driving?", the records
/// pane, the quit card, the touch help picture and the touch menu. Under it the replay's
/// marks (its plots, the REPLAY tag, the replayed-input panel) stay as they were.
#[derive(bevy::ecs::system::SystemParam)]
pub struct CardPause<'w> {
    prompt: Option<Res<'w, crate::name_prompt::NamePrompt>>,
    pane: Option<Res<'w, crate::records_pane::RecordsPane>>,
    quit: Option<Res<'w, QuitCard>>,
    touch_help: Option<Res<'w, crate::touch_menu::TouchHelp>>,
    touch_menu: Option<Res<'w, crate::touch_menu::TouchMenu>>,
}

impl CardPause<'_> {
    pub fn ours(&self) -> bool {
        crate::touch_menu::ui_pause_only(self.touch_help.as_deref(), self.touch_menu.as_deref())
            || self.prompt.as_ref().is_some_and(|p| p.pause_is_ours())
            || self.pane.as_ref().is_some_and(|p| p.pause_is_ours())
            || self
                .quit
                .as_ref()
                .is_some_and(|q| q.open && q.paused_by_card)
    }

    /// A card that holds the pause is open ("Who's driving?", the records pane, the quit
    /// card): the pause does not end under it (`UiFlags::card_takes`).
    pub fn open(&self) -> bool {
        self.prompt.as_ref().is_some_and(|p| p.is_open())
            || self.pane.as_ref().is_some_and(|p| p.is_open())
            || self.quit.as_ref().is_some_and(|q| q.open)
    }
}

/// A text field had egui's focus in the last frame: Esc is the field's (a focused button
/// is no typing).
#[derive(Resource, Default)]
pub struct Typing(pub bool);

pub struct EscPlugin;

impl Plugin for EscPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<QuitCard>()
            .init_resource::<Typing>()
            // (After the input: a B that closes the pane is not also a shift, the controls
            // seeing the pane still open in that frame, `input::gather_input`.)
            .add_systems(Update, esc_rule.after(crate::Stage::Input))
            .add_systems(
                EguiPrimaryContextPass,
                quit_card_ui.after(crate::records_pane::records_pane_ui),
            );
    }
}

#[allow(clippy::too_many_arguments)]
pub(crate) fn esc_rule(
    keys: Res<ButtonInput<KeyCode>>,
    pads: Query<&Gamepad>,
    mut flags: ResMut<UiFlags>,
    mut quit: ResMut<QuitCard>,
    (prompt, typing, notes): (
        Res<crate::name_prompt::NamePrompt>,
        Res<Typing>,
        Res<crate::notes::NoteMode>,
    ),
    mut drawer: ResMut<crate::drawer::DrawerModel>,
    mut pane: ResMut<crate::records_pane::RecordsPane>,
    mut menu: ResMut<crate::touch_menu::TouchMenu>,
    try_card: Option<Res<crate::try_card::TryCard>>,
    (mut globe, mut map, hands): (
        Option<ResMut<crate::globe::Globe>>,
        Option<ResMut<crate::course_map::CourseMap>>,
        Option<Res<crate::globe::Hands>>,
    ),
) {
    let esc = [Function::Back, Function::Quit]
        .into_iter()
        .any(|f| bindings::keyboard().fixed_pressed(&keys, f));
    let b = pads.iter().any(|p| p.just_pressed(GamepadButton::East));
    // (On the globe the controller's button for "back" is its map's or the wheel's binding.)
    let back = hands.is_some_and(|h| h.back);
    if !esc && !b && !back {
        return;
    }
    let mut open: Open = [false; Layer::STACK.len()];
    for (i, l) in Layer::STACK.into_iter().enumerate() {
        open[i] = match l {
            Layer::QuitCard => quit.open,
            Layer::Typing => typing.0,
            // (The globe and the course map hold the game still too: that is no note mode.)
            Layer::Notes => notes.holds(),
            Layer::Prompt => prompt.is_open(),
            Layer::KeyCapture => drawer.open && drawer.kb.capture.is_some(),
            Layer::TryCard => try_card.as_ref().is_some_and(|t| t.shown),
            Layer::Records => pane.is_open(),
            Layer::TouchMenu => menu.open,
            Layer::Help => flags.help,
            Layer::Drawer => drawer.open,
            Layer::Globe => globe.as_ref().is_some_and(|g| g.open),
            Layer::CourseMap => map.as_ref().is_some_and(|m| m.open),
        };
    }
    if !esc && top(&open) == Some(Layer::Globe) {
        if let Some(g) = globe.as_mut().filter(|_| back) {
            g.close();
        }
        return;
    }
    if !esc && !b {
        return;
    }
    // (Esc and B in the same frame: one press, Esc's.)
    match on_press(&open, !esc, crate::help::can_quit()) {
        Does::Nothing => {}
        Does::AskQuit => quit.open(&mut flags),
        Does::Close(l) => match l {
            Layer::QuitCard => quit.close(&mut flags),
            Layer::Records => pane.close(&mut flags),
            Layer::TouchMenu => menu.close(&mut flags),
            Layer::Help => flags.help = false,
            Layer::Drawer => drawer.open = false,
            Layer::Globe => {
                if let Some(g) = globe.as_mut() {
                    g.close();
                }
            }
            Layer::CourseMap => {
                if let Some(m) = map.as_mut() {
                    m.back();
                }
            }
            Layer::Typing | Layer::Notes | Layer::Prompt | Layer::KeyCapture | Layer::TryCard => {}
        },
    }
}

/// The card: "Quit 7m?", Enter quits, Esc (or B) stays.
fn quit_card_ui(
    mut contexts: EguiContexts,
    mut quit: ResMut<QuitCard>,
    mut flags: ResMut<UiFlags>,
    mut cap: ResMut<crate::UiCapture>,
    keys: Res<ButtonInput<KeyCode>>,
    mut exit: MessageWriter<AppExit>,
    mut typing: ResMut<Typing>,
) -> Result {
    let ctx = contexts.ctx_mut()?.clone();
    // (a text field: a focused button is no typing, Esc still closes what is open)
    typing.0 = ctx.text_edit_focused();
    if !quit.open {
        return Ok(());
    }
    cap.keyboard = true;
    cap.pointer = true;
    if bindings::keyboard().fixed_pressed(&keys, Function::Accept) {
        exit.write(AppExit::Success);
        return Ok(());
    }
    let mut stay = false;
    // (Nothing under the card takes a click.)
    let screen = ctx.content_rect();
    egui::Area::new(egui::Id::new("quit_backdrop"))
        .order(egui::Order::Foreground)
        .fixed_pos(screen.min)
        .show(&ctx, |ui| {
            ui.painter()
                .rect_filled(screen, 0.0, egui::Color32::from_black_alpha(120));
            ui.allocate_rect(screen, egui::Sense::click());
        });
    let mut leave = false;
    egui::Area::new(egui::Id::new("quit_card"))
        .anchor(egui::Align2::CENTER_CENTER, [0.0, 0.0])
        .order(egui::Order::Tooltip)
        .show(&ctx, |ui| {
            egui::Frame::new()
                .fill(crate::drawer::PANEL)
                .corner_radius(12.0)
                .inner_margin(egui::Margin::same(18))
                .show(ui, |ui| {
                    ui.label(
                        egui::RichText::new("Quit 7m?")
                            .color(crate::drawer::YELLOW)
                            .strong()
                            .size(20.0),
                    );
                    ui.add_space(6.0);
                    ui.label(
                        egui::RichText::new(format!(
                            "{} quits, {} stays",
                            fixed_first(Function::Accept),
                            fixed_first(Function::Back)
                        ))
                        .color(crate::drawer::DIM),
                    );
                    ui.add_space(8.0);
                    ui.horizontal(|ui| {
                        leave = ui.button("Quit").clicked();
                        stay = ui.button("Stay").clicked();
                    });
                });
        });
    if leave {
        exit.write(AppExit::Success);
    } else if stay {
        quit.close(&mut flags);
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn with(open: &[Layer]) -> Open {
        let mut o: Open = [false; Layer::STACK.len()];
        for (i, l) in Layer::STACK.into_iter().enumerate() {
            o[i] = open.contains(&l);
        }
        o
    }

    /// Esc closes the topmost layer open, one at a time, and asks to quit only once
    /// nothing is open; where nothing quits (a browser tab) it does nothing then.
    #[test]
    fn esc_closes_from_the_top_then_asks() {
        let mut open = vec![Layer::CourseMap, Layer::Globe, Layer::Drawer, Layer::Help, Layer::Records];
        for want in [Layer::Globe, Layer::Records, Layer::Help, Layer::Drawer, Layer::CourseMap] {
            assert_eq!(on_press(&with(&open), false, true), Does::Close(want));
            open.retain(|l| *l != want);
        }
        assert_eq!(on_press(&with(&open), false, true), Does::AskQuit);
        assert_eq!(
            on_press(&with(&open), false, false),
            Does::Nothing,
            "web: no quit"
        );
        assert_eq!(
            on_press(&with(&[Layer::Globe]), false, true),
            Does::Close(Layer::Globe)
        );
        // The card on top: Esc stays (closes the card).
        assert_eq!(
            on_press(&with(&[Layer::QuitCard]), false, true),
            Does::Close(Layer::QuitCard)
        );
    }

    /// Esc closes the globe, under which the game holds still as it does in note mode, and
    /// not first a panel the globe hides.
    #[test]
    fn esc_closes_the_globe() {
        use bevy::ecs::system::RunSystemOnce;
        let mut w = World::new();
        let mut keys = ButtonInput::<KeyCode>::default();
        keys.press(KeyCode::Escape);
        w.insert_resource(keys);
        w.insert_resource(UiFlags { help: true, paused: false, autodrive: false, frozen: true, waiting: false });
        w.init_resource::<QuitCard>();
        w.init_resource::<crate::name_prompt::NamePrompt>();
        w.init_resource::<Typing>();
        w.init_resource::<crate::notes::NoteMode>();
        w.init_resource::<crate::drawer::DrawerModel>();
        w.init_resource::<crate::records_pane::RecordsPane>();
        w.init_resource::<crate::touch_menu::TouchMenu>();
        w.insert_resource(crate::globe::Globe::for_tests());
        w.run_system_once(esc_rule).unwrap();
        assert!(!w.resource::<crate::globe::Globe>().open);
        assert!(w.resource::<UiFlags>().help && !w.resource::<QuitCard>().open);
    }

    /// On the globe a controller closes it with its own button for that; a B that is not it
    /// leaves the globe, and what is under it, open.
    #[test]
    fn a_controller_closes_the_globe_with_its_own_button() {
        use bevy::ecs::system::RunSystemOnce;
        for back in [false, true] {
            let mut w = World::new();
            w.init_resource::<ButtonInput<KeyCode>>();
            w.insert_resource(UiFlags { help: true, paused: false, autodrive: false, frozen: true, waiting: false });
            w.init_resource::<QuitCard>();
            w.init_resource::<crate::name_prompt::NamePrompt>();
            w.init_resource::<Typing>();
            w.init_resource::<crate::notes::NoteMode>();
            w.init_resource::<crate::drawer::DrawerModel>();
            w.init_resource::<crate::records_pane::RecordsPane>();
            w.init_resource::<crate::touch_menu::TouchMenu>();
            w.insert_resource(crate::globe::Globe::for_tests());
            w.insert_resource(crate::globe::Hands::closing(back));
            let mut pad = Gamepad::default();
            pad.digital_mut().press(GamepadButton::East);
            w.spawn(pad);
            w.run_system_once(esc_rule).unwrap();
            assert_eq!(w.resource::<crate::globe::Globe>().open, !back);
            assert!(w.resource::<UiFlags>().help);
        }
    }

    /// A layer whose Esc is its own word is left to it, and hides what is under it.
    #[test]
    fn layers_with_their_own_esc_keep_it() {
        for l in [
            Layer::Typing,
            Layer::Notes,
            Layer::Prompt,
            Layer::KeyCapture,
            Layer::TryCard,
        ] {
            assert_eq!(
                on_press(&with(&[l, Layer::Drawer]), false, true),
                Does::Nothing,
                "{l:?}"
            );
            // (A note of the course map being typed: its box closes, not the map.)
            assert_eq!(
                on_press(&with(&[l, Layer::CourseMap]), false, true),
                Does::Nothing,
                "{l:?}"
            );
        }
    }

    /// B closes the pane and the card, never asks to quit, and leaves the rest (B is a
    /// shift in driving).
    #[test]
    fn b_closes_panes_and_never_quits() {
        assert_eq!(
            on_press(&with(&[Layer::Records, Layer::Drawer]), true, true),
            Does::Close(Layer::Records)
        );
        assert_eq!(
            on_press(&with(&[Layer::QuitCard]), true, true),
            Does::Close(Layer::QuitCard)
        );
        assert_eq!(
            on_press(&with(&[Layer::CourseMap]), true, true),
            Does::Close(Layer::CourseMap)
        );
        assert_eq!(on_press(&with(&[]), true, true), Does::Nothing);
        assert_eq!(
            on_press(&with(&[Layer::Drawer, Layer::Help]), true, true),
            Does::Nothing
        );
    }

    /// The course map with the "Try this" card over it: the first Esc is the card's, the next
    /// closes the map; B closes the map once the card is gone; neither while a note is typed.
    #[test]
    fn the_try_card_over_the_course_map() {
        use crate::course_map::CourseMap;
        use crate::try_card::TryCard;
        use bevy::ecs::system::RunSystemOnce;
        let mut w = World::new();
        w.init_resource::<ButtonInput<KeyCode>>();
        w.insert_resource(UiFlags {
            help: false,
            paused: false,
            autodrive: false,
            frozen: true,
            waiting: false,
        });
        w.init_resource::<QuitCard>();
        w.init_resource::<Typing>();
        w.init_resource::<crate::notes::NoteMode>();
        w.init_resource::<crate::name_prompt::NamePrompt>();
        w.init_resource::<crate::drawer::DrawerModel>();
        w.init_resource::<crate::records_pane::RecordsPane>();
        w.init_resource::<crate::touch_menu::TouchMenu>();
        w.insert_resource(TryCard::build(None, Some("fly"), true));
        w.init_resource::<CourseMap>();
        let press = |w: &mut World, esc: bool| {
            w.resource_mut::<CourseMap>().open = true;
            let pad = w.spawn(Gamepad::default()).id();
            if esc {
                w.resource_mut::<ButtonInput<KeyCode>>()
                    .press(KeyCode::Escape);
            } else {
                let mut p = w.get_mut::<Gamepad>(pad).unwrap();
                p.digital_mut().press(GamepadButton::East);
            }
            w.run_system_once(esc_rule).unwrap();
            w.despawn(pad);
            w.resource_mut::<ButtonInput<KeyCode>>().reset_all();
            assert!(!w.resource::<QuitCard>().open);
            w.resource::<CourseMap>().open
        };
        assert!(press(&mut w, true), "the card's");
        w.resource_mut::<TryCard>().shown = false;
        assert!(!press(&mut w, true));
        assert!(!press(&mut w, false));
        w.resource_mut::<Typing>().0 = true;
        assert!(press(&mut w, true) && press(&mut w, false), "typing");
    }

    /// The card's pause is its own: let go when it closes, kept when the game was paused.
    #[test]
    fn the_card_pauses_only_what_it_paused() {
        let mut flags = UiFlags {
            help: false,
            paused: false,
            autodrive: false,
            frozen: false,
            waiting: false,
        };
        let mut c = QuitCard::default();
        c.open(&mut flags);
        assert!(flags.paused);
        c.close(&mut flags);
        assert!(!flags.paused);
        flags.paused = true;
        c.open(&mut flags);
        c.close(&mut flags);
        assert!(flags.paused);
        // Opened while the live car waits for its ground: the pause is the card's, and
        // closed in the wait the wait still holds it.
        flags.waiting = true;
        c.open(&mut flags);
        assert!(flags.paused && c.paused_by_card);
        c.close(&mut flags);
        assert!(flags.paused, "the wait's");
        // The wait over (`telemetry`) with the card open: the card still holds it.
        c.open(&mut flags);
        flags.waiting = false;
        c.close(&mut flags);
        assert!(!flags.paused, "no holder left");
    }
}

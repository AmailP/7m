//! The help overlay (H / F1 / gamepad Start): a centred card over a dimmed view, with the
//! controls in sections, keys drawn as keycaps. Drawn with egui, in the setup drawer's
//! look (`drawer::setup_style` sets the fonts and colours on the shared context). Rows for
//! remappable actions show the keys bound now (`keymap`, the drawer's Keyboard tab).
//! On the touch layer (iOS, `--touch`) `touch_menu::touch_help_ui` draws instead: labels
//! over the touch controls, or the `IOS_PAD` card while a controller is in use.

use crate::keymap::CAP_UP as UP;
use crate::keymap::{Action, KeyMap, CAP_DOWN as DOWN, CAP_LEFT as LEFT, CAP_RIGHT as RIGHT};
use crate::UiFlags;
use bevy::prelude::*;
use bevy_egui::{egui, EguiContexts, EguiPrimaryContextPass};

pub struct HelpPlugin;

impl Plugin for HelpPlugin {
    fn build(&self, app: &mut App) {
        // After the drawer, which styles the context on its first frame.
        app.add_systems(
            EguiPrimaryContextPass,
            help_ui.after(crate::drawer::drawer_ui),
        );
    }
}

/// One thing in a row's key column.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum K {
    /// A key or button, drawn as a keycap.
    Cap(&'static str),
    /// "or", drawn as a dim slash between keycaps.
    Or,
    /// A plain word ("drag", "left stick").
    Word(&'static str),
    /// The keys bound to an action now, as keycaps with "or" between them.
    Act(Action),
    /// Two actions side by side (steer left, right): their first keys, "or", their
    /// second keys.
    Pair(Action, Action),
}
use K::{Act, Cap, Or, Pair, Word};

/// One thing in a row's key column, with the bindings filled in.
#[derive(Clone, Debug, PartialEq)]
pub enum Item {
    Cap(String),
    Or,
    Word(String),
}

/// A row's keys with the bindings in `map` (an action without a key shows "unbound").
pub fn expand(keys: &[K], map: &KeyMap) -> Vec<Item> {
    let mut out = Vec::new();
    let caps = |a: Action, out: &mut Vec<Item>| {
        let v = map.caps(a);
        if v.is_empty() {
            out.push(Item::Word("unbound".into()));
        }
        for (i, c) in v.into_iter().enumerate() {
            if i > 0 {
                out.push(Item::Or);
            }
            out.push(Item::Cap(c));
        }
    };
    for k in keys {
        match *k {
            Cap(s) => out.push(Item::Cap(s.to_string())),
            Or => out.push(Item::Or),
            Word(s) => out.push(Item::Word(s.to_string())),
            Act(a) => caps(a, &mut out),
            Pair(a, b) => {
                let (ka, kb) = (map.caps(a), map.caps(b));
                if ka.len() == kb.len() && !ka.is_empty() {
                    for (i, (x, y)) in ka.into_iter().zip(kb).enumerate() {
                        if i > 0 {
                            out.push(Item::Or);
                        }
                        out.push(Item::Cap(x));
                        out.push(Item::Cap(y));
                    }
                } else {
                    caps(a, &mut out);
                    out.push(Item::Word(",".into()));
                    caps(b, &mut out);
                }
            }
        }
    }
    out
}

/// Where a row applies.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum On {
    All,
    Desktop,
    Web,
    /// Where the game can end itself: not in a browser tab, not on iOS.
    Quit,
    /// Where the minimap is drawn: not on iOS, whose touch layer leaves it out.
    Map,
}

#[derive(Debug)]
pub struct Row {
    pub keys: &'static [K],
    pub what: &'static str,
    pub on: On,
}

const fn row(keys: &'static [K], what: &'static str) -> Row {
    Row {
        keys,
        what,
        on: On::All,
    }
}
const fn desktop(keys: &'static [K], what: &'static str) -> Row {
    Row {
        keys,
        what,
        on: On::Desktop,
    }
}
const fn map(keys: &'static [K], what: &'static str) -> Row {
    Row {
        keys,
        what,
        on: On::Map,
    }
}
const fn web(keys: &'static [K], what: &'static str) -> Row {
    Row {
        keys,
        what,
        on: On::Web,
    }
}

#[derive(Debug)]
pub struct Section {
    pub title: &'static str,
    /// A dim line under the title.
    pub note: Option<&'static str>,
    pub rows: &'static [Row],
}

pub const DRIVE: Section = Section {
    title: "DRIVE",
    note: None,
    rows: &[
        row(&[Act(Action::Throttle)], "throttle"),
        row(&[Act(Action::Brake)], "brake"),
        row(&[Pair(Action::SteerLeft, Action::SteerRight)], "steer"),
        row(&[Act(Action::Handbrake)], "handbrake"),
        row(&[Act(Action::ShiftUp)], "shift up"),
        row(&[Act(Action::ShiftDown)], "shift down  (1, N, R)"),
        row(&[Act(Action::Neutral)], "neutral"),
        row(&[Act(Action::Engine)], "engine  2.0 l / 1.6 l"),
        row(&[Act(Action::Engine)], "engine  cup / free intake (cup hatchback)"),
        row(
            &[Act(Action::CarControl)],
            "car's own control: roof (city car), 4x4 lever (hatchback 4x4)",
        ),
        row(&[Act(Action::Aids)], "input aids on / off"),
    ],
};

pub const CAR: Section = Section {
    title: "CAR & SCENE",
    note: None,
    rows: &[
        // (Commas, not " / ": with six names the line is as wide as the card allows.)
        row(&[Act(Action::Car)], "next car: roadster, hatchback 4x4, city car, cup hatchback, saloon, bus"),
        row(
            &[Act(Action::StartRun)],
            "start a timed run (stopped in the start box)",
        ),
        row(
            &[Act(Action::Reset)],
            "reset: where it is; loop and yard: a safe spot nearby",
        ),
        row(
            &[Act(Action::Restart)],
            "back to the start, reset the cones",
        ),
        row(
            &[Act(Action::RestartRun)],
            "restart the timed run (back to the start, name kept)",
        ),
        row(
            &[Act(Action::NextScene)],
            "next scene: parking lot / real road",
        ),
    ],
};

pub const VIEW: Section = Section {
    title: "VIEW",
    note: None,
    rows: &[
        row(
            &[Act(Action::Camera)],
            "camera  chase / cockpit / orbit / top",
        ),
        row(&[Word("mouse")], "orbit: drag turns, wheel zooms"),
        row(&[Act(Action::Flex)], "frame flex  x1 / x20 / x100"),
        row(&[Act(Action::Body)], "body  solid / translucent / frame"),
        row(&[Act(Action::Mute)], "engine sound on / off"),
        row(&[Act(Action::Minimap)], "minimap  near / wide / off"),
    ],
};

pub const PANELS: Section = Section {
    title: "PANELS & TOOLS",
    note: None,
    rows: &[
        row(&[Cap("F3")], "telemetry plots"),
        row(&[Cap("Tab")], "setup drawer; Keyboard tab: keys"),
        row(&[Cap("F2")], "controller: wheel, pedals, curves"),
        desktop(
            &[Act(Action::Screenshot), Or, Cap("F12")],
            "screenshot, then pin notes on it",
        ),
        web(
            &[Act(Action::Screenshot)],
            "copy where you are, then pin notes",
        ),
        row(&[Cap("H"), Or, Cap("F1")], "this help"),
        Row {
            keys: &[Cap("Esc")],
            what: "quit",
            on: On::Quit,
        },
    ],
};

pub const REPLAY: Section = Section {
    title: "PAUSE & REPLAY",
    note: Some("the last 5 minutes; keys while paused:"),
    rows: &[
        row(&[Act(Action::Pause)], "pause / back to the live car"),
        row(&[Cap("Space")], "play / pause the replay"),
        row(&[Cap(LEFT), Cap(RIGHT)], "one frame back / forward"),
        row(&[Cap("["), Cap("]")], "previous / next slide"),
        row(&[Cap(UP), Cap(DOWN)], "replay speed"),
        row(&[Cap("Home"), Cap("End")], "start / end of the recording"),
    ],
};

pub const GAMEPAD: Section = Section {
    title: "GAMEPAD",
    note: None,
    rows: &[
        row(&[Word("left stick")], "steer; flick it for small steps"),
        row(&[Cap("RT"), Cap("LT")], "throttle, brake"),
        row(&[Cap("B"), Or, Cap("RB")], "shift up"),
        row(&[Cap("A"), Or, Cap("LB")], "shift down"),
        row(&[Cap("X")], "handbrake"),
        row(&[Cap("Y")], "camera"),
        row(&[Cap("Back")], "reset the car"),
        row(&[Word("d-pad down")], "start a timed run"),
        row(&[Word("d-pad up")], "restart the timed run"),
        row(&[Word("d-pad left")], "car's own control (roof, 4x4 lever)"),
        map(&[Word("d-pad right")], "minimap  near / wide / off"),
        row(&[Word("right stick")], "up / down: shift; click: neutral"),
        row(&[Cap("Start")], "this help"),
    ],
};

/// The controller on the iPad (the touch help shows it while a controller is in use): the
/// gamepad rows, but its Menu button (mapped to Start) opens the touch menu, where the help
/// is, instead of the help itself. Kept row for row with `GAMEPAD` (tested).
pub const IOS_PAD: Section = Section {
    title: "CONTROLLER",
    note: None,
    rows: &[
        row(&[Word("left stick")], "steer; flick it for small steps"),
        row(&[Cap("RT"), Cap("LT")], "throttle, brake"),
        row(&[Cap("B"), Or, Cap("RB")], "shift up"),
        row(&[Cap("A"), Or, Cap("LB")], "shift down"),
        row(&[Cap("X")], "handbrake"),
        row(&[Cap("Y")], "camera"),
        row(&[Cap("Back")], "reset the car"),
        row(&[Word("d-pad down")], "start a timed run"),
        row(&[Word("d-pad up")], "restart the timed run"),
        row(&[Word("d-pad left")], "car's own control (roof, 4x4 lever)"),
        map(&[Word("d-pad right")], "minimap  near / wide / off"),
        row(&[Word("right stick")], "up / down: shift; click: neutral"),
        row(
            &[Cap("Menu")],
            "touch menu (help is in it); d-pad and A in it, B closes",
        ),
    ],
};

pub const WHEEL: Section = Section {
    title: "WHEEL & PEDALS",
    note: None,
    rows: &[row(&[Cap("F2")], "bind them; 1:1 steering, no aids")],
};

/// The card's three columns, top to bottom.
pub const COLUMNS: [&[Section]; 3] = [&[DRIVE, CAR, WHEEL], &[VIEW, PANELS], &[REPLAY, GAMEPAD]];

/// Credits for the real-road scene data (required attribution; full text in
/// SCENE-LICENCE.md).
pub const CREDITS: &str = "Road scenes: © OpenStreetMap contributors (ODbL). Terrain: \
Ministero dell'Ambiente e della Sicurezza Energetica – Geoportale Nazionale, Piano \
Straordinario di Telerilevamento (lidar), CC BY 4.0 (modified); in the Busa, Provincia \
Autonoma di Trento – LiDAR PAT 2014 / 2018, CC BY 4.0 (modified). Contains modified \
Copernicus DEM data, © DLR e.V. 2010-2014 and © Airbus Defence and Space GmbH 2014-2018, \
provided under COPERNICUS by the European Union and ESA; colours checked against \
Copernicus Sentinel data 2025. The scene files are offered under the ODbL 1.0 \
(SCENE-LICENCE.md).";

pub fn shown(r: &Row) -> bool {
    match r.on {
        On::All => true,
        On::Desktop => !cfg!(target_arch = "wasm32"),
        On::Web => cfg!(target_arch = "wasm32"),
        On::Quit => can_quit(),
        On::Map => !cfg!(target_os = "ios"),
    }
}

/// Esc ends the game (see `On::Quit`).
pub const fn can_quit() -> bool {
    !cfg!(any(target_arch = "wasm32", target_os = "ios"))
}

// ---------------------------------------------------------------------------------------
// Look (the drawer's palette)

const ACCENT: egui::Color32 = egui::Color32::from_rgb(255, 140, 13);
const TEXT: egui::Color32 = egui::Color32::from_rgb(242, 242, 247);
const DIM: egui::Color32 = egui::Color32::from_rgb(150, 156, 178);
pub(crate) const PANEL: egui::Color32 = egui::Color32::from_rgba_premultiplied(12, 14, 23, 245);
pub(crate) const EDGE: egui::Color32 = egui::Color32::from_rgb(52, 56, 76);
const CAP_FILL: egui::Color32 = egui::Color32::from_rgb(38, 42, 60);
const CAP_EDGE: egui::Color32 = egui::Color32::from_rgb(92, 98, 128);

const COL_W: f32 = 404.0;
const KEYS_W: f32 = 112.0;
const ROW_H: f32 = 22.0;

fn help_ui(
    mut contexts: EguiContexts,
    flags: Res<UiFlags>,
    wheel: Res<crate::wheel::WheelState>,
    mode: Res<crate::touch_view::TouchMode>,
) -> Result {
    // (On the touch layer the touch help draws instead, `touch_menu::touch_help_ui`.)
    if !flags.help || flags.frozen || mode.enabled {
        return Ok(());
    }
    let ctx = contexts.ctx_mut()?.clone();
    let screen = ctx.content_rect();
    // Dim the view behind the card (drawn only: the scene keeps running underneath).
    ctx.layer_painter(egui::LayerId::new(
        egui::Order::Middle,
        egui::Id::new("help_scrim"),
    ))
    .rect_filled(screen, 0.0, egui::Color32::from_black_alpha(120));

    egui::Area::new(egui::Id::new("help_card"))
        .order(egui::Order::Foreground)
        .anchor(egui::Align2::CENTER_CENTER, egui::Vec2::ZERO)
        .interactable(false)
        .show(&ctx, |ui| {
            egui::Frame::new()
                .fill(PANEL)
                .stroke(egui::Stroke::new(1.0, EDGE))
                .corner_radius(14.0)
                .inner_margin(egui::Margin::symmetric(26, 20))
                .shadow(egui::Shadow {
                    offset: [0, 8],
                    blur: 28,
                    spread: 0,
                    color: egui::Color32::from_black_alpha(140),
                })
                .show(ui, |ui| card(ui, screen, &wheel.keys));
        });
    Ok(())
}

fn card(ui: &mut egui::Ui, screen: egui::Rect, map: &KeyMap) {
    let gap = 28.0;
    let width = 3.0 * COL_W + 2.0 * gap;
    ui.set_width(width.min(screen.width() - 80.0));
    ui.spacing_mut().item_spacing = egui::vec2(6.0, 4.0);

    // Header: title left, how to close right.
    ui.horizontal(|ui| {
        ui.label(egui::RichText::new("7m").size(26.0).color(ACCENT).strong());
        ui.add_space(6.0);
        ui.vertical(|ui| {
            ui.add_space(9.0);
            ui.label(spaced("CONTROLS", 13.0, TEXT, 3.0));
        });
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            // (Right to left: the last item comes first.)
            ui.label(egui::RichText::new("to close").size(12.0).color(DIM));
            keys(
                ui,
                &expand(&[Cap("Start"), Or, Cap("F1"), Or, Cap("H")], map),
            );
        });
    });
    ui.add_space(6.0);
    let r = ui.available_rect_before_wrap();
    ui.painter().hline(
        r.x_range(),
        r.top(),
        egui::Stroke::new(1.5, ACCENT.gamma_multiply(0.7)),
    );
    ui.add_space(16.0);

    // Three columns.
    ui.horizontal_top(|ui| {
        ui.spacing_mut().item_spacing.x = gap;
        for col in COLUMNS {
            ui.vertical(|ui| {
                ui.spacing_mut().item_spacing.x = 6.0;
                ui.set_width(COL_W);
                for (i, s) in col.iter().enumerate() {
                    if i > 0 {
                        ui.add_space(14.0);
                    }
                    section(ui, s, map);
                }
            });
        }
    });

    // Footer: scene credits.
    ui.add_space(14.0);
    let r = ui.available_rect_before_wrap();
    ui.painter()
        .hline(r.x_range(), r.top(), egui::Stroke::new(1.0, EDGE));
    ui.add_space(10.0);
    ui.label(egui::RichText::new(CREDITS).size(10.5).color(DIM));
}

pub(crate) fn spaced(
    s: &str,
    size: f32,
    colour: egui::Color32,
    spacing: f32,
) -> egui::text::LayoutJob {
    let mut job = egui::text::LayoutJob::default();
    job.append(
        s,
        0.0,
        egui::TextFormat {
            font_id: egui::FontId::proportional(size),
            color: colour,
            extra_letter_spacing: spacing,
            ..Default::default()
        },
    );
    job
}

pub(crate) fn section(ui: &mut egui::Ui, s: &Section, map: &KeyMap) {
    ui.label(spaced(s.title, 11.5, ACCENT, 2.0));
    if let Some(n) = s.note {
        ui.label(egui::RichText::new(n).size(11.5).color(DIM));
    }
    ui.add_space(2.0);
    for r in s.rows.iter().filter(|r| shown(r)) {
        ui.horizontal(|ui| {
            ui.set_min_height(ROW_H);
            ui.allocate_ui_with_layout(
                egui::vec2(KEYS_W, ROW_H),
                egui::Layout::left_to_right(egui::Align::Center),
                |ui| {
                    ui.set_width(KEYS_W);
                    keys(ui, &expand(r.keys, map));
                },
            );
            ui.label(egui::RichText::new(r.what).size(13.5).color(TEXT));
        });
    }
}

pub(crate) fn keys(ui: &mut egui::Ui, ks: &[Item]) {
    ui.spacing_mut().item_spacing.x = 4.0;
    for k in ks {
        match k {
            Item::Cap(s) => keycap(ui, s),
            Item::Or => {
                ui.label(egui::RichText::new("/").size(12.0).color(DIM));
            }
            Item::Word(s) => {
                ui.label(egui::RichText::new(s).size(12.5).color(DIM).italics());
            }
        }
    }
}

/// The width of a keycap for `s` (arrows: square).
pub fn keycap_width(ui: &egui::Ui, s: &str) -> f32 {
    if is_arrow(s) {
        return 20.0;
    }
    let galley = ui
        .painter()
        .layout_no_wrap(s.to_string(), egui::FontId::monospace(12.0), TEXT);
    (galley.size().x + 10.0).max(20.0)
}

fn is_arrow(s: &str) -> bool {
    [UP, DOWN, LEFT, RIGHT].contains(&s)
}

/// One key drawn as a keycap (arrows as triangles).
pub fn keycap(ui: &mut egui::Ui, s: &str) {
    let size = egui::vec2(keycap_width(ui, s), 19.0);
    let (rect, _) = ui.allocate_exact_size(size, egui::Sense::hover());
    paint_keycap(ui.painter(), rect, s, CAP_EDGE);
}

/// A keycap in `rect` with an edge colour (the drawer's Keyboard tab draws its key slots
/// with it).
pub fn paint_keycap(p: &egui::Painter, rect: egui::Rect, s: &str, edge: egui::Color32) {
    // A darker lower edge, as on a real key.
    p.rect_filled(
        rect.translate(egui::vec2(0.0, 1.5)),
        4.0,
        egui::Color32::from_rgb(20, 22, 32),
    );
    p.rect(
        rect,
        4.0,
        CAP_FILL,
        egui::Stroke::new(1.0, edge),
        egui::StrokeKind::Inside,
    );
    let arrow = match s {
        UP => Some(egui::vec2(0.0, -1.0)),
        DOWN => Some(egui::vec2(0.0, 1.0)),
        LEFT => Some(egui::vec2(-1.0, 0.0)),
        RIGHT => Some(egui::vec2(1.0, 0.0)),
        _ => None,
    };
    match arrow {
        Some(d) => {
            let c = rect.center();
            let n = egui::vec2(-d.y, d.x);
            let pts = vec![c + d * 4.5, c - d * 3.0 + n * 4.5, c - d * 3.0 - n * 4.5];
            p.add(egui::Shape::convex_polygon(pts, TEXT, egui::Stroke::NONE));
        }
        None => {
            let galley = p.layout_no_wrap(s.to_string(), egui::FontId::monospace(12.0), TEXT);
            p.galley(rect.center() - galley.size() * 0.5, galley, TEXT);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rows() -> impl Iterator<Item = &'static Row> {
        COLUMNS
            .iter()
            .flat_map(|c| c.iter())
            .flat_map(|s| s.rows.iter())
    }

    #[test]
    fn sections_are_complete() {
        for col in COLUMNS {
            for s in col {
                assert!(!s.rows.is_empty(), "{} has no rows", s.title);
                for r in s.rows {
                    assert!(
                        r.keys.iter().any(|k| !matches!(k, Or)),
                        "{}: row without keys",
                        s.title
                    );
                    assert!(!r.what.is_empty());
                    assert_ne!(r.keys.first(), Some(&Or));
                    assert_ne!(r.keys.last(), Some(&Or));
                }
            }
        }
        // Every remappable action has a row.
        for a in Action::ALL {
            assert!(
                rows().any(|r| r.keys.iter().any(|k| match *k {
                    Act(x) => x == a,
                    Pair(x, y) => x == a || y == a,
                    _ => false,
                })),
                "{a:?} is not on the help card"
            );
        }
    }

    /// The controller's d-pad: down starts a timed run, up restarts it, left is the car's
    /// own control (on the PC's card and the iPad's alike).
    #[test]
    fn the_d_pad_rows() {
        for s in [&GAMEPAD, &IOS_PAD] {
            let what = |w: &'static str| s.rows.iter().find(|r| r.keys == [Word(w)]).unwrap().what;
            assert_eq!(what("d-pad down"), "start a timed run");
            assert_eq!(what("d-pad up"), "restart the timed run");
            assert_eq!(what("d-pad left"), "car's own control (roof, 4x4 lever)");
        }
    }

    #[test]
    fn ios_pad_card_names_menu() {
        assert!(IOS_PAD
            .rows
            .iter()
            .any(|r| r.keys.first() == Some(&Cap("Menu"))));
        // Not the PC's Start: help (on iOS the Menu button opens the touch menu).
        assert!(!IOS_PAD.rows.iter().any(|r| r.keys.contains(&Cap("Start"))));
    }

    #[test]
    fn ios_pad_card_is_the_gamepad_card_otherwise() {
        let pc: Vec<_> = GAMEPAD
            .rows
            .iter()
            .filter(|r| r.keys != [Cap("Start")])
            .map(|r| (r.keys, r.what, r.on))
            .collect();
        let ios: Vec<_> = IOS_PAD
            .rows
            .iter()
            .filter(|r| r.keys != [Cap("Menu")])
            .map(|r| (r.keys, r.what, r.on))
            .collect();
        assert_eq!(pc, ios);
        assert_eq!(IOS_PAD.rows.len(), GAMEPAD.rows.len());
    }

    #[test]
    fn desktop_rows() {
        // The desktop build lists quitting and the screenshot key, not the web line.
        let shown: Vec<&Row> = rows().filter(|r| shown(r)).collect();
        assert!(shown.iter().any(|r| r.what == "quit"));
        assert_eq!(
            shown
                .iter()
                .filter(|r| r.keys.first() == Some(&Act(Action::Screenshot)))
                .count(),
            1
        );
    }

    #[test]
    fn rows_follow_the_bindings() {
        use bevy::prelude::KeyCode;
        let cap = |s: &str| Item::Cap(s.to_string());
        let find = |what: &str| rows().find(|r| r.what == what).unwrap().keys;
        // Defaults.
        let m = KeyMap::default();
        assert_eq!(expand(find("throttle"), &m), [cap(UP), Item::Or, cap("W")]);
        assert_eq!(
            expand(find("steer"), &m),
            [cap(LEFT), cap(RIGHT), Item::Or, cap("A"), cap("D")]
        );
        assert_eq!(expand(find("shift up"), &m), [cap("K"), Item::Or, cap("E")]);
        assert_eq!(expand(find("engine  2.0 l / 1.6 l"), &m), [cap("L")]);
        assert_eq!(expand(find("engine sound on / off"), &m), [cap("V")]);
        assert_eq!(
            expand(find("screenshot, then pin notes on it"), &m),
            [cap("I"), Item::Or, cap("F12")]
        );
        // Rebound: the card shows the new keys.
        let mut m = KeyMap::default();
        m.take_over(Action::Camera, 0, KeyCode::ShiftRight).unwrap();
        m.clear(Action::Camera, 1).unwrap();
        m.clear(Action::SteerRight, 1).unwrap();
        m.clear(Action::Mute, 0).unwrap();
        m.take_over(Action::ShiftUp, 0, KeyCode::KeyX).unwrap();
        assert_eq!(
            expand(find("camera  chase / cockpit / orbit / top"), &m),
            [cap("R Shift")]
        );
        assert_eq!(
            expand(find("steer"), &m),
            [
                cap(LEFT),
                Item::Or,
                cap("A"),
                Item::Word(",".into()),
                cap(RIGHT)
            ]
        );
        assert_eq!(
            expand(find("engine sound on / off"), &m),
            [Item::Word("unbound".into())]
        );
        assert_eq!(expand(find("shift up"), &m), [cap("X"), Item::Or, cap("E")]);
        // Fixed keys stay as they are.
        assert_eq!(expand(find("telemetry plots"), &m), [cap("F3")]);
        // The car's own control, the start and the run's restart, by default.
        let m = KeyMap::default();
        assert_eq!(
            expand(
                find("car's own control: roof (city car), 4x4 lever (hatchback 4x4)"),
                &m
            ),
            [cap("X"), Item::Or, cap("J")]
        );
        assert_eq!(
            expand(find("start a timed run (stopped in the start box)"), &m),
            [cap("Y")]
        );
        let c = crate::keymap::cmd_name();
        assert_eq!(
            expand(
                find("restart the timed run (back to the start, name kept)"),
                &m
            ),
            [cap(&format!("{c}+Y"))]
        );
    }
}

//! The help overlay (H / F1 / gamepad Start): a centred card over a dimmed view, with the
//! controls in sections, keys drawn as keycaps. A click on the card closes it too
//! (`show`). Drawn with egui, in the setup drawer's
//! look (`drawer::setup_style` sets the fonts and colours on the shared context). A row names
//! the function, not its key: remappable ones show the keys bound now (`keymap`, the drawer's
//! Keyboard tab), the others those the keyboard's file fixes for them.
//! The card is laid out for the window by `layout`, a function of the context's fonts, the
//! window's size and the key map (measured by the tests without a window), and painted
//! from what it returns: it fits the window with a margin at 1280x720 and above.
//! On the touch layer (iOS, `--touch`) `touch_menu::touch_help_ui` draws instead: labels
//! over the touch controls, or the `IOS_PAD` card while a controller is in use.

use crate::controls::Function;
use crate::controls::keymap::CAP_UP as UP;
use crate::controls::keymap::{fixed_caps, KeyMap, CAP_DOWN as DOWN, CAP_LEFT as LEFT, CAP_RIGHT as RIGHT};
use crate::UiFlags;
use bevy::prelude::*;
use bevy_egui::{egui, EguiContexts, EguiPrimaryContextPass};

pub struct HelpPlugin;

impl Plugin for HelpPlugin {
    fn build(&self, app: &mut App) {
        // After the drawer, which styles the context on its first frame; before the two
        // cards shown over the help, which move themselves to the top each frame: egui
        // brings a pressed area to the front, and theirs is the last word.
        app.add_systems(
            EguiPrimaryContextPass,
            help_ui
                .after(crate::drawer::drawer_ui)
                .before(crate::try_card::card_ui)
                .before(crate::qr::card_ui),
        );
    }
}

/// One thing in a row's key column.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum K {
    /// A controller's button, drawn as a keycap.
    Cap(&'static str),
    /// "or", drawn as a dim slash between keycaps.
    Or,
    /// A plain word ("drag", "left stick").
    Word(&'static str),
    /// The keys bound to a function now, as keycaps with "or" between them.
    Act(Function),
    /// Two functions side by side (steer left, right): their first keys, "or", their
    /// second keys.
    Pair(Function, Function),
    /// The keys fixed for a function, as keycaps with "or" between them.
    Fixed(Function),
    /// The first of them alone, where the others are the same key elsewhere on the keyboard
    /// (Enter, and the numpad's).
    OneFixed(Function),
}
use K::{Act, Cap, Fixed, OneFixed, Or, Pair, Word};

/// One thing in a row's key column, with the bindings filled in.
#[derive(Clone, Debug, PartialEq)]
pub enum Item {
    Cap(String),
    Or,
    Word(String),
}

/// A row's keys with the bindings in `map` (a function without a key shows "unbound").
pub fn expand(keys: &[K], map: &KeyMap) -> Vec<Item> {
    let mut out = Vec::new();
    let list = |v: Vec<String>, out: &mut Vec<Item>| {
        for (i, c) in v.into_iter().enumerate() {
            if i > 0 {
                out.push(Item::Or);
            }
            out.push(Item::Cap(c));
        }
    };
    let caps = |a: Function, out: &mut Vec<Item>| {
        let v = map.caps(a);
        if v.is_empty() {
            out.push(Item::Word("unbound".into()));
        }
        list(v, out);
    };
    for k in keys {
        match *k {
            Cap(s) => out.push(Item::Cap(s.to_string())),
            Or => out.push(Item::Or),
            Word(s) => out.push(Item::Word(s.to_string())),
            Act(a) => caps(a, &mut out),
            Fixed(a) => list(fixed_caps(a), &mut out),
            OneFixed(a) => list(fixed_caps(a).into_iter().take(1).collect(), &mut out),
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
    /// Where it cannot.
    NoQuit,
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
        row(&[Act(Function::Throttle)], "throttle"),
        row(&[Act(Function::Brake)], "brake"),
        row(&[Pair(Function::SteerLeft, Function::SteerRight)], "steer"),
        row(&[Act(Function::Handbrake)], "handbrake"),
        row(
            &[Pair(Function::ShiftUp, Function::ShiftDown)],
            "shift up / down",
        ),
        row(&[Act(Function::Neutral)], "neutral"),
        row(&[Act(Function::Engine)], "switch engine"),
        row(&[Act(Function::CarControl)], "car's own control"),
        row(&[Act(Function::Lights)], "lights: off / low / high"),
        row(
            &[Pair(Function::SignalLeft, Function::SignalRight)],
            "turn signal left / right",
        ),
        row(&[Act(Function::InputAids)], "input aids: on / off"),
    ],
};

pub const CAR: Section = Section {
    title: "CAR & SCENE",
    note: None,
    rows: &[
        row(&[Act(Function::Car)], "next car"),
        row(
            &[Pair(Function::StartRun, Function::RestartRun)],
            "timed run: start / restart",
        ),
        row(&[Act(Function::Reset)], "reset"),
        row(&[Act(Function::BackToStart)], "back to the start"),
        row(&[Act(Function::NextScene)], "next place"),
        // (The map's own keys are in its bottom line, `course_map::keys_line`. In a browser the drawer opens it.)
        desktop(&[Act(Function::CourseMap)], "course map: open / close"),
        desktop(&[Act(Function::CourseMap), Word("then"), OneFixed(Function::MapRace)], "make a race of your own"),
    ],
};

pub const VIEW: Section = Section {
    title: "VIEW",
    note: None,
    rows: &[
        row(
            &[Act(Function::Camera)],
            "camera: chase / cockpit / orbit / top",
        ),
        row(&[Word("mouse")], "orbit: drag turns, wheel zooms"),
        desktop(&[Word("clock")], "drag: time; H D M: wheel / drag; NOW"),
        desktop(&[Word("dash")], "click the lamps and switches"),
        row(&[Act(Function::Body)], "body: solid / translucent / frame"),
        row(&[Act(Function::EngineSound)], "engine sound: on / off"),
        row(&[Act(Function::Minimap)], "minimap: near / wide / off"),
    ],
};

pub const PANELS: Section = Section {
    title: "PANELS & TOOLS",
    note: None,
    rows: &[
        row(&[Fixed(Function::Telemetry)], "telemetry plots"),
        row(
            &[Fixed(Function::Drawer)],
            "setup drawer; Keyboard tab: keys",
        ),
        row(
            &[Fixed(Function::ControllerTab)],
            "controller: gamepad, wheel, pedals",
        ),
        desktop(
            &[Act(Function::Screenshot), Or, Fixed(Function::Screenshot)],
            "screenshot, then pin notes on it",
        ),
        web(
            &[Act(Function::Screenshot)],
            "copy where you are, then pin notes",
        ),
        Row {
            keys: &[Fixed(Function::FullScreen)],
            what: "full screen / window",
            on: On::Quit,
        },
        row(&[Fixed(Function::Help)], "this help"),
        Row {
            keys: &[Fixed(Function::Quit)],
            what: "close what is open; then quit",
            on: On::Quit,
        },
        Row {
            keys: &[Fixed(Function::Back)],
            what: "close what is open",
            on: On::NoQuit,
        },
    ],
};

/// The world scene's globe (a beta): its key, and those while it is open (`globe.rs`). (A
/// browser keeps Cmd-G for itself: no key there until one is chosen in the Keyboard tab.)
pub const GLOBE: Section = Section {
    title: "GLOBE (BETA)",
    note: Some("Cmd/Ctrl-C copies the coordinates; Esc closes it too"),
    rows: &[
        desktop(&[Act(Function::Globe)], "open / close the globe"),
        row(&[Word("drag")], "turn the earth; arrow keys too"),
        row(
            &[Fixed(Function::GlobeIn), Fixed(Function::GlobeOut)],
            "closer / farther; mouse wheel too",
        ),
        row(
            &[Word("click"), OneFixed(Function::GlobeDrive)],
            "choose a place / drive there",
        ),
        row(
            &[Fixed(Function::GlobeNextArea)],
            "over the next area's start",
        ),
        row(
            &[Fixed(Function::GlobeSource)],
            "bricks: this machine / online",
        ),
    ],
};

pub const REPLAY: Section = Section {
    title: "PAUSE & REPLAY",
    note: Some("the last 5 minutes; keys while paused:"),
    rows: &[
        row(&[Act(Function::Pause)], "pause / back to the live car"),
        row(&[Fixed(Function::ReplayPlay)], "play / pause the replay"),
        row(
            &[Fixed(Function::ReplayBack), Fixed(Function::ReplayForward)],
            "one frame back / forward",
        ),
        row(
            &[
                Fixed(Function::ReplayPrevSlide),
                Fixed(Function::ReplayNextSlide),
            ],
            "previous / next slide",
        ),
        row(
            &[Fixed(Function::ReplayFaster), Fixed(Function::ReplaySlower)],
            "replay speed",
        ),
        row(
            &[Fixed(Function::ReplayFirst), Fixed(Function::ReplayLast)],
            "start / end of the recording",
        ),
    ],
};

pub const GAMEPAD: Section = Section {
    title: "GAMEPAD",
    note: None,
    rows: &[
        row(&[Word("left stick")], "steer; click: map"),
        row(&[Cap("RT"), Cap("LT")], "throttle / brake"),
        row(&[Cap("B"), Or, Cap("RB")], "shift up"),
        row(&[Cap("A"), Or, Cap("LB")], "shift down"),
        row(&[Cap("X")], "handbrake"),
        row(&[Cap("Y")], "camera"),
        row(&[Cap("Back")], "reset the car"),
        row(&[Word("d-pad down")], "start a timed run"),
        row(&[Word("d-pad up")], "restart the timed run"),
        row(&[Word("d-pad left")], "car's own control"),
        map(&[Word("d-pad right")], "minimap: near / wide / off"),
        row(&[Word("right stick")], "up / down: shift; click: neutral"),
        row(&[Word("globe")], "stick, RT / LT; A drives there, B closes"),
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
        row(&[Word("left stick")], "steer; click: map"),
        row(&[Cap("RT"), Cap("LT")], "throttle / brake"),
        row(&[Cap("B"), Or, Cap("RB")], "shift up"),
        row(&[Cap("A"), Or, Cap("LB")], "shift down"),
        row(&[Cap("X")], "handbrake"),
        row(&[Cap("Y")], "camera"),
        row(&[Cap("Back")], "reset the car"),
        row(&[Word("d-pad down")], "start a timed run"),
        row(&[Word("d-pad up")], "restart the timed run"),
        row(&[Word("d-pad left")], "car's own control"),
        map(&[Word("d-pad right")], "minimap: near / wide / off"),
        row(&[Word("right stick")], "up / down: shift; click: neutral"),
        row(&[Word("globe")], "stick, RT / LT; A drives there, B closes"),
        row(
            &[Cap("Menu")],
            "touch menu (help is in it); d-pad and A in it, B closes",
        ),
    ],
};

pub const WHEEL: Section = Section {
    title: "WHEEL & PEDALS",
    note: None,
    rows: &[
        row(
            &[Fixed(Function::ControllerTab)],
            "bind them; 1:1 steering, no aids",
        ),
        desktop(&[Word("d-pad")], "as a controller's"),
        desktop(&[Word("globe")], "d-pad turns it, paddles zoom"),
        // (No D-pad of a wheel in a browser: `WheelState::read_dpad`.)
        web(&[Word("globe")], "paddles zoom; bind the rest"),
    ],
};

/// The card's three columns, top to bottom.
pub const COLUMNS: [&[Section]; 3] = [
    &[DRIVE, CAR, WHEEL],
    &[VIEW, PANELS, GLOBE],
    &[REPLAY, GAMEPAD],
];

pub fn shown(r: &Row) -> bool {
    match r.on {
        On::All => true,
        On::Desktop => !cfg!(target_arch = "wasm32"),
        On::Web => cfg!(target_arch = "wasm32"),
        On::Quit => can_quit(),
        On::NoQuit => !can_quit(),
        On::Map => !cfg!(target_os = "ios"),
    }
}

/// Esc, with nothing open, can end the game (see `On::Quit`, `esc`).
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

/// The touch layer's controller card (`touch_menu::pad_card_ui`) lays `IOS_PAD` out with
/// `section` at these fixed sizes; the PC's card is laid out by `layout`.
const KEYS_W: f32 = 112.0;
const ROW_H: f32 = 22.0;

fn help_ui(
    mut contexts: EguiContexts,
    mut flags: ResMut<UiFlags>,
    wheel: Res<crate::wheel::WheelState>,
    mode: Res<crate::touch_view::TouchMode>,
) -> Result {
    // (On the touch layer the touch help draws instead, `touch_menu::touch_help_ui`.)
    if !flags.help || flags.frozen || mode.enabled {
        return Ok(());
    }
    let ctx = contexts.ctx_mut()?.clone();
    if show(&ctx, &wheel.keys, &crate::about::credits()).1 {
        flags.help = false;
    }
    Ok(())
}

/// One pass of the help: the dimmed view and the card; where the card is and whether it
/// was clicked. A click anywhere on the card closes it, as it hides the tuning page's
/// card and the "Try this" card, by the same means (`qr::click_area`): the click is the
/// card's and does not reach the game. A click beside the card, on the dimmed view, is
/// the game's as before (the camera's drag). `credits`: whom the scene's data is from
/// (required attribution; `about::credits`: the loaded set's own words).
pub fn show(ctx: &egui::Context, map: &KeyMap, credits: &str) -> (egui::Rect, bool) {
    let screen = ctx.content_rect();
    // Dim the view behind the card (drawn only: the scene keeps running underneath).
    ctx.layer_painter(egui::LayerId::new(
        egui::Order::Middle,
        egui::Id::new("help_scrim"),
    ))
    .rect_filled(screen, 0.0, egui::Color32::from_black_alpha(120));

    let l = layout(ctx, screen, map, credits);
    let (_, rect, clicked) = crate::qr::click_area(
        ctx,
        "help_card",
        egui::Align2::CENTER_CENTER,
        [0.0, 0.0],
        |ui| {
            egui::Frame::new()
                .fill(PANEL)
                .stroke(egui::Stroke::new(1.0, EDGE))
                .corner_radius(14.0)
                .inner_margin(l.pad)
                .shadow(egui::Shadow {
                    offset: [0, 8],
                    blur: 28,
                    spread: 0,
                    color: egui::Color32::from_black_alpha(140),
                })
                .show(ui, |ui| card(ui, &l));
        },
    );
    (rect, clicked)
}

fn card(ui: &mut egui::Ui, l: &CardLayout) {
    let (rect, _) = ui.allocate_exact_size(l.content.size(), egui::Sense::hover());
    l.paint(ui.painter(), rect.min);
}

// ---------------------------------------------------------------------------------------
// Layout: measured without a window (`layout`), then painted (`CardLayout::paint`)
//
// The rule. The card never comes nearer than `MARGIN` to the window's edge.
// - Width: the card is as wide as the window allows, up to `MAX_W` (scaled with the
//   type), and its three columns share that width equally. A description too long for its column wraps under itself;
//   nothing is cut and nothing scrolls (a click on the card closes it and it takes no
//   key or button of its own, so a scrolled card would hide rows from a driver on a
//   wheel or a pad).
// - Height: wrapping makes the card taller, and a low window (1280x720) has no room for
//   20 rows a column at the full type. So the card is laid out at the largest of
//   `TYPE_STEPS` at which it fits; every size, gap and key cap scales with the step.
// A window too small for the smallest step gets that step and is cut.

/// The description's size at each type step [pt], largest first; every other size, gap
/// and key cap on the card scales with it.
pub const TYPE_STEPS: [f32; 5] = [13.5, 12.5, 11.5, 10.5, 9.5];
/// The least gap between the card and the window's edge, on every side [pt].
pub const MARGIN: f32 = 24.0;
/// The card's greatest width at the full type [pt].
const MAX_W: f32 = 1480.0;
/// At the full type: the gap between two columns, the card's padding, its outline.
const GAP: f32 = 28.0;
const PAD: egui::Vec2 = egui::vec2(26.0, 20.0);
const OUTLINE: f32 = 1.0;
/// The gap between a column's key caps and its descriptions, at the full type.
const KEYS_GAP: f32 = 14.0;
/// The share of a column its key caps may take; a row with wider keys (a long rebound
/// name) pushes its own description right.
const KEYS_SHARE: f32 = 0.45;

/// One row as laid out [window pt]. (Measurements: the game draws from `draw`, the tests
/// read the rest.)
#[cfg_attr(not(test), allow(dead_code))]
#[derive(Clone, Debug)]
pub struct RowBox {
    pub section: &'static str,
    pub what: &'static str,
    /// Which of the card's columns it is in.
    pub column: usize,
    /// Its key caps and its description.
    pub keys: egui::Rect,
    pub text: egui::Rect,
    /// The whole row.
    pub rect: egui::Rect,
    /// The lines its description takes (more than one: wrapped).
    pub lines: usize,
}

/// The card laid out for a window: where everything is [window pt], and what to draw.
#[cfg_attr(not(test), allow(dead_code))]
pub struct CardLayout {
    pub window: egui::Rect,
    /// The card with its outline, centred in the window.
    pub card: egui::Rect,
    /// The card inside its padding.
    pub content: egui::Rect,
    /// The type step chosen (the description's size, pt).
    pub step: f32,
    /// The padding between `card`'s outline and `content`.
    pub pad: egui::Margin,
    pub header: egui::Rect,
    pub columns: [egui::Rect; 3],
    /// Section titles and their notes.
    pub titles: Vec<egui::Rect>,
    pub rows: Vec<RowBox>,
    pub credits: egui::Rect,
    /// What to draw, from `content`'s top left corner.
    draw: Vec<Draw>,
}

enum Draw {
    Text(egui::Pos2, std::sync::Arc<egui::Galley>),
    Cap(egui::Rect, String),
    /// A line across the content: its height, width and colour.
    Line(f32, f32, egui::Color32),
}

impl CardLayout {
    /// Whether the card is inside the window with its margin on every side.
    pub fn fits(&self) -> bool {
        self.window.shrink(MARGIN).contains_rect(self.card)
    }

    fn scale(&self) -> f32 {
        self.step / TYPE_STEPS[0]
    }

    /// Draws the card's content with its top left corner at `at`.
    fn paint(&self, p: &egui::Painter, at: egui::Pos2) {
        let o = at.to_vec2();
        for d in &self.draw {
            match d {
                Draw::Text(pos, g) => {
                    p.galley(*pos + o, g.clone(), TEXT);
                }
                Draw::Cap(r, s) => paint_keycap_sized(p, r.translate(o), s, CAP_EDGE, self.scale()),
                Draw::Line(y, w, c) => {
                    p.hline(
                        at.x..=at.x + self.content.width(),
                        at.y + y,
                        egui::Stroke::new(*w, *c),
                    );
                }
            }
        }
    }
}

/// The card for a window of `window`'s size with the keys bound in `map`: at the largest
/// type step at which it fits (the smallest, if none does). Needs only the context's
/// fonts, so it can be measured without a window (inside a pass: the tests).
pub fn layout(ctx: &egui::Context, window: egui::Rect, map: &KeyMap, credits: &str) -> CardLayout {
    let mut l = layout_at(ctx, window, map, credits, TYPE_STEPS[0]);
    for step in &TYPE_STEPS[1..] {
        if l.fits() {
            break;
        }
        l = layout_at(ctx, window, map, credits, *step);
    }
    l
}

/// One thing in a row's key column, measured.
enum Piece {
    Cap(String, egui::Vec2),
    Text(std::sync::Arc<egui::Galley>),
}

/// Text and key caps at one type step.
struct Pen<'a> {
    ctx: &'a egui::Context,
    /// The step's scale (1 at the full type).
    s: f32,
}

impl Pen<'_> {
    fn job(&self, job: egui::text::LayoutJob) -> std::sync::Arc<egui::Galley> {
        self.ctx.fonts_mut(|f| f.layout_job(job))
    }

    /// `text` at `pt` (at the full type), wrapped at `wrap`.
    fn text(
        &self,
        text: &str,
        pt: f32,
        colour: egui::Color32,
        wrap: f32,
    ) -> std::sync::Arc<egui::Galley> {
        self.job(egui::text::LayoutJob::simple(
            text.to_string(),
            egui::FontId::proportional(pt * self.s),
            colour,
            wrap,
        ))
    }

    /// `what` at `pt` in lines no wider than `width`: broken after a slash where one is in
    /// reach, so that a list of options breaks between two options and not inside a
    /// name, else at a space. (A word wider than `width` is left to the text layout.)
    fn wrapped(&self, what: &str, pt: f32, width: f32) -> String {
        let fits = |t: &str| self.text(t, pt, TEXT, f32::INFINITY).size().x <= width;
        let mut out = String::new();
        let mut rest = what;
        while !fits(rest) {
            let reach: Vec<usize> = rest
                .match_indices(' ')
                .map(|(i, _)| i)
                .filter(|&i| i > 0 && fits(&rest[..i]))
                .collect();
            let after_slash = reach.iter().rev().find(|&&i| rest[..i].ends_with('/'));
            let Some(&cut) = after_slash.or(reach.last()) else {
                break;
            };
            out.push_str(&rest[..cut]);
            out.push('\n');
            rest = &rest[cut + 1..];
        }
        out.push_str(rest);
        out
    }

    /// A row's keys measured, and their width together.
    fn keys(&self, items: &[Item]) -> (Vec<Piece>, f32) {
        let s = self.s;
        let pieces: Vec<Piece> = items
            .iter()
            .map(|k| match k {
                Item::Cap(c) => {
                    let w = if is_arrow(c) {
                        20.0 * s
                    } else {
                        let g = self.job(egui::text::LayoutJob::simple(
                            c.clone(),
                            egui::FontId::monospace(12.0 * s),
                            TEXT,
                            f32::INFINITY,
                        ));
                        (g.size().x + 10.0 * s).max(20.0 * s)
                    };
                    Piece::Cap(c.clone(), egui::vec2(w, 19.0 * s))
                }
                Item::Or => Piece::Text(self.text("/", 12.0, DIM, f32::INFINITY)),
                Item::Word(w) => {
                    let mut job = egui::text::LayoutJob::default();
                    job.append(
                        w,
                        0.0,
                        egui::TextFormat {
                            font_id: egui::FontId::proportional(12.5 * s),
                            color: DIM,
                            italics: true,
                            ..Default::default()
                        },
                    );
                    Piece::Text(self.job(job))
                }
            })
            .collect();
        let width = pieces
            .iter()
            .map(|p| match p {
                Piece::Cap(_, size) => size.x,
                Piece::Text(g) => g.size().x,
            })
            .sum::<f32>()
            + 4.0 * s * pieces.len().saturating_sub(1) as f32;
        (pieces, width)
    }

    /// Puts measured keys in a line from `left`, centred on its height; the space taken.
    fn place(&self, draw: &mut Vec<Draw>, pieces: Vec<Piece>, left: egui::Pos2) -> egui::Rect {
        let mut x = left.x;
        let mut all = egui::Rect::from_min_size(left, egui::Vec2::ZERO);
        for p in pieces {
            let size = match &p {
                Piece::Cap(_, size) => *size,
                Piece::Text(g) => g.size(),
            };
            let r = egui::Rect::from_min_size(egui::pos2(x, left.y - size.y / 2.0), size);
            match p {
                Piece::Cap(c, _) => draw.push(Draw::Cap(r, c)),
                Piece::Text(g) => draw.push(Draw::Text(r.min, g)),
            }
            all = all.union(r);
            x = r.max.x + 4.0 * self.s;
        }
        all
    }
}

/// The card at one type step (`layout` chooses the step).
fn layout_at(ctx: &egui::Context, window: egui::Rect, map: &KeyMap, credits: &str, step: f32) -> CardLayout {
    let s = step / TYPE_STEPS[0];
    let pen = Pen { ctx, s };
    let pad = egui::Margin::symmetric((PAD.x * s).round() as i8, (PAD.y * s).round() as i8);
    // (The frame draws its outline outside the padding.)
    let edge = egui::vec2(pad.left as f32 + OUTLINE, pad.top as f32 + OUTLINE);
    let card_w = (MAX_W * s).min(window.width() - 2.0 * MARGIN).floor();
    let w = (card_w - 2.0 * edge.x).max(0.0);
    let gap = GAP * s;
    let row_h = ROW_H * s;
    let mut draw = Vec::new();

    // Header: title left, how to close right, a line under both.
    let title = pen.text("7m", 26.0, ACCENT, f32::INFINITY);
    let controls = pen.job(spaced("CONTROLS", 13.0 * s, TEXT, 3.0 * s));
    let head_h = title.size().y;
    draw.push(Draw::Text(
        egui::pos2(
            title.size().x + 12.0 * s,
            head_h - controls.size().y - 5.0 * s,
        ),
        controls,
    ));
    draw.push(Draw::Text(egui::Pos2::ZERO, title));
    let close = pen.text("to close", 12.0, DIM, f32::INFINITY);
    let (pieces, kw) = pen.keys(&expand(
        &[
            Fixed(Function::Help),
            Or,
            Fixed(Function::Back),
            Or,
            Cap("Start"),
            Or,
            Word("click"),
        ],
        map,
    ));
    let close_x = w - close.size().x;
    pen.place(
        &mut draw,
        pieces,
        egui::pos2(close_x - 6.0 * s - kw, head_h / 2.0),
    );
    draw.push(Draw::Text(
        egui::pos2(close_x, (head_h - close.size().y) / 2.0),
        close,
    ));
    let header = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(w, head_h));
    let rule = head_h + 6.0 * s;
    draw.push(Draw::Line(rule, 1.5 * s, ACCENT.gamma_multiply(0.7)));
    let top = rule + 16.0 * s;

    // Three columns of equal width. In each, the key caps stand in one column, as wide
    // as the column's widest keys, and the descriptions in the next.
    let col_w = ((w - 2.0 * gap) / 3.0).max(0.0);
    let mut titles = Vec::new();
    let mut rows = Vec::new();
    let mut bottom = top;
    for (c, col) in COLUMNS.iter().enumerate() {
        let x0 = c as f32 * (col_w + gap);
        // (a section with no row shown here, as the globe's on the web, is left out)
        let sections = || col.iter().filter(|s| s.rows.iter().any(shown));
        let keys_w = sections()
            .flat_map(|s| s.rows.iter().filter(|r| shown(r)))
            .map(|r| pen.keys(&expand(r.keys, map)).1)
            .fold(0.0, f32::max)
            .min(col_w * KEYS_SHARE);
        let mut y = top;
        for (i, sec) in sections().enumerate() {
            if i > 0 {
                y += 14.0 * s;
            }
            let t = pen.job(spaced(sec.title, 11.5 * s, ACCENT, 2.0 * s));
            titles.push(egui::Rect::from_min_size(egui::pos2(x0, y), t.size()));
            let h = t.size().y;
            draw.push(Draw::Text(egui::pos2(x0, y), t));
            y += h + 4.0 * s;
            if let Some(n) = sec.note {
                let g = pen.text(n, 11.5, DIM, col_w);
                titles.push(egui::Rect::from_min_size(egui::pos2(x0, y), g.size()));
                let h = g.size().y;
                draw.push(Draw::Text(egui::pos2(x0, y), g));
                y += h + 4.0 * s;
            }
            y += 2.0 * s;
            for r in sec.rows.iter().filter(|r| shown(r)) {
                let (pieces, kw) = pen.keys(&expand(r.keys, map));
                let tx = x0 + keys_w.max(kw) + KEYS_GAP * s;
                let room = (x0 + col_w - tx).max(0.0);
                let what = pen.wrapped(r.what, TYPE_STEPS[0], room);
                let g = pen.text(&what, TYPE_STEPS[0], TEXT, room);
                // The caps and the first line share the middle of a one-line row; a
                // wrapped description goes on under its first line.
                let lines = g.rows.len().max(1);
                let lead = ((row_h - g.size().y / lines as f32) / 2.0).max(0.0);
                let h = row_h.max(g.size().y + 2.0 * lead);
                let keys = pen.place(&mut draw, pieces, egui::pos2(x0, y + row_h / 2.0));
                let text = egui::Rect::from_min_size(egui::pos2(tx, y + lead), g.size());
                draw.push(Draw::Text(text.min, g));
                rows.push(RowBox {
                    section: sec.title,
                    what: r.what,
                    column: c,
                    keys,
                    text,
                    rect: egui::Rect::from_min_max(
                        egui::pos2(x0, y),
                        egui::pos2(keys.max.x.max(text.max.x), y + h),
                    ),
                    lines,
                });
                y += h + 4.0 * s;
            }
        }
        bottom = bottom.max(y - 4.0 * s);
    }
    let columns: [egui::Rect; 3] = std::array::from_fn(|c| {
        let x0 = c as f32 * (col_w + gap);
        egui::Rect::from_min_max(egui::pos2(x0, top), egui::pos2(x0 + col_w, bottom))
    });

    // Footer: the scene credits, whole, wrapped inside the card.
    let rule = bottom + 10.0 * s;
    draw.push(Draw::Line(rule, 1.0, EDGE));
    let g = pen.text(credits, 10.5, DIM, w);
    let foot = egui::Rect::from_min_size(egui::pos2(0.0, rule + 7.0 * s), g.size());
    draw.push(Draw::Text(foot.min, g));

    // Centred in the window, on whole points.
    let size = egui::vec2(w, foot.max.y);
    let card = egui::Rect::from_min_size(
        (window.center() - (size / 2.0 + edge)).round(),
        size + 2.0 * edge,
    );
    let content = egui::Rect::from_min_size(card.min + edge, size);
    let o = content.min.to_vec2();
    for r in &mut rows {
        r.keys = r.keys.translate(o);
        r.text = r.text.translate(o);
        r.rect = r.rect.translate(o);
    }
    CardLayout {
        window,
        card,
        content,
        step,
        pad,
        header: header.translate(o),
        columns: columns.map(|r| r.translate(o)),
        titles: titles.into_iter().map(|r| r.translate(o)).collect(),
        rows,
        credits: foot.translate(o),
        draw,
    }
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
    paint_keycap_sized(p, rect, s, edge, 1.0);
}

/// A keycap in `rect` at a type step's `scale` (1: the full type, 12 pt).
fn paint_keycap_sized(
    p: &egui::Painter,
    rect: egui::Rect,
    s: &str,
    edge: egui::Color32,
    scale: f32,
) {
    // A darker lower edge, as on a real key.
    p.rect_filled(
        rect.translate(egui::vec2(0.0, 1.5 * scale)),
        4.0 * scale,
        egui::Color32::from_rgb(20, 22, 32),
    );
    p.rect(
        rect,
        4.0 * scale,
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
            let d = d * scale;
            let n = egui::vec2(-d.y, d.x);
            let pts = vec![c + d * 4.5, c - d * 3.0 + n * 4.5, c - d * 3.0 - n * 4.5];
            p.add(egui::Shape::convex_polygon(pts, TEXT, egui::Stroke::NONE));
        }
        None => {
            let galley =
                p.layout_no_wrap(s.to_string(), egui::FontId::monospace(12.0 * scale), TEXT);
            p.galley(rect.center() - galley.size() * 0.5, galley, TEXT);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The table's words for the keyboard's functions are the help card's.
    #[test]
    fn help_words_are_the_help_cards() {
        use crate::controls::keymap::OFFERED;
        for a in OFFERED {
            let words = a.def().help;
            let found = COLUMNS
                .iter()
                .flat_map(|c| c.iter())
                .flat_map(|s| s.rows.iter())
                .any(|r| {
                    r.what == words
                        && r.keys.iter().any(|k| match *k {
                            K::Act(x) => x == a,
                            K::Pair(x, y) => x == a || y == a,
                            _ => false,
                        })
                });
            assert!(found, "{a:?}: the help card has no row \"{words}\"");
        }
    }

    fn rows() -> impl Iterator<Item = &'static Row> {
        COLUMNS
            .iter()
            .flat_map(|c| c.iter())
            .flat_map(|s| s.rows.iter())
    }

    /// One click at `at` on the help of a 1600x900 screen (none: laid out only): where the
    /// card is, whether the click closed it, and whether the game was kept from the
    /// pointer while it was pressed and released (an egui area under it, which
    /// `drawer_ui` reads into `UiCapture::pointer` each frame).
    fn click_help(at: Option<egui::Pos2>) -> (egui::Rect, bool, bool) {
        let ctx = egui::Context::default();
        crate::drawer::setup_style(&ctx);
        let map = KeyMap::default();
        let screen = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(1600.0, 900.0));
        let pass = |events: Vec<egui::Event>| {
            ctx.begin_pass(egui::RawInput {
                screen_rect: Some(screen),
                events,
                ..Default::default()
            });
            // What `is_pointer_over_egui` goes by: an area above the background under the
            // pointer. (Not the call itself: in a bare context like this one, with no
            // root panel, it takes the empty background for egui's too.)
            let taken = ctx
                .input(|i| i.pointer.interact_pos())
                .and_then(|p| ctx.layer_id_at(p))
                .is_some_and(|l| l.order != egui::Order::Background);
            let (rect, clicked) = show(&ctx, &map, &crate::about::todays_credits());
            let _ = ctx.end_pass();
            (rect, clicked, taken)
        };
        // (Two passes: egui sizes a new area in its first, unseen and not clickable.)
        pass(vec![]);
        let laid = pass(vec![]);
        let Some(at) = at else { return laid };
        let button = |pressed| egui::Event::PointerButton {
            pos: at,
            button: egui::PointerButton::Primary,
            pressed,
            modifiers: Default::default(),
        };
        pass(vec![egui::Event::PointerMoved(at)]);
        let down = pass(vec![button(true)]);
        let up = pass(vec![button(false)]);
        assert!(!down.1, "closed by the press, not the click");
        (up.0, up.1, down.2 && up.2)
    }

    /// A click anywhere on the help card closes it (titles, keycaps, texts, credits, the
    /// space between), and the game does not get it: the pointer is egui's for the press
    /// and the release.
    #[test]
    fn click_on_the_card_closes_it_and_is_not_the_games() {
        let (rect, clicked, _) = click_help(None);
        assert!(!clicked);
        assert!(rect.width() > 900.0 && rect.height() > 300.0, "{rect:?}");
        let r = rect.shrink(3.0);
        let mut tried = 0;
        let mut y = r.top();
        while y < r.bottom() {
            let mut x = r.left();
            while x < r.right() {
                let p = egui::pos2(x, y);
                let (_, closed, taken) = click_help(Some(p));
                assert!(closed, "a click at {p:?} kept the help");
                assert!(taken, "the click at {p:?} was left to the game");
                tried += 1;
                x += 41.0;
            }
            y += 29.0;
        }
        assert!(tried > 300, "{tried}");
    }

    /// Beside the card, on the dimmed view, a click is the game's and the help stays.
    #[test]
    fn click_beside_the_card_is_the_games() {
        let (rect, ..) = click_help(None);
        let p = egui::pos2(rect.left() * 0.5, rect.center().y);
        assert!(rect.left() > 40.0, "{rect:?}");
        let (_, closed, taken) = click_help(Some(p));
        assert!(
            !closed && !taken,
            "{rect:?} {p:?} closed {closed} taken {taken}"
        );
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
        for a in crate::controls::keymap::OFFERED {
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
            assert_eq!(what("d-pad left"), "car's own control");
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
        assert!(shown
            .iter()
            .any(|r| r.on == On::Quit && r.keys == [Fixed(Function::Quit)]));
        assert!(!shown.iter().any(|r| r.on == On::NoQuit));
        assert_eq!(
            shown
                .iter()
                .filter(|r| r.keys.first() == Some(&Act(Function::Screenshot)))
                .count(),
            1
        );
    }

    /// The card laid out for a window of `w` by `h` points, with the game's fonts and no
    /// window: one pass of a bare egui context.
    fn laid_out(w: f32, h: f32, map: &KeyMap) -> CardLayout {
        laid_out_at(w, h, map, 1.0)
    }

    /// The same on a display of `ppp` pixels a point (2: a Mac's; glyphs are placed on
    /// whole pixels, so widths differ a little).
    fn laid_out_at(w: f32, h: f32, map: &KeyMap, ppp: f32) -> CardLayout {
        let ctx = egui::Context::default();
        ctx.set_pixels_per_point(ppp);
        crate::drawer::setup_style(&ctx);
        let window = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(w, h));
        ctx.begin_pass(egui::RawInput {
            screen_rect: Some(window),
            ..Default::default()
        });
        let l = layout(&ctx, window, map, &crate::about::todays_credits());
        let _ = ctx.end_pass();
        l
    }

    /// The card drawn is the card laid out: `show`'s own rectangle (egui's frame, with its
    /// stroke and margins) against the one `layout` computes and the fit tests go by, so a
    /// change to the frame cannot push the drawn card over the margin unseen.
    #[test]
    fn the_drawn_card_is_the_one_laid_out() {
        let map = KeyMap::default();
        for (w, h) in [(1600.0, 900.0), (1280.0, 720.0)] {
            let ctx = egui::Context::default();
            crate::drawer::setup_style(&ctx);
            let window = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(w, h));
            let mut seen = None;
            // (Two passes: egui sizes a new area in its first.)
            for _ in 0..2 {
                ctx.begin_pass(egui::RawInput {
                    screen_rect: Some(window),
                    ..Default::default()
                });
                let l = layout(&ctx, window, &map, &crate::about::todays_credits());
                let (drawn, _) = show(&ctx, &map, &crate::about::todays_credits());
                let _ = ctx.end_pass();
                seen = Some((l.card, drawn));
            }
            let (laid, drawn) = seen.unwrap();
            for (a, b) in [
                (laid.min.x, drawn.min.x),
                (laid.min.y, drawn.min.y),
                (laid.max.x, drawn.max.x),
                (laid.max.y, drawn.max.y),
            ] {
                assert!(
                    (a - b).abs() <= 1.0,
                    "{w}x{h}: laid {laid:?}, drawn {drawn:?}"
                );
            }
        }
    }

    /// Everything on the card is inside it, and the card inside the window with its
    /// margin; in each column the caps start on one line and the descriptions on the next.
    fn check_fit(l: &CardLayout, name: &str) {
        // (Half a point of slack: positions are sums of scaled, unrounded sizes.)
        let inside = |outer: egui::Rect, r: egui::Rect| outer.expand(0.5).contains_rect(r);
        assert!(
            l.fits(),
            "{name}: card {:?} in window {:?}",
            l.card,
            l.window
        );
        assert!(inside(l.window.shrink(MARGIN), l.card), "{name}: margin");
        assert!(inside(l.card, l.content), "{name}: content");
        assert!(inside(l.content, l.header), "{name}: header");
        assert!(
            inside(l.content, l.credits),
            "{name}: credits {:?}",
            l.credits
        );
        for (c, col) in l.columns.iter().enumerate() {
            assert!(inside(l.content, *col), "{name}: column {c} {col:?}");
            assert!(col.width() > 0.0 && col.height() > 0.0);
            if c > 0 {
                assert!(
                    l.columns[c - 1].max.x < col.min.x,
                    "{name}: columns overlap"
                );
            }
            assert!(
                col.max.y < l.credits.min.y,
                "{name}: column over the credits"
            );
            assert!(col.min.y > l.header.max.y, "{name}: column over the header");
        }
        for t in &l.titles {
            assert!(
                l.columns.iter().any(|c| inside(*c, *t)),
                "{name}: title {t:?}"
            );
        }
        // Every row the build shows is there, once.
        let want = COLUMNS
            .iter()
            .flat_map(|c| c.iter())
            .flat_map(|s| s.rows.iter())
            .filter(|r| shown(r))
            .count();
        assert_eq!(l.rows.len(), want, "{name}: rows");
        for (i, r) in l.rows.iter().enumerate() {
            let col = l.columns[r.column];
            let what = format!("{name}: {} / {}", r.section, r.what);
            assert!(inside(col, r.rect), "{what}: {:?} outside {col:?}", r.rect);
            assert!(inside(l.card, r.rect), "{what}: outside the card");
            assert!(
                inside(r.rect, r.keys),
                "{what}: keys {:?} {:?}",
                r.keys,
                r.rect
            );
            assert!(
                inside(r.rect, r.text),
                "{what}: text {:?} {:?}",
                r.text,
                r.rect
            );
            assert!(r.keys.max.x < r.text.min.x, "{what}: keys over the text");
            assert!(r.text.width() > 0.0 && r.lines >= 1, "{what}: no text");
            if let Some(prev) = i.checked_sub(1).map(|j| &l.rows[j]) {
                if prev.column == r.column {
                    assert!(
                        prev.rect.max.y <= r.rect.min.y,
                        "{what}: over the row above"
                    );
                }
            }
        }
        for t in &l.titles {
            assert!(
                l.rows.iter().all(|r| !r.rect.intersects(*t)),
                "{name}: a title over a row"
            );
        }
    }

    /// With the default keys, the caps of a column share their left edge and the
    /// descriptions theirs.
    fn check_aligned(l: &CardLayout, name: &str) {
        for c in 0..3 {
            let rows: Vec<&RowBox> = l.rows.iter().filter(|r| r.column == c).collect();
            for r in &rows {
                assert_eq!(r.keys.min.x, rows[0].keys.min.x, "{name}: {}", r.what);
                assert_eq!(r.text.min.x, rows[0].text.min.x, "{name}: {}", r.what);
            }
        }
    }

    #[test]
    fn the_card_fits_the_window() {
        let m = KeyMap::default();
        for (w, h) in [(1280.0, 720.0), (1600.0, 900.0), (1920.0, 1080.0)] {
            let name = format!("{w}x{h}");
            let l = laid_out(w, h, &m);
            check_fit(&l, &name);
            check_aligned(&l, &name);
            let col = l.columns[0];
            println!(
                "{name}: card {:.0}x{:.0} at ({:.0}, {:.0}), type {} pt, columns {:.0} wide, \
                 keys {:.0} / {:.0} / {:.0}, wrapped: {:?}",
                l.card.width(),
                l.card.height(),
                l.card.min.x,
                l.card.min.y,
                l.step,
                col.width(),
                l.rows.iter().find(|r| r.column == 0).unwrap().text.min.x - l.columns[0].min.x,
                l.rows.iter().find(|r| r.column == 1).unwrap().text.min.x - l.columns[1].min.x,
                l.rows.iter().find(|r| r.column == 2).unwrap().text.min.x - l.columns[2].min.x,
                l.rows
                    .iter()
                    .filter(|r| r.lines > 1)
                    .map(|r| r.what)
                    .collect::<Vec<_>>()
            );
        }
        // The README's size and above: the full type. 1280x720 is three steps down.
        assert_eq!(laid_out(1600.0, 900.0, &m).step, TYPE_STEPS[0]);
        assert_eq!(laid_out(1920.0, 1080.0, &m).step, TYPE_STEPS[0]);
        assert_eq!(laid_out(1280.0, 720.0, &m).step, 10.5);
        // With the default keys no row wraps at any of the three.
        for (w, h) in [(1280.0, 720.0), (1600.0, 900.0), (1920.0, 1080.0)] {
            let l = laid_out(w, h, &m);
            let wrapped: Vec<_> = l.rows.iter().filter(|r| r.lines > 1).collect();
            assert!(wrapped.is_empty(), "{w}x{h}: {wrapped:?}");
        }
        // A narrow, tall window has the height for the full type: the longest rows wrap.
        let l = laid_out(1280.0, 1024.0, &m);
        check_fit(&l, "1280x1024");
        check_aligned(&l, "1280x1024");
        assert_eq!(l.step, TYPE_STEPS[0]);
        assert!(l.rows.iter().any(|r| r.lines > 1));
    }

    /// A list of options breaks after a slash, never inside a name, and a row without a
    /// slash in reach breaks at a space.
    #[test]
    fn a_list_breaks_between_its_options() {
        let ctx = egui::Context::default();
        crate::drawer::setup_style(&ctx);
        ctx.begin_pass(egui::RawInput::default());
        let pen = Pen { ctx: &ctx, s: 1.0 };
        let wide = |t: &str| pen.text(t, TYPE_STEPS[0], TEXT, f32::INFINITY).size().x;
        let what = "car: la Scheggia / il Camoscio / la Piera / la Peperina / la Paciosa / la Berta";
        for chars in [20.0, 24.0, 33.0, 41.0, 50.0] {
            // (Half a point over a whole number of characters: no tie at the edge.)
            let room = chars * wide("x") + 0.5;
            let text = pen.wrapped(what, TYPE_STEPS[0], room);
            let lines: Vec<&str> = text.lines().collect();
            assert!(lines.len() > 1, "{lines:?}");
            assert_eq!(lines.join(" "), what);
            for l in &lines {
                assert!(wide(l) <= room, "{chars}: {l:?}");
            }
            for l in &lines[..lines.len() - 1] {
                assert!(l.ends_with('/'), "{chars}: {lines:?}");
            }
        }
        let room = 20.0 * wide("x") + 0.5;
        assert_eq!(
            pen.wrapped("screenshot, then pin notes on it", TYPE_STEPS[0], room),
            "screenshot, then pin\nnotes on it"
        );
        assert_eq!(pen.wrapped("this help", TYPE_STEPS[0], room), "this help");
        let _ = ctx.end_pass();
    }

    /// The card fits on a display of 2 and of 1.5 pixels a point too.
    #[test]
    fn the_card_fits_at_other_pixel_scales() {
        let m = KeyMap::default();
        for ppp in [1.5, 2.0] {
            for (w, h) in [(1280.0, 720.0), (1600.0, 900.0), (1920.0, 1080.0)] {
                let name = format!("{w}x{h} at {ppp}");
                let l = laid_out_at(w, h, &m, ppp);
                check_fit(&l, &name);
                check_aligned(&l, &name);
                println!(
                    "{name}: type {} pt, card {:.0}x{:.0}",
                    l.step,
                    l.card.width(),
                    l.card.height()
                );
            }
        }
    }

    /// Keys rebound to long names keep every row inside the card: the description moves
    /// right and wraps.
    #[test]
    fn long_key_names_still_fit() {
        use bevy::prelude::KeyCode;
        let mut m = KeyMap::default();
        m.take_over(Function::Camera, 0, KeyCode::ShiftRight)
            .unwrap();
        m.take_over(Function::Camera, 1, KeyCode::ControlRight)
            .unwrap();
        m.take_over(Function::Handbrake, 0, KeyCode::ShiftLeft)
            .unwrap();
        m.clear(Function::SteerRight, 1).unwrap();
        m.clear(Function::EngineSound, 0).unwrap();
        for (w, h) in [(1280.0, 720.0), (1600.0, 900.0), (1920.0, 1080.0)] {
            check_fit(&laid_out(w, h, &m), &format!("rebound {w}x{h}"));
        }
    }

    /// The credits are whole and inside the card at every size (wrapped, not shortened).
    #[test]
    fn the_credits_wrap_inside_the_card() {
        for (w, h) in [(1280.0, 720.0), (1600.0, 900.0), (1920.0, 1080.0)] {
            let l = laid_out(w, h, &KeyMap::default());
            assert!(l.credits.width() <= l.content.width() + 0.5);
            assert!(l.credits.max.y <= l.content.max.y + 0.5);
            assert!(l.credits.height() > 2.0 * 10.5 * l.step / TYPE_STEPS[0]);
        }
    }

    /// One short phrase a row: none longer than the 42 characters a column holds at the
    /// README's size, and no double space.
    #[test]
    fn rows_are_short() {
        for r in rows().chain(IOS_PAD.rows) {
            let n = r.what.chars().count();
            if r.keys == [Cap("Menu")] {
                continue;
            }
            assert!(n <= 42, "{:?} has {n} characters", r.what);
            assert!(!r.what.contains("  "), "{:?}: a double space", r.what);
        }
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
        assert_eq!(
            expand(find("shift up / down"), &m),
            [cap("K"), cap("M"), Item::Or, cap("E"), cap("Q")]
        );
        assert_eq!(expand(find("switch engine"), &m), [cap("L")]);
        assert_eq!(expand(find("engine sound: on / off"), &m), [cap("V")]);
        assert_eq!(
            expand(find("screenshot, then pin notes on it"), &m),
            [cap("I"), Item::Or, cap("F12")]
        );
        // Rebound: the card shows the new keys.
        let mut m = KeyMap::default();
        m.take_over(Function::Camera, 0, KeyCode::ShiftRight)
            .unwrap();
        m.clear(Function::Camera, 1).unwrap();
        m.clear(Function::SteerRight, 1).unwrap();
        m.clear(Function::EngineSound, 0).unwrap();
        m.take_over(Function::ShiftUp, 0, KeyCode::KeyX).unwrap();
        assert_eq!(
            expand(find("camera: chase / cockpit / orbit / top"), &m),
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
            expand(find("engine sound: on / off"), &m),
            [Item::Word("unbound".into())]
        );
        assert_eq!(
            expand(find("shift up / down"), &m),
            [cap("X"), cap("M"), Item::Or, cap("E"), cap("Q")]
        );
        // Fixed keys stay as they are.
        assert_eq!(expand(find("telemetry plots"), &m), [cap("F3")]);
        assert_eq!(
            expand(find("this help"), &m),
            [cap("H"), Item::Or, cap("F1")]
        );
        assert_eq!(
            expand(find("one frame back / forward"), &m),
            [cap(LEFT), cap(RIGHT)]
        );
        assert_eq!(expand(find("replay speed"), &m), [cap(UP), cap(DOWN)]);
        // (The numpad's Enter is Enter.)
        assert_eq!(
            expand(find("choose a place / drive there"), &m),
            [Item::Word("click".into()), cap("Enter")]
        );
        // The car's own control, the start and the run's restart, by default.
        let m = KeyMap::default();
        assert_eq!(
            expand(find("car's own control"), &m),
            [cap("X"), Item::Or, cap("J")]
        );
        let c = crate::controls::keymap::cmd_name();
        assert_eq!(
            expand(find("timed run: start / restart"), &m),
            [cap("Y"), cap(&format!("{c}+Y"))]
        );
    }
}

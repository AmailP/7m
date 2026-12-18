//! Touch controls (pure, no Bevy systems): where the controls sit on the screen, which
//! finger holds which control, and what the fingers ask of the car this frame.
//!
//! Positions are logical points (on the iPad 1 pt = 2 px), origin top-left, y down.
//! Steering goes through the stick law and the pedals through the analogue pedal path
//! (`shaping`), both linear: no response curve, and no flick steering while a finger steers.

use crate::hud::HudRoot;
use crate::shaping::RawInput;
use bevy::math::{Rect, Vec2};

/// Finger travel from the touch-down point for full lock [pt]. Basis: the owner's test on
/// the iPad Air 11-inch (2026-12-16): the first estimate, 110 pt, steered too sharply;
/// 220 pt, about 42 mm each way, felt right. (The mm figures here take the iPad Air
/// 11-inch at Apple's published 264 pixels per inch, 2 pixels per point: 132 pt per inch.)
pub const STEER_FULL_PT: f32 = 220.0;
/// Pedal width [pt]. Estimate: a thumb pad with room to slide, about 18.5 mm.
pub const PEDAL_W: f32 = 96.0;
/// Pedal height, the whole travel 0..1 [pt]. Estimate: a thumb's reach up the right edge
/// without the hand moving, about 48 mm.
pub const PEDAL_H: f32 = 250.0;
/// Gap between neighbouring controls [pt]. Estimate: enough that a thumb on one does not
/// land on the next.
pub const PEDAL_GAP: f32 = 12.0;
/// Distance of the pedals from the screen edge (inside the safe area) [pt]. Estimate.
pub const EDGE: f32 = 16.0;
/// Height of the shift up / down buttons [pt]. Estimate.
pub const SHIFT_H: f32 = 72.0;
/// Height of the handbrake bar [pt]. Estimate.
pub const HANDBRAKE_H: f32 = 56.0;
/// Side of a corner button (menu, help, camera, reset, pause) [pt]. Estimate, above the
/// 44 pt minimum.
pub const CORNER_BTN: f32 = 56.0;
/// Gap between corner buttons [pt]. Estimate.
pub const CORNER_GAP: f32 = 8.0;
/// Distance of the corner buttons from the safe-area edges [pt]. Estimate.
pub const CORNER_MARGIN: f32 = 12.0;
/// Smallest touch target [pt]: Apple's Human Interface Guidelines, 44 x 44 pt.
pub const MIN_TARGET: f32 = 44.0;

/// Safe-area insets [pt]: the screen strips the system keeps for itself.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Insets {
    pub top: f32,
    pub bottom: f32,
    pub left: f32,
    pub right: f32,
}

/// The insets of an iPad without a home button in landscape, used off the device
/// (`--touch`); the device reads its own. Basis: the status bar is hidden
/// (`UIStatusBarHidden` in `scripts/package-ios.sh`), so 0 at the top; 20 pt at the bottom
/// for the home indicator (estimate, the figure such iPads report in landscape).
pub const IPAD_LANDSCAPE_INSETS: Insets = Insets {
    top: 0.0,
    bottom: 20.0,
    left: 0.0,
    right: 0.0,
};

/// The corner buttons, and the ROOF button beside the pedals (`TouchLayout::roof`).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Button {
    Menu,
    Help,
    Camera,
    Reset,
    Pause,
    /// The car's own control: the roof, the 4x4 lever (only on a car that has one,
    /// `cars::has_own_control`).
    Roof,
}

/// What a finger can hold.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Control {
    Steer,
    Throttle,
    Brake,
    ShiftUp,
    ShiftDown,
    Handbrake,
    Button(Button),
}

/// Where the controls are on a screen of this size.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct TouchLayout {
    pub screen: Vec2,
    pub steer: Rect,
    pub throttle: Rect,
    pub brake: Rect,
    pub shift_up: Rect,
    pub shift_down: Rect,
    pub handbrake: Rect,
    /// The corner buttons.
    pub buttons: [(Button, Rect); 5],
    /// The ROOF button, on a car with its own control (`cars::has_own_control`; labelled
    /// by `cars::own_control_label`): left of the brake,
    /// level with its top. Not one of the corner clusters (the HUD's top bar is fitted
    /// between those).
    pub roof: Option<Rect>,
}

/// The controls on a screen of `screen` points with these safe-area insets: pedals at the
/// bottom right (throttle outboard), shift buttons above them, the handbrake above those;
/// menu and help top left, camera, reset and pause top right; steering on the open left
/// half below the corner buttons. With `roof` (a car with its own control) the ROOF button too,
/// a corner button's size, `PEDAL_GAP` left of the brake and level with its top: in reach
/// of the right thumb, and clear of the column's help labels (beside the handbrake and the
/// shift buttons) and of the HUD's centre panel (tested, `hud_clear_of_touch_controls`).
pub fn layout(screen: Vec2, insets: Insets, roof: bool) -> TouchLayout {
    let (w, h) = (screen.x, screen.y);
    let right = w - insets.right - EDGE;
    let bottom = h - insets.bottom - EDGE;
    let throttle = Rect::new(right - PEDAL_W, bottom - PEDAL_H, right, bottom);
    let brake_right = throttle.min.x - PEDAL_GAP;
    let brake = Rect::new(brake_right - PEDAL_W, bottom - PEDAL_H, brake_right, bottom);
    let shift_bottom = throttle.min.y - PEDAL_GAP;
    let shift_up = Rect::new(
        throttle.min.x,
        shift_bottom - SHIFT_H,
        throttle.max.x,
        shift_bottom,
    );
    let shift_down = Rect::new(
        brake.min.x,
        shift_bottom - SHIFT_H,
        brake.max.x,
        shift_bottom,
    );
    let hb_bottom = shift_up.min.y - PEDAL_GAP;
    let handbrake = Rect::new(
        brake.min.x,
        hb_bottom - HANDBRAKE_H,
        throttle.max.x,
        hb_bottom,
    );

    let top = insets.top + CORNER_MARGIN;
    let btn = |x: f32| Rect::new(x, top, x + CORNER_BTN, top + CORNER_BTN);
    let step = CORNER_BTN + CORNER_GAP;
    let left = insets.left + CORNER_MARGIN;
    let right_end = w - insets.right - CORNER_MARGIN;
    let buttons = [
        (Button::Menu, btn(left)),
        (Button::Help, btn(left + step)),
        (Button::Camera, btn(right_end - CORNER_BTN - 2.0 * step)),
        (Button::Reset, btn(right_end - CORNER_BTN - step)),
        (Button::Pause, btn(right_end - CORNER_BTN)),
    ];
    let roof = roof.then(|| {
        let x = brake.min.x - PEDAL_GAP;
        Rect::new(x - CORNER_BTN, brake.min.y, x, brake.min.y + CORNER_BTN)
    });
    let steer = Rect::new(
        insets.left,
        top + CORNER_BTN + CORNER_GAP,
        w / 2.0,
        h - insets.bottom,
    );
    TouchLayout {
        screen,
        steer,
        throttle,
        brake,
        shift_up,
        shift_down,
        handbrake,
        buttons,
        roof,
    }
}

impl TouchLayout {
    /// Where control `c` is (for a corner button not in the layout, an empty rect).
    pub fn rect(&self, c: Control) -> Rect {
        match c {
            Control::Steer => self.steer,
            Control::Throttle => self.throttle,
            Control::Brake => self.brake,
            Control::ShiftUp => self.shift_up,
            Control::ShiftDown => self.shift_down,
            Control::Handbrake => self.handbrake,
            Control::Button(b) => self
                .all_buttons()
                .find(|(k, _)| *k == b)
                .map_or(Rect::default(), |(_, r)| r),
        }
    }

    /// The corner buttons and, when it shows, the ROOF button.
    pub fn all_buttons(&self) -> impl Iterator<Item = (Button, Rect)> + '_ {
        self.buttons
            .iter()
            .copied()
            .chain(self.roof.map(|r| (Button::Roof, r)))
    }

    /// The control under `p`: the buttons first, then the pedal column, then steering.
    pub fn hit(&self, p: Vec2) -> Option<Control> {
        if let Some((b, _)) = self.all_buttons().find(|(_, r)| r.contains(p)) {
            return Some(Control::Button(b));
        }
        [
            (self.throttle, Control::Throttle),
            (self.brake, Control::Brake),
            (self.shift_up, Control::ShiftUp),
            (self.shift_down, Control::ShiftDown),
            (self.handbrake, Control::Handbrake),
            (self.steer, Control::Steer),
        ]
        .into_iter()
        .find(|(r, _)| r.contains(p))
        .map(|(_, c)| c)
    }
}

/// A touch event's phase (Bevy's `Canceled` is passed in as `End`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Phase {
    Start,
    Move,
    End,
}

/// What touches may do: drive, press only the corner buttons (paused), or nothing (a menu
/// or the help picture is open and takes the touches).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Gate {
    #[default]
    Drive,
    ButtonsOnly,
    Off,
}

pub fn gate(menu_open: bool, help: bool, paused: bool) -> Gate {
    if menu_open || help {
        Gate::Off
    } else if paused {
        Gate::ButtonsOnly
    } else {
        Gate::Drive
    }
}

/// Whether a touch may take `c` under the gate. While paused, the corner buttons and ROOF,
/// but not RESET: the live car stays as it stopped, so a reset is not queued then
/// (`input::gather_input`) and the button would do nothing.
pub fn allowed(c: Control, g: Gate) -> bool {
    match g {
        Gate::Drive => true,
        Gate::ButtonsOnly => matches!(c, Control::Button(b) if b != Button::Reset),
        Gate::Off => false,
    }
}

#[derive(Clone, Copy, Debug)]
struct Finger {
    id: u64,
    /// The control taken at touch-down, kept until the finger lifts (`None`: landed on
    /// nothing, or its control was taken away by a stricter gate).
    control: Option<Control>,
    down: Vec2,
    at: Vec2,
}

/// The fingers on the screen, in touch-down order, and the taps not yet reported.
#[derive(Clone, Debug, Default)]
pub struct TouchControls {
    fingers: Vec<Finger>,
    taps: TouchFrame,
}

impl TouchControls {
    /// One touch event. A finger takes the control under its touch-down point (if `gate`
    /// allows it) and keeps it wherever it slides until it lifts.
    pub fn event(&mut self, id: u64, phase: Phase, pos: Vec2, layout: &TouchLayout, gate: Gate) {
        match phase {
            Phase::Start => {
                // (A repeated id means its end was lost: the new touch replaces it.)
                self.fingers.retain(|f| f.id != id);
                let control = layout.hit(pos).filter(|c| allowed(*c, gate));
                match control {
                    Some(Control::ShiftUp) => self.taps.shift_up = true,
                    Some(Control::ShiftDown) => self.taps.shift_down = true,
                    Some(Control::Button(b)) => match b {
                        Button::Menu => self.taps.menu = true,
                        Button::Help => self.taps.help = true,
                        Button::Camera => self.taps.camera = true,
                        Button::Reset => self.taps.reset = true,
                        Button::Pause => self.taps.pause = true,
                        Button::Roof => self.taps.own_control = true,
                    },
                    _ => {}
                }
                self.fingers.push(Finger {
                    id,
                    control,
                    down: pos,
                    at: pos,
                });
            }
            Phase::Move => {
                if let Some(f) = self.fingers.iter_mut().find(|f| f.id == id) {
                    f.at = pos;
                }
            }
            Phase::End => self.fingers.retain(|f| f.id != id),
        }
    }

    /// A new gate: fingers holding a control it forbids let go of it, and take nothing new
    /// until they lift.
    pub fn set_gate(&mut self, gate: Gate) {
        for f in &mut self.fingers {
            if f.control.is_some_and(|c| !allowed(c, gate)) {
                f.control = None;
            }
        }
    }

    /// Every finger lets go (focus lost, app to the background).
    pub fn clear(&mut self) {
        self.fingers.clear();
        self.taps = TouchFrame::default();
    }

    pub fn held(&self, c: Control) -> bool {
        self.fingers.iter().any(|f| f.control == Some(c))
    }

    /// The newest finger holding `c`.
    fn newest(&self, c: Control) -> Option<&Finger> {
        self.fingers.iter().rev().find(|f| f.control == Some(c))
    }

    /// What the fingers ask for now, measured on `layout` (the current one, so a held
    /// pedal follows a resized screen); the taps are reported once and cleared.
    pub fn frame(&mut self, layout: &TouchLayout) -> TouchFrame {
        let travel = |f: &Finger, r: Rect| ((r.max.y - f.at.y) / r.height()).clamp(0.0, 1.0) as f64;
        let steer_f = self.newest(Control::Steer);
        TouchFrame {
            steer: steer_f.map(|f| ((f.at.x - f.down.x) / STEER_FULL_PT).clamp(-1.0, 1.0) as f64),
            steer_points: steer_f.map(|f| (f.down, f.at)),
            throttle: self
                .newest(Control::Throttle)
                .map(|f| travel(f, layout.throttle)),
            brake: self.newest(Control::Brake).map(|f| travel(f, layout.brake)),
            handbrake: self.held(Control::Handbrake),
            ..std::mem::take(&mut self.taps)
        }
    }
}

/// What touch asks of the car this frame. Continuous values are `None` while no finger
/// holds the control; the bools other than `handbrake` and `enabled` are one-frame taps.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct TouchFrame {
    /// The touch layer is on (iOS or `--touch`), set by `track_touches`.
    pub enabled: bool,
    /// −1 (left) .. 1 (right).
    pub steer: Option<f64>,
    /// The steering finger's touch-down point and where it is now.
    pub steer_points: Option<(Vec2, Vec2)>,
    /// Pedal travel 0..1.
    pub throttle: Option<f64>,
    pub brake: Option<f64>,
    pub handbrake: bool,
    pub shift_up: bool,
    pub shift_down: bool,
    pub menu: bool,
    pub help: bool,
    pub camera: bool,
    pub reset: bool,
    pub pause: bool,
    /// The ROOF button: the car's own control (`input::car_control`).
    pub own_control: bool,
}

/// Merges touch into the raw input as the keyboard and pad blocks left it: steering as a
/// stick (linear, the stick law), only while a finger steers and no steering key is held;
/// the pedals as a pair of analogue triggers (linear), as the pad block takes them: while a
/// finger holds either pedal and no pedal key is held, both are written, so a lone pedal
/// finger sets the other pedal to 0. Returns true when touch steered.
pub fn apply_to_raw(f: &TouchFrame, r: &mut RawInput, keys_steer: bool, keys_pedals: bool) -> bool {
    let mut steered = false;
    if let (Some(s), false) = (f.steer, keys_steer) {
        r.steer = s;
        r.stick_travel = Some(s);
        r.analog_steer = true;
        r.direct_steer = false;
        steered = true;
    }
    if (f.throttle.is_some() || f.brake.is_some()) && !keys_pedals {
        r.throttle = f.throttle.unwrap_or(0.0);
        r.brake = f.brake.unwrap_or(0.0);
        r.analog_pedals = true;
        r.direct_pedals = false;
    }
    if f.handbrake {
        r.handbrake = 1.0;
    }
    steered
}

/// Whether the overlay shows next frame: a touch shows it, other input (a key, a button,
/// a stick) hides it, nothing leaves it as it is.
pub fn next_visible(visible: bool, touched: bool, other_input: bool) -> bool {
    if touched {
        true
    } else if other_input {
        false
    } else {
        visible
    }
}

/// Safe-area insets from the safe rect `inner` inside the screen rect `outer`, both in
/// physical pixels, at `scale` pixels per point. (winit 0.30.13 reports the iOS safe area
/// as the window's inner rect and the screen as its outer rect,
/// `platform_impl/ios/window.rs` 158-193.)
#[cfg_attr(not(any(test, target_os = "ios")), allow(dead_code))]
pub fn insets_between(inner: Rect, outer: Rect, scale: f32) -> Insets {
    Insets {
        top: (inner.min.y - outer.min.y).max(0.0) / scale,
        bottom: (outer.max.y - inner.max.y).max(0.0) / scale,
        left: (inner.min.x - outer.min.x).max(0.0) / scale,
        right: (outer.max.x - inner.max.x).max(0.0) / scale,
    }
}

/// Which of winit's rects Bevy's window is: the whole screen (outer rect), the safe area
/// (inner rect), or neither.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[cfg_attr(not(any(test, target_os = "ios")), allow(dead_code))]
pub enum WindowFrame {
    Screen,
    Safe,
    Unknown,
}

/// The insets to lay the controls out with, in the frame the window, the drawing and the
/// touches share. `window` is Bevy's window [pt]; `inner` (safe area) and `outer` (screen)
/// are winit's rects [px] at `scale` px per pt.
///
/// - The window is the screen (what winit 0.30.13's source gives, see `touch_view::
///   read_insets`): the insets as measured, subtracted once by `layout`.
/// - The window is already the safe area: no insets, or `layout` would subtract them a
///   second time.
/// - Neither (a size within 1 pt of neither rect): the measured insets, flagged.
#[cfg_attr(not(any(test, target_os = "ios")), allow(dead_code))]
pub fn layout_insets(window: Vec2, inner: Rect, outer: Rect, scale: f32) -> (Insets, WindowFrame) {
    // (1 pt: the rects are whole pixels, the window's logical size may round.)
    let near = |r: Rect| (r.size() / scale - window).abs().max_element() < 1.0;
    if near(outer) {
        (insets_between(inner, outer, scale), WindowFrame::Screen)
    } else if near(inner) {
        (Insets::default(), WindowFrame::Safe)
    } else {
        (insets_between(inner, outer, scale), WindowFrame::Unknown)
    }
}

/// The window height the HUD was laid out for [px]: the default 1600 x 900 window
/// (`main.rs`, `--size`).
pub const HUD_BASE_H: f32 = 900.0;

/// The HUD's scale: 1 on the PC; on the touch layer the screen height over the height the
/// HUD was laid out for, held to 0.6..1.5 (estimate: below that the 11 px labels blur,
/// above it the panels crowd the controls).
pub fn hud_scale(touch: bool, height_pt: f32) -> f32 {
    if touch {
        (height_pt / HUD_BASE_H).clamp(0.6, 1.5)
    } else {
        1.0
    }
}

/// The HUD panels' sizes [UI px, before the scale], measured on a 1600 x 900 PC screenshot
/// of the roadster (`--size 1600x900 --screenshot`): the dial panel 390 x 200 (two 180 px
/// dials, 10 px padding and gap: as `hud.rs` builds it), the centre panel 240 x 148; for
/// the top bar the width of the status line's text, 745, and its two text lines, 40 (text
/// measured 8..43 px down the screen, rounded up to the 14 px lines' boxes: estimate). The
/// status line's width is the roadster's in keyboard mode; another car or input changes it
/// a little (estimate). (The g-g / tyre panel is hidden on the touch layer: no entry.)
pub const HUD_NOMINAL: [(HudRoot, Vec2); 3] = [
    (HudRoot::Dials, Vec2::new(390.0, 200.0)),
    (HudRoot::Centre, Vec2::new(240.0, 148.0)),
    (HudRoot::TopBar, Vec2::new(745.0, 40.0)),
];

/// The PC HUD's distance of the bottom panels from the window edges [UI px] (`hud.rs`).
const HUD_EDGE: f32 = 16.0;
/// The PC top bar's distance from the top of the window [UI px] (`hud.rs`).
const HUD_TOP: f32 = 8.0;

/// Where the HUD's root nodes go on the touch layer [UI px, i.e. pt / scale], each from
/// the screen edge its pair names. The g-g / tyre panel has no place: the touch layer
/// hides it (the owner's choice; the pedal column has the bottom right).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct HudPlace {
    /// Dial panel: left, bottom. (The centre panel shares its bottom.)
    pub dials: (f32, f32),
    /// Centre panel: left.
    pub centre_left: f32,
    /// Top bar: left, right, top.
    pub top_bar: (f32, f32, f32),
}

/// The HUD on the touch layer: the dials bottom left at the PC's 16 px inside the safe
/// area; the centre panel centred in the free span between the dials and the brake; the
/// top bar narrowed to the gap between the two corner clusters. (The g-g / tyre panel is
/// hidden on the touch layer, `touch_view::fit_hud`.)
///
/// It fits (tested, `hud_fits_other_touch_screens`) on a landscape screen at least 467 pt
/// high (447 pt without the home-indicator inset; lower, the handbrake rises into the top
/// bar) and at least 344 + 745 x height / 900 pt wide, the height taken as at least 540
/// (the 0.6 scale floor): 792 up to 540 pt high, 868 x 632, 960 x 744, 1023 x 820
/// (narrower, the status line wraps and the top bar grows downwards). Every
/// iPad's full screen in landscape is above both; a split-view or Stage Manager window
/// may not be.
pub fn hud_place(screen: Vec2, insets: Insets, l: &TouchLayout, scale: f32) -> HudPlace {
    let k = scale;
    let size = |r: HudRoot| {
        HUD_NOMINAL
            .iter()
            .find(|n| n.0 == r)
            .map_or(Vec2::ZERO, |n| n.1)
    };
    let dials = (HUD_EDGE + insets.left / k, HUD_EDGE + insets.bottom / k);
    // The free span between the dials' right edge and the brake [pt].
    let dials_right = (dials.0 + size(HudRoot::Dials).x) * k;
    let mid = (dials_right + l.brake.min.x) / 2.0;
    let centre_left = mid / k - size(HudRoot::Centre).x / 2.0;
    // The corner clusters: the buttons left and right of the middle [pt].
    let half = screen.x / 2.0;
    let left_end = l
        .buttons
        .iter()
        .filter(|b| b.1.center().x < half)
        .map(|b| b.1.max.x)
        .fold(insets.left, f32::max);
    let right_start = l
        .buttons
        .iter()
        .filter(|b| b.1.center().x >= half)
        .map(|b| b.1.min.x)
        .fold(screen.x - insets.right, f32::min);
    HudPlace {
        dials,
        centre_left,
        top_bar: (
            (left_end + CORNER_GAP) / k,
            (screen.x - right_start + CORNER_GAP) / k,
            HUD_TOP + insets.top / k,
        ),
    }
}

/// Height of the replay bar [pt]: the plan's figure (decided), room for 48 pt buttons
/// (above Apple's 44 pt minimum) with 8 pt above and below.
pub const REPLAY_BAR_H: f32 = 64.0;

/// The replay bar on the touch layer: along the bottom of the safe area, `EDGE` in from its
/// left and bottom edges as the pedals are from theirs, up to the pedal column (the brake's
/// left edge, which the shift-down button and the handbrake share) less `PEDAL_GAP`.
pub fn replay_bar(l: &TouchLayout, insets: Insets) -> Rect {
    let bottom = l.screen.y - insets.bottom - EDGE;
    Rect::new(
        insets.left + EDGE,
        bottom - REPLAY_BAR_H,
        l.brake.min.x - PEDAL_GAP,
        bottom,
    )
}

/// The replayed-input panel (`telemetry::inputs_overlay`) [pt]: measured 233 x 87 on a
/// 1180 x 820 `--touch --rewind` picture (a 64 pt wheel and four text rows in 8 pt
/// margins), rounded up for the fifth ("handbrake") row it adds while the handbrake is
/// pulled and for a wider wheel figure (estimate).
#[cfg_attr(not(test), allow(dead_code))] // (the HUD clearance test holds it clear)
pub const REPLAY_INPUTS: Vec2 = Vec2::new(240.0, 100.0);

/// The HUD while replaying on the touch layer: as `hud_place`, with the dial and centre
/// panels lifted to `PEDAL_GAP` above the replay bar. Also the replayed-input panel's place:
/// its left edge and its distance from the bottom of the screen [pt], `PEDAL_GAP` above the
/// dials, flush with their left edge.
pub fn hud_place_replay(
    screen: Vec2,
    insets: Insets,
    l: &TouchLayout,
    scale: f32,
) -> (HudPlace, (f32, f32)) {
    let k = scale;
    let mut p = hud_place(screen, insets, l, k);
    let bar = replay_bar(l, insets);
    p.dials.1 = (screen.y - bar.min.y + PEDAL_GAP) / k;
    let dials_h = HUD_NOMINAL
        .iter()
        .find(|n| n.0 == HudRoot::Dials)
        .map_or(0.0, |n| n.1.y);
    let inputs = (p.dials.0 * k, (p.dials.1 + dials_h) * k + PEDAL_GAP);
    (p, inputs)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::shaping::RawInput;
    use bevy::math::Vec2;

    const IPAD: Vec2 = Vec2::new(1180.0, 820.0);
    const WIDE: Vec2 = Vec2::new(1280.0, 720.0); // 16:9
    /// Half lock to the right of a finger put down at x = 300.
    const HALF_RIGHT: f32 = 300.0 + STEER_FULL_PT / 2.0;

    /// The iPad's layout with the ROOF button (the city car), so every control is in it.
    fn ipad() -> TouchLayout {
        layout(IPAD, IPAD_LANDSCAPE_INSETS, true)
    }

    /// The point `frac` of the way up a pedal (0 = bottom, 1 = top), at its centre line.
    fn on_pedal(r: bevy::math::Rect, frac: f32) -> Vec2 {
        Vec2::new(r.center().x, r.max.y - frac * r.height())
    }

    fn close(a: Option<f64>, b: f64) -> bool {
        a.is_some_and(|a| (a - b).abs() < 1e-6)
    }

    #[test]
    fn layout_fits_and_targets_are_big_enough() {
        for ((s, i), roof) in [(IPAD, IPAD_LANDSCAPE_INSETS), (WIDE, Insets::default())]
            .into_iter()
            .flat_map(|si| [(si, false), (si, true)])
        {
            let l = layout(s, i, roof);
            assert_eq!(l.roof.is_some(), roof);
            let all: Vec<bevy::math::Rect> =
                [l.throttle, l.brake, l.shift_up, l.shift_down, l.handbrake]
                    .into_iter()
                    .chain(l.all_buttons().map(|b| b.1))
                    .collect();
            for r in &all {
                assert!(r.width() >= MIN_TARGET && r.height() >= MIN_TARGET, "{r:?}");
                assert!(r.min.x >= i.left && r.max.x <= s.x - i.right, "{r:?}");
                assert!(r.min.y >= i.top && r.max.y <= s.y - i.bottom, "{r:?}");
            }
            // Nothing overlaps (steering excluded: it is the open left half, checked below).
            for (a, ra) in all.iter().enumerate() {
                for rb in &all[a + 1..] {
                    assert!(ra.intersect(*rb).is_empty(), "{ra:?} overlaps {rb:?}");
                }
            }
            // Brake inboard of throttle, both PEDAL_H tall, shift buttons above the pedals,
            // the handbrake above those.
            assert!(l.brake.max.x <= l.throttle.min.x);
            assert_eq!(l.throttle.height(), PEDAL_H);
            assert_eq!(l.brake.height(), PEDAL_H);
            assert!(l.shift_up.max.y <= l.throttle.min.y && l.handbrake.max.y <= l.shift_up.min.y);
            assert!(l.shift_down.max.y <= l.brake.min.y && l.handbrake.max.y <= l.shift_down.min.y);
            assert!(l.steer.max.x <= s.x / 2.0 + 0.01 && l.steer.max.x < l.brake.min.x);
            // Steering starts below the corner buttons.
            for (_, r) in l.buttons {
                assert!(r.max.y <= l.steer.min.y);
            }
            // The ROOF button: a corner button's size, left of the brake and level with its
            // top, on the right of the steering half.
            if let Some(r) = l.roof {
                assert_eq!(r.size(), Vec2::splat(CORNER_BTN));
                assert_eq!(r.min.y, l.brake.min.y);
                assert_eq!(r.max.x, l.brake.min.x - PEDAL_GAP);
                assert!(r.min.x > l.steer.max.x);
            }
        }
    }

    /// The ROOF button is the car's own control: the city car and the hatchback 4x4 have
    /// it, the roadster not (its place is open road and its rect empty).
    #[test]
    fn the_roof_button_on_cars_with_their_own_control() {
        use crate::cars::{has_own_control, CarKind};
        for k in [CarKind::CityCar, CarKind::Hatchback4x4] {
            let l = layout(IPAD, IPAD_LANDSCAPE_INSETS, has_own_control(k));
            assert_eq!(l, ipad(), "{k:?}");
        }
        let with = ipad();
        let without = layout(
            IPAD,
            IPAD_LANDSCAPE_INSETS,
            has_own_control(CarKind::Roadster),
        );
        let r = with.roof.unwrap();
        assert_eq!(with.hit(r.center()), Some(Control::Button(Button::Roof)));
        assert_eq!(without.hit(r.center()), None);
        assert_eq!(without.rect(Control::Button(Button::Roof)), Rect::default());
        assert_eq!(without.all_buttons().count(), 5);
        // Everything else is where it was.
        assert_eq!(without.brake, with.brake);
        assert_eq!(without.buttons, with.buttons);
        assert_eq!(without.steer, with.steer);
        let mut t = TouchControls::default();
        t.event(1, Phase::Start, r.center(), &without, Gate::Drive);
        assert_eq!(t.frame(&without), TouchFrame::default());
    }

    #[test]
    fn hit_finds_each_control() {
        let l = ipad();
        let mut cases = vec![
            (l.steer, Control::Steer),
            (l.throttle, Control::Throttle),
            (l.brake, Control::Brake),
            (l.shift_up, Control::ShiftUp),
            (l.shift_down, Control::ShiftDown),
            (l.handbrake, Control::Handbrake),
        ];
        cases.extend(l.all_buttons().map(|(b, r)| (r, Control::Button(b))));
        for (r, c) in cases {
            assert_eq!(l.hit(r.center()), Some(c), "{c:?}");
        }
        // The six buttons are the six kinds, once each.
        let kinds: Vec<Button> = l.all_buttons().map(|b| b.0).collect();
        for b in [
            Button::Menu,
            Button::Help,
            Button::Camera,
            Button::Reset,
            Button::Pause,
            Button::Roof,
        ] {
            assert_eq!(kinds.iter().filter(|k| **k == b).count(), 1, "{b:?}");
        }
        // The top-right corner above the pedals is open road: nothing.
        assert_eq!(l.hit(Vec2::new(IPAD.x - 30.0, IPAD.y / 2.0 - 150.0)), None);
    }

    #[test]
    fn rect_is_where_hit_finds_the_control() {
        let l = ipad();
        let mut all = vec![
            Control::Steer,
            Control::Throttle,
            Control::Brake,
            Control::ShiftUp,
            Control::ShiftDown,
            Control::Handbrake,
        ];
        all.extend(l.all_buttons().map(|b| Control::Button(b.0)));
        for c in all {
            assert_eq!(l.hit(l.rect(c).center()), Some(c), "{c:?}");
        }
    }

    #[test]
    fn steer_is_linear_from_touch_down() {
        let l = ipad();
        let mut t = TouchControls::default();
        t.event(1, Phase::Start, Vec2::new(300.0, 500.0), &l, Gate::Drive);
        assert!(close(t.frame(&l).steer, 0.0));
        t.event(
            1,
            Phase::Move,
            Vec2::new(HALF_RIGHT, 500.0),
            &l,
            Gate::Drive,
        );
        let f = t.frame(&l);
        assert!(close(f.steer, 0.5), "{f:?}");
        assert_eq!(
            f.steer_points,
            Some((Vec2::new(300.0, 500.0), Vec2::new(HALF_RIGHT, 500.0)))
        );
        t.event(
            1,
            Phase::Move,
            Vec2::new(300.0 - STEER_FULL_PT, 500.0),
            &l,
            Gate::Drive,
        );
        assert!(close(t.frame(&l).steer, -1.0));
    }

    /// The steering track (`STEER_FULL_PT` either way, the full-lock travel) fits inside the
    /// steering area on the full screens of the iPads in landscape (Apple's published
    /// sizes): a thumb put down in the middle of it reaches full lock both ways on it. (On
    /// the smallest windows `hud_place` names, 868 x 632 and 792 x 467, it does not: the
    /// finger may slide past the area, it keeps steering.)
    #[test]
    fn full_lock_fits_in_the_steering_area() {
        for s in [IPAD, Vec2::new(1133.0, 744.0), Vec2::new(1024.0, 768.0)] {
            let st = layout(s, IPAD_LANDSCAPE_INSETS, false).steer;
            assert!(st.width() >= 2.0 * STEER_FULL_PT, "{s}: {st:?}");
        }
    }

    #[test]
    fn steer_and_pedal_together() {
        let l = ipad();
        let mut t = TouchControls::default();
        t.event(1, Phase::Start, Vec2::new(300.0, 500.0), &l, Gate::Drive);
        t.event(2, Phase::Start, on_pedal(l.throttle, 0.75), &l, Gate::Drive);
        t.event(
            1,
            Phase::Move,
            Vec2::new(HALF_RIGHT, 500.0),
            &l,
            Gate::Drive,
        );
        let f = t.frame(&l);
        assert!(close(f.steer, 0.5), "{f:?}");
        assert!(close(f.throttle, 0.75), "{f:?}");
        assert_eq!(f.brake, None);
    }

    #[test]
    fn throttle_and_brake_together() {
        // Heel-and-toe with two thumbs: both pedals held at once reach the raw input.
        let l = ipad();
        let mut t = TouchControls::default();
        t.event(1, Phase::Start, on_pedal(l.throttle, 0.4), &l, Gate::Drive);
        t.event(2, Phase::Start, on_pedal(l.brake, 0.8), &l, Gate::Drive);
        let f = t.frame(&l);
        assert!(close(f.throttle, 0.4), "{f:?}");
        assert!(close(f.brake, 0.8), "{f:?}");
        let mut r = RawInput::default();
        assert!(!apply_to_raw(&f, &mut r, false, false));
        assert!(
            (r.throttle - 0.4).abs() < 1e-6 && (r.brake - 0.8).abs() < 1e-6,
            "{r:?}"
        );
        assert!(r.analog_pedals && !r.direct_pedals);
    }

    #[test]
    fn slide_off_pedal_keeps_control() {
        let l = ipad();
        let mut t = TouchControls::default();
        t.event(1, Phase::Start, on_pedal(l.throttle, 0.5), &l, Gate::Drive);
        t.event(
            1,
            Phase::Move,
            Vec2::new(200.0, l.throttle.min.y - 100.0),
            &l,
            Gate::Drive,
        );
        assert!(t.held(Control::Throttle));
        assert!(close(t.frame(&l).throttle, 1.0));
        t.event(
            1,
            Phase::Move,
            Vec2::new(200.0, IPAD.y + 50.0),
            &l,
            Gate::Drive,
        );
        let f = t.frame(&l);
        assert!(close(f.throttle, 0.0), "{f:?}");
        assert_eq!(f.steer, None);
    }

    /// Steering, throttle and handbrake held, then all lifted with `lift`.
    fn hold_three_then(lift: impl Fn(&mut TouchControls, &TouchLayout)) {
        let l = ipad();
        let mut t = TouchControls::default();
        t.event(1, Phase::Start, Vec2::new(300.0, 500.0), &l, Gate::Drive);
        t.event(2, Phase::Start, on_pedal(l.throttle, 0.9), &l, Gate::Drive);
        t.event(3, Phase::Start, l.handbrake.center(), &l, Gate::Drive);
        let f = t.frame(&l);
        assert!(f.steer.is_some() && f.throttle.is_some() && f.handbrake);
        lift(&mut t, &l);
        let f = t.frame(&l);
        assert_eq!(
            (f.steer, f.throttle, f.brake, f.handbrake),
            (None, None, None, false)
        );
        assert_eq!(f.steer_points, None);
        for c in [Control::Steer, Control::Throttle, Control::Handbrake] {
            assert!(!t.held(c));
        }
    }

    #[test]
    fn release_returns_none() {
        hold_three_then(|t, l| {
            t.event(1, Phase::End, Vec2::new(360.0, 500.0), l, Gate::Drive);
            t.event(2, Phase::End, l.throttle.center(), l, Gate::Drive);
            t.event(3, Phase::End, l.handbrake.center(), l, Gate::Drive);
        });
    }

    #[test]
    fn cancel_releases_like_end() {
        // A touch the system takes away (Control Center, a call) ends as `Canceled`, which
        // `track_touches` passes in as `End`, often at a point away from the control: the
        // control lets go all the same.
        hold_three_then(|t, l| {
            for id in 1..=3 {
                t.event(id, Phase::End, Vec2::ZERO, l, Gate::Drive);
            }
        });
    }

    #[test]
    fn clear_releases_everything() {
        hold_three_then(|t, _| t.clear());
        // Edges queued before a clear are dropped too.
        let l = ipad();
        let mut t = TouchControls::default();
        t.event(1, Phase::Start, l.shift_up.center(), &l, Gate::Drive);
        t.clear();
        assert_eq!(t.frame(&l), TouchFrame::default());
    }

    #[test]
    fn newest_finger_steers() {
        let l = ipad();
        let mut t = TouchControls::default();
        t.event(1, Phase::Start, Vec2::new(300.0, 500.0), &l, Gate::Drive);
        t.event(
            1,
            Phase::Move,
            Vec2::new(HALF_RIGHT, 500.0),
            &l,
            Gate::Drive,
        );
        t.event(2, Phase::Start, Vec2::new(100.0, 300.0), &l, Gate::Drive);
        // The second counts from its own anchor.
        assert!(close(t.frame(&l).steer, 0.0));
        t.event(
            2,
            Phase::Move,
            Vec2::new(100.0 - STEER_FULL_PT / 4.0, 300.0),
            &l,
            Gate::Drive,
        );
        assert!(close(t.frame(&l).steer, -0.25));
        // It lifts: the first counts again.
        t.event(
            2,
            Phase::End,
            Vec2::new(100.0 - STEER_FULL_PT / 4.0, 300.0),
            &l,
            Gate::Drive,
        );
        assert!(close(t.frame(&l).steer, 0.5));
        // Pedals likewise: the newest finger on the throttle counts.
        t.event(3, Phase::Start, on_pedal(l.throttle, 0.2), &l, Gate::Drive);
        t.event(4, Phase::Start, on_pedal(l.throttle, 0.6), &l, Gate::Drive);
        assert!(close(t.frame(&l).throttle, 0.6));
        t.event(4, Phase::End, on_pedal(l.throttle, 0.6), &l, Gate::Drive);
        assert!(close(t.frame(&l).throttle, 0.2));
    }

    #[test]
    fn buttons_fire_once() {
        let l = ipad();
        let mut t = TouchControls::default();
        t.event(1, Phase::Start, l.shift_up.center(), &l, Gate::Drive);
        let f = t.frame(&l);
        assert!(f.shift_up && !f.shift_down);
        assert!(!t.frame(&l).shift_up, "still held, no second shift");
        let menu = l.buttons.iter().find(|b| b.0 == Button::Menu).unwrap().1;
        t.event(2, Phase::Start, menu.center(), &l, Gate::Drive);
        assert!(t.frame(&l).menu);
        assert!(!t.frame(&l).menu);
        t.event(3, Phase::Start, l.handbrake.center(), &l, Gate::Drive);
        for _ in 0..3 {
            assert!(t.frame(&l).handbrake);
        }
        // Each button reports its own edge.
        for (b, r) in l.all_buttons() {
            let mut t = TouchControls::default();
            t.event(9, Phase::Start, r.center(), &l, Gate::Drive);
            let f = t.frame(&l);
            let got = [f.menu, f.help, f.camera, f.reset, f.pause, f.own_control];
            assert_eq!(got.iter().filter(|x| **x).count(), 1, "{b:?}");
            let want = match b {
                Button::Menu => f.menu,
                Button::Help => f.help,
                Button::Camera => f.camera,
                Button::Reset => f.reset,
                Button::Pause => f.pause,
                Button::Roof => f.own_control,
            };
            assert!(want, "{b:?}");
            assert!(!t.frame(&l).own_control, "{b:?}: once");
        }
        // Shift down too.
        let mut t = TouchControls::default();
        t.event(1, Phase::Start, l.shift_down.center(), &l, Gate::Drive);
        let f = t.frame(&l);
        assert!(f.shift_down && !f.shift_up);
    }

    #[test]
    fn touch_in_gap_takes_nothing() {
        let l = ipad();
        let mut t = TouchControls::default();
        let gap = Vec2::new(l.brake.max.x + PEDAL_GAP / 2.0, l.throttle.center().y);
        assert_eq!(l.hit(gap), None);
        t.event(1, Phase::Start, gap, &l, Gate::Drive);
        t.event(1, Phase::Move, l.throttle.center(), &l, Gate::Drive);
        let f = t.frame(&l);
        assert_eq!((f.throttle, f.brake), (None, None));
        assert!(!t.held(Control::Throttle));
        // Between two corner buttons as well.
        let a = l.buttons[0].1;
        let b = l.buttons[1].1;
        let between = Vec2::new((a.max.x + b.min.x) / 2.0, a.center().y);
        assert_eq!(l.hit(between), None);
        t.event(2, Phase::Start, between, &l, Gate::Drive);
        t.event(2, Phase::Move, b.center(), &l, Gate::Drive);
        assert_eq!(t.frame(&l), TouchFrame::default());
    }

    #[test]
    fn gate_change_drops_held_controls() {
        let l = ipad();
        let mut t = TouchControls::default();
        t.event(1, Phase::Start, on_pedal(l.throttle, 0.8), &l, Gate::Drive);
        assert!(close(t.frame(&l).throttle, 0.8));
        t.set_gate(Gate::Off);
        assert_eq!(t.frame(&l).throttle, None);
        t.set_gate(Gate::Drive);
        t.event(1, Phase::Move, on_pedal(l.throttle, 0.9), &l, Gate::Drive);
        assert_eq!(t.frame(&l).throttle, None, "the finger took nothing back");
        t.event(2, Phase::Start, on_pedal(l.throttle, 0.4), &l, Gate::Drive);
        assert!(close(t.frame(&l).throttle, 0.4), "a new finger works");
        t.event(1, Phase::End, on_pedal(l.throttle, 0.9), &l, Gate::Drive);
        assert!(close(t.frame(&l).throttle, 0.4));
        // ButtonsOnly strips driving controls but keeps a held button.
        let pause = l.buttons.iter().find(|b| b.0 == Button::Pause).unwrap().1;
        t.event(3, Phase::Start, pause.center(), &l, Gate::Drive);
        t.set_gate(Gate::ButtonsOnly);
        assert!(t.held(Control::Button(Button::Pause)));
        assert!(!t.held(Control::Throttle));
    }

    #[test]
    fn buttons_only_gate() {
        let l = ipad();
        let mut t = TouchControls::default();
        t.event(
            1,
            Phase::Start,
            on_pedal(l.throttle, 0.5),
            &l,
            Gate::ButtonsOnly,
        );
        t.event(
            2,
            Phase::Start,
            Vec2::new(300.0, 500.0),
            &l,
            Gate::ButtonsOnly,
        );
        t.event(3, Phase::Start, l.shift_up.center(), &l, Gate::ButtonsOnly);
        t.event(4, Phase::Start, l.handbrake.center(), &l, Gate::ButtonsOnly);
        let pause = l.buttons.iter().find(|b| b.0 == Button::Pause).unwrap().1;
        t.event(5, Phase::Start, pause.center(), &l, Gate::ButtonsOnly);
        // RESET does nothing while paused (the live car stays as it stopped): refused.
        let reset = l.buttons.iter().find(|b| b.0 == Button::Reset).unwrap().1;
        t.event(7, Phase::Start, reset.center(), &l, Gate::ButtonsOnly);
        assert!(!t.held(Control::Button(Button::Reset)));
        // (The ROOF button is let through while paused, as its key is: the roof works then,
        // the 4x4 lever does not, `input::gather_input`.)
        t.event(
            6,
            Phase::Start,
            l.roof.unwrap().center(),
            &l,
            Gate::ButtonsOnly,
        );
        let f = t.frame(&l);
        assert_eq!(
            f,
            TouchFrame {
                pause: true,
                own_control: true,
                ..Default::default()
            }
        );
        // Off: not even a button.
        let mut t = TouchControls::default();
        t.event(1, Phase::Start, pause.center(), &l, Gate::Off);
        t.event(2, Phase::Start, on_pedal(l.throttle, 0.5), &l, Gate::Off);
        t.event(3, Phase::Start, l.roof.unwrap().center(), &l, Gate::Off);
        assert_eq!(t.frame(&l), TouchFrame::default());
    }

    #[test]
    fn layout_change_keeps_held_fingers() {
        let l = ipad();
        let mut t = TouchControls::default();
        t.event(1, Phase::Start, Vec2::new(300.0, 500.0), &l, Gate::Drive);
        t.event(
            1,
            Phase::Move,
            Vec2::new(HALF_RIGHT, 500.0),
            &l,
            Gate::Drive,
        );
        t.event(2, Phase::Start, on_pedal(l.throttle, 0.5), &l, Gate::Drive);
        let w = layout(WIDE, Insets::default(), false);
        let f = t.frame(&w);
        assert!(close(f.steer, 0.5), "{f:?}");
        // The throttle finger measures its travel on the new throttle rect.
        let y = l.throttle.max.y - 0.5 * l.throttle.height();
        let want = ((w.throttle.max.y - y) / w.throttle.height()).clamp(0.0, 1.0) as f64;
        assert!(close(f.throttle, want), "{f:?} want {want}");
        // New touches hit the new layout.
        t.event(3, Phase::Start, on_pedal(w.brake, 0.25), &w, Gate::Drive);
        assert!(close(t.frame(&w).brake, 0.25));
    }

    #[test]
    fn gate_rules() {
        assert_eq!(gate(true, false, false), Gate::Off);
        assert_eq!(gate(false, true, true), Gate::Off);
        assert_eq!(gate(false, false, true), Gate::ButtonsOnly);
        assert_eq!(gate(false, false, false), Gate::Drive);
    }

    #[test]
    fn apply_to_raw_maps_linearly() {
        let f = TouchFrame {
            steer: Some(0.5),
            throttle: Some(0.6),
            handbrake: true,
            ..Default::default()
        };
        let mut r = RawInput::default();
        assert!(apply_to_raw(&f, &mut r, false, false));
        assert_eq!(
            (r.steer, r.stick_travel, r.analog_steer),
            (0.5, Some(0.5), true)
        );
        assert_eq!(
            (r.throttle, r.brake, r.analog_pedals, r.handbrake),
            (0.6, 0.0, true, 1.0)
        );
        assert!(!r.direct_steer && !r.direct_pedals);
    }

    #[test]
    fn keys_win_over_touch() {
        let f = TouchFrame {
            steer: Some(-0.7),
            throttle: Some(0.3),
            brake: Some(0.4),
            ..Default::default()
        };
        // As the key block leaves it: right arrow and throttle key held.
        let keys = RawInput {
            steer: 1.0,
            throttle: 1.0,
            ..Default::default()
        };
        let mut r = keys;
        assert!(!apply_to_raw(&f, &mut r, true, true));
        assert_eq!(
            (r.steer, r.analog_steer, r.stick_travel),
            (keys.steer, false, None)
        );
        assert_eq!(
            (r.throttle, r.brake, r.analog_pedals),
            (keys.throttle, keys.brake, false)
        );
        // Keys on one function only: touch keeps the other.
        let mut r = keys;
        assert!(apply_to_raw(&f, &mut r, false, true));
        assert_eq!((r.steer, r.throttle), (-0.7, 1.0));
        let mut r = keys;
        assert!(!apply_to_raw(&f, &mut r, true, false));
        assert_eq!((r.steer, r.throttle, r.brake), (1.0, 0.3, 0.4));
    }

    #[test]
    fn touch_overrides_pad_only_while_held() {
        // As the pad block leaves it.
        let pad = RawInput {
            steer: 0.3,
            stick_travel: Some(0.5),
            analog_steer: true,
            throttle: 0.2,
            analog_pedals: true,
            ..Default::default()
        };
        let mut r = pad;
        assert!(!apply_to_raw(&TouchFrame::default(), &mut r, false, false));
        assert_eq!(r, pad);
        let mut r = pad;
        let f = TouchFrame {
            steer: Some(-0.4),
            ..Default::default()
        };
        assert!(apply_to_raw(&f, &mut r, false, false));
        let want = RawInput {
            steer: -0.4,
            stick_travel: Some(-0.4),
            ..pad
        };
        assert_eq!(r, want);
        // A pedal finger alone takes both pedals, the stick keeps steering.
        let mut r = pad;
        let f = TouchFrame {
            brake: Some(0.5),
            ..Default::default()
        };
        assert!(!apply_to_raw(&f, &mut r, false, false));
        let want = RawInput {
            throttle: 0.0,
            brake: 0.5,
            ..pad
        };
        assert_eq!(r, want);
    }

    /// What is drawn over the road besides the controls: a HUD panel, or while replaying
    /// the replay bar and the replayed-input panel.
    #[derive(Clone, Copy, Debug, PartialEq)]
    enum Part {
        Hud(HudRoot),
        ReplayBar,
        ReplayInputs,
    }

    /// The HUD panels' rects in points, as `fit_hud` places them from `hud_place` (or
    /// `hud_place_replay` while replaying) and `HUD_NOMINAL` (the centre panel sits on the
    /// dials' bottom line; the g-g / tyre panel is hidden on the touch layer); while
    /// replaying, the replay bar and the replayed-input panel too.
    fn hud_rects(screen: Vec2, insets: Insets, l: &TouchLayout, replay: bool) -> Vec<(Part, Rect)> {
        let k = hud_scale(true, screen.y);
        let (p, inputs) = if replay {
            hud_place_replay(screen, insets, l, k)
        } else {
            (hud_place(screen, insets, l, k), (0.0, 0.0))
        };
        let size = |r: HudRoot| HUD_NOMINAL.iter().find(|n| n.0 == r).unwrap().1 * k;
        let (w, h) = (screen.x, screen.y);
        let d = size(HudRoot::Dials);
        let c = size(HudRoot::Centre);
        let t = size(HudRoot::TopBar);
        let base = h - p.dials.1 * k;
        let mut v = vec![
            (
                Part::Hud(HudRoot::Dials),
                Rect::new(p.dials.0 * k, base - d.y, p.dials.0 * k + d.x, base),
            ),
            (
                Part::Hud(HudRoot::Centre),
                Rect::new(p.centre_left * k, base - c.y, p.centre_left * k + c.x, base),
            ),
            (
                Part::Hud(HudRoot::TopBar),
                Rect::new(
                    p.top_bar.0 * k,
                    p.top_bar.2 * k,
                    w - p.top_bar.1 * k,
                    p.top_bar.2 * k + t.y,
                ),
            ),
        ];
        if replay {
            v.push((Part::ReplayBar, replay_bar(l, insets)));
            let (x, from_bottom) = inputs;
            v.push((
                Part::ReplayInputs,
                Rect::new(
                    x,
                    h - from_bottom - REPLAY_INPUTS.y,
                    x + REPLAY_INPUTS.x,
                    h - from_bottom,
                ),
            ));
        }
        v
    }

    #[test]
    fn hud_scale_is_one_off_touch() {
        assert_eq!(hud_scale(false, 820.0), 1.0);
        assert_eq!(hud_scale(false, 2000.0), 1.0);
        assert!((hud_scale(true, 820.0) - 820.0 / 900.0).abs() < 1e-6);
        // The clamp keeps text legible on a small or a very tall screen.
        assert_eq!(hud_scale(true, 300.0), 0.6);
        assert_eq!(hud_scale(true, 3000.0), 1.5);
    }

    /// The first way the HUD fails to fit on a screen of `s` with insets `i`: a panel out of
    /// the safe area, on another panel or under a control other than steering, or a top bar
    /// too narrow for the status line on one line. While replaying, the replay bar and the
    /// replayed-input panel are held to the same. With `roof`, the ROOF button is one of the
    /// controls. `None`: it fits.
    fn hud_fault(s: Vec2, i: Insets, replay: bool, roof: bool) -> Option<String> {
        let l = layout(s, i, roof);
        let hud = hud_rects(s, i, &l, replay);
        let controls: Vec<Rect> = [l.throttle, l.brake, l.shift_up, l.shift_down, l.handbrake]
            .into_iter()
            .chain(l.all_buttons().map(|b| b.1))
            .collect();
        for (a, (ra_k, ra)) in hud.iter().enumerate() {
            if ra.min.x < i.left
                || ra.max.x > s.x - i.right
                || ra.min.y < i.top
                || ra.max.y > s.y - i.bottom
            {
                return Some(format!("{ra_k:?} {ra:?} outside the safe area ({s})"));
            }
            for (rb_k, rb) in &hud[a + 1..] {
                if !ra.intersect(*rb).is_empty() {
                    return Some(format!("{ra_k:?} {ra:?} overlaps {rb_k:?} {rb:?} ({s})"));
                }
            }
            for c in &controls {
                if !ra.intersect(*c).is_empty() {
                    return Some(format!("{ra_k:?} {ra:?} under {c:?} ({s})"));
                }
            }
        }
        let k = hud_scale(true, s.y);
        let bar = hud
            .iter()
            .find(|h| h.0 == Part::Hud(HudRoot::TopBar))
            .unwrap()
            .1;
        let need = HUD_NOMINAL
            .iter()
            .find(|n| n.0 == HudRoot::TopBar)
            .unwrap()
            .1
            .x
            * k;
        if bar.width() < need {
            return Some(format!("top bar {} < {need} ({s})", bar.width()));
        }
        None
    }

    #[test]
    fn hud_clear_of_touch_controls() {
        // Every placed root has its nominal size, once; the hidden g-g panel none.
        assert!(HUD_NOMINAL.iter().all(|n| n.0 != HudRoot::Gg));
        for r in [HudRoot::Dials, HudRoot::Centre, HudRoot::TopBar] {
            assert_eq!(HUD_NOMINAL.iter().filter(|n| n.0 == r).count(), 1, "{r:?}");
        }
        for (s, i) in [(IPAD, IPAD_LANDSCAPE_INSETS), (WIDE, Insets::default())] {
            // Driving and replaying (the replay bar, the replayed-input panel, the lifted
            // dials and centre panel held to the same), with and without the ROOF button.
            for roof in [false, true] {
                assert_eq!(hud_fault(s, i, false, roof), None);
                assert_eq!(hud_fault(s, i, true, roof), None);
            }
            // Dials at the PC's 16 px from the bottom-left corner of the safe area; the
            // ROOF button moves no HUD panel.
            let k = hud_scale(true, s.y);
            let p = hud_place(s, i, &layout(s, i, false), k);
            assert_eq!(p, hud_place(s, i, &layout(s, i, true), k));
            assert!((p.dials.0 - (16.0 + i.left / k)).abs() < 1e-4);
            assert!((p.dials.1 - (16.0 + i.bottom / k)).abs() < 1e-4);
        }
    }

    #[test]
    fn hud_fits_other_touch_screens() {
        // Other iPads in landscape (iPad mini 1133 x 744 pt, a 9.7-inch iPad 1024 x 768 pt;
        // Apple's published screen sizes), with and without the home-indicator inset, and
        // the smallest screen `hud_place` names.
        for s in [
            Vec2::new(1133.0, 744.0),
            Vec2::new(1024.0, 768.0),
            Vec2::new(868.0, 632.0),
            Vec2::new(792.0, 467.0),
        ] {
            for i in [IPAD_LANDSCAPE_INSETS, Insets::default()] {
                for replay in [false, true] {
                    for roof in [false, true] {
                        assert_eq!(
                            hud_fault(s, i, replay, roof),
                            None,
                            "replay {replay} roof {roof}"
                        );
                    }
                }
            }
        }
        // The limits are where `hud_place` says: 1 pt lower, the handbrake rises into the
        // top bar; 1 pt narrower, the status line no longer fits on one line.
        // (Replaying and the ROOF button do not move these limits.)
        let i = IPAD_LANDSCAPE_INSETS;
        for (r, roof) in [(false, false), (true, false), (false, true), (true, true)] {
            let fault = |w: f32, h: f32, i: Insets| hud_fault(Vec2::new(w, h), i, r, roof);
            assert!(fault(1180.0, 466.0, i).is_some_and(|f| f.contains("TopBar")));
            assert_eq!(fault(1180.0, 447.0, Insets::default()), None);
            assert!(fault(867.0, 632.0, i).is_some_and(|f| f.contains("top bar")));
            assert!(fault(791.0, 467.0, i).is_some_and(|f| f.contains("top bar")));
        }
    }

    #[test]
    fn replay_bar_along_the_bottom_left_of_the_pedals() {
        for (s, i) in [(IPAD, IPAD_LANDSCAPE_INSETS), (WIDE, Insets::default())] {
            let l = layout(s, i, false);
            let bar = replay_bar(&l, i);
            assert_eq!(bar.height(), REPLAY_BAR_H);
            assert!(bar.height() >= MIN_TARGET);
            // On the pedals' bottom line, clear of the whole pedal column.
            assert_eq!(bar.max.y, l.brake.max.y);
            for c in [l.throttle, l.brake, l.shift_up, l.shift_down, l.handbrake] {
                assert!(bar.max.x + PEDAL_GAP <= c.min.x, "{c:?}");
            }
            assert_eq!(bar.min.x, i.left + EDGE);
            // The dials and the centre panel sit above it while it shows.
            let k = hud_scale(true, s.y);
            let (p, _) = hud_place_replay(s, i, &l, k);
            assert!((s.y - p.dials.1 * k - (bar.min.y - PEDAL_GAP)).abs() < 1e-3);
            // Driving, they are where `hud_place` puts them.
            assert_eq!(hud_place(s, i, &l, k).dials.1, 16.0 + i.bottom / k);
        }
    }

    #[test]
    fn insets_count_once_in_the_window_frame() {
        let outer = Rect::new(0.0, 0.0, 2360.0, 1640.0);
        let inner = Rect::new(0.0, 0.0, 2360.0, 1600.0);
        // A window the size of the screen: the controls keep clear of the home indicator.
        let (i, f) = layout_insets(Vec2::new(1180.0, 820.0), inner, outer, 2.0);
        assert_eq!((i.bottom, f), (20.0, WindowFrame::Screen));
        let l = layout(Vec2::new(1180.0, 820.0), i, false);
        assert_eq!(l.throttle.max.y, 820.0 - 20.0 - EDGE);
        // A window that is already the safe area: no second subtraction, the controls sit
        // as far from its edge as from the screen's above.
        let (i, f) = layout_insets(Vec2::new(1180.0, 800.0), inner, outer, 2.0);
        assert_eq!((i, f), (Insets::default(), WindowFrame::Safe));
        let l = layout(Vec2::new(1180.0, 800.0), i, false);
        assert_eq!(l.throttle.max.y, 800.0 - EDGE);
        // No insets at all: the screen, whichever rect matches.
        let (i, f) = layout_insets(Vec2::new(1180.0, 820.0), outer, outer, 2.0);
        assert_eq!((i, f), (Insets::default(), WindowFrame::Screen));
        // Neither: the measured insets, flagged.
        let (i, f) = layout_insets(Vec2::new(1000.0, 700.0), inner, outer, 2.0);
        assert_eq!((i.bottom, f), (20.0, WindowFrame::Unknown));
    }

    #[test]
    fn insets_are_the_safe_area_inside_the_screen() {
        // A landscape screen of 1180 x 820 pt with the home indicator's 20 pt at the bottom,
        // as winit reports it on iOS (the inner rect is the safe area), at scale 2.
        let outer = Rect::new(0.0, 0.0, 2360.0, 1640.0);
        let inner = Rect::new(0.0, 0.0, 2360.0, 1600.0);
        assert_eq!(
            insets_between(inner, outer, 2.0),
            Insets {
                bottom: 20.0,
                ..Default::default()
            }
        );
        let inner = Rect::new(88.0, 48.0, 2360.0 - 88.0, 1640.0 - 42.0);
        assert_eq!(
            insets_between(inner, outer, 2.0),
            Insets {
                top: 24.0,
                bottom: 21.0,
                left: 44.0,
                right: 44.0,
            }
        );
    }

    #[test]
    fn visibility_rules() {
        assert!(next_visible(false, true, true)); // a touch wins
        assert!(!next_visible(true, false, true)); // key / button / stick hides
        assert!(next_visible(true, false, false));
        assert!(!next_visible(false, false, false));
    }
}

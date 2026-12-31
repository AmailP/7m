//! The touch layer in Bevy: on iOS or with `--touch` it reads the touch events into the
//! finger tracking of `touch`, leaves this frame's `TouchFrame` for `gather_input` and
//! draws the controls over the HUD (bevy_ui). Everywhere else it only inserts its
//! resources, switched off, and runs no system.

use crate::hud::HudRoot;
use crate::touch::{
    gate, hud_place, hud_place_replay, hud_scale, layout, next_visible, Control, Gate, Insets,
    Phase, TouchControls, TouchFrame, TouchLayout,
};
use crate::touch_menu::TouchMenu;
use crate::views::ViewId;
use crate::UiFlags;
use bevy::input::touch::{TouchInput, TouchPhase};
use bevy::prelude::*;
use bevy::window::WindowFocused;

/// The touch layer's switches and where its controls are.
#[derive(Resource)]
pub struct TouchMode {
    /// On iOS or with `--touch`.
    pub enabled: bool,
    /// The overlay shows.
    pub visible: bool,
    /// Safe-area insets [pt].
    pub insets: Insets,
    /// The controls on the current screen.
    pub layout: TouchLayout,
    /// HUD scale on the touch layer (1 on the PC).
    pub scale: f32,
}

/// What touch asks of the car this frame (read by `gather_input`).
#[derive(Resource, Default)]
pub struct TouchFrameRes(pub TouchFrame);

/// The fingers on the screen.
#[derive(Resource, Default)]
pub struct TouchState(pub TouchControls);

pub struct TouchPlugin {
    /// `--touch`: the touch layer off the device.
    pub forced: bool,
}

/// The screen the layout starts from until the window reports its own [pt]: the iPad Air
/// 11-inch in landscape, 1180 x 820 pt (Apple's published screen size).
const START_SCREEN: Vec2 = Vec2::new(1180.0, 820.0);

impl Plugin for TouchPlugin {
    fn build(&self, app: &mut App) {
        let enabled = cfg!(target_os = "ios") || self.forced;
        // Off the device the estimated iPad insets stand in; the device reads its own.
        let insets = if cfg!(target_os = "ios") {
            Insets::default()
        } else {
            crate::touch::IPAD_LANDSCAPE_INSETS
        };
        app.insert_resource(TouchMode {
            enabled,
            // Touch is the iPad's own input: the overlay shows from the start.
            visible: enabled,
            insets,
            layout: layout(START_SCREEN, insets, false),
            scale: 1.0,
        })
        .init_resource::<TouchFrameRes>()
        .init_resource::<TouchState>();
        if enabled {
            app.add_systems(Startup, spawn_overlay).add_systems(
                Update,
                (
                    (update_layout, touch_visibility, track_touches)
                        .chain()
                        .in_set(crate::Stage::Input)
                        .before(crate::input::gather_input),
                    (fit_hud, draw_overlay, label_own_control)
                        .chain()
                        .in_set(crate::Stage::Hud),
                ),
            );
            #[cfg(target_os = "ios")]
            app.add_systems(
                Update,
                read_insets
                    .in_set(crate::Stage::Input)
                    .before(update_layout),
            );
        }
    }
}

/// What touches may do now: nothing while the menu or the help is open, only the buttons
/// while paused. (From the menu and flags as the last frame left them: the menu opens in
/// the egui pass, after `track_touches`.)
fn current_gate(menu: &TouchMenu, flags: &UiFlags) -> Gate {
    gate(menu.open, flags.help, flags.paused)
}

/// Keeps the layout on the HUD camera's viewport (the window, or the screenshot image;
/// it ends above the telemetry panel), in logical points like the touch positions. The
/// viewport is the whole window, safe area included, and `mode.insets` are the strips to
/// keep clear inside it, subtracted once by `layout` (see `read_insets` for why on iOS,
/// and what the device check must confirm). The ROOF button is in it while the car has a
/// control of its own (`cars::has_own_control`, as its key).
pub fn update_layout(
    mut mode: ResMut<TouchMode>,
    // (The touch layer is the first view's, player 1's.)
    cams: crate::views::HudCams,
    // (Absent where only the touch layer is built.)
    sim: Option<Res<crate::SimRes>>,
) {
    let Some(size) =
        crate::views::hud_camera(&cams, ViewId::FIRST).and_then(|c| c.logical_viewport_size())
    else {
        return;
    };
    let roof = sim.is_some_and(|s| crate::cars::has_own_control(s.0.cars[0].kind));
    let l = layout(size, mode.insets, roof);
    if mode.layout != l {
        mode.layout = l;
    }
}

/// The device's own safe-area insets [pt], read from winit: its inner rect (the safe area)
/// inside its outer rect (the screen) (winit 0.30.13 `platform_impl/ios/window.rs`
/// 158-205, 672-683). Runs on the main thread, where winit keeps its windows.
///
/// The frame: everything the touch layer places (`layout`, the overlay nodes, the HUD) and
/// the touch positions it hit-tests must be in one frame, and the insets subtracted in it
/// once. On iOS that frame is the whole window, by the sources:
/// - Bevy's window size comes from winit's `Resized` events (bevy_winit 0.20.1
///   `state.rs` 255, `react_to_resize`); on iOS these carry the window's bounds, the
///   full screen, not the safe area (winit `ios/view.rs` 65-96 `layoutSubviews`, 124-147,
///   `ios/window.rs` 533-558 at creation). bevy_winit asks for `inner_size` (the safe
///   area) only through `request_inner_size` when the app changes the window's
///   resolution, which 7m never does on iOS.
/// - The render surface, and with it the HUD camera's viewport that `update_layout` lays
///   out on, follow the window's size (bevy_render `view/window`).
/// - Touch positions are `locationInView(nil)`: window coordinates from its top-left
///   corner, in points (winit `ios/view.rs` 482, bevy_winit `convert_touch_input`).
///
/// So the insets are measured and `layout` subtracts them once. Should the window turn
/// out to be the safe area after all, `layout_insets` drops the insets (no second
/// subtraction) and this warns once. To confirm on the device (Task 10): no warning in the
/// log; the reported insets (about 20 pt at the bottom on the iPad Air in landscape); a tap
/// at the very corner of each corner button and at the bottom of each pedal lands on it.
#[cfg(target_os = "ios")]
pub fn read_insets(
    _main: bevy::ecs::system::NonSendMarker,
    mut mode: ResMut<TouchMode>,
    windows: Query<(Entity, &Window), With<bevy::window::PrimaryWindow>>,
    mut warned: Local<bool>,
) {
    use crate::touch::{layout_insets, WindowFrame};
    let Ok((e, win)) = windows.single() else {
        return;
    };
    let size = Vec2::new(win.width(), win.height());
    let read = bevy::winit::WINIT_WINDOWS.with_borrow(|ww| {
        let w = ww.get_window(e)?;
        let (ip, op) = (w.inner_position().ok()?, w.outer_position().ok()?);
        let (is, os) = (w.inner_size(), w.outer_size());
        let rect = |x: i32, y: i32, wd: u32, ht: u32| {
            Rect::new(
                x as f32,
                y as f32,
                (x as f32) + wd as f32,
                (y as f32) + ht as f32,
            )
        };
        Some(layout_insets(
            size,
            rect(ip.x, ip.y, is.width, is.height),
            rect(op.x, op.y, os.width, os.height),
            w.scale_factor() as f32,
        ))
    });
    let Some((insets, frame)) = read else {
        return;
    };
    if frame != WindowFrame::Screen && !*warned {
        *warned = true;
        warn!(
            "touch: the window ({size}) is not winit's screen rect ({frame:?}); \
             safe-area insets {insets:?}, touches may be offset by the safe area's origin"
        );
    }
    if mode.insets != insets {
        mode.insets = insets;
    }
}

/// Fits the HUD to the touch layer: `UiScale` (and `TouchMode.scale`, which the overlay
/// divides by) from the screen height, the dials, centre panel and top bar moved clear of
/// the controls and inside the safe area (`touch::hud_place`), and the clock and inclinometer panel
/// hidden (the owner's choice: the pedal column has its corner). Runs only on the touch
/// layer: on the PC the HUD keeps the places `hud.rs` gives it, the clock and inclinometer panel shows and
/// `UiScale` stays 1. While replaying, the dials and the centre panel sit above the replay
/// bar (`touch::hud_place_replay`), also while the menu or the help covers the bar, so they
/// do not jump as those open and close; not when the pause is only the menu's own
/// (`TouchMenu::pause_is_ours`), which ends without a replay bar. (Under the help
/// picture's own pause they stay lifted: that keeps them clear of its credits block.)
pub fn fit_hud(
    mut mode: ResMut<TouchMode>,
    mut ui_scale: ResMut<UiScale>,
    mut roots: Query<(&ViewId, &HudRoot, &mut Node)>,
    // (Inserted by `TelemetryPlugin`; absent where only the touch layer is built.)
    rewind: Option<Res<crate::replay::Rewind>>,
    touch_menu: Option<Res<crate::touch_menu::TouchMenu>>,
) {
    let k = hud_scale(true, mode.layout.screen.y);
    if mode.scale != k {
        mode.scale = k;
    }
    if ui_scale.0 != k {
        ui_scale.0 = k;
    }
    let menu_pause = touch_menu.is_some_and(|m| m.pause_is_ours());
    let p = if rewind.is_some_and(|r| r.active) && !menu_pause {
        hud_place_replay(mode.layout.screen, mode.insets, &mode.layout, k).0
    } else {
        hud_place(mode.layout.screen, mode.insets, &mode.layout, k)
    };
    let auto = Val::Auto;
    for (_, r, mut n) in roots.iter_mut().filter(|n| *n.0 == ViewId::FIRST) {
        if *r == HudRoot::Instruments {
            if n.display != Display::None {
                n.display = Display::None;
            }
            continue;
        }
        // left, right, top, bottom, left margin
        let want = match r {
            HudRoot::Dials => (px(p.dials.0), auto, auto, px(p.dials.1), n.margin.left),
            // (The PC centres it with `left: 50%` and a negative margin; here the left edge
            // is placed, so no margin.)
            HudRoot::Centre => (px(p.centre_left), auto, auto, px(p.dials.1), px(0)),
            HudRoot::Instruments => continue,
            HudRoot::TopBar => (
                px(p.top_bar.0),
                px(p.top_bar.1),
                px(p.top_bar.2),
                auto,
                n.margin.left,
            ),
        };
        // Assigned only on a change, so a HUD at rest is not laid out again.
        if (n.left, n.right, n.top, n.bottom, n.margin.left) != want {
            (n.left, n.right, n.top, n.bottom, n.margin.left) = want;
        }
    }
}

/// Shows the overlay on a touch and hides it on other input: a key, a pad button, a stick
/// pushed past the left-stick deadzone `gather_input` uses (0.08). The stick counts when it
/// crosses that line, not while it rests beyond it: a drifting stick or a wheel axis that
/// rests off centre would otherwise hide the overlay again the frame after every touch.
/// When the window loses focus (app to the background, Control Center) every finger lets
/// go: iOS may never send the ends of the touches it took.
pub fn touch_visibility(
    mut mode: ResMut<TouchMode>,
    mut state: ResMut<TouchState>,
    mut touches: MessageReader<TouchInput>,
    mut focus: MessageReader<WindowFocused>,
    keys: Res<ButtonInput<KeyCode>>,
    pads: Query<(Entity, &Gamepad)>,
    mut sticks_out: Local<Vec<Entity>>,
) {
    if focus.read().any(|f| !f.focused) {
        state.0.clear();
    }
    let touched = touches.read().any(|t| t.phase == TouchPhase::Started);
    let mut pushed = false;
    let mut out = Vec::new();
    for (e, p) in &pads {
        if p.left_stick().abs().max_element() > 0.08 || p.right_stick().abs().max_element() > 0.08 {
            pushed |= !sticks_out.contains(&e);
            out.push(e);
        }
    }
    *sticks_out = out;
    let other = keys.get_just_pressed().next().is_some()
        || pushed
        || pads
            .iter()
            .any(|(_, p)| p.get_just_pressed().next().is_some());
    let v = next_visible(mode.visible, touched, other);
    if mode.visible != v {
        mode.visible = v;
    }
}

/// Feeds this frame's touch events to the finger tracking and leaves the result in
/// `TouchFrameRes`. Reads the events rather than `Touches`, so a touch that starts and
/// ends within one frame is still seen (a tap on a button).
pub fn track_touches(
    mut events: MessageReader<TouchInput>,
    mut state: ResMut<TouchState>,
    mut frame: ResMut<TouchFrameRes>,
    mode: Res<TouchMode>,
    flags: Res<UiFlags>,
    menu: Res<TouchMenu>,
    // (Absent where only the touch layer is built.)
    control: Option<Res<crate::control::ControlUi>>,
) {
    let g = current_gate(&menu, &flags);
    state.0.set_gate(g);
    // The tuning page's QR card (egui, `qr::card_ui`) takes a touch that starts on it: it
    // starts no finger here, so its moves and its end find none and do nothing.
    let card = control.and_then(|c| c.card_rect);
    for e in events.read() {
        if e.phase == TouchPhase::Started && card.is_some_and(|r| r.contains(e.position)) {
            continue;
        }
        let phase = match e.phase {
            TouchPhase::Started => Phase::Start,
            TouchPhase::Moved => Phase::Move,
            // A touch the system takes away (Control Center, a call) lets go like a lift.
            TouchPhase::Ended | TouchPhase::Canceled => Phase::End,
        };
        // (Bevy's touch positions are logical pixels, which are points on iOS.)
        state.0.event(e.id, phase, e.position, &mode.layout, g);
    }
    let mut f = state.0.frame(&mode.layout);
    f.enabled = mode.enabled;
    frame.0 = f;
}

/// An overlay node standing for a control (pedals, shift buttons, handbrake, corner
/// buttons).
#[derive(Component)]
pub struct TouchUi(pub Control);

/// The ROOF button's word: what the car's own control is on the driven car
/// (`cars::own_control_label`; `label_own_control`).
#[derive(Component)]
pub struct OwnControlLabel;

/// The fill inside a pedal, as tall as the pedal's travel.
#[derive(Component)]
pub(crate) struct PedalFill(Control);

/// The steering marks, all on the touch-down point's height (steering reads only the
/// sideways travel): a soft track from full left lock to full right lock, a tick at its
/// centre (straight ahead) and a dot at the finger's sideways position, held at the track's
/// ends past full lock.
#[derive(Component, Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum SteerMark {
    Track,
    Centre,
    Dot,
}

/// A node standing on the steering area that clips the track and its tick to it: the track
/// is 440 pt long, and near the area's edges or on a small window it would otherwise draw
/// over the pedals and the buttons. (The dot is not clipped: the finger keeps steering
/// wherever it slides.)
#[derive(Component)]
pub(crate) struct SteerClip;

/// Fill alpha of a control at rest and while held. Estimate: the road shows through at
/// rest, a held control stands out.
const IDLE_ALPHA: f32 = 0.25;
const PRESSED_ALPHA: f32 = 0.5;
/// Half the track's length [pt]: the finger travel for full lock (`STEER_FULL_PT`), so the
/// dot at a track's end is full lock.
const TRACK_HALF: f32 = crate::touch::STEER_FULL_PT;
/// Track height and centre tick size [pt]. Estimate, chosen by eye: a thin bar, a tick a
/// little taller.
const TRACK_H: f32 = 6.0;
const TICK_W: f32 = 2.0;
const TICK_H: f32 = 18.0;
/// Dot radius [pt]. Estimate: under a fingertip, so it shows beside the thumb (28 pt
/// across, some 5 mm at the 11-inch iPad's 132 points an inch).
const DOT_R: f32 = 14.0;

/// The colours of the steering marks. Estimate, chosen by eye: soft, the road showing
/// through; the track in the controls' dark blue with a faint edge.
const TRACK_FILL: Color = Color::srgba(0.05, 0.06, 0.10, 0.35);
const TRACK_EDGE: Color = Color::srgba(1.0, 1.0, 1.0, 0.2);
const TICK: Color = Color::srgba(1.0, 1.0, 1.0, 0.35);
const DOT: Color = Color::srgba(1.0, 1.0, 1.0, 0.45);

/// Where a steering mark goes, as (centre, half size) in screen points, from the finger's
/// touch-down point and where it is now.
fn steer_mark_rect(m: SteerMark, down: Vec2, at: Vec2) -> (Vec2, Vec2) {
    match m {
        SteerMark::Track => (down, Vec2::new(TRACK_HALF, TRACK_H / 2.0)),
        SteerMark::Centre => (down, Vec2::new(TICK_W / 2.0, TICK_H / 2.0)),
        SteerMark::Dot => {
            let x = at.x.clamp(down.x - TRACK_HALF, down.x + TRACK_HALF);
            (Vec2::new(x, down.y), Vec2::splat(DOT_R))
        }
    }
}
/// Above the HUD's own nodes (which keep the default 0) and the 3D view; egui (menu,
/// drawer, help) has its own camera, drawn after this one.
const OVERLAY_Z: i32 = 10;

/// A control's fill: the HUD panels' dark blue, so white labels read over sky and road.
fn fill(pressed: bool) -> Color {
    let a = if pressed { PRESSED_ALPHA } else { IDLE_ALPHA };
    Color::srgba(0.05, 0.06, 0.10, a)
}

/// A control's outline, brighter while held (estimate, chosen by eye).
fn edge(pressed: bool) -> Color {
    Color::srgba(1.0, 1.0, 1.0, if pressed { 0.9 } else { 0.45 })
}

/// The overlay's nodes, placed each frame by `draw_overlay` (the ROOF button's node is
/// always spawned, and shown only while the layout has it).
fn spawn_overlay(mut commands: Commands, mode: Res<TouchMode>) {
    use crate::touch::Button;
    let mut controls = vec![
        (Control::Throttle, "GAS"),
        (Control::Brake, "BRAKE"),
        (Control::ShiftUp, "UP"),
        (Control::ShiftDown, "DOWN"),
        (Control::Handbrake, "HANDBRAKE"),
    ];
    let roof = [(Button::Roof, Rect::default())];
    controls.extend(mode.layout.buttons.iter().chain(&roof).map(|(b, _)| {
        let label = match b {
            Button::Menu => "MENU",
            Button::Help => "HELP",
            Button::Camera => "CAM",
            Button::Reset => "RESET",
            Button::Pause => "PAUSE",
            Button::Roof => "ROOF",
        };
        (Control::Button(*b), label)
    }));
    for (c, label) in controls {
        let pedal = matches!(c, Control::Throttle | Control::Brake);
        // Label text [pt]. Estimates: the corner buttons' longest word ("PAUSE", "RESET")
        // fits their 56 pt square with room; the pedals' and shift buttons' a little larger,
        // readable at a glance on the wider controls ("HANDBRAKE" across its bar).
        let size = if matches!(c, Control::Button(_)) {
            13.0
        } else {
            17.0
        };
        commands
            .spawn((
                TouchUi(c),
                Node {
                    position_type: PositionType::Absolute,
                    justify_content: JustifyContent::Center,
                    align_items: if pedal {
                        AlignItems::FlexStart
                    } else {
                        AlignItems::Center
                    },
                    // Estimates, the look: the pedal's word 10 pt below its top edge (clear of
                    // the rounded corner), a 2 pt outline plainly visible on the road, 10 pt
                    // corners (round without eating into a 56 pt button).
                    padding: UiRect::top(px(if pedal { 10 } else { 0 })),
                    border: UiRect::all(px(2)),
                    border_radius: BorderRadius::all(px(10)),
                    overflow: Overflow::clip(),
                    ..default()
                },
                BackgroundColor(fill(false)),
                BorderColor::all(edge(false)),
                GlobalZIndex(OVERLAY_Z),
                Visibility::Hidden,
            ))
            .with_children(|p| {
                if pedal {
                    // Green for gas, red for brake, as the HUD's pedal bars; shade and
                    // alpha: estimates, by eye.
                    let colour = if c == Control::Throttle {
                        Color::srgba(0.25, 0.85, 0.35, 0.55)
                    } else {
                        Color::srgba(0.95, 0.30, 0.25, 0.55)
                    };
                    p.spawn((
                        PedalFill(c),
                        Node {
                            position_type: PositionType::Absolute,
                            left: px(0),
                            right: px(0),
                            bottom: px(0),
                            height: percent(0),
                            ..default()
                        },
                        BackgroundColor(colour),
                    ));
                }
                let mut text = p.spawn((
                    Text::new(label),
                    TextFont {
                        font_size: size.into(),
                        ..default()
                    },
                    TextColor(Color::WHITE),
                ));
                if c == Control::Button(Button::Roof) {
                    text.insert(OwnControlLabel);
                }
            });
    }
    let clip = commands
        .spawn((
            SteerClip,
            Node {
                position_type: PositionType::Absolute,
                overflow: Overflow::clip(),
                ..default()
            },
            GlobalZIndex(OVERLAY_Z),
        ))
        .id();
    for (m, colour) in [
        (SteerMark::Track, TRACK_FILL),
        (SteerMark::Centre, TICK),
        (SteerMark::Dot, DOT),
    ] {
        let mark = commands
            .spawn((
                m,
                Node {
                    position_type: PositionType::Absolute,
                    border: UiRect::all(px(if m == SteerMark::Track { 1 } else { 0 })),
                    border_radius: BorderRadius::MAX,
                    ..default()
                },
                BackgroundColor(colour),
                Visibility::Hidden,
            ))
            .id();
        if m == SteerMark::Track {
            commands.entity(mark).insert(BorderColor::all(TRACK_EDGE));
        }
        if m == SteerMark::Dot {
            commands.entity(mark).insert(GlobalZIndex(OVERLAY_Z));
        } else {
            commands.entity(clip).add_child(mark);
        }
    }
}

/// The ROOF button says what the driven car's own control is (ROOF, 4x4); unchanged on a
/// car without one (the button is hidden then).
pub fn label_own_control(
    sim: Option<Res<crate::SimRes>>,
    mut texts: Query<&mut Text, With<OwnControlLabel>>,
) {
    let Some(word) = sim.and_then(|s| crate::cars::own_control_label(s.0.cars[0].kind)) else {
        return;
    };
    for mut t in &mut texts {
        if t.0 != word {
            t.0 = word.to_string();
        }
    }
}

/// Assigns only on a change, so an overlay at rest does not lay the UI out again.
fn set<T: PartialEq>(slot: &mut T, v: T) {
    if *slot != v {
        *slot = v;
    }
}

fn shown(on: bool) -> Visibility {
    if on {
        Visibility::Inherited
    } else {
        Visibility::Hidden
    }
}

/// Places the overlay on the current layout and shows what is held. Positions are in
/// points divided by the HUD scale, which `UiScale` multiplies back. Everything hides
/// while the overlay is hidden; the driving controls also while paused or under the menu,
/// the corner buttons only under the menu (it covers the screen). Under the help picture
/// every control shows, for its labels to sit on. The ROOF button shows only while the
/// layout has it (a car with its own control).
#[allow(clippy::type_complexity)]
pub fn draw_overlay(
    mode: Res<TouchMode>,
    state: Res<TouchState>,
    frame: Res<TouchFrameRes>,
    flags: Res<UiFlags>,
    menu: Res<TouchMenu>,
    mut nodes: Query<(
        &TouchUi,
        &mut Node,
        &mut BackgroundColor,
        &mut BorderColor,
        &mut Visibility,
    )>,
    mut fills: Query<(&PedalFill, &mut Node), Without<TouchUi>>,
    mut marks: Query<
        (&SteerMark, &mut Node, &mut Visibility),
        (Without<TouchUi>, Without<PedalFill>),
    >,
    mut clip: Query<
        &mut Node,
        (
            With<SteerClip>,
            Without<TouchUi>,
            Without<PedalFill>,
            Without<SteerMark>,
        ),
    >,
) {
    let g = current_gate(&menu, &flags);
    // The help picture labels the controls where they are: they stay under it (touches
    // still do nothing, the gate is off).
    let help_picture = flags.help && !menu.open;
    let k = mode.scale;
    for (t, mut n, mut bg, mut border, mut v) in &mut nodes {
        let in_layout =
            t.0 != Control::Button(crate::touch::Button::Roof) || mode.layout.roof.is_some();
        let on = mode.visible && in_layout && (help_picture || crate::touch::allowed(t.0, g));
        set(&mut *v, shown(on));
        let r = mode.layout.rect(t.0);
        set(&mut n.left, px(r.min.x / k));
        set(&mut n.top, px(r.min.y / k));
        set(&mut n.width, px(r.width() / k));
        set(&mut n.height, px(r.height() / k));
        let held = state.0.held(t.0);
        set(&mut bg.0, fill(held));
        set(&mut *border, BorderColor::all(edge(held)));
    }
    for (p, mut n) in &mut fills {
        let travel = match p.0 {
            Control::Throttle => frame.0.throttle,
            _ => frame.0.brake,
        };
        set(&mut n.height, percent(100.0 * travel.unwrap_or(0.0) as f32));
    }
    let points = frame
        .0
        .steer_points
        .filter(|_| mode.visible && g == Gate::Drive);
    let st = mode.layout.steer;
    for mut n in &mut clip {
        set(&mut n.left, px(st.min.x / k));
        set(&mut n.top, px(st.min.y / k));
        set(&mut n.width, px(st.width() / k));
        set(&mut n.height, px(st.height() / k));
    }
    for (m, mut n, mut v) in &mut marks {
        set(&mut *v, shown(points.is_some()));
        if let Some((down, at)) = points {
            // (The track and its tick are placed inside the clip node, the dot on the
            // screen.)
            let (mut c, h) = steer_mark_rect(*m, down, at);
            if *m != SteerMark::Dot {
                c -= st.min;
            }
            set(&mut n.left, px((c.x - h.x) / k));
            set(&mut n.top, px((c.y - h.y) / k));
            set(&mut n.width, px(2.0 * h.x / k));
            set(&mut n.height, px(2.0 * h.y / k));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::touch::{Button, PEDAL_H};

    /// A headless app with the touch layer's input-side systems and its overlay (no
    /// window, no renderer).
    fn app() -> App {
        let mut app = App::new();
        app.add_plugins(MinimalPlugins)
            .add_message::<TouchInput>()
            .add_message::<WindowFocused>()
            .init_resource::<ButtonInput<KeyCode>>()
            .insert_resource(UiFlags {
                help: false,
                paused: false,
                autodrive: false,
                frozen: false,
                waiting: false,
            })
            .insert_resource(TouchMode {
                enabled: true,
                visible: false,
                insets: crate::touch::IPAD_LANDSCAPE_INSETS,
                layout: layout(START_SCREEN, crate::touch::IPAD_LANDSCAPE_INSETS, false),
                scale: 1.0,
            })
            .init_resource::<TouchFrameRes>()
            .init_resource::<TouchState>()
            .init_resource::<TouchMenu>()
            .add_systems(Startup, spawn_overlay)
            .add_systems(
                Update,
                (touch_visibility, track_touches, draw_overlay).chain(),
            );
        app.update();
        app
    }

    fn touch(app: &mut App, id: u64, phase: TouchPhase, at: Vec2) {
        app.world_mut().write_message(TouchInput {
            phase,
            position: at,
            window: Entity::PLACEHOLDER,
            force: None,
            id,
        });
    }

    fn visible(app: &mut App) -> bool {
        app.world().resource::<TouchMode>().visible
    }

    /// The overlay node of `c`: its node, fill colour and visibility.
    fn node_of(app: &mut App, c: Control) -> (Node, Color, Visibility) {
        let mut q = app
            .world_mut()
            .query::<(&TouchUi, &Node, &BackgroundColor, &Visibility)>();
        let (_, n, bg, v) = q
            .iter(app.world())
            .find(|(t, ..)| t.0 == c)
            .unwrap_or_else(|| panic!("no node for {c:?}"));
        (n.clone(), bg.0, *v)
    }

    fn all_controls(app: &App) -> Vec<Control> {
        let l = app.world().resource::<TouchMode>().layout;
        let mut all = vec![
            Control::Throttle,
            Control::Brake,
            Control::ShiftUp,
            Control::ShiftDown,
            Control::Handbrake,
        ];
        all.extend(l.all_buttons().map(|b| Control::Button(b.0)));
        all
    }

    /// The ROOF button: hidden while the layout has none (a car without its own control),
    /// shown with the corner buttons and on its rect while it has; a tap on it is the own
    /// control's one-frame tap, also while paused (its key is let through then too).
    #[test]
    fn roof_button_only_with_the_cars_own_control() {
        let mut app = app();
        touch(&mut app, 9, TouchPhase::Started, Vec2::new(1.0, 1.0));
        touch(&mut app, 9, TouchPhase::Ended, Vec2::new(1.0, 1.0));
        app.update();
        let roof = Control::Button(Button::Roof);
        assert_eq!(node_of(&mut app, roof).2, Visibility::Hidden);
        let with = layout(START_SCREEN, crate::touch::IPAD_LANDSCAPE_INSETS, true);
        app.world_mut().resource_mut::<TouchMode>().layout = with;
        app.update();
        let (n, _, v) = node_of(&mut app, roof);
        let r = with.roof.unwrap();
        assert_eq!(v, Visibility::Inherited);
        assert_eq!((n.left, n.top), (px(r.min.x), px(r.min.y)));
        app.world_mut().resource_mut::<UiFlags>().paused = true;
        touch(&mut app, 1, TouchPhase::Started, r.center());
        app.update();
        assert!(app.world().resource::<TouchFrameRes>().0.own_control);
        assert_ne!(node_of(&mut app, roof).2, Visibility::Hidden);
        app.update();
        assert!(
            !app.world().resource::<TouchFrameRes>().0.own_control,
            "once"
        );
        // The menu open: hidden, and a tap does nothing.
        app.world_mut().resource_mut::<TouchMenu>().open = true;
        touch(&mut app, 2, TouchPhase::Started, r.center());
        app.update();
        assert!(!app.world().resource::<TouchFrameRes>().0.own_control);
        assert_eq!(node_of(&mut app, roof).2, Visibility::Hidden);
    }

    /// The ROOF button says what it works: ROOF on the city car, 4x4 on the hatchback 4x4,
    /// following a change of car.
    #[test]
    fn the_roof_button_is_labelled_by_the_car() {
        use crate::cars::CarKind;
        let mut app = app();
        app.add_systems(Update, label_own_control);
        let mut sim = crate::sim::Sim::new();
        sim.set_car(0, CarKind::Piera);
        app.insert_resource(crate::SimRes(sim));
        app.update();
        let text = |app: &mut App| {
            let mut q = app
                .world_mut()
                .query_filtered::<&Text, With<OwnControlLabel>>();
            let v: Vec<String> = q.iter(app.world()).map(|t| t.0.clone()).collect();
            v
        };
        assert_eq!(text(&mut app), ["ROOF"]);
        app.world_mut()
            .resource_mut::<crate::SimRes>()
            .0
            .set_car(0, CarKind::Camoscio);
        app.update();
        assert_eq!(text(&mut app), ["4x4"]);
    }

    #[test]
    fn a_touch_shows_and_a_key_hides() {
        let mut app = app();
        assert!(!visible(&mut app));
        touch(&mut app, 1, TouchPhase::Started, Vec2::new(300.0, 500.0));
        app.update();
        assert!(visible(&mut app));
        // Moving and lifting the finger changes nothing.
        touch(&mut app, 1, TouchPhase::Ended, Vec2::new(300.0, 500.0));
        app.update();
        assert!(visible(&mut app));
        app.world_mut()
            .resource_mut::<ButtonInput<KeyCode>>()
            .press(KeyCode::ArrowUp);
        app.update();
        assert!(!visible(&mut app));
        // Held, the key is not pressed again: nothing changes until the next touch.
        app.update();
        assert!(!visible(&mut app));
    }

    #[test]
    fn a_resting_stick_does_not_hide_the_overlay_again() {
        let mut app = app();
        app.world_mut().resource_mut::<TouchMode>().visible = true;
        let mut pad = Gamepad::default();
        pad.analog_mut().set(GamepadAxis::LeftStickX, 0.3);
        app.world_mut().spawn(pad);
        // Pushed past the deadzone: hides.
        app.update();
        assert!(!visible(&mut app));
        // Held there, a touch shows the overlay and it stays.
        touch(&mut app, 1, TouchPhase::Started, Vec2::new(300.0, 500.0));
        app.update();
        assert!(visible(&mut app));
        for _ in 0..3 {
            app.update();
            assert!(visible(&mut app));
        }
        // Back to centre and out again: a new push hides.
        let mut q = app.world_mut().query::<&mut Gamepad>();
        q.single_mut(app.world_mut())
            .unwrap()
            .analog_mut()
            .set(GamepadAxis::LeftStickX, 0.0);
        app.update();
        assert!(visible(&mut app));
        let mut q = app.world_mut().query::<&mut Gamepad>();
        q.single_mut(app.world_mut())
            .unwrap()
            .analog_mut()
            .set(GamepadAxis::LeftStickX, -0.5);
        app.update();
        assert!(!visible(&mut app));
    }

    /// A touch that starts on the tuning page's QR card reaches no touch control under it
    /// (its moves and its end neither); with the card gone the same touch works.
    #[test]
    fn touch_on_the_qr_card_reaches_no_control() {
        let mut app = app();
        let l = app.world().resource::<TouchMode>().layout;
        app.world_mut().insert_resource(crate::control::ControlUi {
            card_rect: Some(Rect::from_center_size(
                l.throttle.center(),
                Vec2::splat(200.0),
            )),
            ..default()
        });
        touch(&mut app, 1, TouchPhase::Started, l.throttle.center());
        app.update();
        touch(
            &mut app,
            1,
            TouchPhase::Moved,
            l.throttle.center() + Vec2::new(0.0, 5.0),
        );
        app.update();
        assert_eq!(app.world().resource::<TouchFrameRes>().0.throttle, None);
        touch(&mut app, 1, TouchPhase::Ended, l.throttle.center());
        app.update();
        app.world_mut()
            .resource_mut::<crate::control::ControlUi>()
            .card_rect = None;
        touch(&mut app, 2, TouchPhase::Started, l.throttle.center());
        app.update();
        assert!(app.world().resource::<TouchFrameRes>().0.throttle.is_some());
    }

    #[test]
    fn focus_loss_lets_every_finger_go() {
        let mut app = app();
        let l = app.world().resource::<TouchMode>().layout;
        touch(&mut app, 1, TouchPhase::Started, l.throttle.center());
        touch(&mut app, 2, TouchPhase::Started, l.steer.center());
        app.update();
        assert!(app.world().resource::<TouchFrameRes>().0.throttle.is_some());
        // The app goes to the background: no `Ended` ever comes for those fingers.
        app.world_mut().write_message(WindowFocused {
            window: Entity::PLACEHOLDER,
            focused: false,
        });
        app.update();
        let f = app.world().resource::<TouchFrameRes>().0;
        assert_eq!((f.throttle, f.steer), (None, None), "{f:?}");
        assert!(!app
            .world()
            .resource::<TouchState>()
            .0
            .held(Control::Throttle));
    }

    #[test]
    fn overlay_sits_on_the_layout() {
        let mut app = app();
        touch(&mut app, 9, TouchPhase::Started, Vec2::new(1.0, 1.0));
        touch(&mut app, 9, TouchPhase::Ended, Vec2::new(1.0, 1.0));
        app.update();
        let l = app.world().resource::<TouchMode>().layout;
        for c in all_controls(&app) {
            let (n, _, v) = node_of(&mut app, c);
            let r = l.rect(c);
            assert_eq!(n.position_type, PositionType::Absolute);
            assert_eq!((n.left, n.top), (px(r.min.x), px(r.min.y)), "{c:?}");
            assert_eq!(
                (n.width, n.height),
                (px(r.width()), px(r.height())),
                "{c:?}"
            );
            assert_eq!(v, Visibility::Inherited, "{c:?}");
        }
        // With a HUD scale the nodes are laid out in scaled units (UiScale multiplies back).
        app.world_mut().resource_mut::<TouchMode>().scale = 2.0;
        app.update();
        let (n, ..) = node_of(&mut app, Control::Throttle);
        assert_eq!(n.left, px(l.throttle.min.x / 2.0));
        assert_eq!(n.width, px(l.throttle.width() / 2.0));
    }

    /// The HUD's root nodes as `hud.rs` spawns them on the PC (the places that matter).
    fn spawn_hud_roots(app: &mut App) {
        let pc = |r: HudRoot| match r {
            HudRoot::Dials => Node {
                left: px(16),
                bottom: px(16),
                ..default()
            },
            HudRoot::Centre => Node {
                left: percent(50),
                bottom: px(16),
                margin: UiRect::left(px(-120)),
                ..default()
            },
            HudRoot::Instruments => Node {
                right: px(16),
                bottom: px(16),
                ..default()
            },
            HudRoot::TopBar => Node {
                left: px(12),
                right: px(12),
                top: px(8),
                ..default()
            },
        };
        for r in [
            HudRoot::Dials,
            HudRoot::Centre,
            HudRoot::Instruments,
            HudRoot::TopBar,
        ] {
            app.world_mut().spawn((r, pc(r)));
        }
    }

    fn root(app: &mut App, r: HudRoot) -> Node {
        let mut q = app.world_mut().query::<(&HudRoot, &Node)>();
        q.iter(app.world())
            .find(|(k, _)| **k == r)
            .unwrap()
            .1
            .clone()
    }

    #[test]
    fn fit_hud_scales_and_places_the_hud() {
        let mut app = app();
        app.init_resource::<UiScale>()
            .add_systems(Update, fit_hud.before(draw_overlay));
        spawn_hud_roots(&mut app);
        touch(&mut app, 9, TouchPhase::Started, Vec2::new(1.0, 1.0));
        touch(&mut app, 9, TouchPhase::Ended, Vec2::new(1.0, 1.0));
        app.update();
        let mode = app.world().resource::<TouchMode>();
        let (l, i) = (mode.layout, mode.insets);
        let k = hud_scale(true, START_SCREEN.y);
        assert_eq!(mode.scale, k);
        assert_eq!(app.world().resource::<UiScale>().0, k);
        let p = hud_place(START_SCREEN, i, &l, k);
        let n = root(&mut app, HudRoot::Dials);
        assert_eq!(
            (n.left, n.bottom, n.right, n.top),
            (px(p.dials.0), px(p.dials.1), Val::Auto, Val::Auto)
        );
        let n = root(&mut app, HudRoot::Centre);
        assert_eq!(
            (n.left, n.bottom, n.margin.left),
            (px(p.centre_left), px(p.dials.1), px(0))
        );
        // The clock and inclinometer panel is hidden on the touch layer, left where the PC has it.
        let n = root(&mut app, HudRoot::Instruments);
        assert_eq!(n.display, Display::None);
        assert_eq!((n.right, n.bottom), (px(16), px(16)));
        let n = root(&mut app, HudRoot::TopBar);
        assert_eq!(
            (n.left, n.right, n.top, n.bottom),
            (px(p.top_bar.0), px(p.top_bar.1), px(p.top_bar.2), Val::Auto)
        );
        // The overlay is laid out in the same scaled units, in the same frame.
        let (n, ..) = node_of(&mut app, Control::Throttle);
        assert_eq!(n.left, px(l.throttle.min.x / k));
    }

    #[test]
    fn fit_hud_lifts_the_bottom_panels_over_the_replay_bar() {
        let mut app = app();
        app.init_resource::<UiScale>()
            .insert_resource(crate::replay::Rewind::default())
            .add_systems(Update, fit_hud.before(draw_overlay));
        spawn_hud_roots(&mut app);
        app.update();
        let mode = app.world().resource::<TouchMode>();
        let (l, i, k) = (mode.layout, mode.insets, mode.scale);
        let driving = hud_place(START_SCREEN, i, &l, k);
        let (replay, _) = crate::touch::hud_place_replay(START_SCREEN, i, &l, k);
        assert!(replay.dials.1 > driving.dials.1);
        assert_eq!(root(&mut app, HudRoot::Dials).bottom, px(driving.dials.1));
        app.world_mut()
            .resource_mut::<crate::replay::Rewind>()
            .active = true;
        app.update();
        assert_eq!(root(&mut app, HudRoot::Dials).bottom, px(replay.dials.1));
        assert_eq!(root(&mut app, HudRoot::Centre).bottom, px(replay.dials.1));
        // The top bar stays.
        assert_eq!(root(&mut app, HudRoot::TopBar).top, px(driving.top_bar.2));
        // Back to driving: back down.
        app.world_mut()
            .resource_mut::<crate::replay::Rewind>()
            .active = false;
        app.update();
        assert_eq!(root(&mut app, HudRoot::Dials).bottom, px(driving.dials.1));
        // Paused by the menu alone (no replay asked for): the dials stay down.
        let mut flags = UiFlags {
            help: false,
            paused: false,
            autodrive: false,
            frozen: false,
            waiting: false,
        };
        let mut menu = crate::touch_menu::TouchMenu::default();
        menu.open(&mut flags);
        app.insert_resource(menu);
        app.world_mut()
            .resource_mut::<crate::replay::Rewind>()
            .active = true;
        app.update();
        assert_eq!(root(&mut app, HudRoot::Dials).bottom, px(driving.dials.1));
    }

    #[test]
    fn gg_panel_hidden_on_the_touch_layer() {
        let mut app = app();
        app.init_resource::<UiScale>()
            .add_systems(Update, fit_hud.before(draw_overlay));
        spawn_hud_roots(&mut app);
        assert_eq!(root(&mut app, HudRoot::Instruments).display, Display::Flex);
        app.update();
        assert_eq!(root(&mut app, HudRoot::Instruments).display, Display::None);
        // The other panels still show.
        for r in [HudRoot::Dials, HudRoot::Centre, HudRoot::TopBar] {
            assert_eq!(root(&mut app, r).display, Display::Flex, "{r:?}");
        }
    }

    #[test]
    fn the_pc_hud_is_left_alone() {
        let mut app = App::new();
        app.add_plugins(MinimalPlugins)
            .init_resource::<UiScale>()
            .add_plugins(TouchPlugin { forced: false });
        spawn_hud_roots(&mut app);
        let before: Vec<Node> = [
            HudRoot::Dials,
            HudRoot::Centre,
            HudRoot::Instruments,
            HudRoot::TopBar,
        ]
        .into_iter()
        .map(|r| root(&mut app, r))
        .collect();
        for _ in 0..3 {
            app.update();
        }
        assert!(!app.world().resource::<TouchMode>().enabled);
        assert_eq!(app.world().resource::<TouchMode>().scale, 1.0);
        assert_eq!(app.world().resource::<UiScale>().0, 1.0);
        for (r, b) in [
            HudRoot::Dials,
            HudRoot::Centre,
            HudRoot::Instruments,
            HudRoot::TopBar,
        ]
        .into_iter()
        .zip(before)
        {
            assert_eq!(root(&mut app, r), b, "{r:?}");
        }
        // The clock and inclinometer panel shows on the PC.
        assert_eq!(root(&mut app, HudRoot::Instruments).display, Display::Flex);
    }

    #[test]
    fn pressed_pedal_fills_to_its_travel() {
        let mut app = app();
        let l = app.world().resource::<TouchMode>().layout;
        let idle = node_of(&mut app, Control::Throttle).1;
        // A quarter of the way down from the top: three quarters of the travel.
        let at = Vec2::new(l.throttle.center().x, l.throttle.min.y + 0.25 * PEDAL_H);
        touch(&mut app, 1, TouchPhase::Started, at);
        app.update();
        let pressed = node_of(&mut app, Control::Throttle).1;
        assert_eq!(idle.alpha(), IDLE_ALPHA);
        assert_eq!(pressed.alpha(), PRESSED_ALPHA);
        assert_eq!(node_of(&mut app, Control::Brake).1.alpha(), IDLE_ALPHA);
        let mut q = app.world_mut().query::<(&PedalFill, &Node)>();
        let fills: Vec<(Control, Val)> =
            q.iter(app.world()).map(|(p, n)| (p.0, n.height)).collect();
        assert!(
            fills.contains(&(Control::Throttle, percent(75.0))),
            "{fills:?}"
        );
        assert!(fills.contains(&(Control::Brake, percent(0.0))), "{fills:?}");
        // Lifted: back to idle and empty.
        touch(&mut app, 1, TouchPhase::Ended, at);
        app.update();
        assert_eq!(node_of(&mut app, Control::Throttle).1.alpha(), IDLE_ALPHA);
    }

    #[test]
    fn steering_marks_follow_the_finger() {
        let mut app = app();
        let mark = |app: &mut App, m: SteerMark| {
            let mut q = app.world_mut().query::<(&SteerMark, &Node, &Visibility)>();
            let (_, n, v) = q.iter(app.world()).find(|(k, ..)| **k == m).unwrap();
            (n.clone(), *v)
        };
        app.update();
        assert_eq!(mark(&mut app, SteerMark::Track).1, Visibility::Hidden);
        touch(&mut app, 1, TouchPhase::Started, Vec2::new(300.0, 500.0));
        touch(&mut app, 1, TouchPhase::Moved, Vec2::new(340.0, 510.0));
        app.update();
        let (track, tv) = mark(&mut app, SteerMark::Track);
        let (tick, cv) = mark(&mut app, SteerMark::Centre);
        let (dot, dv) = mark(&mut app, SteerMark::Dot);
        assert_eq!(
            (tv, cv, dv),
            (
                Visibility::Inherited,
                Visibility::Inherited,
                Visibility::Inherited
            )
        );
        // The track and the tick centred on the touch-down point (inside the steering
        // area's clip node, which stands on the steering area); the dot at the finger's
        // sideways position on the track's height, not following the finger up or down.
        let st = app.world().resource::<TouchMode>().layout.steer;
        assert_eq!(track.left, px(300.0 - st.min.x - TRACK_HALF));
        assert_eq!(track.top, px(500.0 - st.min.y - TRACK_H / 2.0));
        assert_eq!(track.width, px(2.0 * TRACK_HALF));
        assert_eq!(track.height, px(TRACK_H));
        assert_eq!(tick.left, px(300.0 - st.min.x - TICK_W / 2.0));
        assert_eq!(tick.top, px(500.0 - st.min.y - TICK_H / 2.0));
        assert_eq!(dot.left, px(340.0 - DOT_R));
        assert_eq!(dot.top, px(500.0 - DOT_R));
        // Past full lock the dot stays at the track's end.
        touch(
            &mut app,
            1,
            TouchPhase::Moved,
            Vec2::new(300.0 - 2.0 * TRACK_HALF, 480.0),
        );
        app.update();
        let (dot, _) = mark(&mut app, SteerMark::Dot);
        assert_eq!(dot.left, px(300.0 - TRACK_HALF - DOT_R));
        assert_eq!(dot.top, px(500.0 - DOT_R));
        // And at the other end the same way.
        touch(
            &mut app,
            1,
            TouchPhase::Moved,
            Vec2::new(300.0 + 2.0 * TRACK_HALF, 520.0),
        );
        app.update();
        let (dot, _) = mark(&mut app, SteerMark::Dot);
        assert_eq!(dot.left, px(300.0 + TRACK_HALF - DOT_R));
        assert_eq!(dot.top, px(500.0 - DOT_R));
        touch(&mut app, 1, TouchPhase::Ended, Vec2::new(340.0, 510.0));
        app.update();
        assert_eq!(mark(&mut app, SteerMark::Dot).1, Visibility::Hidden);
    }

    /// The track (full lock either way, 440 pt long) and its tick are clipped to the
    /// steering area, so near the area's edges and on small windows they do not draw over
    /// the pedals or the buttons; the travel stays `STEER_FULL_PT`.
    #[test]
    fn steering_track_is_clipped_to_the_steering_area() {
        let mut app = app();
        let clip = |app: &mut App| {
            let mut q = app
                .world_mut()
                .query_filtered::<(Entity, &Node), With<SteerClip>>();
            let v: Vec<(Entity, Node)> = q.iter(app.world()).map(|(e, n)| (e, n.clone())).collect();
            assert_eq!(v.len(), 1);
            v[0].clone()
        };
        app.update();
        for screen in [
            START_SCREEN,
            Vec2::new(868.0, 632.0),
            Vec2::new(792.0, 467.0),
        ] {
            let l = layout(screen, crate::touch::IPAD_LANDSCAPE_INSETS, false);
            app.world_mut().resource_mut::<TouchMode>().layout = l;
            app.update();
            let (e, n) = clip(&mut app);
            assert_eq!(n.overflow, Overflow::clip(), "{screen}");
            assert_eq!(
                (n.left, n.top, n.width, n.height),
                (
                    px(l.steer.min.x),
                    px(l.steer.min.y),
                    px(l.steer.width()),
                    px(l.steer.height())
                ),
                "{screen}"
            );
            let mut q = app.world_mut().query::<(&SteerMark, &ChildOf)>();
            for m in [SteerMark::Track, SteerMark::Centre] {
                let parent = q
                    .iter(app.world())
                    .find(|(k, _)| **k == m)
                    .map(|(_, p)| p.parent());
                assert_eq!(parent, Some(e), "{m:?} is inside the clip node");
            }
        }
        assert_eq!(TRACK_HALF, crate::touch::STEER_FULL_PT, "travel kept");
    }

    /// The menu open: a held pedal lets go and stays let go after the menu closes until
    /// the finger lifts; every control hides.
    #[test]
    fn the_menu_stops_touch_driving() {
        let mut app = app();
        let l = app.world().resource::<TouchMode>().layout;
        touch(&mut app, 1, TouchPhase::Started, l.throttle.center());
        app.update();
        assert!(app.world().resource::<TouchFrameRes>().0.throttle.is_some());
        app.world_mut()
            .resource_scope(|w, mut m: Mut<TouchMenu>| m.open(&mut w.resource_mut::<UiFlags>()));
        app.update();
        assert_eq!(app.world().resource::<TouchFrameRes>().0.throttle, None);
        for c in all_controls(&app) {
            assert_eq!(node_of(&mut app, c).2, Visibility::Hidden, "{c:?}");
        }
        app.world_mut()
            .resource_scope(|w, mut m: Mut<TouchMenu>| m.close(&mut w.resource_mut::<UiFlags>()));
        touch(&mut app, 1, TouchPhase::Moved, l.throttle.center());
        app.update();
        assert_eq!(app.world().resource::<TouchFrameRes>().0.throttle, None);
        assert!(!app.world().resource::<UiFlags>().paused);
    }

    #[test]
    fn gates_hide_what_cannot_be_used() {
        let mut app = app();
        touch(&mut app, 9, TouchPhase::Started, Vec2::new(1.0, 1.0));
        touch(&mut app, 9, TouchPhase::Ended, Vec2::new(1.0, 1.0));
        app.update();
        let shown = |app: &mut App, c: Control| node_of(app, c).2 != Visibility::Hidden;
        // Paused: only the corner buttons.
        app.world_mut().resource_mut::<UiFlags>().paused = true;
        app.update();
        assert!(!shown(&mut app, Control::Throttle));
        assert!(!shown(&mut app, Control::Handbrake));
        assert!(!shown(&mut app, Control::ShiftUp));
        assert!(shown(&mut app, Control::Button(Button::Pause)));
        // RESET does nothing while paused: hidden.
        assert!(!shown(&mut app, Control::Button(Button::Reset)));
        // Help open: every control, under the help's labels (they name what is there).
        app.world_mut().resource_mut::<UiFlags>().help = true;
        app.update();
        for c in all_controls(&app) {
            assert!(shown(&mut app, c), "{c:?}");
        }
        // The menu open: nothing (the menu covers the screen).
        app.world_mut().resource_mut::<UiFlags>().help = false;
        app.world_mut().resource_mut::<TouchMenu>().open = true;
        app.update();
        for c in all_controls(&app) {
            assert!(!shown(&mut app, c), "{c:?}");
        }
        app.world_mut().resource_mut::<TouchMenu>().open = false;
        // Driving again, but hidden by a key press: nothing.
        {
            let mut f = app.world_mut().resource_mut::<UiFlags>();
            f.help = false;
            f.paused = false;
        }
        app.world_mut()
            .resource_mut::<ButtonInput<KeyCode>>()
            .press(KeyCode::KeyW);
        app.update();
        for c in all_controls(&app) {
            assert!(!shown(&mut app, c), "{c:?}");
        }
    }
}

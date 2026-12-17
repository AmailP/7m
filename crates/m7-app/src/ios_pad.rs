//! Controllers on iOS, through Apple's GameController framework (gilrs has no iOS
//! backend). Each frame the poller reads every connected controller's extended gamepad
//! profile into a `PadState` and writes what changed as Bevy's raw gamepad messages, the
//! way `bevy_gilrs` writes them (`gilrs_system.rs`), so Bevy's gamepad processing, the
//! wheel tracking and `gather_input` take an iOS controller as they take any other pad.
//!
//! The pure part (the button and axis order, `PadState`, `changes`) is built and tested
//! on every platform's tests; the poller only on iOS.

use bevy::input::gamepad::{GamepadAxis, GamepadButton};

/// The buttons a controller reports, in `PadState::buttons` order: the Xbox layout
/// `gather_input` reads (GameController's A, B, X, Y are South, East, West, North; the
/// shoulders are LeftTrigger / RightTrigger, the analogue triggers LeftTrigger2 /
/// RightTrigger2; Options is Select, Menu is Start, Home is Mode).
pub const BUTTONS: [GamepadButton; 17] = [
    GamepadButton::South,
    GamepadButton::East,
    GamepadButton::West,
    GamepadButton::North,
    GamepadButton::LeftTrigger,
    GamepadButton::RightTrigger,
    GamepadButton::LeftTrigger2,
    GamepadButton::RightTrigger2,
    GamepadButton::Select,
    GamepadButton::Start,
    GamepadButton::Mode,
    GamepadButton::LeftThumb,
    GamepadButton::RightThumb,
    GamepadButton::DPadUp,
    GamepadButton::DPadDown,
    GamepadButton::DPadLeft,
    GamepadButton::DPadRight,
];

/// The stick axes, in `PadState::axes` order (y positive up, in GameController as in Bevy).
pub const AXES: [GamepadAxis; 4] = [
    GamepadAxis::LeftStickX,
    GamepadAxis::LeftStickY,
    GamepadAxis::RightStickX,
    GamepadAxis::RightStickY,
];

/// One controller's inputs at one moment: buttons 0..1 (the triggers analogue, the rest 0
/// or 1 as GameController reports them), axes −1..1.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct PadState {
    pub buttons: [f32; 17],
    pub axes: [f32; 4],
}

/// A change between two states, as Bevy's raw gamepad messages carry it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum PadChange {
    Button(GamepadButton, f32),
    Axis(GamepadAxis, f32),
}

/// What changed from `prev` to `now`: the buttons in `BUTTONS` order, then the axes in
/// `AXES` order. Exact comparison: Bevy's own button and axis settings filter small
/// changes, as they do for gilrs' events.
pub fn changes(prev: &PadState, now: &PadState) -> Vec<PadChange> {
    let buttons = BUTTONS
        .iter()
        .zip(prev.buttons.iter().zip(&now.buttons))
        .filter(|(_, (p, n))| p != n)
        .map(|(b, (_, n))| PadChange::Button(*b, *n));
    let axes = AXES
        .iter()
        .zip(prev.axes.iter().zip(&now.axes))
        .filter(|(_, (p, n))| p != n)
        .map(|(a, (_, n))| PadChange::Axis(*a, *n));
    buttons.chain(axes).collect()
}

#[cfg(target_os = "ios")]
pub use poller::IosPadPlugin;

#[cfg(target_os = "ios")]
mod poller {
    use super::{changes, PadChange, PadState};
    use bevy::input::gamepad::{
        GamepadConnection, GamepadConnectionEvent, RawGamepadAxisChangedEvent,
        RawGamepadButtonChangedEvent, RawGamepadEvent,
    };
    use bevy::prelude::*;
    use objc2::rc::Retained;
    use objc2_game_controller::{
        GCController, GCControllerButtonInput, GCDevice, GCExtendedGamepad,
    };

    /// Polls the controllers before Bevy's input systems, as `bevy_gilrs` does.
    pub struct IosPadPlugin;

    impl Plugin for IosPadPlugin {
        fn build(&self, app: &mut App) {
            app.insert_non_send(IosPads::default()).add_systems(
                PreUpdate,
                poll_controllers.before(bevy::input::InputSystems),
            );
        }
    }

    /// A controller seen before: its entity and the state last written.
    struct Known {
        /// Held, so its address stays its own while it is tracked.
        ctl: Retained<GCController>,
        entity: Entity,
        state: PadState,
    }

    /// The controllers being tracked. Not `Send` (GameController objects): a non-send
    /// resource, so the poller runs on the main thread, where GameController delivers its
    /// updates by default.
    #[derive(Default)]
    pub struct IosPads(Vec<Known>);

    /// The extended gamepad's inputs in `BUTTONS` / `AXES` order. Buttons GameController
    /// may not have on a controller (Options, Home, the stick clicks) read as released.
    fn read(pad: &GCExtendedGamepad) -> PadState {
        // SAFETY: plain property getters on a live profile object, on the main thread.
        unsafe {
            let v = |b: Retained<GCControllerButtonInput>| b.value();
            let opt = |b: Option<Retained<GCControllerButtonInput>>| b.map_or(0.0, |b| b.value());
            let dpad = pad.dpad();
            let (ls, rs) = (pad.leftThumbstick(), pad.rightThumbstick());
            PadState {
                buttons: [
                    v(pad.buttonA()),
                    v(pad.buttonB()),
                    v(pad.buttonX()),
                    v(pad.buttonY()),
                    v(pad.leftShoulder()),
                    v(pad.rightShoulder()),
                    v(pad.leftTrigger()),
                    v(pad.rightTrigger()),
                    opt(pad.buttonOptions()),
                    v(pad.buttonMenu()),
                    // (Home: read like the rest, but the system answers it and the game
                    // gives Mode no role.)
                    opt(pad.buttonHome()),
                    opt(pad.leftThumbstickButton()),
                    opt(pad.rightThumbstickButton()),
                    v(dpad.up()),
                    v(dpad.down()),
                    v(dpad.left()),
                    v(dpad.right()),
                ],
                axes: [
                    ls.xAxis().value(),
                    ls.yAxis().value(),
                    rs.xAxis().value(),
                    rs.yAxis().value(),
                ],
            }
        }
    }

    /// Each frame: controllers that came are connected (a new entity, named by the vendor),
    /// controllers that went are disconnected, and every other one's changes since the last
    /// frame are written as raw button and axis messages, to both the combined stream
    /// Bevy's gamepad processing reads and the per-kind streams the wheel tracking reads.
    /// Only controllers with the extended gamepad profile count (the layout the game reads).
    pub fn poll_controllers(
        mut pads: NonSendMut<IosPads>,
        mut commands: Commands,
        mut raw: MessageWriter<RawGamepadEvent>,
        mut conn: MessageWriter<GamepadConnectionEvent>,
        mut buttons: MessageWriter<RawGamepadButtonChangedEvent>,
        mut axes: MessageWriter<RawGamepadAxisChangedEvent>,
    ) {
        // (A pool round the frame's GameController calls: the autoreleased objects they
        // return are let go each frame, whatever pool the run loop has round this system.)
        objc2::rc::autoreleasepool(|_| {
            // SAFETY: a class property getter, on the main thread.
            let now: Vec<(Retained<GCController>, Retained<GCExtendedGamepad>)> =
                unsafe { GCController::controllers() }
                    .to_vec()
                    .into_iter()
                    .filter_map(|c| {
                        let pad = unsafe { c.extendedGamepad() }?;
                        Some((c, pad))
                    })
                    .collect();
            let same = |a: &GCController, b: &GCController| std::ptr::eq(a, b);

            pads.0.retain(|k| {
                let here = now.iter().any(|(c, _)| same(c, &k.ctl));
                if !here {
                    let e = GamepadConnectionEvent::new(k.entity, GamepadConnection::Disconnected);
                    raw.write(e.clone().into());
                    conn.write(e);
                }
                here
            });

            for (c, pad) in &now {
                let Some(k) = pads.0.iter_mut().find(|k| same(c, &k.ctl)) else {
                    // New: Bevy gives the entity its `Gamepad` when it handles the connection;
                    // the inputs follow from the next frame on (from a released state). A
                    // controller that reconnects comes as a new one with a new entity: the
                    // old entity was disconnected and holds nothing the game needs.
                    let name = unsafe { c.vendorName() }
                        .map(|n| n.to_string())
                        .unwrap_or_else(|| "controller".to_string());
                    let entity = commands.spawn_empty().id();
                    let e = GamepadConnectionEvent::new(
                        entity,
                        GamepadConnection::Connected {
                            name,
                            vendor_id: None,
                            product_id: None,
                        },
                    );
                    raw.write(e.clone().into());
                    conn.write(e);
                    pads.0.push(Known {
                        ctl: c.clone(),
                        entity,
                        state: PadState::default(),
                    });
                    continue;
                };
                let state = read(pad);
                for ch in changes(&k.state, &state) {
                    match ch {
                        PadChange::Button(b, v) => {
                            let m = RawGamepadButtonChangedEvent::new(k.entity, b, v);
                            raw.write(m.into());
                            buttons.write(m);
                        }
                        PadChange::Axis(a, v) => {
                            let m = RawGamepadAxisChangedEvent::new(k.entity, a, v);
                            raw.write(m.into());
                            axes.write(m);
                        }
                    }
                }
                k.state = state;
            }
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn no_change_no_events() {
        let mut s = PadState::default();
        s.buttons[3] = 1.0;
        s.axes[2] = 0.25;
        assert!(changes(&s, &s).is_empty());
    }

    #[test]
    fn button_and_axis_changes() {
        let prev = PadState::default();
        let mut now = prev;
        now.buttons[0] = 1.0;
        now.axes[0] = -0.5;
        assert_eq!(
            changes(&prev, &now),
            [
                PadChange::Button(GamepadButton::South, 1.0),
                PadChange::Axis(GamepadAxis::LeftStickX, -0.5),
            ]
        );
        // And back: the release is a change too.
        assert_eq!(
            changes(&now, &prev),
            [
                PadChange::Button(GamepadButton::South, 0.0),
                PadChange::Axis(GamepadAxis::LeftStickX, 0.0),
            ]
        );
    }

    #[test]
    fn trigger_reports_analog_value() {
        let prev = PadState::default();
        let mut now = prev;
        let i = BUTTONS
            .iter()
            .position(|b| *b == GamepadButton::RightTrigger2)
            .unwrap();
        now.buttons[i] = 0.37;
        assert_eq!(
            changes(&prev, &now),
            [PadChange::Button(GamepadButton::RightTrigger2, 0.37)]
        );
    }

    /// The mapping names each button and axis once.
    #[test]
    fn buttons_and_axes_are_distinct() {
        for (i, a) in BUTTONS.iter().enumerate() {
            assert!(!BUTTONS[i + 1..].contains(a), "{a:?} twice");
        }
        for (i, a) in AXES.iter().enumerate() {
            assert!(!AXES[i + 1..].contains(a), "{a:?} twice");
        }
    }
}

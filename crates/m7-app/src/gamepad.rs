//! The gamepad: what its sticks, triggers and buttons are in each part of the game (`PAD_MAP`, `MAP_PAD`,
//! `PAD_GLOBE`), and what it gives the car in a frame (`Given::read`), which `input::gather_input` puts
//! beside the keyboard's (`controls::driver`), a finger's (`touch`) and a wheel's (`wheel`). How it steers
//! and brakes is its law, `controls::shaping::gamepad`; its page in the drawer is `gamepad_page`.

use crate::controls::function::{FunctionSet, Kind};
use crate::controls::shaping::gamepad::ControllerSettings;
use crate::controls::Function;
use bevy::prelude::{Gamepad, GamepadAxis, GamepadButton};

fn deadzone(v: f32, dz: f32) -> f32 {
    if v.abs() < dz {
        0.0
    } else {
        (v - dz * v.signum()) / (1.0 - dz)
    }
}

/// An input of a plain gamepad, as its built-in map uses it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) enum PadIn {
    /// A stick's axis as a position.
    Stick(GamepadAxis),
    /// A trigger's travel as a position.
    Trigger(GamepadButton),
    Button(GamepadButton),
    /// A push of a stick past 60 % as one press (re-armed under 30 %): up or right when
    /// `true`, down or left otherwise.
    Push(GamepadAxis, bool),
}

impl PadIn {
    /// The raw input it reads, as the Controller tab's raw list names it.
    pub(crate) fn source(self) -> crate::wheel::Source {
        match self {
            PadIn::Stick(a) | PadIn::Push(a, _) => crate::wheel::Source::Axis(a),
            PadIn::Trigger(b) | PadIn::Button(b) => crate::wheel::Source::Button(b),
        }
    }

    /// Its name on the screen.
    pub(crate) fn label(self) -> String {
        match self {
            PadIn::Push(_, up) => {
                let across = matches!(
                    self,
                    PadIn::Push(GamepadAxis::LeftStickX | GamepadAxis::RightStickX, _)
                );
                let way = match (across, up) {
                    (true, true) => "right",
                    (true, false) => "left",
                    (false, true) => "up",
                    (false, false) => "down",
                };
                format!("{} {way}", self.source().label())
            }
            _ => self.source().label(),
        }
    }

    /// Whether a raw value of its input has it on (a position: moved off its rest).
    pub(crate) fn on(self, v: f32) -> bool {
        match self {
            PadIn::Push(_, up) => v.abs() > 0.6 && (v > 0.0) == up,
            PadIn::Button(_) => v > 0.5,
            PadIn::Stick(_) | PadIn::Trigger(_) => v.abs() > 0.02,
        }
    }

    /// How far it is moved, 0..1, for a function that is held: a button whole, a stick's push
    /// and a trigger by their travel past the rest.
    pub(crate) fn travel(self, pad: &Gamepad) -> f64 {
        // (Over the steering's start, 5 % as the game has it: here a drift would turn the earth for
        // as long as the globe is open. A choice.)
        let past = |v: Option<f32>| deadzone(v.unwrap_or(0.0), 0.12) as f64;
        match self {
            PadIn::Stick(a) => past(pad.get(a)).abs(),
            PadIn::Push(a, up) => (past(pad.get(a)) * if up { 1.0 } else { -1.0 }).max(0.0),
            PadIn::Trigger(b) => past(pad.get(b)),
            PadIn::Button(b) => pad.pressed(b) as i32 as f64,
        }
    }

    /// Whether it is a button that went down in this frame.
    pub(crate) fn pressed(self, pad: &Gamepad) -> bool {
        matches!(self, PadIn::Button(b) if pad.just_pressed(b))
    }

    /// Let go: a stick near its middle (a worn one's rest is some way off it), a trigger near its
    /// top (choices).
    pub(crate) fn at_rest(self, pad: &Gamepad) -> bool {
        match self {
            PadIn::Stick(a) => pad.get(a).unwrap_or(0.0).abs() < 0.25,
            PadIn::Push(a, _) => pad.get(a).unwrap_or(0.0).abs() < 0.3,
            PadIn::Trigger(b) => pad.get(b).unwrap_or(0.0) < 0.1,
            PadIn::Button(b) => !pad.pressed(b),
        }
    }

    /// How far it is pressed or pushed (0..1; a stick's position -1..1), 8 % of a stick's
    /// travel ignored at rest: what flies the course map. (An assumed figure, over the steering's start.)
    pub(crate) fn amount(self, pad: &Gamepad) -> f64 {
        let axis = |a: GamepadAxis| f64::from(deadzone(pad.get(a).unwrap_or(0.0), 0.08));
        match self {
            PadIn::Button(b) => f64::from(u8::from(pad.pressed(b))),
            PadIn::Trigger(b) => f64::from(pad.get(b).unwrap_or(0.0)).clamp(0.0, 1.0),
            PadIn::Stick(a) => axis(a),
            PadIn::Push(a, up) => (if up { axis(a) } else { -axis(a) }).max(0.0),
        }
    }
}

/// What a plain gamepad gives, the whole of its built-in map (Xbox layout: A is South, B
/// East, X West, Y North): `gather_input` drives by it and the Controller tab lists it.
pub(crate) const PAD_MAP: [(PadIn, Function); 19] = [
    (PadIn::Stick(GamepadAxis::LeftStickX), Function::Steer),
    (
        PadIn::Trigger(GamepadButton::RightTrigger2),
        Function::Throttle,
    ),
    (PadIn::Trigger(GamepadButton::LeftTrigger2), Function::Brake),
    (PadIn::Button(GamepadButton::East), Function::ShiftUp),
    (
        PadIn::Button(GamepadButton::RightTrigger),
        Function::ShiftUp,
    ),
    (PadIn::Button(GamepadButton::South), Function::ShiftDown),
    (
        PadIn::Button(GamepadButton::LeftTrigger),
        Function::ShiftDown,
    ),
    (PadIn::Button(GamepadButton::West), Function::Handbrake),
    (PadIn::Button(GamepadButton::North), Function::Camera),
    (PadIn::Button(GamepadButton::Select), Function::Reset),
    (PadIn::Button(GamepadButton::Start), Function::Help),
    (PadIn::Button(GamepadButton::RightThumb), Function::Neutral),
    // Start the timed run (stopped in a start box).
    (PadIn::Button(GamepadButton::DPadDown), Function::StartRun),
    // Restart the timed run (circuit, yard, a race).
    (PadIn::Button(GamepadButton::DPadUp), Function::RestartRun),
    // The car's own control (the roof, the 4x4 lever), as X.
    (PadIn::Button(GamepadButton::DPadLeft), Function::CarControl),
    // The minimap near / wide / off.
    (PadIn::Button(GamepadButton::DPadRight), Function::Minimap),
    // Right stick up / down: one shift per push.
    (
        PadIn::Push(GamepadAxis::RightStickY, true),
        Function::ShiftUp,
    ),
    (
        PadIn::Push(GamepadAxis::RightStickY, false),
        Function::ShiftDown,
    ),
    // The course map, in a start box before the start (`course_run::before_the_start`).
    (PadIn::Button(GamepadButton::LeftThumb), Function::CourseMap),
];

/// What the same gamepad gives while the course map is open, which reads it itself
/// (`course_map`); a stick's push there is as far as it goes (`PadIn::amount`). B leaves by
/// `esc`'s one rule.
pub(crate) const MAP_PAD: [(PadIn, Function); 19] = [
    (
        PadIn::Push(GamepadAxis::LeftStickY, true),
        Function::MapForward,
    ),
    (
        PadIn::Push(GamepadAxis::LeftStickY, false),
        Function::MapBack,
    ),
    (
        PadIn::Push(GamepadAxis::LeftStickX, false),
        Function::MapLeft,
    ),
    (
        PadIn::Push(GamepadAxis::LeftStickX, true),
        Function::MapRight,
    ),
    (
        PadIn::Trigger(GamepadButton::RightTrigger2),
        Function::MapUp,
    ),
    (
        PadIn::Trigger(GamepadButton::LeftTrigger2),
        Function::MapDown,
    ),
    (
        PadIn::Push(GamepadAxis::RightStickX, false),
        Function::MapTurnLeft,
    ),
    (
        PadIn::Push(GamepadAxis::RightStickX, true),
        Function::MapTurnRight,
    ),
    (
        PadIn::Push(GamepadAxis::RightStickY, true),
        Function::MapPitchUp,
    ),
    (
        PadIn::Push(GamepadAxis::RightStickY, false),
        Function::MapPitchDown,
    ),
    (
        PadIn::Button(GamepadButton::LeftTrigger),
        Function::MapRollLeft,
    ),
    (
        PadIn::Button(GamepadButton::RightTrigger),
        Function::MapRollRight,
    ),
    (PadIn::Button(GamepadButton::RightThumb), Function::MapLevel),
    (
        PadIn::Button(GamepadButton::DPadLeft),
        Function::MapPrevLine,
    ),
    (
        PadIn::Button(GamepadButton::DPadRight),
        Function::MapNextLine,
    ),
    (PadIn::Button(GamepadButton::DPadUp), Function::MapFirst),
    (PadIn::Button(GamepadButton::DPadDown), Function::MapLast),
    (PadIn::Button(GamepadButton::South), Function::MapNote),
    (PadIn::Button(GamepadButton::East), Function::Back),
];

/// The same gamepad on the globe, where none of the rows above acts (`globe::Hands`).
pub(crate) const PAD_GLOBE: [(PadIn, Function); 12] = [
    (
        PadIn::Push(GamepadAxis::LeftStickX, false),
        Function::GlobePanWest,
    ),
    (
        PadIn::Push(GamepadAxis::LeftStickX, true),
        Function::GlobePanEast,
    ),
    (
        PadIn::Push(GamepadAxis::LeftStickY, true),
        Function::GlobePanNorth,
    ),
    (
        PadIn::Push(GamepadAxis::LeftStickY, false),
        Function::GlobePanSouth,
    ),
    (
        PadIn::Button(GamepadButton::DPadLeft),
        Function::GlobePanWest,
    ),
    (
        PadIn::Button(GamepadButton::DPadRight),
        Function::GlobePanEast,
    ),
    (
        PadIn::Button(GamepadButton::DPadUp),
        Function::GlobePanNorth,
    ),
    (
        PadIn::Button(GamepadButton::DPadDown),
        Function::GlobePanSouth,
    ),
    (
        PadIn::Trigger(GamepadButton::RightTrigger2),
        Function::GlobeIn,
    ),
    (
        PadIn::Trigger(GamepadButton::LeftTrigger2),
        Function::GlobeOut,
    ),
    (PadIn::Button(GamepadButton::South), Function::GlobeDrive),
    (PadIn::Button(GamepadButton::East), Function::Back),
];

/// What a gamepad gives the car in one frame.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Given {
    /// Where the steering stick, the throttle's and the brake's trigger are: the page's dots.
    pub at: [f64; 3],
    /// The travel left between what is ignored at rest and the end, the throttle's by its curve. (The
    /// laws are the shaping's.)
    pub steer: f64,
    pub throttle: f64,
    pub brake: f64,
    pub held: FunctionSet,
    pub pressed: FunctionSet,
}

impl Given {
    /// `pad` by `PAD_MAP`, without the inputs that `wait` to be released and the functions that are
    /// `shut` now. `pushed`: the shifting stick's push, kept from frame to frame.
    pub fn read(
        pad: &Gamepad,
        feel: &ControllerSettings,
        wait: &[PadIn],
        shut: impl Fn(Function) -> bool,
        pushed: &mut bool,
    ) -> Given {
        let live = || PAD_MAP.iter().filter(|(i, _)| !wait.contains(i));
        // (The positions of the map's sticks and triggers; nothing mapped reads 0.)
        let at = [Function::Steer, Function::Throttle, Function::Brake].map(|f| {
            let found = live().find_map(|(i, g)| match i {
                PadIn::Stick(a) if *g == f => Some(pad.get(*a)),
                PadIn::Trigger(b) if *g == f => Some(pad.get(*b)),
                _ => None,
            });
            f64::from(found.flatten().unwrap_or(0.0))
        });
        // A stick's pushes: one press per push (past 60 %, re-armed under 30 %).
        let ry = live().find_map(|(i, _)| match i {
            PadIn::Push(a, _) => Some(pad.get(*a).unwrap_or(0.0)),
            _ => None,
        });
        let ry = ry.unwrap_or(0.0);
        let push = !*pushed && ry.abs() > 0.6;
        if push {
            *pushed = true;
        } else if ry.abs() < 0.3 {
            *pushed = false;
        }
        let (mut held, mut pressed) = (FunctionSet::default(), FunctionSet::default());
        for &(i, f) in live() {
            match i {
                PadIn::Button(_) if shut(f) => {}
                PadIn::Button(b) => {
                    held.insert_if(f, pad.pressed(b));
                    // (The driving buttons are positions, not presses.)
                    pressed.insert_if(f, f.def().kind == Kind::Press && pad.just_pressed(b));
                }
                PadIn::Push(_, up) => pressed.insert_if(f, push && (ry > 0.0) == up),
                PadIn::Stick(_) | PadIn::Trigger(_) => {}
            }
        }
        Given {
            at,
            steer: feel.stick.travel(at[0]),
            throttle: feel.throttle.curved(feel.throttle.travel(at[1])),
            brake: feel.brake.travel(at[2]),
            held,
            pressed,
        }
    }

    /// Whether the shifting stick is off its middle: when the game goes on it is a push already made.
    pub fn is_pushed(pad: &Gamepad) -> bool {
        let ry = pad.get(GamepadAxis::RightStickY);
        ry.is_some_and(|v| v.abs() >= 0.3)
    }
}

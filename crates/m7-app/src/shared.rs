//! What every part of the running game shares: the simulation as a resource, who holds the pause,
//! who uses the pointer and the keyboard, the measured rates, and the order of a frame's stages.

use crate::sim::Sim;
use bevy::prelude::*;

/// The simulation, shared by all systems.
#[derive(Resource)]
pub struct SimRes(pub Sim);

/// Whether the setup drawer (egui) is using the pointer / keyboard this frame, or the HUD's
/// clock the pointer (`instruments`); the camera and the driving keys ignore that input.
#[derive(Resource, Default)]
pub struct UiCapture {
    pub pointer: bool,
    pub keyboard: bool,
}

#[derive(Resource)]
pub struct UiFlags {
    pub help: bool,
    pub paused: bool,
    pub autodrive: bool,
    /// Note mode (`notes`): everything holds still (physics, recorders, input, effects,
    /// sound, force feedback) until the notes are done.
    pub frozen: bool,
    /// The pause is the live car's wait for its ground after a replay (`telemetry`), not
    /// the player's: the game runs once the ground is there unless a card holds it.
    pub waiting: bool,
}

/// One rule for the pause: it is held by the player (P, a replay), by the live car's wait
/// for its ground (`waiting`) or by a card ("Who's driving?", the records pane, the quit
/// card), and it ends only when no holder is left.
impl UiFlags {
    /// A card opens: the pause is the card's own when the game ran, or only waited for its
    /// ground (it would run on under the card); the player's pause stays the player's.
    pub fn card_takes(&mut self) -> bool {
        let own = !self.paused || self.waiting;
        self.paused = true;
        own
    }

    /// A card closes with its pause (`own`): the game runs, unless the wait still holds
    /// it (then it runs once the ground is there).
    pub fn card_lets_go(&mut self, own: bool) {
        if own && !self.waiting {
            self.paused = false;
        }
    }
}

/// Measured frame rate and physics tick rate (smoothed).
#[derive(Resource, Default)]
pub struct PhysRate {
    pub fps: f64,
    pub hz: f64,
}

#[derive(SystemSet, Debug, Clone, PartialEq, Eq, Hash)]
pub enum Stage {
    Input,
    Physics,
    View,
    Camera,
    Hud,
}

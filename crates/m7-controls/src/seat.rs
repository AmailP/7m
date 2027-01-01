//! A player's seat: what they ask for in this drawn frame, whatever they hold. The devices
//! are read into it once a frame (`input::gather_input`); the game reads it (`frame`): the
//! physics takes the positions, `input::act` does what was pressed.

use super::actions::Actions;
use bevy_ecs::prelude::Resource;

/// Player 1's seat (one player for now).
#[derive(Resource, Default)]
pub struct Seat {
    actions: Actions,
}

impl Seat {
    /// This frame's requests.
    pub fn frame(&self) -> &Actions {
        &self.actions
    }

    /// A new drawn frame, to be filled: the last one's presses are over and nothing is
    /// known to be held. The positions stay as they were until they are read again (note
    /// mode and "Who's driving?" do not read them).
    pub fn begin_frame(&mut self) -> &mut Actions {
        self.actions.pressed.clear();
        self.actions.held.clear();
        &mut self.actions
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Function;

    #[test]
    fn a_new_frame_ends_the_presses_and_keeps_the_positions() {
        let mut seat = Seat::default();
        let a = seat.begin_frame();
        a.pressed.insert(Function::Camera);
        a.held.insert(Function::Handbrake);
        a.raw.throttle = 0.4;
        assert!(seat.frame().pressed.contains(Function::Camera));
        seat.begin_frame();
        let a = seat.frame();
        assert!(a.pressed.is_empty() && a.held.is_empty());
        assert_eq!(a.raw.throttle, 0.4);
    }
}

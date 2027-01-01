//! The keys of the game's file as the panels' own input has them, for the cards that read keys there.

use crate::controls::bindings;
use crate::controls::keymap::{key_name, Bind};
use crate::controls::Function;

/// Whether the press of a key fixed for `f` is among the panels' own events of the frame, for a
/// card that reads them: they count the repeats of a held key too. (`Bindings::fixed_pressed` is
/// the same of the game's keyboard.)
pub fn fixed_typed(i: &bevy_egui::egui::InputState, f: Function) -> bool {
    let pressed = |b: &Bind| {
        let key = key_name(b.key).and_then(|n| bevy_egui::egui::Key::from_name(&n));
        key.is_some_and(|k| i.key_pressed(k)) && (!b.cmd || i.modifiers.command)
    };
    bindings::keyboard().fixed(f).iter().any(pressed)
}

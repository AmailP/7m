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

#[cfg(test)]
mod tests {
    use super::*;

    /// The cards that read the panels' events know each of their fixed keys there.
    #[test]
    fn the_cards_keys_have_a_name_in_the_panels() {
        for f in [Function::Accept, Function::Back, Function::Screenshot] {
            let keys = bindings::keyboard().fixed(f);
            assert!(!keys.is_empty(), "{f:?}");
            for b in keys {
                let name = key_name(b.key).unwrap();
                assert!(
                    bevy_egui::egui::Key::from_name(&name).is_some(),
                    "{f:?}: {name}"
                );
            }
        }
    }
}

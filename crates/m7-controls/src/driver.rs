//! The driver: gives each player what their layouts ask for. Each layout of a device in use is
//! read by itself (`Reading`), the players' file says whose it is (`players`), and a player's
//! layouts are merged into one reading, their seat's.
//!
//! A function of one player (`Scope::Player`: the throttle, the camera) reaches the seat of the
//! player whose layout gave it. One for the whole game (`Scope::Shared`: pause, the screenshot,
//! the next place) counts from any player's.

use super::actions::{DeviceKind, Reading};
use super::function::{FunctionSet, Scope};
use super::players::{Players, PLAYERS_MAX};
use super::Function;
use crate::keymap::KeyMap;
use bevy_input::keyboard::KeyCode;
use bevy_input::ButtonInput;

/// What the players' layouts give in a drawn frame.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct ByPlayer {
    seats: [Reading; PLAYERS_MAX],
    /// The functions for the whole game, whoever gave them.
    pub shared: Reading,
}

impl ByPlayer {
    /// What `player`, from 1, asks for with their own layouts.
    pub fn seat(&self, player: usize) -> Reading {
        self.seats[player - 1]
    }

    /// Adds what a layout of `player` gives.
    fn add(&mut self, player: usize, r: Reading) {
        let (own, shared) = by_scope(r);
        let seat = &mut self.seats[player - 1];
        *seat = seat.merged(own);
        self.shared = self.shared.merged(shared);
    }
}

/// A reading in two: the functions of the player who gave it, and those for the whole game.
fn by_scope(r: Reading) -> (Reading, Reading) {
    let mut game = FunctionSet::default();
    for f in Function::ALL {
        game.insert_if(f, f.def().scope == Scope::Shared);
    }
    let own = Reading {
        held: r.held.minus(game),
        pressed: r.pressed.minus(game),
    };
    let shared = Reading {
        held: r.held.minus(own.held),
        pressed: r.pressed.minus(own.pressed),
    };
    (own, shared)
}

/// `map` with the layouts that are somebody's alone; one that is nobody's has no keys in it.
pub fn in_use(map: &KeyMap, players: &Players) -> KeyMap {
    map.only(|layout| players.player(DeviceKind::Keyboard, layout).is_some())
}

/// The keyboard's layouts in the frame `input` is of, each read (`KeyMap::read`, `paused` as
/// there) and given to its player. A layout that is nobody's gives nothing and changes nothing
/// of what the others give (`in_use`). Whoever asks what the players' keys do goes by this: the
/// input, the screenshot and its notes, the name prompt; the replay by `in_use`.
pub fn read_keyboard(
    map: &KeyMap,
    players: &Players,
    input: &ButtonInput<KeyCode>,
    paused: bool,
) -> ByPlayer {
    let map = &in_use(map, players);
    let mut given = ByPlayer::default();
    for layout in map.layouts() {
        if let Some(player) = players.player(DeviceKind::Keyboard, &layout.name) {
            given.add(player, map.read(layout, input, paused));
        }
    }
    given
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::bindings::LAYOUTS;
    use KeyCode as K;

    /// The players' file with the arrows player `arrows`'s and the letters player `letters`'s.
    fn players(arrows: usize, letters: usize) -> Players {
        let text = format!(
            r#"{{
  "format": 2, "revision": 1, "kind": "players", "name": "Mine",
  "devices": {{ "keyboard": {{ "arrows": {arrows}, "letters": {letters} }} }}
}}"#
        );
        Players::from_text("mine.json", &text).unwrap()
    }

    fn set(fs: &[Function]) -> FunctionSet {
        let mut s = FunctionSet::default();
        for f in fs {
            s.insert(*f);
        }
        s
    }

    /// The keyboard with `keys` pressed in this frame.
    fn board(keys: &[KeyCode]) -> ButtonInput<KeyCode> {
        let mut input = ButtonInput::default();
        for k in keys {
            input.press(*k);
        }
        input
    }

    /// Two players on one keyboard: in one frame the arrows' throttle and steering and the
    /// letters' brake, each in the seat of its player and in no other. With the game's file the
    /// same keys are all player 1's.
    #[test]
    fn two_players_share_a_keyboard() {
        use Function::{Brake, ShiftDown, ShiftUp, SteerLeft, Throttle};
        let map = KeyMap::default();
        // (Up, left, K for shift up; S, Q for shift down.)
        let keys = board(&[K::ArrowUp, K::ArrowLeft, K::KeyK, K::KeyS, K::KeyQ]);

        let two = read_keyboard(&map, &players(1, 2), &keys, false);
        assert_eq!(two.seat(1).held, set(&[Throttle, SteerLeft, ShiftUp]));
        assert_eq!(two.seat(1).pressed, set(&[ShiftUp]));
        assert_eq!(two.seat(2).held, set(&[Brake, ShiftDown]));
        assert_eq!(two.seat(2).pressed, set(&[ShiftDown]));
        assert_eq!(two.shared, Reading::default());

        let one = read_keyboard(&map, &Players::built_in(), &keys, false);
        let all = set(&[Throttle, SteerLeft, ShiftUp, Brake, ShiftDown]);
        assert_eq!(one.seat(1).held, all);
        assert_eq!(one.seat(1).pressed, set(&[ShiftUp, ShiftDown]));
        for player in 2..=PLAYERS_MAX {
            assert_eq!(one.seat(player), Reading::default());
        }
    }

    /// A function both of a player's layouts have is held while either key is.
    #[test]
    fn a_players_layouts_are_merged() {
        let map = KeyMap::default();
        let both = players(1, 1);
        for keys in [&[K::ArrowUp][..], &[K::KeyW], &[K::ArrowUp, K::KeyW]] {
            let given = read_keyboard(&map, &both, &board(keys), false);
            assert_eq!(given.seat(1).held, set(&[Function::Throttle]), "{keys:?}");
        }
    }

    /// With two players a function for the whole game reaches it from either layout and is in no
    /// seat; the camera is its player's own.
    #[test]
    fn a_function_for_the_game_comes_from_either_layout() {
        let mut map = KeyMap::default();
        // (The game's letters have none of these: engine sound on Z, the camera on 1.)
        map.take_over(Function::EngineSound, 1, K::KeyZ).unwrap();
        map.take_over(Function::Camera, 1, K::Digit1).unwrap();
        let two = players(1, 2);
        let sound = set(&[Function::EngineSound]);
        // (V is the arrows' key, Z the letters'.)
        for k in [K::KeyV, K::KeyZ] {
            let given = read_keyboard(&map, &two, &board(&[k]), false);
            assert_eq!((given.shared.pressed, given.shared.held), (sound, sound));
            assert_eq!(given.seat(1), Reading::default());
            assert_eq!(given.seat(2), Reading::default());
        }
        let camera = set(&[Function::Camera]);
        let given = read_keyboard(&map, &two, &board(&[K::Digit1]), false);
        assert_eq!(given.seat(2).pressed, camera);
        assert_eq!(given.seat(1), Reading::default());
        assert_eq!(given.shared, Reading::default());
        // Pause from the letters' player while the game is paused: it goes on.
        map.take_over(Function::Pause, 1, K::End).unwrap();
        let given = read_keyboard(&map, &two, &board(&[K::End]), true);
        assert_eq!(given.shared.pressed, set(&[Function::Pause]));
    }

    /// A keyboard that is not in use gives nothing.
    #[test]
    fn a_layout_that_is_nobodys_gives_nothing() {
        let text =
            r#"{ "format": 2, "revision": 1, "kind": "players", "name": "", "devices": {} }"#;
        let none = Players::from_text("mine.json", text).unwrap();
        let keys = board(&[K::ArrowUp, K::KeyP]);
        let given = read_keyboard(&KeyMap::default(), &none, &keys, false);
        assert_eq!(given, ByPlayer::default());
        // Nor does it change what the others' keys do: with End in it for the pause, the replay
        // has every key of its own; the same key in a layout of a player's is the pause's.
        let mut map = KeyMap::default();
        map.take_over(Function::Pause, 1, K::End).unwrap();
        assert!(!in_use(&map, &players(1, 2)).replay_uses(K::End));
        assert!(in_use(&map, &none).replay_uses(K::End));
        assert!(LAYOUTS.iter().all(|l| {
            let map = in_use(&map, &none);
            let l = map.layouts().iter().find(|o| o.name == *l).unwrap();
            Function::ALL.iter().all(|f| l.key(*f).is_none())
        }));
    }
}

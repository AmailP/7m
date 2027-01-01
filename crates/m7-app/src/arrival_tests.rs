use super::*;
use crate::controls::wheel_functions::Func;
use crate::toasts::Toasts;
use crate::wheel::Binding;
use bevy::input::gamepad::{
    GamepadAxis, GamepadConnection, GamepadConnectionEvent, RawGamepadAxisChangedEvent,
    RawGamepadButtonChangedEvent,
};
use std::time::Duration;

const RIM: GamepadAxis = GamepadAxis::LeftStickX;
const PEDAL: GamepadAxis = GamepadAxis::LeftZ;
const G29: &str = "A G29 wheel";

/// The game's reading of controllers alone, 100 frames a second, the wheel's bindings saved.
struct Game(App);

impl Game {
    fn new() -> Game {
        let mut w = WheelState::default();
        w.path = std::env::temp_dir().join("m7-unused.json");
        let e = Entity::from_raw_u32(99).unwrap();
        w.connect(e, G29, Some(0x046d), Some(0xc24f));
        w.bind(e, Func::Steer, Binding::new(Source::Axis(RIM), 0.0, 1.0, Func::Steer), 0.0);
        w.bind(e, Func::Throttle, Binding::new(Source::Axis(PEDAL), -1.0, 1.0, Func::Throttle), 0.0);
        w.dirty_at = None;
        w.devices.clear();
        let mut app = App::new();
        app.insert_resource(w)
            .insert_resource(UiFlags { help: false, paused: false, autodrive: false, frozen: false, waiting: false })
            .init_resource::<Toasts>()
            .init_resource::<Time>()
            .add_message::<GamepadConnectionEvent>()
            .add_message::<RawGamepadAxisChangedEvent>()
            .add_message::<RawGamepadButtonChangedEvent>()
            .add_systems(Update, (crate::wheel::track_raw, tell).chain());
        Game(app)
    }
    fn run(&mut self, s: f64) {
        for _ in 0..(s * 100.0).round() as usize {
            self.0.world_mut().resource_mut::<Time>().advance_by(Duration::from_millis(10));
            self.0.update();
            self.w().poll();
        }
    }
    /// Plugged in while the game runs, at rest at `rest` and ready since this frame.
    fn with_a_ready_wheel(rest: f32) -> (Game, Entity) {
        let mut g = Game::new();
        g.run(1.0);
        let e = g.plug(1, G29, 0xc24f);
        g.says(e, RIM, rest);
        while g.told("Wheel ready") == 0 {
            g.run(0.01);
        }
        (g, e)
    }
    fn w(&mut self) -> Mut<'_, WheelState> {
        self.0.world_mut().resource_mut::<WheelState>()
    }
    fn plug(&mut self, n: u32, name: &str, product: u16) -> Entity {
        let e = Entity::from_raw_u32(n).unwrap();
        let connection = GamepadConnection::Connected {
            name: name.into(),
            vendor_id: Some(0x046d),
            product_id: Some(product),
        };
        self.0.world_mut().write_message(GamepadConnectionEvent { gamepad: e, connection });
        e
    }
    fn pull(&mut self, e: Entity) {
        let connection = GamepadConnection::Disconnected;
        self.0.world_mut().write_message(GamepadConnectionEvent { gamepad: e, connection });
    }
    fn says(&mut self, e: Entity, axis: GamepadAxis, value: f32) {
        self.0.world_mut().write_message(RawGamepadAxisChangedEvent { gamepad: e, axis, value });
    }
    fn paused(&self) -> bool {
        self.0.world().resource::<UiFlags>().paused
    }
    fn goes_on(&mut self) {
        self.0.world_mut().resource_mut::<UiFlags>().paused = false;
    }
    fn steer(&mut self) -> Option<f64> {
        self.w().poll().steer
    }
    fn told(&self, what: &str) -> usize {
        self.0.world().resource::<Toasts>().shown.iter().filter(|t| t.0.contains(what)).count()
    }
    fn still_told(&self, what: &str) -> bool {
        let now = self.0.world().resource::<Time>().elapsed_secs_f64();
        self.0.world().resource::<Toasts>().shown.iter().any(|t| t.0.contains(what) && t.1 > now)
    }
    /// The rim turning by itself, as in the recording of 31 December.
    fn finds_its_middle(&mut self, e: Entity) {
        self.run(2.4);
        for v in [-0.638, -0.33, -0.239, 0.118, -0.05, 0.0] {
            self.says(e, RIM, v);
            self.run(0.05);
            assert_eq!(self.steer(), None, "its own turning is no driver's");
        }
    }
    /// A game with the wheel there from the start, driving.
    fn with_the_wheel() -> (Game, Entity) {
        let mut g = Game::new();
        let e = g.plug(1, G29, 0xc24f);
        g.run(1.2);
        g.says(e, RIM, 0.0);
        g.run(0.1);
        // (Slowly, as a hand turns it: a hundredth a report.)
        for n in 1..=30 {
            g.says(e, RIM, n as f32 * 0.01);
            g.run(0.01);
        }
        g.says(e, PEDAL, 1.0);
        g.run(0.1);
        assert!(g.steer().is_some_and(|s| s > 0.1));
        (g, e)
    }
}

#[test]
fn a_wheel_plugged_in_while_driving_waits_until_it_is_still_and_then_until_it_is_used() {
    let mut g = Game::new();
    g.run(1.0);
    let e = g.plug(1, G29, 0xc24f);
    g.run(0.1);
    assert_eq!(g.told("hands off"), 1);
    g.finds_its_middle(e);
    assert!(!g.w().may_be_set_up("046d:c24f", false, 3.0));
    g.run(0.6);
    assert!(g.w().may_be_set_up("046d:c24f", false, 3.0));
    assert_eq!((g.steer(), g.told("turn it or press a pedal")), (None, 1), "whoever drove goes on");
    assert!(!g.w().steers_with("046d:c24f"), "no force on a rim that nobody holds");
    // A brush of the hand is not a turn; a turn is.
    g.says(e, RIM, 0.02);
    g.run(0.1);
    assert_eq!(g.steer(), None);
    g.says(e, RIM, 0.1);
    g.run(0.1);
    assert!(g.steer().is_some() && g.w().steers_with("046d:c24f") && g.w().steering_is_known());
    assert!(!g.paused());
}

/// The game sets a ready wheel's range, and the same place of the rim reads less in a wider one: that is no
/// hand, however far the rim is from its middle and whenever the range is set. (A G29 on record read -0.05 or so,
/// then -0.012 for nine seconds until a hand came.)
#[test]
fn a_new_range_is_no_hand_on_the_wheel() {
    for (rest, again) in [(-0.055, -0.012), (0.5, 0.15), (-0.98, -0.3)] {
        for late in [0.0, 3.0] {
            let (mut g, e) = Game::with_a_ready_wheel(rest);
            g.run(late);
            // (A brush of the hand before it.)
            g.says(e, RIM, rest + 0.02);
            g.run(0.05);
            // (A hand that rests on it is never quite still: two more readings in the old scale.)
            g.says(e, RIM, rest + 0.021);
            g.w().ranges += 1;
            g.run(0.01);
            g.says(e, RIM, rest + 0.022);
            g.run(0.01);
            g.says(e, RIM, again);
            g.run(5.0);
            assert_eq!(g.steer(), None, "{rest} {late}");
            g.says(e, RIM, again + TURNED + 0.01);
            g.run(0.05);
            assert!(g.steer().is_some(), "{rest} {late}");
        }
    }
}

/// A hand that turns the wheel in the very moment it is ready drives at once, whether its range is set or not.
#[test]
fn a_hand_that_turns_at_once_takes_over_at_once() {
    for set in [0, 1] {
        let (mut g, e) = Game::with_a_ready_wheel(0.5);
        g.w().ranges += set;
        // (0.03 a frame: half the range in 0.17 s. The first may be in the new scale.)
        for v in [0.18, 0.21, 0.24] {
            g.says(e, RIM, v);
            g.run(0.01);
        }
        assert!(g.steer().is_some(), "{set}");
    }
}

#[test]
fn a_pedal_takes_over_too_but_not_its_first_report() {
    let mut g = Game::new();
    g.run(1.0);
    let e = g.plug(1, G29, 0xc24f);
    g.finds_its_middle(e);
    g.run(0.6);
    g.says(e, PEDAL, -0.9);
    g.run(0.1);
    assert_eq!(g.steer(), None);
    g.says(e, PEDAL, 0.0);
    g.run(0.1);
    assert!(g.steer().is_some());
}

#[test]
fn a_wheel_that_reports_nothing_is_ready_after_the_longest_time() {
    let mut g = Game::new();
    g.run(1.0);
    g.plug(1, G29, 0xc24f);
    g.run(LONGEST_S - 0.1);
    assert!(!g.w().may_be_set_up("046d:c24f", false, 0.0));
    g.run(0.2);
    assert!(g.w().may_be_set_up("046d:c24f", false, 0.0));
}

#[test]
fn a_wheel_that_is_there_at_the_start_drives_after_a_second_untold() {
    let mut g = Game::new();
    let e = g.plug(1, G29, 0xc24f);
    g.run(0.5);
    assert_eq!(g.steer(), None);
    g.run(0.6);
    assert_eq!(g.steer(), Some(0.0));
    // (Where the rim is, it has not said: no force on a guess.)
    assert!(!g.w().steering_is_known());
    g.says(e, RIM, 0.01);
    g.run(0.05);
    assert!(g.w().steering_is_known());
    assert_eq!(g.told(""), 0);
}

#[test]
fn unplugged_it_leaves_nothing_behind_and_the_game_waits_for_it() {
    let (mut g, e) = Game::with_the_wheel();
    g.pull(e);
    g.run(0.05);
    let i = g.w().poll();
    assert_eq!((i.steer, i.throttle, i.brake), (None, None, None));
    assert_eq!((g.paused(), g.told("unplugged")), (UNPLUGGED == Unplugged::Pauses, 1));
    g.run(20.0);
    assert!(g.still_told("Plug the controller in"), "as long as the pause it explains");
    // Back, as another device to the system, with the bindings it had: ready, it drives at once.
    let e = g.plug(2, G29, 0xc24f);
    g.finds_its_middle(e);
    assert!(g.paused() && !g.still_told("Plug the controller in"));
    g.run(0.6);
    assert_eq!(g.steer(), Some(0.0), "not where it was as it went");
    assert_eq!((g.paused(), g.told("ready")), (true, 1), "the player goes on, not the wheel");
}

#[test]
fn who_goes_on_without_it_keeps_the_car_when_it_comes_back() {
    let (mut g, e) = Game::with_the_wheel();
    g.pull(e);
    g.run(0.05);
    let e = g.plug(2, G29, 0xc24f);
    g.run(0.05);
    g.goes_on();
    g.finds_its_middle(e);
    g.run(0.6);
    assert_eq!(g.steer(), None);
}

#[test]
fn the_change_of_mode_and_quick_cycles_end_in_one_ready_wheel() {
    let mut g = Game::new();
    g.run(1.0);
    let mut e = g.plug(1, G29, 0xc260);
    for n in 2..6 {
        g.run(0.1);
        g.pull(e);
        g.run(0.3);
        e = g.plug(n, G29, 0xc24f);
    }
    g.run(0.05);
    assert_eq!((g.told("hands off"), g.told("unplugged"), g.paused()), (1, 0, false));
    g.finds_its_middle(e);
    g.run(0.6);
    assert_eq!(g.told("Wheel ready"), 1);
    assert_eq!(g.w().devices.iter().filter(|d| d.connected).count(), 1);
}

#[test]
fn a_ready_wheel_that_nobody_used_goes_without_stopping_the_game() {
    let mut g = Game::new();
    g.run(1.0);
    let e = g.plug(1, G29, 0xc24f);
    g.finds_its_middle(e);
    g.run(0.6);
    g.pull(e);
    g.run(0.05);
    assert_eq!((g.paused(), g.told("unplugged")), (false, 1));
}

#[test]
fn a_gamepad_in_the_hands_stops_the_game_and_one_on_the_table_does_not() {
    for (idle, stops) in [(1.0, true), (IN_HAND_S + 1.0, false)] {
        let mut g = Game::new();
        let e = g.plug(1, "A Pad", 0x1234);
        g.run(0.1);
        for v in [0.0, 0.5] {
            g.says(e, RIM, v);
            g.run(0.05);
        }
        g.run(idle);
        g.pull(e);
        g.run(0.05);
        assert_eq!((g.paused(), g.told("unplugged")), (stops, 1), "{idle}");
    }
}

/// A gamepad that comes back drives at once, and the game no longer asks for it; a wheel that waits to be
/// used does not hide what the pause is for.
#[test]
fn a_gamepad_back_is_not_asked_for_and_an_unused_wheel_hides_nothing() {
    let mut g = Game::new();
    let pad = g.plug(1, "A Pad", 0x1234);
    g.run(1.0);
    let wheel = g.plug(2, G29, 0xc24f);
    g.finds_its_middle(wheel);
    g.run(0.6);
    for v in [0.0, 0.5] {
        g.says(pad, RIM, v);
        g.run(0.05);
    }
    g.pull(pad);
    // (The bound wheel does not drive yet: the pad had the car.)
    g.run(1.0);
    assert!(g.paused() && g.still_told("Plug the controller in"));
    g.plug(3, "A Pad", 0x1234);
    g.run(1.0);
    assert!(g.paused() && !g.still_told("Plug the controller in"));
    assert_eq!(g.told("Controller ready"), 1);
    g.goes_on();
    g.run(0.1);
    assert!(!g.paused());
}

/// Unplugged under a card or the globe, whose end lets the game run: it pauses then.
#[test]
fn unplugged_while_the_game_is_held_it_pauses_as_that_lets_go() {
    for frozen in [true, false] {
        let (mut g, e) = Game::with_the_wheel();
        let hold = |g: &mut Game, on| {
            let mut f = g.0.world_mut().resource_mut::<UiFlags>();
            if frozen { f.frozen = on } else { f.paused = on }
        };
        hold(&mut g, true);
        g.pull(e);
        g.run(1.0);
        assert_eq!(g.paused(), !frozen);
        hold(&mut g, false);
        g.run(0.05);
        assert!(g.paused() && g.still_told("Plug the controller in"));
        g.goes_on();
        g.run(1.0);
        assert!(!g.paused());
    }
}

/// Back, and gone again before the player goes on: one pause, that one press of the key ends.
#[test]
fn unplugged_twice_in_one_pause_it_is_one_pause() {
    let (mut g, e) = Game::with_the_wheel();
    g.pull(e);
    g.run(0.05);
    let e = g.plug(2, G29, 0xc24f);
    g.finds_its_middle(e);
    assert!(g.still_told("hands off"));
    g.run(0.6);
    g.says(e, RIM, 0.3);
    g.run(0.1);
    g.pull(e);
    g.run(1.0);
    assert!(g.paused() && g.still_told("Plug the controller in"));
    g.goes_on();
    g.run(1.0);
    assert!(!g.paused());
}

/// Both in one long frame.
#[test]
fn unplugged_and_back_in_one_frame() {
    let (mut g, e) = Game::with_the_wheel();
    g.pull(e);
    let e = g.plug(2, G29, 0xc24f);
    g.run(0.02);
    assert!(g.paused() && !g.still_told("Plug the controller in"));
    g.finds_its_middle(e);
    g.run(0.6);
    assert_eq!(g.steer(), Some(0.0));
}

#[test]
fn the_button_it_takes_over_with_is_no_press_for_the_game() {
    use bevy::input::gamepad::GamepadButton;
    for (button, dpad) in [(GamepadButton::Select, false), (GamepadButton::DPadUp, true)] {
        takes_over_with(button, dpad);
    }
}

/// `dpad`: a direction of the D-pad, which acts without being bound.
fn takes_over_with(button: bevy::input::gamepad::GamepadButton, dpad: bool) {
    let mut g = Game::new();
    g.run(1.0);
    let e = g.plug(1, G29, 0xc24f);
    g.run(0.05);
    if !dpad {
        g.w().bind(e, Func::Reset, Binding::new(Source::Button(button), 0.0, 1.0, Func::Reset), 1.0);
    }
    g.finds_its_middle(e);
    g.run(0.6);
    let press = |g: &mut Game, v| {
        g.0.world_mut().write_message(RawGamepadButtonChangedEvent { gamepad: e, button, value: v });
        g.0.world_mut().resource_mut::<Time>().advance_by(Duration::from_millis(10));
        g.0.update();
        let i = g.w().poll();
        i.pressed[Func::Reset.idx()] || i.dpad.on(button, |_| false) == Some(true)
    };
    assert!(!press(&mut g, 1.0) && g.w().steers_with("046d:c24f"));
    assert!(!press(&mut g, 0.0) && press(&mut g, 1.0), "the next one is");
}

/// Driven with the wheel, then with the keys: the wheel's going stops nobody.
#[test]
fn unplugged_while_the_keys_drive_the_game_runs_on() {
    for (ago, stops) in [(0.0, false), (KEYS_S - 1.0, false), (KEYS_S + 1.0, true)] {
        let (mut g, e) = Game::with_the_wheel();
        g.w().key_drives = true;
        g.run(0.5);
        g.w().key_drives = false;
        // (Held for a minute in between: that is no driving.)
        g.0.world_mut().resource_mut::<UiFlags>().paused = true;
        g.run(60.0);
        g.goes_on();
        g.run(ago);
        g.pull(e);
        g.run(0.05);
        assert_eq!((g.paused(), g.told("unplugged")), (stops, 1), "{ago}");
    }
}

#[test]
fn a_wheel_that_only_lay_there_goes_without_stopping_the_game() {
    let mut g = Game::new();
    let e = g.plug(1, G29, 0xc24f);
    g.run(1.2);
    g.says(e, RIM, 0.0);
    g.run(1.0);
    g.pull(e);
    g.run(0.05);
    assert_eq!((g.paused(), g.told("unplugged")), (false, 1));
}

#[test]
fn an_armed_bind_does_not_take_the_wheels_own_turning() {
    let mut g = Game::new();
    g.run(1.0);
    g.w().start_capture(Func::Throttle, 1.0);
    let e = g.plug(1, G29, 0xc24f);
    g.finds_its_middle(e);
    assert!(g.w().capture.is_some());
}

/// A gear lever left in gear, a paddle that hangs: held before, not used now.
#[test]
fn a_button_held_all_along_does_not_take_over() {
    let mut a = Arrival::new(0.0, true, false);
    let b = Source::Button(bevy::input::gamepad::GamepadButton::South);
    let steer = Source::Axis(RIM);
    let mut step = |now, button| a.step(now, 0, &[(steer, 0.0), (b, button)], steer, &[steer]);
    assert!(!step(0.0, 1.0) && step(1.0, 1.0));
    assert!(!step(1.1, 1.0) && !step(1.2, 0.0) && step(1.3, 1.0));
}

#[test]
fn a_wheel_without_bindings_does_not_steer_as_a_gamepad_while_it_turns() {
    let mut g = Game::new();
    g.run(1.0);
    let e = g.plug(1, "Some Racing Wheel", 0x1234);
    g.run(0.1);
    assert_eq!(g.w().pick_pad([e].into_iter()), None);
    g.says(e, RIM, 0.0);
    g.run(0.6);
    g.says(e, RIM, 0.5);
    g.run(0.05);
    assert_eq!(g.w().pick_pad([e].into_iter()), Some(e));
}

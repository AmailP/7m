//! The controller every car of the sim has: one pair of hands (`shaping::Hands`), told each
//! tick what is asked of it, whoever asks (a player's devices, a script, a recording).

use super::settings::Settings;
use super::shaping::{Aids, Hands, RawInput};
use super::{CarSide, Controller};
use m7_physics::Controls;

/// Hands that do what they were last told (`set`).
#[derive(Clone, Copy, Debug)]
pub struct Scripted {
    hands: Hands,
    raw: RawInput,
    aids: Aids,
}

impl Scripted {
    /// Hands off everything, asked for nothing. `base_lock_deg`: the full lock the shaping is
    /// calibrated on; `settings`: the devices' and the aids' figures (`Hands::new`).
    pub fn new(base_lock_deg: f64, settings: Settings) -> Scripted {
        Scripted {
            hands: Hands::new(base_lock_deg, settings),
            raw: RawInput::default(),
            aids: Aids::default(),
        }
    }

    /// What the steps from here on ask for, until it is set again.
    pub fn set(&mut self, raw: &RawInput, aids: Aids) {
        self.raw = *raw;
        self.aids = aids;
    }

    /// Other figures from the next step on, the hands where they are (`Hands::set_settings`).
    pub fn set_settings(&mut self, settings: Settings) {
        self.hands.set_settings(settings);
    }

    /// Where the hands and feet are now.
    pub fn hands(&self) -> &Hands {
        &self.hands
    }

    /// To start a replay from the recorded steering (`road_eval`).
    #[cfg(test)]
    pub fn hands_mut(&mut self) -> &mut Hands {
        &mut self.hands
    }
}

impl Controller for Scripted {
    fn step(&mut self, car: &CarSide, dt: f64) -> Controls {
        self.hands.step(&self.raw, self.aids, car, dt)
    }

    /// What was asked for and the aids stay: they are the driver's, not the car's.
    fn reset(&mut self) {
        self.hands.reset();
    }
}

#[cfg(test)]
mod tests {
    use super::super::shaping::BASE_LOCK_DEG;
    use super::*;

    const CAR: CarSide = CarSide {
        wheel_turn_deg: 612.0,
        full_lock_deg: 24.7,
        wheelbase_m: 2.225,
        speed: 15.0,
        front_alpha: 0.02,
        rear_alpha: 0.01,
        // (The wheels spin: the traction aid's ceiling comes down too.)
        rear_slip: 0.4,
        slip_rate: 0.1,
    };

    fn bits(c: &Controls) -> [u64; 5] {
        [c.steer, c.throttle, c.brake, c.clutch, c.handbrake].map(f64::to_bits)
    }

    /// Figures changed in the middle of a key press: the hands stay where they are and go on
    /// from there at the new rates, and a reset keeps the new figures.
    #[test]
    fn new_figures_mid_press_carry_on() {
        let settings = Settings::fixture();
        let mut hands = Scripted::new(BASE_LOCK_DEG, settings);
        let raw = RawInput {
            steer: 1.0,
            throttle: 1.0,
            ..Default::default()
        };
        // (Without the traction aid, whose ceiling moves the throttle too.)
        let aids = Aids {
            traction: false,
            flick: true,
        };
        hands.set(&raw, aids);
        let before = (0..50).map(|_| hands.step(&CAR, 0.001)).last().unwrap();
        let mut slow = settings;
        slow.keys.steer.turn_in_speed /= 2.0;
        slow.keys.throttle.press_speed = 1.0;
        let mut same = hands;
        hands.set_settings(slow);
        assert_eq!(hands.hands().steer().to_bits(), before.steer.to_bits());
        assert_eq!(hands.hands().throttle(), before.throttle);
        let (a, b) = (same.step(&CAR, 0.001), hands.step(&CAR, 0.001));
        assert!((b.throttle - before.throttle - 0.001).abs() < 1e-12);
        let (fast, half) = (a.steer - before.steer, b.steer - before.steer);
        assert!(half > 0.0, "{half}");
        assert!((2.0 * half - fast).abs() < 1e-12, "{fast} {half}");
        hands.reset();
        assert_eq!(hands.hands().settings(), &slow);
    }

    /// A reset in the middle of a key press, and in the middle of a flick of the stick: the
    /// controller goes on bit for bit as a new one that is asked the same, the aids as they
    /// were set.
    #[test]
    fn a_reset_starts_from_rest() {
        let settings = Settings::fixture();
        let keys = RawInput {
            steer: 1.0,
            throttle: 1.0,
            brake: 0.7,
            handbrake: 1.0,
            ..Default::default()
        };
        let stick = RawInput {
            steer: 1.0,
            analog_steer: true,
            stick_travel: Some(1.0),
            ..keys
        };
        for raw in [keys, stick] {
            for (traction, flick) in [(true, true), (true, false), (false, true), (false, false)] {
                let aids = Aids { traction, flick };
                let mut used = Scripted::new(BASE_LOCK_DEG, settings);
                used.set(&raw, aids);
                for _ in 0..80 {
                    used.step(&CAR, 0.001);
                }
                let h = used.hands();
                assert!(h.steer() > 0.0 && h.throttle() > 0.0, "mid press: {h:?}");
                used.reset();
                // (`Debug` shows every field: the flick's state and the aid's ceiling too.)
                assert_eq!(
                    format!("{:?}", used.hands()),
                    format!("{:?}", Hands::new(BASE_LOCK_DEG, settings))
                );
                // Not set again: what was asked for is kept.
                let mut new = Scripted::new(BASE_LOCK_DEG, settings);
                new.set(&raw, aids);
                for k in 0..500 {
                    let (a, b) = (used.step(&CAR, 0.001), new.step(&CAR, 0.001));
                    assert_eq!(bits(&a), bits(&b), "{raw:?}, {aids:?}, step {k}");
                }
            }
        }
    }
}

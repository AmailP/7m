//! Driver input shaping (app side, not physics): rate-limited, speed-sensitive steering
//! with self-centring and ramped pedals for keyboards (`keyboard`), the curves of
//! gamepads (`gamepad`), a steering wheel
//! used as it is (`wheel`), the traction aid over the throttle (`traction`). Runs at the physics rate so it
//! is frame-rate independent and identical in the self-test.
//!
//! One file per kind of device, over one shared piece (`rate`). A kind does
//! not use another and has its own figures, also where two are equal today (the
//! handbrake's), so one is changed on its own. They meet here (`Hands::step`).
//! The figures are data: each kind's are the `settings` of its device file, the traction aid's
//! those of the aids' file, and everything here is given them (`Settings`; which are in use is
//! decided by who builds the car, from the sets in `controls::settings`).

pub mod curve;
pub mod gamepad;
pub mod keyboard;
pub mod rate;
pub mod traction;
pub mod wheel;

pub use gamepad::*;
pub use keyboard::*;

use super::settings::Settings;
use super::CarSide;
use m7_physics::Controls;

/// The road wheels' angle at full lock [deg] on which the keys' limits and rates are
/// calibrated, for every car (`Hands::new`). It is la Scheggia's, 24.7 deg, with the
/// last digits the physics gives it on macOS, Apple silicon, where the controls' parity record was
/// made; a test of the cars holds the two together (`cars::tests`).
pub const BASE_LOCK_DEG: f64 = 24.70004945873819;
/// The roadster's steering wheel, lock to lock [deg], for the same tests (the car's own
/// figure is its file's, `CarKind::wheel_turn_deg`).
#[cfg(any(test, feature = "test-helpers"))]
pub const TEST_WHEEL_TURN_DEG: f64 = 612.0;

/// Raw driver intent for one frame, from keyboard / gamepad / script.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct RawInput {
    /// −1 (left) .. 1 (right).
    pub steer: f64,
    /// True when `steer` is a stick's travel (a gamepad's after its dead zone, or a finger's).
    pub analog_steer: bool,
    /// Pedal targets 0..1.
    pub throttle: f64,
    pub brake: f64,
    pub handbrake: f64,
    /// True when pedals are analogue triggers: `throttle` is the pedal asked for, `brake` the
    /// trigger's travel.
    pub analog_pedals: bool,
    /// Steering wheel: `steer` is the road-wheel lock fraction itself (1:1 with the wheel
    /// angle), used as is with no shaping and no aids.
    pub direct_steer: bool,
    /// Wheel pedals: throttle / brake used as is (linear, no smoothing, no aids).
    pub direct_pedals: bool,
    /// Clutch pedal 0..1 (1 = pressed), passed straight to the physics; 0 = auto clutch.
    pub clutch: f64,
}

/// The driver's aids that are on.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Aids {
    /// Keyboard "throttle foot": a digital key cannot modulate, so when this is on the
    /// keyboard throttle target is eased back while the driven wheels spin up (what a
    /// driver's right foot does). Input side only; the physics never sees it. On a
    /// gamepad and the touch screen the same switch ends the stick at the car's best cornering
    /// and the brake's trigger just under a second locked wheel instead.
    pub traction: bool,
}

impl Default for Aids {
    /// On, as a new player has them.
    fn default() -> Self {
        Aids { traction: true }
    }
}

/// The driver's hands and feet: where the controls are now, whatever device moves them. One
/// state for all of them, so a change of device carries on from the last position.
#[derive(Clone, Copy, Debug)]
pub struct Hands {
    /// Road-wheel angle at full lock the keys' limits and rates are calibrated on [deg].
    base_lock_deg: f64,
    /// How each kind of device moves the controls, and how the aids act.
    settings: Settings,
    steer: f64,
    throttle: f64,
    brake: f64,
    handbrake: f64,
    /// Current throttle ceiling from the traction aid (0..1).
    throttle_cap: f64,
}

impl Hands {
    /// Hands and feet off everything. `base_lock_deg`: the road-wheel angle at full lock [deg]
    /// the keys' limits and rates are calibrated on, the same for every car (not the driven car's, `CarSide::full_lock_deg`): a car or setup with more lock
    /// gets the same road-wheel angles at speed and its extra lock only where it is used
    /// (parking, opposite lock). `settings`: the figures of every kind of device and of the
    /// aids, kept until others are given (`set_settings`).
    pub fn new(base_lock_deg: f64, settings: Settings) -> Self {
        Hands {
            base_lock_deg,
            settings,
            steer: 0.0,
            throttle: 0.0,
            brake: 0.0,
            handbrake: 0.0,
            throttle_cap: 1.0,
        }
    }

    /// One physics tick of `dt` seconds: the controls moved as the driver asks. Steering and
    /// pedals each follow their own device; the handbrake moves at the rates of the device
    /// that gives the pedals.
    pub fn step(&mut self, raw: &RawInput, aids: Aids, car: &CarSide, dt: f64) -> Controls {
        let set = &self.settings;
        if raw.direct_steer {
            self.steer = wheel::wheel_steer(raw);
        } else if raw.analog_steer {
            self.steer = stick_steer(self.steer, raw, aids, car, &set.controller, dt);
        } else {
            let base = self.base_lock_deg;
            self.steer = key_steer(self.steer, raw, car, base, &set.keys, dt);
        }

        let lever = if raw.direct_pedals {
            self.throttle_cap = 1.0;
            (self.throttle, self.brake) = wheel::wheel_pedals(raw);
            &set.wheel.handbrake
        } else if raw.analog_pedals {
            let k = &set.controller;
            let brake = gamepad::brake_pedal(raw.brake, aids.traction, &car.grip, &k.brake);
            let to = (k.throttle.of_max(raw.throttle), brake);
            (self.throttle, self.brake) = gamepad::triggers((self.throttle, self.brake), to, dt);
            &gamepad::HANDBRAKE
        } else {
            let (on, k) = (aids.traction, &set.aids.traction);
            self.throttle_cap = traction::throttle_cap(self.throttle_cap, on, car.rear_slip, k, dt);
            let cap = self.throttle_cap;
            (self.throttle, self.brake) =
                key_pedals(self.throttle, self.brake, cap, raw, &set.keys, dt);
            &set.keys.handbrake
        };
        let pulled = raw.handbrake.clamp(0.0, 1.0);
        self.handbrake = rate::towards(self.handbrake, pulled, lever.rise, lever.fall, dt);

        Controls {
            steer: self.steer,
            throttle: self.throttle,
            brake: self.brake,
            clutch: raw.clutch.clamp(0.0, 1.0),
            handbrake: self.handbrake,
            shift_up: false,
            shift_down: false,
        }
    }

    /// Hands and feet off everything.
    pub fn reset(&mut self) {
        *self = Hands::new(self.base_lock_deg, self.settings);
    }

    /// Other figures from the next step on, the hands and feet where they are.
    pub fn set_settings(&mut self, settings: Settings) {
        self.settings = settings;
    }

    /// The figures these hands were given.
    pub fn settings(&self) -> &Settings {
        &self.settings
    }

    /// The steering now, −1 (left) .. 1 (right) of the car's lock.
    pub fn steer(&self) -> f64 {
        self.steer
    }

    /// The throttle now, 0..1.
    pub fn throttle(&self) -> f64 {
        self.throttle
    }
}

#[cfg(test)]
mod tests {
    use super::rate::{towards, RiseFall};
    use super::*;
    use crate::Grip;

    /// Hands, the aids and the car they feel, by default the roadster's figures. The tests
    /// set what they vary and step it 1 ms at a time.
    #[derive(Clone, Copy)]
    pub(super) struct Rig {
        pub(super) hands: Hands,
        pub(super) aids: Aids,
        pub(super) car: CarSide,
    }

    impl Default for Rig {
        fn default() -> Self {
            Rig {
                hands: Hands::new(BASE_LOCK_DEG, Settings::fixture()),
                aids: Aids::default(),
                car: CarSide {
                    wheel_turn_deg: TEST_WHEEL_TURN_DEG,
                    full_lock_deg: 24.7,
                    top_speed: 200.0 / 3.6,
                    wheelbase_m: 2.225,
                    speed: 0.0,
                    rear_alpha: 0.0,
                    rear_slip: 0.0,
                    grip: Grip {
                        best_g: 1.0,
                        slip_deg: 2.0,
                        second_lock: 1.0,
                    },
                },
            }
        }
    }

    impl Rig {
        /// One millisecond at this speed, slip ratio of the driven wheels and rear slip
        /// angle; the car's other figures as they are set.
        pub(super) fn step(
            &mut self,
            raw: &RawInput,
            speed: f64,
            rear_slip: f64,
            rear_alpha: f64,
        ) -> Controls {
            self.car.speed = speed;
            self.car.rear_slip = rear_slip;
            self.car.rear_alpha = rear_alpha;
            self.hands.step(raw, self.aids, &self.car, 0.001)
        }
    }

    #[test]
    fn wheel_input_bypasses_shaping() {
        let mut s = Rig::default();
        assert!(s.aids.traction);
        // Wheel at 0.4 of lock, full throttle with the rears spinning, 30 % brake, clutch
        // half down: all reach the physics unchanged in the very first millisecond.
        let raw = RawInput {
            steer: 0.4,
            direct_steer: true,
            throttle: 1.0,
            brake: 0.3,
            direct_pedals: true,
            clutch: 0.5,
            ..Default::default()
        };
        let c = s.step(&raw, 25.0, 0.5, 0.2);
        assert_eq!(
            (c.steer, c.throttle, c.brake, c.clutch),
            (0.4, 1.0, 0.3, 0.5)
        );
        assert_eq!(s.hands.throttle_cap, 1.0, "no traction aid");
        // Full lock at speed (the stick and keyboard paths limit it).
        let c = s.step(&RawInput { steer: -1.0, ..raw }, 30.0, 0.0, 0.0);
        assert_eq!(c.steer, -1.0);
        // The same values from a stick are shaped.
        let mut p = Rig::default();
        let c = p.step(
            &RawInput {
                steer: 0.4,
                analog_steer: true,
                throttle: 1.0,
                analog_pedals: true,
                ..Default::default()
            },
            25.0,
            0.5,
            0.2,
        );
        assert!(c.steer.abs() < 0.1 && c.throttle < 0.1 && c.clutch == 0.0);
    }

    #[test]
    fn the_keys_limits_are_road_wheel_angles() {
        // The default rack's lock, the one the limits were calibrated on.
        let lock = BASE_LOCK_DEG;
        // A long rack (the drift setup: 90 mm, 48 deg): full lock when parking, the same
        // road-wheel angles as the default from 50 km/h.
        let long = 48.2;
        let keys = &Settings::fixture().keys;
        assert_eq!(key_steer_limit(0.0, long, lock, keys), 1.0);
        for v in [14.0, 20.0, 30.0, 45.0] {
            let (a, b) = (
                key_steer_limit(v, long, lock, keys) * long,
                key_steer_limit(v, lock, lock, keys) * lock,
            );
            assert!(
                (a - b).abs() < 0.01 * b + 0.05,
                "key at {v}: {a:.2} vs {b:.2} deg"
            );
        }
    }

    /// What gives the pedals: the keys, a controller's triggers (the touch layer too), or a
    /// wheel's pedals, everything asked for.
    fn asked_by_each() -> [RawInput; 3] {
        let keys = RawInput {
            throttle: 1.0,
            brake: 1.0,
            handbrake: 1.0,
            ..Default::default()
        };
        [
            keys,
            RawInput {
                analog_pedals: true,
                ..keys
            },
            RawInput {
                direct_pedals: true,
                ..keys
            },
        ]
    }

    /// (throttle, brake, handbrake) after 20 ms of `raw` on `settings`.
    fn after_20_ms(settings: Settings, raw: &RawInput) -> [f64; 3] {
        let mut s = Rig {
            hands: Hands::new(BASE_LOCK_DEG, settings),
            ..Default::default()
        };
        let mut c = Controls::default();
        for _ in 0..20 {
            c = s.step(raw, 10.0, 0.0, 0.0);
        }
        [c.throttle, c.brake, c.handbrake]
    }

    /// The handbrake moves at the rates of the kind that gives the pedals: one kind's rise
    /// changed alone changes that kind's lever, and no other position of any kind.
    #[test]
    fn each_kinds_handbrake_is_its_own() {
        let game = Settings::fixture();
        let slow = RiseFall {
            rise: 2.0,
            fall: 10.0,
        };
        // (A controller's, kind 1, is no figure.)
        for changed in [0, 2] {
            let mut mine = game;
            match changed {
                0 => mine.keys.handbrake = slow,
                _ => mine.wheel.handbrake = slow,
            }
            for (kind, raw) in asked_by_each().iter().enumerate() {
                let (a, b) = (after_20_ms(game, raw), after_20_ms(mine, raw));
                assert_eq!(a[..2], b[..2], "pedals, kind {kind}, changed {changed}");
                assert!((a[2] - 0.2).abs() < 1e-12, "{a:?}");
                let expected = if kind == changed { 0.04 } else { a[2] };
                assert!((b[2] - expected).abs() < 1e-12, "kind {kind}: {b:?}");
            }
        }
    }

    /// The keyboard law as it was before `key_rates` was factored out, on the frozen settings.
    fn legacy_key(s: &mut Rig, raw: &RawInput, speed: f64, dt: f64) {
        let v = speed.abs();
        let lock = s.car.full_lock_deg.max(5.0);
        let base = BASE_LOCK_DEG;
        let keys = &Settings::fixture().keys;
        let limit = key_steer_limit(v, lock, base, keys);
        let scale = limit / key_steer_limit(v, base, base, keys);
        let target = raw.steer.clamp(-1.0, 1.0) * limit;
        let turn_rate = scale * keys.steer.turn_in_speed / (1.0 + v / keys.steer.turn_in_halves_at);
        let centre_rate = scale * keys.steer.return_speed / (1.0 + v / keys.steer.return_halves_at);
        let towards_centre = target.abs() < s.hands.steer.abs() || target * s.hands.steer < 0.0;
        let rate = if towards_centre {
            centre_rate.max(turn_rate)
        } else {
            turn_rate
        };
        s.hands.steer = towards(s.hands.steer, target, rate, rate, dt);
    }

    /// A deterministic, busy driving sequence: (stick or key value, speed, rear slip angle)
    /// per millisecond, with taps, holds, slow sweeps, slides both ways and speeds from parking to
    /// 200 km/h.
    fn busy(n: usize) -> Vec<(f64, f64, f64)> {
        let mut x = 0x2545_f491_4f6c_dd1du64;
        let mut rnd = move || {
            x ^= x << 13;
            x ^= x >> 7;
            x ^= x << 17;
            (x >> 11) as f64 / (1u64 << 53) as f64
        };
        let (mut stick, mut hold) = (0.0, 0usize);
        (0..n)
            .map(|i| {
                if hold == 0 {
                    hold = 5 + (rnd() * 300.0) as usize;
                    stick = match (rnd() * 4.0) as u32 {
                        0 => 0.0,
                        1 => {
                            if rnd() < 0.5 {
                                1.0
                            } else {
                                -1.0
                            }
                        }
                        _ => rnd() * 2.0 - 1.0,
                    };
                }
                hold -= 1;
                let t = i as f64 * 0.001;
                let speed = 28.0 + 27.0 * (0.37 * t).sin();
                let ra = 0.25 * (0.9 * t).sin() * (0.23 * t).cos();
                (stick, speed, ra)
            })
            .collect()
    }

    #[test]
    fn wheel_and_keyboard_untouched_bit_for_bit() {
        // Keyboard: the same as before `key_rates` was factored out.
        let mut s = Rig::default();
        let mut r = s;
        for (k, (x, v, ra)) in busy(60_000).into_iter().enumerate() {
            let raw = RawInput {
                steer: x.round(),
                ..Default::default()
            };
            s.step(&raw, v, 0.0, ra);
            legacy_key(&mut r, &raw, v, 0.001);
            let bits = |r: &Rig| r.hands.steer.to_bits();
            assert_eq!(bits(&s), bits(&r), "key, step {k}");
        }
        // Wheel: as is.
        let mut s = Rig::default();
        for (x, v, ra) in busy(5_000) {
            let raw = RawInput {
                steer: x,
                direct_steer: true,
                ..Default::default()
            };
            assert_eq!(s.step(&raw, v, 0.0, ra).steer.to_bits(), x.to_bits());
        }
    }
}

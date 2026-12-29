//! The keyboard: rate-limited and speed-sensitive steering with self-centring, and pedals that
//! ramp. Its figures are data (`KeySettings`), the `settings` of the keyboard's device file
//! (`assets/controls/keyboard.json`), and every function here is given them: which settings a
//! run uses is decided in `controls::settings`.

use super::rate::{key_rate, towards, RiseFall};
use super::RawInput;
use crate::controls::{figures, CarSide};
use crate::data_file::FileError;
use std::sync::OnceLock;

/// How the keys move the controls. The game's own figures are assumed: carried unchanged from
/// the shaping before this module, no measured basis is recorded for them.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct KeySettings {
    pub steer: KeySteer,
    pub throttle: KeyThrottle,
    pub brake: KeyBrake,
    /// The handbrake, while the keys give the pedals (`Hands::step`).
    pub handbrake: RiseFall,
}

/// The steering keys. Rates and limits are road-wheel angles on the lock they are calibrated
/// on (`Hands::new`). Each figure is told in the table, `figures::KEYBOARD`. (Speeds are in m/s
/// here, in km/h in the file and on screen.)
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct KeySteer {
    pub turn_in_speed: f64,
    pub turn_in_halves_at: f64, // [m/s]
    /// Faster than turning in: the caster pulls the wheel back.
    pub return_speed: f64,
    pub return_halves_at: f64, // [m/s]
    pub reach_halves_at: f64,  // [m/s]
    /// Above 0, so there is always countersteer.
    pub least_reach: f64,
    pub reach_sharpness: f64,
    pub parking_lock_halves_at: f64, // [m/s]
    pub parking_lock_sharpness: f64,
}

/// The throttle key.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct KeyThrottle {
    pub full_press: f64,
    pub press_speed: f64,
    pub release_speed: f64,
}

/// The brake key.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct KeyBrake {
    /// Full pedal locks the rears (intended physics); a digital key presses most of the way,
    /// about the threshold of a hard stop.
    pub full_press: f64,
    pub press_speed: f64,
    pub release_speed: f64,
}

impl KeySettings {
    /// The settings of a keyboard's file, `file` its name for the errors, by the keyboard's
    /// table (`figures::KEYBOARD`).
    pub fn from_text(file: &str, text: &str) -> Result<KeySettings, FileError> {
        figures::KEYBOARD.from_text(file, text)
    }

    /// The game's own settings.
    pub fn built_in() -> &'static KeySettings {
        static KEYS: OnceLock<KeySettings> = OnceLock::new();
        KEYS.get_or_init(|| figures::KEYBOARD.read_game())
    }
}

/// Largest keyboard steering fraction at forward speed `v` [m/s] with `lock` [deg] at
/// full lock. The limits are road-wheel angles calibrated on the full lock `base` [deg]
/// (`Hands::new`), for every car. As a road-wheel angle: `base` when parking, falling as
/// 1/(1 + (v / `reach_halves_at`)^`reach_sharpness`), never below `least_reach` of `base`; a
/// rack with more lock adds its extra only at walking pace (fading as
/// 1/(1 + (v / `parking_lock_halves_at`)^`parking_lock_sharpness`)).
/// With the game's figures and 24.7 deg: 8.4 deg at 70 km/h, never below 4.4 deg; 0.3 of the
/// extra at 18 km/h, under 1 % from 50 km/h.
pub fn key_steer_limit(v: f64, lock: f64, base: f64, keys: &KeySettings) -> f64 {
    let k = &keys.steer;
    let lock = lock.max(5.0);
    let v = v.abs();
    let frac = (1.0 / (1.0 + raised(v / k.reach_halves_at, k.reach_sharpness))).max(k.least_reach);
    let fade = raised(v / k.parking_lock_halves_at, k.parking_lock_sharpness);
    let extra = (lock - base).max(0.0) / (1.0 + fade);
    (frac * (base / lock) + extra / lock).min(1.0)
}

/// `x` to the power `p`, a whole one by multiplying.
fn raised(x: f64, p: f64) -> f64 {
    if p.fract() == 0.0 {
        x.powi(p as i32)
    } else {
        x.powf(p)
    }
}

/// Keyboard steering at forward speed `v` [m/s] with `lock` [deg] at full lock: (limit,
/// turn rate, centring rate), rates in lock fractions per second. Limits and rates are
/// road-wheel angles calibrated on the lock `base` [deg], so more lock changes nothing at
/// speed (`key_steer_limit`); the rates are scaled with the limit so the time to reach
/// it is the same.
pub fn key_rates(v: f64, lock: f64, base: f64, keys: &KeySettings) -> (f64, f64, f64) {
    let k = &keys.steer;
    let limit = key_steer_limit(v, lock, base, keys);
    let scale = limit / key_steer_limit(v, base, base, keys);
    let turn_rate = scale * k.turn_in_speed / (1.0 + v / k.turn_in_halves_at);
    let centre_rate = scale * k.return_speed / (1.0 + v / k.return_halves_at);
    (limit, turn_rate, centre_rate)
}

/// The steering after one tick on the keys (`key_rates`), from `steer`; `base`: the lock the
/// limits are calibrated on [deg].
pub fn key_steer(
    steer: f64,
    raw: &RawInput,
    car: &CarSide,
    base: f64,
    keys: &KeySettings,
    dt: f64,
) -> f64 {
    let v = car.speed.abs();
    let lock = car.full_lock_deg.max(5.0);
    let (limit, turn_rate, centre_rate) = key_rates(v, lock, base, keys);
    let target = raw.steer.clamp(-1.0, 1.0) * limit;
    let rate = key_rate(steer, target, turn_rate, centre_rate);
    towards(steer, target, rate, rate, dt)
}

/// (throttle, brake) after one tick on keys, the throttle at most `limit` (0..1) of what the key
/// asks. How far a pedal key asks is in `raw` already (its `full_press`, where the keys are
/// read).
pub fn key_pedals(
    throttle: f64,
    brake: f64,
    limit: f64,
    raw: &RawInput,
    keys: &KeySettings,
    dt: f64,
) -> (f64, f64) {
    let (t, b) = (&keys.throttle, &keys.brake);
    let target = raw.throttle.clamp(0.0, 1.0) * limit;
    (
        towards(throttle, target, t.press_speed, t.release_speed, dt),
        towards(
            brake,
            raw.brake.clamp(0.0, 1.0),
            b.press_speed,
            b.release_speed,
            dt,
        ),
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::controls::device_file;
    use crate::controls::settings::{Settings, KEYBOARD_FIXTURE};
    use serde_json::{json, Value};

    /// The frozen figures, each written down here and nowhere else in the code. They never
    /// change: a new default is a change of the game's file alone.
    #[test]
    fn the_fixtures_figures() {
        let expected = KeySettings {
            steer: KeySteer {
                turn_in_speed: 2.2,
                turn_in_halves_at: 10.0,
                return_speed: 3.5,
                return_halves_at: 25.0,
                reach_halves_at: 14.0,
                least_reach: 0.18,
                reach_sharpness: 2.0,
                parking_lock_halves_at: 4.0,
                parking_lock_sharpness: 4.0,
            },
            throttle: KeyThrottle {
                full_press: 1.0,
                press_speed: 5.0,
                release_speed: 8.0,
            },
            brake: KeyBrake {
                full_press: 0.7,
                press_speed: 5.0,
                release_speed: 10.0,
            },
            handbrake: RiseFall {
                rise: 10.0,
                fall: 10.0,
            },
        };
        let read = KeySettings::from_text("keyboard.json", KEYBOARD_FIXTURE);
        assert_eq!(read, Ok(expected));
        assert_eq!(Settings::fixture().keys, expected);
    }

    /// The keys' law on the frozen figures is the one they were written down for, its figures
    /// and powers in the code, bit for bit: over speeds to 250 km/h and locks from a short
    /// rack's to the drift setup's.
    #[test]
    fn the_law_with_its_figures_written_out() {
        let base = crate::controls::shaping::BASE_LOCK_DEG;
        let keys = Settings::fixture().keys;
        for lock in [3.0, 20.0, base, 33.0, 48.2] {
            for v in (0..=280).map(|i| 0.25 * i as f64) {
                let reach = |lock: f64| {
                    let lock = lock.max(5.0);
                    let frac = (1.0 / (1.0 + (v / 14.0).powi(2))).max(0.18);
                    let extra = (lock - base).max(0.0) / (1.0 + (v / 4.0).powi(4));
                    (frac * (base / lock) + extra / lock).min(1.0)
                };
                let (limit, scale) = (reach(lock), reach(lock) / reach(base));
                let turn = scale * 2.2 / (1.0 + v / 10.0);
                let centre = scale * 3.5 / (1.0 + v / 25.0);
                let r = key_rates(v, lock, base, &keys);
                assert_eq!(
                    [r.0, r.1, r.2].map(f64::to_bits),
                    [limit, turn, centre].map(f64::to_bits),
                    "lock {lock}, {v} m/s"
                );
            }
        }
        // (A power between two whole ones.)
        assert!((raised(2.0, 2.5) - 32f64.sqrt()).abs() < 1e-12);
    }

    /// The frozen file with one edit, read.
    fn edited(edit: impl Fn(&mut Value)) -> Result<KeySettings, FileError> {
        let text = device_file::edited(KEYBOARD_FIXTURE, edit);
        KeySettings::from_text("keyboard.json", &text)
    }

    #[test]
    fn a_wrong_file_is_refused_with_its_field() {
        let remove = |v: &mut Value, k: &str| {
            v.as_object_mut().unwrap().remove(k).expect("in the file");
        };
        // (A missing field is named with the object it is missing from.)
        let e = edited(|v| remove(&mut v["settings"]["brake"], "press_speed")).unwrap_err();
        assert_eq!(e.field, "settings.brake");
        assert!(e.what.contains("\"press_speed\" is missing"), "{e}");
        let e = edited(|v| remove(v, "settings")).unwrap_err();
        assert!(e.what.contains("\"settings\" is missing"), "{e}");

        let e = edited(|v| v["kind"] = json!("wheel")).unwrap_err();
        assert_eq!((e.file.as_str(), e.field.as_str()), ("keyboard.json", "kind"));
    }

    /// Sections this does not read are let through.
    #[test]
    fn what_a_file_may_hold() {
        let k = edited(|v| v["bindings"] = json!({ "brake": ["KeyS"] })).unwrap();
        assert_eq!(k, Settings::fixture().keys);
    }

    /// Written and read again, the game's figures and the frozen ones are the same to the bit;
    /// what else the file holds stays, and it says what it was made from.
    #[test]
    fn a_file_written_reads_back_the_same() {
        let kind = &figures::KEYBOARD;
        for text in [kind.text, KEYBOARD_FIXTURE] {
            let keys = KeySettings::from_text("keyboard.json", text).unwrap();
            let own = device_file::edited(kind.text, |v| v["name"] = json!("Mine"));
            let out = kind.to_text(Some(&own), &keys);
            assert_eq!(KeySettings::from_text("keyboard.json", &out), Ok(keys));
            let v: Value = serde_json::from_str(&out).unwrap();
            assert_eq!((&v["name"], &v["made_from"]["file"]), (&json!("Mine"), &json!("keyboard")));
            assert!(v["made_from"]["revision"].is_number(), "{out}");
        }
    }

    /// One figure changed changes that and nothing else: the brake's rise, pressed for 20 ms
    /// and let go.
    #[test]
    fn the_brakes_rise_is_its_own() {
        let game = Settings::fixture().keys;
        let mut slow = game;
        slow.brake.press_speed = game.brake.press_speed / 2.0;
        let on = RawInput {
            throttle: 1.0,
            brake: 1.0,
            ..Default::default()
        };
        let (mut a, mut b) = ((0.0, 0.0), (0.0, 0.0));
        for _ in 0..20 {
            a = key_pedals(a.0, a.1, 1.0, &on, &game, 0.001);
            b = key_pedals(b.0, b.1, 1.0, &on, &slow, 0.001);
            assert_eq!(a.0, b.0, "the throttle");
        }
        let (fast, half) = (0.02 * game.brake.press_speed, 0.02 * slow.brake.press_speed);
        assert!((a.1 - fast).abs() < 1e-12, "{}", a.1);
        assert!((b.1 - half).abs() < 1e-12, "{}", b.1);
        // Let go from the same place: both fall alike.
        let off = RawInput::default();
        assert_eq!(
            key_pedals(a.0, 0.5, 1.0, &off, &game, 0.001),
            key_pedals(a.0, 0.5, 1.0, &off, &slow, 0.001)
        );
        assert_eq!(
            key_rates(20.0, 30.0, 24.7, &game),
            key_rates(20.0, 30.0, 24.7, &slow)
        );
    }
}

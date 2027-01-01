//! The traction aid, the player's (`Aids::traction`): a layer over the throttle, whichever
//! kind of device gave it. It gives a ceiling from the driven wheels' slip and knows no
//! device; `Hands::step` decides whose throttle goes under it, today the keys' alone. Its
//! figures are data (`AidSettings`), the `settings` of the aids' own file
//! (`assets/controls/aids.json`), which is the player's as the aid is, not a device's.

use crate::figures;
use m7_files::data_file::FileError;
use std::sync::OnceLock;

/// How the driver's aids act, when they are on (which are is `Aids`). The game's own figures
/// are assumed: carried unchanged from the shaping before this module, no measured basis is
/// recorded for them.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct AidSettings {
    pub traction: TractionSettings,
}

/// The traction aid: how it moves the throttle's ceiling (1: the whole pedal).
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct TractionSettings {
    /// Slip ratio of the driven wheels above which it backs the throttle off.
    pub slip: f64,
    /// How fast the ceiling comes down just above that slip [1/s].
    pub ease: f64,
    /// How much faster for each 1 of slip ratio beyond it [1/s].
    pub ease_per_slip: f64,
    /// The fastest it comes down [1/s].
    pub ease_limit: f64,
    /// How fast it goes up again while the wheels grip [1/s].
    pub give_back: f64,
    /// The lowest it goes (0..1].
    pub floor: f64,
}

impl AidSettings {
    /// The settings of an aids' file, `file` its name for the errors, by the aids'
    /// table (`figures::AIDS`).
    pub fn from_text(file: &str, text: &str) -> Result<AidSettings, FileError> {
        figures::AIDS.from_text(file, text)
    }

    /// The game's own settings.
    pub fn built_in() -> &'static AidSettings {
        static AIDS: OnceLock<AidSettings> = OnceLock::new();
        AIDS.get_or_init(|| figures::AIDS.read_game())
    }
}

/// The traction aid's throttle ceiling after one tick, from `cap`: eased back while the
/// driven wheels spin (`rear_slip`), given back when they grip, 1 with the aid off.
pub fn throttle_cap(
    cap: f64,
    traction: bool,
    rear_slip: f64,
    k: &TractionSettings,
    dt: f64,
) -> f64 {
    if traction {
        let cap = if rear_slip > k.slip {
            cap - (k.ease + k.ease_per_slip * (rear_slip - k.slip)).min(k.ease_limit) * dt
        } else {
            cap + k.give_back * dt
        };
        cap.clamp(k.floor, 1.0)
    } else {
        1.0
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::device_file;
    use crate::settings::{Settings, AIDS_FIXTURE};
    use serde_json::{json, Value};

    /// The frozen figures, each written down here and nowhere else in the code. They never
    /// change: a new default is a change of the game's file alone.
    #[test]
    fn the_fixtures_figures() {
        let expected = AidSettings {
            traction: TractionSettings {
                slip: 0.12,
                ease: 2.0,
                ease_per_slip: 20.0,
                ease_limit: 8.0,
                give_back: 1.2,
                floor: 0.1,
            },
        };
        let read = AidSettings::from_text("aids.json", AIDS_FIXTURE);
        assert_eq!(read, Ok(expected));
        assert_eq!(Settings::fixture().aids, expected);
    }

    #[test]
    fn a_wrong_file_is_refused_with_its_field() {
        let refused = |edit: fn(&mut Value)| {
            let text = device_file::edited(AIDS_FIXTURE, edit);
            AidSettings::from_text("aids.json", &text).unwrap_err()
        };
        let e = refused(|v| v["settings"]["traction"] = json!({ "acts_above_slip": 0.12 }));
        assert_eq!(e.field, "settings.traction");
        assert!(e.what.contains("\"throttle_cut_speed\" is missing"), "{e}");
        let e = refused(|v| v["settings"]["traction"]["give_back_speed"] = json!(0));
        assert_eq!(e.field, "settings.traction.give_back_speed");
        // (A ceiling that cannot go under the whole pedal is fair; one above it is not.)
        let e = refused(|v| v["settings"]["traction"]["least_throttle"] = json!(1.5));
        assert_eq!(e.field, "settings.traction.least_throttle");
        assert_eq!(refused(|v| v["kind"] = json!("keyboard")).field, "kind");
    }

    /// The slip alone changed moves where the aid begins, not how fast it gives back or how
    /// low it goes, and nothing with the aid off.
    #[test]
    fn the_slip_is_where_it_begins() {
        let game = Settings::fixture().aids.traction;
        let late = TractionSettings {
            slip: 2.0 * game.slip,
            ..game
        };
        let between = 1.5 * game.slip;
        let after = |k: &TractionSettings, slip: f64| throttle_cap(0.5, true, slip, k, 0.001);
        assert!(after(&game, between) < 0.5);
        assert!(after(&late, between) > 0.5);
        assert_eq!(after(&game, 0.0), after(&late, 0.0));
        let low = |k: &TractionSettings| throttle_cap(k.floor, true, 1.0, k, 0.001);
        assert_eq!(low(&game), low(&late));
        assert_eq!(throttle_cap(0.5, false, 1.0, &late, 0.001), 1.0);
    }
}

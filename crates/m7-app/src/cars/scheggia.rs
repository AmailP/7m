//! The roadster: the open-wheel roadster (`assets/cars/scheggia/car.ron`), the
//! first car, drawn from its file (`car_view::Body::File`). Its setups are the setups folder
//! itself and its files are written as before there was a second car.

use super::{Axle, CarCamera, CarDef, CarKind, EngineVoice, LookBack};

/// Its steering wheel's rotation for the full lock, lock to lock [deg]: about 1.7 turns, the
/// same as the wheel settings' default (`wheel::WheelSettings`). An assumed figure: no
/// measured basis is recorded for it.
const WHEEL_TURN_DEG: f64 = 612.0;

pub static DEF: CarDef = CarDef {
    kind: CarKind::Scheggia,
    key: "scheggia",
    label: "la Scheggia",
    engines: &[("2.0", "2.0 l / 180 bhp"), ("1.6", "1.6 l / 135 bhp")],
    tyres: &["road-track"],
    engine_hint: "\"2.0\" (2.0 l / 180 bhp) or \"1.6\" (1.6 l / 135 bhp)",
    shape: |_| &crate::contact::SCHEGGIA_SHAPE,
    // Driver's eyes in the right-hand seat, inside the helmet.
    camera: || CarCamera {
        chase_back: 6.0,
        chase_up: 2.1,
        chase_look: 0.7,
        chase_ahead: 2.0,
        eye: [-0.27, 0.97, 0.24],
        look_back: LookBack::SEATED,
    },
    speedo: (240.0, 40.0),
    // The 2.0 l twin-cam on open exhausts: deep, burbling, hard-edged on load.
    voice: EngineVoice {
        orders: [0.55, 0.30, 0.18, 0.15],
        edge: 3.0,
        hiss: 0.25,
        volume: 0.18,
        pulse: 0.0,
    },
    wheel_turn: |_| WHEEL_TURN_DEG,
    // Rack travel scales the 24.7 deg of the base car.
    autodrive_full_lock: Some(|p| (24.7 * p.steering.rack_travel / 0.050).to_radians()),
    setups_subdir: None,
    builtin_setups: crate::control::BUILTIN_SETUPS,
    body: crate::car_view::Body::File(None),
    // (Its file's.)
    paint: None,
    drawn_tyre: None,
    traction_axle: Axle::Rear,
    tunables: Vec::new,
    hidden_tunables: &[],
    tunable_ranges: &[],
    options: &[],
    // (The self-test's own lines are the roadster's.)
    selftest: None,
};

/// Road-wheel angle at full lock with this car's default rack [deg] (24.7), from the
/// physics: the lock the keys' limits and rates and the stick's flick are calibrated on, for
/// every car (`controls::shaping::Hands::new`). Computed once, at the first call: it builds
/// the car.
pub fn keys_base_lock_deg() -> f64 {
    static LOCK: std::sync::OnceLock<f64> = std::sync::OnceLock::new();
    *LOCK.get_or_init(|| {
        m7_physics::Car::new(CarKind::Scheggia.params())
            .info()
            .full_lock_deg
            .abs()
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The shaping's own tests, which name no car, use this car's lock written down: it is the
    /// computed one, to the bit where it was computed (as the shaping's parity record,
    /// `controls_parity`), elsewhere within what another maths library changes.
    #[test]
    fn the_shaping_is_calibrated_on_this_cars_full_lock() {
        use crate::controls::shaping::TEST_BASE_LOCK_DEG;
        let lock = keys_base_lock_deg();
        assert!((lock - 24.7).abs() < 0.01, "default lock {lock:.2}");
        assert!(
            (lock - TEST_BASE_LOCK_DEG).abs() < 1e-9,
            "the physics gives {lock:?}, the shaping's tests have {TEST_BASE_LOCK_DEG:?}"
        );
        if cfg!(all(target_os = "macos", target_arch = "aarch64")) {
            assert_eq!(
                lock.to_bits(),
                TEST_BASE_LOCK_DEG.to_bits(),
                "the physics gives {lock:?}, the shaping's tests have {TEST_BASE_LOCK_DEG:?}"
            );
        }
    }
}

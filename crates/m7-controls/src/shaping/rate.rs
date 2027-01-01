//! Rates shared by the kinds of device: a value moved towards its target at a limited rate,
//! and how fast hands turn a steering wheel.

/// How fast a pedal or the handbrake follows what is asked of it, a figure of each kind of
/// device: the whole travel is 1, so 5 is a fifth of a second for all of it.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct RiseFall {
    /// Travel per second while more is asked [1/s].
    pub rise: f64,
    /// Travel per second while less is asked [1/s].
    pub fall: f64,
}

/// `x` moved towards `target` for `dt` seconds, at most `up` per second when rising and
/// `down` when falling.
pub fn towards(x: f64, target: f64, up: f64, down: f64, dt: f64) -> f64 {
    if target > x {
        (x + up * dt).min(target)
    } else {
        (x - down * dt).max(target)
    }
}

/// The rate from `steer` towards `target`, on the keys: the
/// centring rate (or the turn rate if faster) when the wheel moves back towards or through
/// the centre.
pub fn key_rate(steer: f64, target: f64, turn_rate: f64, centre_rate: f64) -> f64 {
    let towards_centre = target.abs() < steer.abs() || target * steer < 0.0;
    if towards_centre {
        centre_rate.max(turn_rate)
    } else {
        turn_rate
    }
}

/// The steering rate in lock fractions per second of hands that turn the steering wheel at
/// `hand_speed` [deg/s], on a wheel of `wheel_turn` degrees lock to lock.
pub fn hand_rate_for(hand_speed: f64, wheel_turn: f64) -> f64 {
    hand_speed / (wheel_turn / 2.0)
}

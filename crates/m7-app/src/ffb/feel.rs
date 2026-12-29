//! The feel stage: from what the car does to the steering to a force for the wheel's motor.
//! Pure code (no Bevy, no HID, no clocks), the same on every system.
//!
//! The force, driving, is the car's steering-column torque (`SimCar::steer_torque`: the
//! tie-rod forces along the rack times the rack travel per radian of steering wheel,
//! low-passed at 35 Hz), scaled by the strength and the wheel's peak torque:
//! `demand = torque [Nm] * strength / peak [Nm]`, a fraction of the motor. Strength 1.0
//! is the car's torque 1:1 up to what the wheel can give. Then, in order:
//! - the **soft limit** under the **force limit** (`limit`, the most the wheel is asked
//!   for while driving): linear up to `SOFT_KNEE` x limit, then a smooth approach to the
//!   limit (so nothing is flat-clipped);
//! - near standstill the **standstill centring** aid takes over, blended by speed: the
//!   tyre model gives no usable torque below walking pace;
//! - **damping**, against the wheel's speed: it stands in for the column friction the
//!   steering model lacks;
//! - the hard cap, then the **minimum force** (lifts small forces past the motor's
//!   deadband).
//!
//! Bit for bit on every system: the maths here uses the pure-Rust `libm` (`tanhf`), not
//! the platform's library, whose results may differ in the last bit between systems.
//! Everything else is exactly rounded (+ - * /, sqrt, abs, clamp, round, fract).

use super::classic_hid::G29_PEAK_NM;
use serde_json::{json, Value};

/// Largest force we ever command (fraction of the motor's full force). A design choice
/// kept from before, with no derived basis.
pub const HARD_CAP: f32 = 0.85;
/// The soft limit's knee, as a share of the force limit: up to here the force is the
/// car's torque, scaled 1:1. A design choice kept from before, with no derived basis.
pub const SOFT_KNEE: f32 = 0.6;
/// Force limit's range and default (0.5: the old default strength, which was the
/// ceiling of the driving force).
pub const LIMIT_MIN: f32 = 0.05;
pub const LIMIT_MAX: f32 = 1.0;
pub const DEFAULT_LIMIT: f32 = 0.5;
/// Largest strength (2: twice the car's torque, for weak wheels and light cars).
pub const STRENGTH_MAX: f32 = 2.0;
/// Largest damping [motor fraction per rad/s].
pub const DAMPING_MAX: f32 = 0.5;
/// Largest standstill centring [motor fraction at full lock].
pub const CENTRING_MAX: f32 = 0.3;
/// Largest minimum force [motor fraction].
pub const MIN_FORCE_MAX: f32 = 0.3;
/// The standstill centring's friction part to its spring part (0.08 to 0.12 since the
/// aid was first tuned by hand; kept).
const CENTRING_FRICTION: f32 = 0.08 / 0.12;

// ---- Settings written by earlier versions ----------------------------------------------
//
// Before this law, the force was `soft_clip(torque * gain / 2.1 Nm) * strength`, the
// damping and the standstill aid also multiplied by `strength` (a spring of 0.12 at full
// lock); 2.1 Nm was the G29's torque, without a stated basis. The old strength was two
// things at once: the scale and the ceiling of the driving force. Old files are mapped to
// the two settings it now is (strength = gain x strength x 2.3 / 2.1, force limit =
// strength): the old law reparametrised, so the force is the same as before at every
// torque for an old strength of 0.05 to 1 and a gain x strength up to 1.82. Outside
// that the new settings' ranges clamp: an old strength under 0.05 (but not 0) gets the
// smallest force limit, 0.05, so its ceiling is higher than before; a hand-edited gain x
// strength above 1.82 gets strength 2 and is weaker than before.

/// The old law's torque scale [Nm].
const OLD_SCALE_NM: f32 = 2.1;
/// The old defaults.
const OLD_STRENGTH: f32 = 0.5;
const OLD_GAIN: f32 = 0.15;
const OLD_DAMPING: f32 = 0.03;
/// The old standstill spring at full lock (times the old strength).
const OLD_CENTRING: f32 = 0.12;

/// The strength that gives the old law's scale on the G29 family, the only wheels old
/// files were written for.
fn mapped_strength(gain: f32, strength: f32) -> f32 {
    gain * strength * G29_PEAK_NM / OLD_SCALE_NM
}

/// Default strength: the old defaults, mapped (0.15 x 0.5 x 2.3 / 2.1 = 0.082: 1 Nm at
/// the car is 3.6 % of the G29's motor).
pub const DEFAULT_STRENGTH: f32 = OLD_GAIN * OLD_STRENGTH * G29_PEAK_NM / OLD_SCALE_NM;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct FfbSettings {
    /// On, from the first start: the direction is the one `classic_hid::encode_force` takes.
    pub enabled: bool,
    /// The player has had a say: answered the direction test, or set the switch or the direction.
    /// A saved "off" counts only with it: versions up to 0.3.0 wrote "off" for every wheel whose
    /// direction had not been tried, and let it be switched off only after that. (They also
    /// wrote so when a tried direction was changed again: such a file cannot be told apart.)
    pub confirmed: bool,
    /// Strength: motor fraction = column torque [Nm] x strength / the wheel's peak torque
    /// [Nm]. 1.0: the car's torque 1:1 up to the wheel's capacity. 0..`STRENGTH_MAX`.
    pub strength: f32,
    /// Force limit: the most the wheel is asked for while driving [motor fraction],
    /// `LIMIT_MIN`..`LIMIT_MAX`; the soft limit starts at `SOFT_KNEE` of it.
    pub limit: f32,
    /// Damping [motor fraction per rad/s of wheel speed], 0..`DAMPING_MAX`: stands in for
    /// the column friction the steering model lacks.
    pub damping: f32,
    /// Smallest non-zero force (motor deadband compensation), 0..`MIN_FORCE_MAX`.
    pub min_force: f32,
    /// Flip the force direction (the direction test's answer "reversed", or the tab's box).
    pub invert: bool,
    /// Aid: slide rumble on.
    pub rumble_on: bool,
    /// Slide rumble: peak amplitude of the vibration added while the rear axle slides,
    /// fraction of full motor force, 0..`RUMBLE_MAX`.
    pub slide_rumble: f32,
    /// Aid: standstill centring on.
    pub centring_on: bool,
    /// Standstill centring: spring at full lock [motor fraction], 0..`CENTRING_MAX`, with
    /// a friction part of `CENTRING_FRICTION` of it.
    pub centring: f32,
}

impl Default for FfbSettings {
    fn default() -> Self {
        FfbSettings {
            enabled: true,
            confirmed: false,
            strength: DEFAULT_STRENGTH,
            limit: DEFAULT_LIMIT,
            // The old defaults mapped: 0.03 x 0.5 and 0.12 x 0.5.
            damping: 0.015,
            min_force: 0.0,
            invert: false,
            rumble_on: true,
            slide_rumble: 0.12,
            centring_on: true,
            centring: 0.06,
        }
    }
}

impl FfbSettings {
    /// The player's switch.
    pub fn switch(&mut self, on: bool) {
        self.enabled = on;
        self.confirmed = true;
    }

    /// The other direction, by the player: it pulled the wrong way.
    pub fn reverse(&mut self) {
        self.invert = !self.invert;
        self.confirmed = true;
    }

    /// The settings as saved. The law's values have keys of their own (`car_strength`,
    /// `damping_abs`), so a file is never read with the other law's meaning.
    pub fn to_json(&self) -> Value {
        json!({"enabled": self.enabled, "confirmed": self.confirmed,
               "car_strength": self.strength, "force_limit": self.limit,
               "damping_abs": self.damping,
               "min_force": self.min_force, "invert": self.invert,
               "rumble_on": self.rumble_on, "slide_rumble": self.slide_rumble,
               "centring_on": self.centring_on, "centring": self.centring})
    }

    pub fn from_json(v: &Value) -> FfbSettings {
        let d = FfbSettings::default();
        let f = |k: &str, d: f32| {
            v.get(k)
                .and_then(|x| x.as_f64())
                .map(|x| x as f32)
                .unwrap_or(d)
        };
        let b = |k: &str, d: bool| v.get(k).and_then(|x| x.as_bool()).unwrap_or(d);
        let confirmed = b("confirmed", d.confirmed);
        let (strength, limit, damping, centring, centring_on, rumble_on) =
            if v.get("car_strength").is_some() {
                (
                    f("car_strength", d.strength),
                    f("force_limit", d.limit),
                    f("damping_abs", d.damping),
                    f("centring", d.centring),
                    b("centring_on", d.centring_on),
                    b("rumble_on", d.rumble_on),
                )
            } else {
                // Written by an earlier version (or empty): the old law's values, mapped.
                let s = f("strength", OLD_STRENGTH).clamp(0.0, 1.0);
                let gain = f("gain", OLD_GAIN).clamp(0.0, 2.0);
                let damping = f("damping", OLD_DAMPING).clamp(0.0, 0.5);
                (
                    mapped_strength(gain, s),
                    s,
                    damping * s,
                    OLD_CENTRING * s,
                    true,
                    true,
                )
            };
        FfbSettings {
            enabled: b("enabled", d.enabled) || !confirmed,
            confirmed,
            strength: strength.clamp(0.0, STRENGTH_MAX),
            limit: limit.clamp(LIMIT_MIN, LIMIT_MAX),
            damping: damping.clamp(0.0, DAMPING_MAX),
            min_force: f("min_force", d.min_force).clamp(0.0, MIN_FORCE_MAX),
            invert: b("invert", d.invert),
            rumble_on,
            slide_rumble: f("slide_rumble", d.slide_rumble).clamp(0.0, RUMBLE_MAX),
            centring_on,
            centring: centring.clamp(0.0, CENTRING_MAX),
        }
    }
}

/// The soft limit's shape (the old soft clip, unchanged): linear up to `SOFT_KNEE`, then a
/// tanh approach to 1 (detail near the limit survives instead of flattening; slope 1 at
/// the knee).
pub fn soft_shape(x: f32) -> f32 {
    let a = x.abs();
    if a <= SOFT_KNEE {
        x
    } else {
        let room = 1.0 - SOFT_KNEE;
        x.signum() * (SOFT_KNEE + room * libm::tanhf((a - SOFT_KNEE) / room))
    }
}

/// The soft limit under a force limit: `limit x soft_shape(x / limit)`, linear up to
/// `SOFT_KNEE x limit`, then approaching `limit`.
pub fn soft_limit(x: f32, limit: f32) -> f32 {
    limit * soft_shape(x / limit)
}

/// What the car does to the steering this frame.
#[derive(Clone, Copy, Debug, Default)]
pub struct FfbInput {
    /// Steering torque [Nm], positive pushes the wheel to the right (car frame).
    pub torque_nm: f32,
    /// Car speed [m/s].
    pub speed: f32,
    /// Steering position, −1..1 of lock (right positive).
    pub steer: f32,
    /// Steering-wheel speed [rad/s], right positive.
    pub wheel_rate: f32,
}

/// One frame of the feel stage.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Feel {
    /// What the car asks of the motor before the soft limit [motor fraction].
    pub demand: f32,
    /// The force limit in use [motor fraction].
    pub limit: f32,
    /// Weight of the driving force against the standstill aid (0 parked, 1 from 3 m/s).
    pub weight: f32,
    /// Force to send, −1..1 of the motor, right positive.
    pub target: f32,
}

impl Feel {
    /// The car asks for more than the wheel's linear range while driving (the driving
    /// force weighs at least half): the soft limit is shaping the force.
    pub fn limited(&self) -> bool {
        self.weight >= 0.5 && self.demand.abs() > SOFT_KNEE * self.limit
    }
}

/// The force for this frame on a wheel of `peak_nm`.
pub fn feel(i: &FfbInput, s: &FfbSettings, peak_nm: f32) -> Feel {
    let demand = if peak_nm > 0.0 {
        i.torque_nm * s.strength / peak_nm
    } else {
        0.0
    };
    let limit = s.limit.clamp(LIMIT_MIN, LIMIT_MAX);
    let drive = soft_limit(demand, limit);
    let park = if s.centring_on {
        -s.centring * i.steer - s.centring * CENTRING_FRICTION * libm::tanhf(2.0 * i.wheel_rate)
    } else {
        0.0
    };
    let w = ((i.speed.abs() - 0.5) / 2.5).clamp(0.0, 1.0);
    let mut f =
        (w * drive + (1.0 - w) * park - s.damping * i.wheel_rate).clamp(-HARD_CAP, HARD_CAP);
    if !f.is_finite() {
        f = 0.0;
    } else if f.abs() > 0.002 && s.min_force > 0.0 {
        f = f.signum() * (s.min_force + (1.0 - s.min_force) * f.abs()).min(HARD_CAP);
    }
    Feel {
        demand,
        limit,
        weight: w,
        target: f,
    }
}

/// The target force alone (see `feel`).
#[cfg(test)]
pub fn target_force(i: &FfbInput, s: &FfbSettings, peak_nm: f32) -> f32 {
    feel(i, s, peak_nm).target
}

// ---- Clipping shown ---------------------------------------------------------------------

/// The clipping meter's window [s]. Chosen (long enough to span a corner, short enough to
/// follow a change of strength), no derived basis.
pub const CLIP_WINDOW_S: f32 = 5.0;
const CLIP_BUCKETS: usize = 50;
const CLIP_BUCKET_S: f32 = CLIP_WINDOW_S / CLIP_BUCKETS as f32;

/// Share of the last `CLIP_WINDOW_S` spent limited, in 0.1 s buckets (the oldest falls
/// out whole, so the window covers 4.9 to 5 s).
#[derive(Clone, Debug)]
pub struct ClipMeter {
    limited: [f32; CLIP_BUCKETS],
    total: [f32; CLIP_BUCKETS],
    at: usize,
}

impl Default for ClipMeter {
    fn default() -> Self {
        ClipMeter {
            limited: [0.0; CLIP_BUCKETS],
            total: [0.0; CLIP_BUCKETS],
            at: 0,
        }
    }
}

impl ClipMeter {
    /// One frame of `dt` seconds, limited or not; returns the share.
    pub fn feed(&mut self, dt: f32, limited: bool) -> f32 {
        let mut dt = if dt.is_finite() {
            dt.clamp(0.0, CLIP_WINDOW_S)
        } else {
            0.0
        };
        while dt > 0.0 {
            let room = CLIP_BUCKET_S - self.total[self.at];
            if room <= 0.0 {
                self.at = (self.at + 1) % CLIP_BUCKETS;
                self.limited[self.at] = 0.0;
                self.total[self.at] = 0.0;
                continue;
            }
            let take = dt.min(room);
            self.total[self.at] += take;
            if limited {
                self.limited[self.at] += take;
            }
            dt -= take;
        }
        self.share()
    }

    /// Share (0..1) of the window spent limited (0 before any time).
    pub fn share(&self) -> f32 {
        let t: f32 = self.total.iter().sum();
        if t > 0.0 {
            (self.limited.iter().sum::<f32>() / t).clamp(0.0, 1.0)
        } else {
            0.0
        }
    }
}

// ---- Slide rumble ----------------------------------------------------------------------
//
// An aid, not physics. A real driver feels the rear step out through the seat before the
// car has rotated far. The wheel is the only thing that touches a sim driver, so a rear
// slide adds a small vibration (25-35 Hz, growing with the slip) on top of the steering
// force. It is made on the writer thread (500 Hz loop), after the 35 Hz low-pass of the
// steering torque and after the slew limit, so neither smooths it away.

/// Largest slide-rumble setting (fraction of full motor force).
pub const RUMBLE_MAX: f32 = 0.3;
/// Mean rear slip angle where the rumble (and the HUD "SLIDE" tag) starts [deg].
pub const REAR_SLIDE_DEG: f32 = 7.0;
/// ... and where it reaches full amplitude [deg].
const REAR_SLIDE_FULL_DEG: f32 = 15.0;
/// Mean rear slip ratio where the rumble starts / is full (wheelspin or lock-up).
const REAR_KAPPA_FROM: f32 = 0.25;
const REAR_KAPPA_FULL: f32 = 0.6;
/// Horizontal speed where the rumble starts / is allowed in full [m/s].
const RUMBLE_SPEED_FROM: f32 = 2.0;
const RUMBLE_SPEED_FULL: f32 = 4.0;
/// Rumble frequency at the onset and at full slide [Hz].
pub const RUMBLE_HZ: (f32, f32) = (25.0, 35.0);

/// Mean slip angle [rad] and mean slip ratio of the rear axle.
pub fn rear_slip(t: &m7_physics::Telemetry) -> (f32, f32) {
    let w = &t.wheels;
    (
        0.5 * (w[2].alpha + w[3].alpha) as f32,
        0.5 * (w[2].kappa + w[3].kappa) as f32,
    )
}

/// Rear slide -> (amplitude, frequency [Hz]) of the rumble. `speed` is the car's
/// horizontal speed [m/s]; `setting` the peak amplitude from the settings. Zero below the
/// thresholds, when stopped, or for non-finite input.
pub fn slide_rumble(rear_alpha: f32, rear_kappa: f32, speed: f32, setting: f32) -> (f32, f32) {
    if !(rear_alpha.is_finite() && rear_kappa.is_finite() && speed.is_finite()) {
        return (0.0, RUMBLE_HZ.0);
    }
    let a =
        (rear_alpha.abs().to_degrees() - REAR_SLIDE_DEG) / (REAR_SLIDE_FULL_DEG - REAR_SLIDE_DEG);
    let k = (rear_kappa.abs() - REAR_KAPPA_FROM) / (REAR_KAPPA_FULL - REAR_KAPPA_FROM);
    let x = a.max(k).clamp(0.0, 1.0);
    let gate = ((speed.abs() - RUMBLE_SPEED_FROM) / (RUMBLE_SPEED_FULL - RUMBLE_SPEED_FROM))
        .clamp(0.0, 1.0);
    // sqrt: clearly there soon after the onset, then growing more slowly.
    let amp = setting.clamp(0.0, RUMBLE_MAX) * x.sqrt() * gate;
    (amp, RUMBLE_HZ.0 + (RUMBLE_HZ.1 - RUMBLE_HZ.0) * x)
}

/// The law before the force limit and the derived scale, as it was written (`soft_clip`
/// to 1 times the strength; damping and the parked aid times the strength; std `tanh`),
/// for the tests that check old settings give the old force.
#[cfg(test)]
pub fn old_target(i: &FfbInput, strength: f32, gain: f32, damping: f32) -> f32 {
    let x = i.torque_nm * gain / 2.1;
    let drive = if x.abs() <= 0.6 {
        x
    } else {
        x.signum() * (0.6 + 0.4 * ((x.abs() - 0.6) / 0.4).tanh())
    };
    let park = -0.12 * i.steer - 0.08 * (i.wheel_rate * 2.0).tanh();
    let w = ((i.speed.abs() - 0.5) / 2.5).clamp(0.0, 1.0);
    let f = w * drive + (1.0 - w) * park - damping * i.wheel_rate;
    (f * strength).clamp(-HARD_CAP, HARD_CAP)
}

#[cfg(test)]
mod tests {
    use super::*;

    const PEAK: f32 = G29_PEAK_NM;

    fn driving(nm: f32) -> FfbInput {
        FfbInput {
            torque_nm: nm,
            speed: 15.0,
            ..Default::default()
        }
    }

    #[test]
    fn soft_limit_shape() {
        // Linear to the knee (0.6 of the limit), then rising towards the limit without
        // reaching it.
        assert_eq!(soft_limit(0.3, 1.0), 0.3);
        assert_eq!(soft_limit(-0.6, 1.0), -0.6);
        let a = soft_limit(0.7, 1.0);
        assert!(a > 0.6 && a < 0.7, "{a}");
        assert!(soft_limit(1.5, 1.0) > soft_limit(1.2, 1.0), "still rising");
        assert!(soft_limit(10.0, 1.0) <= 1.0 && soft_limit(10.0, 1.0) > 1.0 - 1e-4);
        assert_eq!(soft_limit(-10.0, 1.0), -soft_limit(10.0, 1.0));
        // Under a limit of 0.5: knee at 0.3, approaching 0.5.
        assert_eq!(soft_limit(0.25, 0.5), 0.25);
        let b = soft_limit(0.4, 0.5);
        assert!(b > 0.3 && b < 0.4, "{b}");
        assert!(soft_limit(5.0, 0.5) <= 0.5 && soft_limit(5.0, 0.5) > 0.5 - 1e-4);
        // Slope 1 at the knee: no corner.
        let e = 1e-3;
        let slope = (soft_limit(SOFT_KNEE + e, 1.0) - SOFT_KNEE) / e;
        assert!((slope - 1.0).abs() < 0.01, "{slope}");
    }

    #[test]
    fn scaling_damping_centring_min_force() {
        let s = FfbSettings {
            strength: 1.0,
            limit: 1.0,
            damping: 0.0,
            ..Default::default()
        };
        let at = |nm: f32| target_force(&driving(nm), &s, PEAK);
        // Strength 1: the car's torque 1:1 on a 2.3 Nm wheel. Aligning torque with the car
        // steered right is negative: the wheel is pulled left.
        assert!(
            (at(-1.15) + 0.5).abs() < 1e-6,
            "1.15 Nm of 2.3 = half the motor"
        );
        assert!(
            at(1.0) > 0.0,
            "a reversed torque (tail out) pulls the other way"
        );
        // Limit 1 is still under the hard cap.
        assert!(at(100.0) <= HARD_CAP && at(-100.0) >= -HARD_CAP);
        // Above the knee the soft limit shapes it and `limited` says so.
        let f = feel(&driving(2.0), &s, PEAK);
        assert!(f.limited() && f.target < f.demand && f.target > SOFT_KNEE);
        assert!(!feel(&driving(1.0), &s, PEAK).limited());
        // A lower limit moves the knee: 0.5 -> limited from 0.3 of the motor, and the
        // force approaches 0.5.
        let low = FfbSettings { limit: 0.5, ..s };
        assert!(feel(&driving(0.8), &low, PEAK).limited());
        assert!(!feel(&driving(0.6), &low, PEAK).limited());
        let top = target_force(&driving(100.0), &low, PEAK);
        assert!(top <= 0.5 && top > 0.499, "{top}");
        // Parked or slow (the driving force weighs less than half), nothing is limited.
        let slow = |speed: f32| FfbInput {
            torque_nm: 30.0,
            speed,
            ..Default::default()
        };
        assert!(!feel(&slow(0.0), &s, PEAK).limited());
        assert!(!feel(&slow(1.7), &s, PEAK).limited());
        assert!(feel(&slow(2.0), &s, PEAK).limited());
        // Half the strength, half the force (in the linear range).
        let half = target_force(&driving(-1.15), &FfbSettings { strength: 0.5, ..s }, PEAK);
        assert!((half + 0.25).abs() < 1e-6);
        // Damping opposes the wheel's motion, and does not depend on the strength.
        for strength in [0.05, 1.0] {
            let d = target_force(
                &FfbInput {
                    speed: 15.0,
                    wheel_rate: 2.0,
                    ..Default::default()
                },
                &FfbSettings {
                    strength,
                    damping: 0.05,
                    ..Default::default()
                },
                PEAK,
            );
            assert!((d + 0.1).abs() < 1e-6, "{d}");
        }
        // Parked: the centring aid (0.06 at full lock: -0.03 at half lock), no raw torque.
        let p = |on: bool| {
            target_force(
                &FfbInput {
                    torque_nm: 30.0,
                    speed: 0.0,
                    steer: 0.5,
                    ..Default::default()
                },
                &FfbSettings {
                    centring_on: on,
                    damping: 0.0,
                    ..Default::default()
                },
                PEAK,
            )
        };
        assert!((p(true) + 0.03).abs() < 1e-6, "{}", p(true));
        assert_eq!(p(false), 0.0, "aid off: nothing at a standstill");
        // Min force lifts small forces past the deadband.
        let m = target_force(
            &driving(0.07),
            &FfbSettings {
                min_force: 0.05,
                ..s
            },
            PEAK,
        );
        assert!(m > 0.05 && m < 0.09, "{m}");
        // Nonsense in, nothing out.
        assert_eq!(target_force(&driving(f32::NAN), &s, PEAK), 0.0);
        assert_eq!(target_force(&driving(1.0), &s, 0.0), 0.0);
    }

    #[test]
    fn old_settings_give_the_old_force_at_every_torque() {
        let old = json!({"enabled": true, "confirmed": true, "strength": 0.7, "gain": 0.3,
                         "damping": 0.1, "min_force": 0.04, "invert": true});
        let s = FfbSettings::from_json(&old);
        assert!((s.strength - 0.3 * 0.7 * 2.3 / 2.1).abs() < 1e-6);
        assert_eq!(s.limit, 0.7);
        assert!((s.damping - 0.07).abs() < 1e-6);
        assert!((s.centring - 0.084).abs() < 1e-6);
        assert!(s.enabled && s.confirmed && s.invert && s.rumble_on && s.centring_on);
        assert_eq!(s.min_force, 0.04);
        let no_min = FfbSettings {
            min_force: 0.0,
            ..s
        };
        // Old knee: torque x 0.3 / 2.1 = 0.6, i.e. 4.2 Nm. Below it and far above it, at
        // every speed band: the old law reparametrised.
        for speed in [0.0, 1.5, 15.0] {
            for nm in [
                -400.0, -40.0, -8.0, -4.1, -3.0, -0.5, 0.0, 1.2, 4.1, 4.3, 9.0, 60.0,
            ] {
                for (steer, rate) in [(0.0, 0.0), (0.3, 0.5), (-0.6, -1.5)] {
                    let i = FfbInput {
                        torque_nm: nm,
                        speed,
                        steer,
                        wheel_rate: rate,
                    };
                    let new = target_force(&i, &no_min, PEAK);
                    let was = old_target(&i, 0.7, 0.3, 0.1);
                    assert!((new - was).abs() < 1e-6, "{i:?}: {new} vs {was}");
                }
            }
        }
        // An old file with the defaults (or none of the law's keys) gives the defaults.
        let d = FfbSettings::default();
        assert_eq!(FfbSettings::from_json(&json!({})), d);
        assert_eq!(
            FfbSettings::from_json(&json!({"strength": 0.5, "gain": 0.15, "damping": 0.03})),
            d
        );
        assert!((d.strength - 0.0821).abs() < 1e-4, "{}", d.strength);
        // An old strength under the force limit's range takes its lowest value.
        assert_eq!(
            FfbSettings::from_json(&json!({"strength": 0.0})).limit,
            LIMIT_MIN
        );
    }

    #[test]
    fn settings_json_round_trip() {
        let s = FfbSettings {
            enabled: true,
            confirmed: true,
            strength: 1.3,
            limit: 0.65,
            damping: 0.1,
            min_force: 0.04,
            invert: true,
            rumble_on: false,
            slide_rumble: 0.2,
            centring_on: false,
            centring: 0.1,
        };
        let v = s.to_json();
        assert_eq!(FfbSettings::from_json(&v), s);
        // The old law's keys are not written: an earlier version reading this file takes
        // its own defaults rather than a value with another meaning.
        assert!(v.get("strength").is_none() && v.get("gain").is_none());
        assert!(v.get("damping").is_none());
        // New keys win over old ones in the same file.
        let mut both = v.clone();
        both["strength"] = json!(0.1);
        both["gain"] = json!(1.9);
        assert_eq!(FfbSettings::from_json(&both), s);
        // Files from before the slide rumble existed get the default; out of range is clamped.
        assert_eq!(
            FfbSettings::from_json(&json!({"car_strength": 0.5})).slide_rumble,
            0.12
        );
        let wild = FfbSettings::from_json(&json!({"car_strength": 9.0, "damping_abs": 3.0,
            "centring": 2.0, "slide_rumble": 5.0, "min_force": 1.0, "force_limit": 7.0}));
        assert_eq!(wild.limit, LIMIT_MAX);
        assert_eq!(
            FfbSettings::from_json(&json!({"car_strength": 0.5, "force_limit": 0.0})).limit,
            LIMIT_MIN
        );
        assert_eq!(wild.strength, STRENGTH_MAX);
        assert_eq!(wild.damping, DAMPING_MAX);
        assert_eq!(wild.centring, CENTRING_MAX);
        assert_eq!(wild.slide_rumble, RUMBLE_MAX);
        assert_eq!(wild.min_force, MIN_FORCE_MAX);
        assert_eq!(
            FfbSettings::from_json(&json!({"slide_rumble": 0.0})).slide_rumble,
            0.0
        );
    }

    /// On from the first start. Off is kept from a player who chose it, and not from a file that
    /// an earlier version wrote before the direction was tried; the direction is kept from both.
    #[test]
    fn the_force_is_on_unless_the_player_switched_it_off() {
        let on = |v: Value| FfbSettings::from_json(&v).enabled;
        assert!(FfbSettings::default().enabled && !FfbSettings::default().invert);
        assert!(on(json!({})));
        for law in [json!({"car_strength": 0.1}), json!({"strength": 0.5})] {
            let file = |enabled: bool, confirmed: bool| {
                let mut v = law.clone();
                (v["enabled"], v["confirmed"]) = (json!(enabled), json!(confirmed));
                v["invert"] = json!(true);
                v
            };
            assert!(on(file(false, false)), "never answered");
            assert!(!on(file(false, true)), "answered, then switched off");
            assert!(on(file(true, true)));
            assert!(FfbSettings::from_json(&file(false, false)).invert);
        }
        // Switched off now and saved: off at the next start.
        let mut s = FfbSettings::default();
        s.switch(false);
        assert!(!on(s.to_json()));
        s.switch(true);
        assert!(on(s.to_json()));
        // The other way round: it stays as it was, on or off.
        for enabled in [true, false] {
            let mut s = FfbSettings { enabled, ..Default::default() };
            s.reverse();
            assert_eq!((s.invert, s.enabled), (true, enabled));
            assert_eq!(FfbSettings::from_json(&s.to_json()), s);
        }
    }

    #[test]
    fn clip_meter_window() {
        let mut m = ClipMeter::default();
        assert_eq!(m.share(), 0.0);
        assert_eq!(m.feed(0.0, true), 0.0, "zero dt is harmless");
        assert_eq!(m.feed(f32::NAN, true), 0.0);
        // 1 s limited, 1 s not: half.
        for _ in 0..60 {
            m.feed(1.0 / 60.0, true);
        }
        for _ in 0..60 {
            m.feed(1.0 / 60.0, false);
        }
        assert!((m.share() - 0.5).abs() < 0.02, "{}", m.share());
        // 5 s more, not limited: the limited second has fallen out.
        for _ in 0..300 {
            m.feed(1.0 / 60.0, false);
        }
        assert_eq!(m.share(), 0.0);
        // A quarter of the window limited.
        for i in 0..300 {
            m.feed(1.0 / 60.0, i % 4 == 0);
        }
        assert!((m.share() - 0.25).abs() < 0.02, "{}", m.share());
        // A long frame fills the window at once.
        assert_eq!(m.feed(9.0, true), 1.0);
        // The same feed gives the same bits.
        let run = || {
            let mut m = ClipMeter::default();
            let mut x = 0.0;
            for i in 0..1000 {
                x = m.feed(0.0137 + (i % 7) as f32 * 0.001, i % 3 == 0);
            }
            x.to_bits()
        };
        assert_eq!(run(), run());
    }

    #[test]
    fn slide_rumble_thresholds_and_cap() {
        let d = |x: f32| x.to_radians();
        // Normal cornering (5 deg rear slip, small kappa): nothing.
        assert_eq!(slide_rumble(d(5.0), 0.05, 15.0, 0.12).0, 0.0);
        assert_eq!(slide_rumble(d(-6.9), 0.2, 15.0, 0.12).0, 0.0);
        // Beyond 7 deg either way: on, growing with slip, capped at the setting.
        let a8 = slide_rumble(d(8.0), 0.0, 15.0, 0.12).0;
        let a12 = slide_rumble(d(-12.0), 0.0, 15.0, 0.12).0;
        let a30 = slide_rumble(d(30.0), 0.0, 15.0, 0.12).0;
        assert!(a8 > 0.02 && a8 < a12 && a12 < a30, "{a8} {a12} {a30}");
        assert!((a30 - 0.12).abs() < 1e-6);
        // Wheelspin past 0.25 also triggers it.
        assert!(slide_rumble(0.0, 0.4, 15.0, 0.12).0 > 0.05);
        assert!(slide_rumble(0.0, -0.4, 15.0, 0.12).0 > 0.05, "rear lock-up");
        // Stationary / slow: nothing; setting 0: off; setting is capped at RUMBLE_MAX.
        assert_eq!(slide_rumble(d(30.0), 1.0, 0.0, 0.12).0, 0.0);
        assert_eq!(slide_rumble(d(30.0), 1.0, 1.9, 0.12).0, 0.0);
        assert_eq!(slide_rumble(d(30.0), 0.0, 15.0, 0.0).0, 0.0);
        assert_eq!(slide_rumble(d(30.0), 0.0, 15.0, 9.0).0, RUMBLE_MAX);
        assert_eq!(slide_rumble(f32::NAN, 0.0, 15.0, 0.12).0, 0.0);
        // Frequency 25-35 Hz.
        let (_, f0) = slide_rumble(d(8.0), 0.0, 15.0, 0.12);
        let (_, f1) = slide_rumble(d(40.0), 0.0, 15.0, 0.12);
        assert!(f0 >= 25.0 && f0 < 27.0 && (f1 - 35.0).abs() < 1e-4);
    }
}

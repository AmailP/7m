//! Driver input shaping (app side, not physics): rate-limited, speed-sensitive steering
//! with self-centring for keyboards, ramped pedals. Runs at the physics rate so it is
//! frame-rate independent and identical in the self-test.

use m7_physics::Controls;

/// Raw driver intent for one frame, from keyboard / gamepad / script.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct RawInput {
    /// −1 (left) .. 1 (right).
    pub steer: f64,
    /// True when `steer` is an analogue stick value (no speed limit, light smoothing).
    pub analog_steer: bool,
    /// Pedal targets 0..1.
    pub throttle: f64,
    pub brake: f64,
    pub handbrake: f64,
    /// True when pedals are analogue triggers (follow closely instead of ramping).
    pub analog_pedals: bool,
    /// Steering wheel: `steer` is the road-wheel lock fraction itself (1:1 with the wheel
    /// angle), used as is with no shaping and no aids.
    pub direct_steer: bool,
    /// Wheel pedals: throttle / brake used as is (linear, no smoothing, no aids).
    pub direct_pedals: bool,
    /// Clutch pedal 0..1 (1 = pressed), passed straight to the physics; 0 = auto clutch.
    pub clutch: f64,
}

/// Keyboard brake pedal target. Full pedal locks the rears (intended physics); a digital
/// key presses most of the way, which is about the threshold of a hard stop.
pub const KEY_BRAKE: f64 = 0.7;

#[derive(Clone, Copy, Debug)]
pub struct InputShaper {
    /// Mean front slip angle [rad], set by the sim before `update` (free-wheel return).
    pub front_alpha: f64,
    /// Road-wheel angle at full lock [deg] for the current rack travel, set by the sim.
    pub full_lock_deg: f64,
    pub steer: f64,
    pub throttle: f64,
    pub brake: f64,
    pub handbrake: f64,
    /// Keyboard "throttle foot": a digital key cannot modulate, so when this is on the
    /// keyboard throttle target is eased back while the driven wheels spin up (what a
    /// driver's right foot does). Input side only; the physics never sees it. On a
    /// gamepad the same switch enables the speed-sensitive stick lock and the progressive
    /// trigger curve instead.
    pub traction_aid: bool,
    /// Current throttle ceiling from the traction aid (0..1).
    pub throttle_cap: f64,
}

impl Default for InputShaper {
    fn default() -> Self {
        InputShaper { steer: 0.0, throttle: 0.0, brake: 0.0, handbrake: 0.0, traction_aid: true, throttle_cap: 1.0, front_alpha: 0.0, full_lock_deg: 24.7 }
    }
}

/// Rear slip ratio above which the keyboard traction aid backs the throttle off.
const AID_SLIP: f64 = 0.12;

fn approach(x: f64, target: f64, up_rate: f64, down_rate: f64, dt: f64) -> f64 {
    if target > x {
        (x + up_rate * dt).min(target)
    } else {
        (x - down_rate * dt).max(target)
    }
}

impl InputShaper {
    /// Largest keyboard steering fraction at forward speed `v` [m/s]: full lock when
    /// parking, ~0.25 at 70 km/h, never below 0.18 so there is always countersteer.
    pub fn key_steer_limit(v: f64) -> f64 {
        let v = v.abs();
        (1.0 / (1.0 + (v / 14.0).powi(2))).max(0.18)
    }

    /// Largest stick steering fraction at speed `v` [m/s]: the road-wheel angle for a
    /// 1.05 g corner at this speed plus 5° of front slip angle (just past the tyre's peak),
    /// plus whatever the tail is already out by so there is always opposite lock available.
    pub fn stick_steer_limit(v: f64, rear_alpha: f64) -> f64 {
        const FULL_LOCK: f64 = 24.7; // deg at the road wheels
        const WHEELBASE: f64 = 2.225;
        let v = v.abs().max(3.0);
        let kinematic = (WHEELBASE * 1.05 * 9.81 / (v * v)).atan().to_degrees();
        let allowed = kinematic + 5.0 + rear_alpha.abs().to_degrees();
        (allowed / FULL_LOCK).clamp(0.2, 1.0)
    }

    /// `rear_slip` is the larger driven-wheel slip ratio (positive = wheelspin).
    /// `rear_alpha` is the mean rear slip angle [rad] (how far the tail is out).
    pub fn update(&mut self, raw: &RawInput, speed: f64, rear_slip: f64, rear_alpha: f64, dt: f64) -> Controls {
        let v = speed.abs();
        if raw.direct_steer {
            // Steering wheel: the driver's hands are the shaping.
            self.steer = raw.steer.clamp(-1.0, 1.0);
        } else if raw.analog_steer {
            // A thumb-stick has ~1 cm of travel where a steering wheel has 1.3 turns, so
            // full stick maps to the lock a driver would actually use at this speed, not
            // to full lock. With the aid off the stick is raw full lock.
            // Extra lock only for opposite lock: the tail's slip angle has the sign of the
            // turn, so it widens the limit when the stick points the other way and never
            // lets the driver wind on more lock into a slide.
            let opposite = raw.steer * rear_alpha < 0.0;
            let extra = if opposite { rear_alpha } else { 0.0 };
            let limit = if self.traction_aid { Self::stick_steer_limit(v, extra) } else { 1.0 };
            // Stick held: the wheel follows the stick closely, within the limited range.
            // Stick centred: the hands are open and the wheel is free. The caster turns it to
            // where the front tyres run straight along their own path (zero front slip angle):
            // straight ahead in normal driving, opposite lock when the tail is out.
            let stick = raw.steer.clamp(-1.0, 1.0);
            // With the aid on and the car moving, the stick does not set the wheel angle
            // relative to the car: it sets how far the front tyres are turned away from the
            // path they are travelling on (their slip angle). Centre = wheel free, the caster
            // lets the fronts trail along their path (straight ahead normally, opposite lock
            // when the tail is out). Full stick = STICK_SLIP degrees into the turn, just past
            // the tyre's peak, at any speed and at any drift angle. That is what hands on a
            // real wheel do by feel, and a thumb-stick cannot.
            const STICK_SLIP: f64 = 9.0;
            let lock = self.full_lock_deg.max(5.0);
            let by_slip = (self.steer + (stick * STICK_SLIP - self.front_alpha.to_degrees()) / lock).clamp(-1.0, 1.0);
            let by_angle = stick * limit;
            // Below walking pace slip angles mean nothing: plain stick-to-angle there.
            let w = if self.traction_aid { ((speed - 2.0) / 3.0).clamp(0.0, 1.0) } else { 0.0 };
            let target = w * by_slip + (1.0 - w) * by_angle;
            // Follow closely (~0.1 s), never faster than quick hands.
            let step = ((target - self.steer) * 12.0).clamp(-10.0, 10.0) * dt;
            self.steer = (self.steer + step).clamp(-1.0, 1.0);
        } else {
            let limit = Self::key_steer_limit(v);
            let target = raw.steer.clamp(-1.0, 1.0) * limit;
            // Steering-wheel rate in lock fractions per second, slower at speed.
            let turn_rate = 2.2 / (1.0 + v / 10.0);
            // Self-centring is faster than turning in (the caster pulls the wheel back).
            let centre_rate = 3.5 / (1.0 + v / 25.0);
            let towards_centre = target.abs() < self.steer.abs() || target * self.steer < 0.0;
            let rate = if towards_centre { centre_rate.max(turn_rate) } else { turn_rate };
            self.steer = approach(self.steer, target, rate, rate, dt);
        }

        if raw.direct_pedals {
            self.throttle_cap = 1.0;
            self.throttle = raw.throttle.clamp(0.0, 1.0);
            self.brake = raw.brake.clamp(0.0, 1.0);
        } else if raw.analog_pedals {
            // A trigger has ~8 mm of travel where a throttle pedal has ~50 mm: a progressive
            // curve gives the first half of the trigger the fine control (half trigger ≈ 30 %
            // pedal), and the foot takes ~0.15 s to reach the floor.
            let t = raw.throttle.clamp(0.0, 1.0);
            // The pedal follows the trigger directly: linear, with only ~30 ms of smoothing.
            let target = t;
            self.throttle = approach(self.throttle, target, 30.0, 40.0, dt);
            self.brake = approach(self.brake, raw.brake.clamp(0.0, 1.0), 20.0, 20.0, dt);
        } else {
            if self.traction_aid {
                if rear_slip > AID_SLIP {
                    self.throttle_cap -= (2.0 + 20.0 * (rear_slip - AID_SLIP)).min(8.0) * dt;
                } else {
                    self.throttle_cap += 1.2 * dt;
                }
                self.throttle_cap = self.throttle_cap.clamp(0.1, 1.0);
            } else {
                self.throttle_cap = 1.0;
            }
            // ~0.2 s to full throttle, ~0.12 s to lift.
            let target = raw.throttle.clamp(0.0, 1.0) * self.throttle_cap;
            self.throttle = approach(self.throttle, target, 5.0, 8.0, dt);
            // ~0.2 s to the key brake target, quick release.
            self.brake = approach(self.brake, raw.brake.clamp(0.0, 1.0), 1.0 / 0.2, 10.0, dt);
        }
        self.handbrake = approach(self.handbrake, raw.handbrake.clamp(0.0, 1.0), 10.0, 10.0, dt);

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

    pub fn reset(&mut self) {
        *self = InputShaper { traction_aid: self.traction_aid, ..InputShaper::default() };
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn wheel_input_bypasses_shaping() {
        let mut s = InputShaper::default();
        assert!(s.traction_aid);
        s.front_alpha = 0.1; // the stick path would steer relative to this
        // Wheel at 0.4 of lock, full throttle with the rears spinning, 30 % brake, clutch
        // half down: all reach the physics unchanged in the very first millisecond.
        let raw = RawInput { steer: 0.4, direct_steer: true, throttle: 1.0, brake: 0.3, direct_pedals: true, clutch: 0.5, ..Default::default() };
        let c = s.update(&raw, 25.0, 0.5, 0.2, 0.001);
        assert_eq!((c.steer, c.throttle, c.brake, c.clutch), (0.4, 1.0, 0.3, 0.5));
        assert_eq!(s.throttle_cap, 1.0, "no traction aid");
        // Full lock at speed (the stick and keyboard paths limit it).
        let c = s.update(&RawInput { steer: -1.0, ..raw }, 30.0, 0.0, 0.0, 0.001);
        assert_eq!(c.steer, -1.0);
        // The same values from a stick are shaped.
        let mut p = InputShaper::default();
        let c = p.update(&RawInput { steer: 0.4, analog_steer: true, throttle: 1.0, analog_pedals: true, ..Default::default() }, 25.0, 0.5, 0.2, 0.001);
        assert!(c.steer.abs() < 0.1 && c.throttle < 0.1 && c.clutch == 0.0);
    }
}

//! Driver input shaping (app side, not physics): rate-limited, speed-sensitive steering
//! with self-centring for keyboards, the stick law for gamepads (a steering angle, with
//! caster countersteer when the tail slides, and flick steering), ramped pedals. Runs at the
//! physics rate so it is frame-rate independent and identical in the self-test.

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
    /// Stick: how far the thumb has pushed the stick, −1..1 (after the deadzone, before the
    /// response curve), for flick steering. `None` (scripts, recordings): taken back from
    /// `steer` through the gamepad's default response curve.
    pub stick_travel: Option<f64>,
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
    /// The car's steering-wheel rotation lock to lock [deg] and wheelbase [m], set by the
    /// sim (the hands' speed limit is in steering-wheel degrees; the stick's corner is the
    /// car's own).
    pub wheel_turn_deg: f64,
    pub wheelbase: f64,
    /// Body-slip rate [rad/s]: yaw rate (positive left) minus the turn rate of the path
    /// (lateral acceleration / speed), set by the sim; the stick's catch in a slide.
    pub slip_rate: f64,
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
    /// Flick steering on the stick (Controller tab, saved in `controls.json`; on by
    /// default): a flick turns the wheel at the keyboard's rates instead of jumping to the
    /// stick's angle. Off: the plain proportional stick.
    pub flick: bool,
    /// State of the flick detector (stick path only).
    pub(crate) flick_state: Flick,
}

/// Flick detector of the stick path.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub(crate) struct Flick {
    /// Flicking: the angle mode moves at the keyboard's rates.
    on: bool,
    /// This flick reached the edge (`FLICK_EDGE`): it stays on until the wheel is back on
    /// the proportional angle.
    edge: bool,
    /// Stick travel low-passed with `STICK_SPEED_TAU` (for its speed).
    travel_lp: f64,
    /// Time the stick has been slower than `FLICK_SPEED` [s].
    slow_for: f64,
    /// The stick has been at the edge since the tail was last out (not a flick).
    held_edge: bool,
}

impl Default for InputShaper {
    fn default() -> Self {
        InputShaper {
            steer: 0.0,
            throttle: 0.0,
            brake: 0.0,
            handbrake: 0.0,
            traction_aid: true,
            throttle_cap: 1.0,
            front_alpha: 0.0,
            full_lock_deg: 24.7,
            wheel_turn_deg: WHEEL_TURN,
            wheelbase: STICK_WHEELBASE,
            slip_rate: 0.0,
            flick: true,
            flick_state: Flick::default(),
        }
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

/// Road-wheel angle at full lock with the default rack [deg] (24.7), from the physics: the
/// keyboard and stick limits below are road-wheel angles calibrated on it, so a setup with
/// more lock gets the same angles at speed and its extra lock only where it is used
/// (parking, opposite lock).
fn base_lock() -> f64 {
    static LOCK: std::sync::OnceLock<f64> = std::sync::OnceLock::new();
    *LOCK.get_or_init(|| {
        m7_physics::Car::new(m7_physics::CarParams::roadster())
            .info()
            .full_lock_deg
            .abs()
    })
}

/// Stick, angle mode: full stick is a little more wheel than the car can use. Measured on
/// the default car (constant speed, steer ramped slowly; physics test
/// `steer_angle_at_the_grip_peak`): the cornering grip peaks at 1.19 g at 60-80 km/h falling
/// to 1.09 g at 190, with the road wheels 4.6 to 6.1 deg beyond the kinematic angle of that
/// corner (95 % of the grip is reached 2 to 3 deg earlier). So the limit is the kinematic
/// angle of a STICK_GRIP corner plus a margin [deg]: STICK_MARGIN up to STICK_FAST_FROM
/// [m/s] (100 km/h), falling linearly to STICK_MARGIN_FAST at STICK_FAST_TO (170 km/h) and
/// to STICK_MARGIN_TOP at STICK_TOP_V (200 km/h): 11.4 deg at 60 km/h, 7.9 at 100, 5.7 at
/// 130, 4.3 at 150, 3.2 at 170, 2.5 at 200. The taper is for stability, not grip: with
/// 6 deg at 170 km/h a full-stick pulse swings back by 26 % of its first yaw peak and
/// with 4.5 the wider sweep still fails at 170 and 200 (`road_eval::stick_law_damped`,
/// `stick_pendulum_report`); this taper passes both. So full stick is just past the grip
/// peak up to about 110 km/h and short of it above (still over 95 % of the grip to about
/// 170 km/h). (Until 2026-12 the margin fell from 5 deg towards 1.5 with speed, which kept
/// full stick below the peak from 60 km/h up.)
pub const STICK_GRIP: f64 = 1.2;
pub const STICK_MARGIN: f64 = 6.0;
pub const STICK_MARGIN_FAST: f64 = 2.5;
pub const STICK_FAST_FROM: f64 = 28.0;
pub const STICK_FAST_TO: f64 = 47.0;
pub const STICK_MARGIN_TOP: f64 = 2.0;
pub const STICK_TOP_V: f64 = 55.5;
/// Stick, slide mode: front slip angle at full stick [deg].
pub const STICK_SLIP: f64 = 9.0;
/// Stick: rate [1/s] at which the road wheels follow the target (the angle mode always; the
/// slide mode up to `SERVO_V`, and above that speed [m/s] (59 km/h) falling as
/// (SERVO_V / v)^2.5).
pub const SERVO_RATE: f64 = 12.0;
pub const SERVO_V: f64 = 16.5;
/// Stick: how fast hands can turn the steering wheel [deg/s of steering-wheel angle]. A
/// thumb-stick moves end to end in a few hundredths of a second; a driver's hands do not.
/// About 800 deg/s is a quick, skilled correction (emergency manoeuvres measured on real
/// drivers peak around 700 to 1000 deg/s). Always applied to the stick's angle mode, with
/// the aid on or off; the slide mode is the caster turning the wheel through light hands
/// and keeps its own rate.
pub const HAND_SPEED: f64 = 800.0;
/// Steering-wheel rotation for the car's full lock, lock to lock [deg] (about 1.7 turns;
/// the same figure as the wheel settings' default).
pub const WHEEL_TURN: f64 = 612.0;
/// The roadster's wheelbase [m]: the stick's corner (`stick_steer_limit`) unless the sim
/// sets the car's own (`InputShaper::wheelbase`).
pub const STICK_WHEELBASE: f64 = 2.225;
/// Rear slip angle [deg] at which the stick's slide mode (caster countersteer) starts to
/// fade in, and where it is fully in.
pub const SLIDE_FROM: f64 = 4.0;
pub const SLIDE_TO: f64 = 8.0;
/// The catch: degrees [road-wheel angle; front slip angle in the slide mode] the hands steer
/// against the car's rotation relative to its path, per rad/s of body-slip rate. Fully in
/// the slide mode; in the angle mode only at speed, fading in from CATCH_FROM to CATCH_TO
/// [m/s] (90 to 180 km/h), where the car's own yaw damping is low.
pub const YAW_CATCH: f64 = 4.0;
pub const CATCH_FROM: f64 = 25.0;
pub const CATCH_TO: f64 = 50.0;
/// Flick steering (stick only). Hitting "30 % stick" with a thumb is hard, so players flick
/// the stick to the edge and back, like tapping a key; with the plain stick law a flick
/// is a near-full-limit jab however short it is (the servo is 70 % there in 0.1 s). While
/// the stick flicks, the angle mode's wheel moves towards the same target (stick x the
/// stick limit, so the stick's speed-dependent limit is kept) at the keyboard's rates
/// (`key_rates`: turning in at its turn rate, back towards centre at its centring rate),
/// so a short flick is a small step and a long one a big step.
///
/// A flick starts when the raw stick travel (before the response curve) reaches
/// FLICK_EDGE, or when the stick moves outwards faster than FLICK_SPEED [travel/s] (full
/// travel in 0.1 s; so the way out to the edge does not jump the wheel). It ends when the
/// stick is inside FLICK_EDGE and has been slower than FLICK_SPEED for FLICK_SETTLE [s],
/// and, if it reached the edge, the wheel is back within FLICK_CONVERGED [lock fraction]
/// of where the proportional law puts it (so letting go returns at the centring rate). A
/// quick but deliberate move to a middle position is therefore rate-limited only while it
/// moves (plus FLICK_SETTLE), and a quick move back towards the centre from a held angle
/// is the plain stick. The stick's speed is |travel − travel low-passed| /
/// STICK_SPEED_TAU, which is the speed for a steady movement and ignores the steps of a
/// stick read once per frame.
///
/// With the tail out (rear slip angle past SLIDE_FROM, where the slide mode starts; with
/// the aid on or off) there are no flicks: the stick law is exactly the plain one, so
/// catching a slide is unchanged, and a stick held at the edge through the slide is not
/// taken for a flick when the tail comes back.
pub const FLICK_EDGE: f64 = 0.85;
pub const FLICK_SPEED: f64 = 10.0;
pub const FLICK_SETTLE: f64 = 0.03;
pub const STICK_SPEED_TAU: f64 = 0.02;
pub const FLICK_CONVERGED: f64 = 0.002;

impl InputShaper {
    /// Servo rate of the stick's slide mode at forward speed `v` [m/s] (along the car) [1/s].
    ///
    /// Why it falls with speed (from when the slip law was the whole stick law): it holds the front slip angle where the stick puts
    /// it, so within its bandwidth the front axle stops resisting yaw and the car yaws on
    /// the rear axle alone. In the linear bicycle model that mode has a natural frequency
    /// sqrt(b Cr / Iz), independent of speed (~1.5 Hz here), and a damping rate
    /// Cr (1/m + b^2/Iz) / v that falls as 1/v; the servo's lag takes damping away on top.
    /// Keeping the servo slower than the mode at speed leaves the wheel effectively held
    /// over one yaw swing (close to the fixed-wheel car, which damps it) while the slip angle still
    /// settles where the stick asks. The model (rear and front axle stiffness and the
    /// tyres' relaxation fitted to this car's measured yaw responses) gives the fastest rate
    /// for a damping ratio of 0.5 as about 13 /s at 60 km/h, 5.3 at 80, 3.0 at 100 and
    /// 1.8 at 120, falling as about v^-2.7; on the simulation 12 (59 km/h / v)^2.5 keeps
    /// the stick pulse at a damping ratio of 0.74 or more at every speed tested to 200 km/h
    /// (5.7 /s at 80, 2.1 at 120, 1.0 at 160, 0.6 at 200 km/h), and the old fixed 12 /s
    /// up to 59 km/h, where it was already well damped.
    pub fn servo_rate(v: f64) -> f64 {
        SERVO_RATE * (SERVO_V / v.abs().max(0.1)).powf(2.5).min(1.0)
    }

    /// Largest keyboard steering fraction at forward speed `v` [m/s] with `lock` [deg] at
    /// full lock. As a road-wheel angle: the default rack's full lock (24.7 deg) when parking,
    /// falling as 1/(1 + (v / 14 m/s)^2) (8.4 deg at 70 km/h), never below 4.4 deg so there
    /// is always countersteer; a rack with more lock adds its extra only at walking pace
    /// (fading as 1/(1 + (v / 4 m/s)^4): 0.3 of it at 18 km/h, under 1 % from 50 km/h).
    pub fn key_steer_limit(v: f64, lock: f64) -> f64 {
        let (lock, base) = (lock.max(5.0), base_lock());
        let v = v.abs();
        let frac = (1.0 / (1.0 + (v / 14.0).powi(2))).max(0.18);
        let extra = (lock - base).max(0.0) / (1.0 + (v / 4.0).powi(4));
        (frac * (base / lock) + extra / lock).min(1.0)
    }

    /// The hands' steering rate in lock fractions per second (`HAND_SPEED`).
    pub fn hand_rate() -> f64 {
        Self::hand_rate_for(WHEEL_TURN)
    }

    /// The same for a steering wheel of `wheel_turn` degrees lock to lock.
    pub fn hand_rate_for(wheel_turn: f64) -> f64 {
        HAND_SPEED / (wheel_turn / 2.0)
    }

    /// Keyboard steering at forward speed `v` [m/s] with `lock` [deg] at full lock: (limit,
    /// turn rate, centring rate), rates in lock fractions per second. Limits and rates are
    /// road-wheel angles calibrated on the default lock, so more lock changes nothing at
    /// speed (`key_steer_limit`); the rates are scaled with the limit so the time to reach
    /// it is the same. Also the stick's rates while it flicks.
    pub fn key_rates(v: f64, lock: f64) -> (f64, f64, f64) {
        let limit = Self::key_steer_limit(v, lock);
        let scale = limit / Self::key_steer_limit(v, base_lock());
        // Steering-wheel rate in lock fractions per second (default lock), slower at speed.
        let turn_rate = scale * 2.2 / (1.0 + v / 10.0);
        // Self-centring is faster than turning in (the caster pulls the wheel back).
        let centre_rate = scale * 3.5 / (1.0 + v / 25.0);
        (limit, turn_rate, centre_rate)
    }

    /// The keyboard's rate from `steer` towards `target`: the centring rate (or the turn
    /// rate if faster) when the wheel moves back towards or through the centre.
    fn key_rate(steer: f64, target: f64, turn_rate: f64, centre_rate: f64) -> f64 {
        let towards_centre = target.abs() < steer.abs() || target * steer < 0.0;
        if towards_centre {
            centre_rate.max(turn_rate)
        } else {
            turn_rate
        }
    }

    /// Flick detector, once per physics step on the stick path: true while the stick
    /// flicks (`FLICK_EDGE`); `converged`: the wheel is on the proportional law's target;
    /// `sliding`: the tail is out, which ends a flick and starts none.
    fn flick_step(&mut self, travel: f64, converged: bool, sliding: bool, dt: f64) -> bool {
        let f = &mut self.flick_state;
        f.travel_lp += (travel - f.travel_lp) * (dt / STICK_SPEED_TAU).min(1.0);
        let moved = travel - f.travel_lp;
        // Fast outwards only: snapping back towards the centre from a held angle is the
        // plain stick (a flick's own way back is already a flick).
        let fast = moved.abs() > FLICK_SPEED * STICK_SPEED_TAU;
        let outwards = fast && moved * travel > 0.0;
        let edge = travel.abs() >= FLICK_EDGE;
        f.slow_for = if fast { 0.0 } else { f.slow_for + dt };
        if sliding {
            // Tail out: the plain stick law (the slide mode and its catch exactly as
            // without flicks). A stick still at the edge from the slide is not a new flick.
            f.on = false;
            f.edge = false;
            f.held_edge = edge;
            return false;
        }
        f.held_edge &= edge;
        if (edge && !f.held_edge) || outwards {
            f.on = true;
            f.edge |= edge;
        } else if f.on && !edge && f.slow_for >= FLICK_SETTLE && (!f.edge || converged) {
            f.on = false;
            f.edge = false;
        }
        f.on
    }

    /// Largest stick steering fraction at speed `v` [m/s] with `lock` [deg] at full lock:
    /// the road-wheel angle for a `STICK_GRIP` corner at this speed plus the margin for the
    /// tyres' slip (together about the grip peak, see the constants), plus whatever
    /// the tail is already out by so there is always opposite lock available.
    pub fn stick_steer_limit(v: f64, rear_alpha: f64, lock: f64) -> f64 {
        Self::stick_steer_limit_wb(v, rear_alpha, lock, STICK_WHEELBASE)
    }

    /// `stick_steer_limit` for a car of wheelbase `wheelbase` [m].
    pub fn stick_steer_limit_wb(v: f64, rear_alpha: f64, lock: f64, wheelbase: f64) -> f64 {
        let v = v.abs().max(3.0);
        let kinematic = (wheelbase * STICK_GRIP * 9.81 / (v * v)).atan().to_degrees();
        let fast = ((v - STICK_FAST_FROM) / (STICK_FAST_TO - STICK_FAST_FROM)).clamp(0.0, 1.0);
        let top = ((v - STICK_FAST_TO) / (STICK_TOP_V - STICK_FAST_TO)).clamp(0.0, 1.0);
        let margin = STICK_MARGIN
            + (STICK_MARGIN_FAST - STICK_MARGIN) * fast
            + (STICK_MARGIN_TOP - STICK_MARGIN_FAST) * top;
        let allowed = kinematic + margin + rear_alpha.abs().to_degrees();
        (allowed / lock.max(5.0)).min(1.0)
    }

    /// `rear_slip` is the larger driven-wheel slip ratio (positive = wheelspin).
    /// `rear_alpha` is the mean rear slip angle [rad] (how far the tail is out).
    pub fn update(
        &mut self,
        raw: &RawInput,
        speed: f64,
        rear_slip: f64,
        rear_alpha: f64,
        dt: f64,
    ) -> Controls {
        let v = speed.abs();
        if raw.direct_steer {
            // Steering wheel: the driver's hands are the shaping.
            self.steer = raw.steer.clamp(-1.0, 1.0);
        } else if raw.analog_steer {
            // A thumb-stick has ~1 cm of travel where a steering wheel has 1.3 turns, so
            // full stick maps to the lock a driver would actually use at this speed, not
            // to full lock. With the aid off the stick is raw full lock and a plain angle.
            // Extra lock only for opposite lock: the tail's slip angle has the sign of the
            // turn, so it widens the limit when the stick points the other way and never
            // lets the driver wind on more lock into a slide.
            let opposite = raw.steer * rear_alpha < 0.0;
            let extra = if opposite { rear_alpha } else { 0.0 };
            let lock = self.full_lock_deg.max(5.0);
            let limit = if self.traction_aid {
                Self::stick_steer_limit_wb(v, extra, lock, self.wheelbase)
            } else {
                1.0
            };
            let stick = raw.steer.clamp(-1.0, 1.0);
            // Hands on the wheel (the tail not sliding): the stick sets the road-wheel angle,
            // stick x limit; centred = wheel held straight, so the front axle keeps its yaw
            // stiffness and damping and the car runs straight hands-off. At speed (fading in
            // from 90 to 180 km/h, where the car's own yaw damping is low) the hands also
            // catch the car's rotation relative to its path: YAW_CATCH deg of wheel against
            // each rad/s of body-slip rate.
            let gate = if self.traction_aid {
                ((speed - 2.0) / 3.0).clamp(0.0, 1.0)
            } else {
                0.0
            };
            let fast = ((v - CATCH_FROM) / (CATCH_TO - CATCH_FROM)).clamp(0.0, 1.0);
            let by_angle = stick * limit + gate * fast * YAW_CATCH * self.slip_rate / lock;
            // Tail out (rear slip angle fading in from SLIDE_FROM to SLIDE_TO): the hands go
            // light and the caster turns the wheel towards the front axle's path (opposite
            // lock); the stick then sets how far the front tyres point away from that path
            // (their slip angle, STICK_SLIP at full stick), plus the catch at any speed: the
            // hands unwind the countersteer as the car rotates back and add to it while the
            // slide grows (YAW_CATCH deg of front slip per rad/s of body-slip rate), which
            // stops the swing back from becoming a tank-slapper. The road-wheel angle d [deg]
            // moves as
            //     dd/dt = servo_rate(u) * (STICK_SLIP * stick + catch - front slip angle).
            let catch = YAW_CATCH * self.slip_rate;
            let by_slip = (self.steer
                + (stick * STICK_SLIP + catch - self.front_alpha.to_degrees()) / lock)
                .clamp(-1.0, 1.0);
            let w = self.slide_weight(speed, rear_alpha);
            let target = w * by_slip + (1.0 - w) * by_angle;
            // The yaw mode's speed is the forward speed along the car (u in the bicycle
            // model): speed x cos(rear slip angle), so in a drift (tail out 35 deg at
            // 60 km/h is 49 km/h forward) the servo stays at its low-speed rate.
            // Stick-to-angle (parking, or the aid off) follows at the low-speed rate.
            let u = v * rear_alpha.cos().max(0.0);
            let k = w * Self::servo_rate(u) + (1.0 - w) * SERVO_RATE;
            let mut step = ((target - self.steer) * k).clamp(-10.0, 10.0) * dt;
            if self.flick {
                // Flick steering (see FLICK_EDGE): with the tail in, the wheel moves towards
                // the angle mode's target at the keyboard's rates instead of the servo's.
                // With the tail out (past SLIDE_FROM, where the slide mode starts; also with
                // the aid off) the law is as above, so catching a slide is exactly as
                // without flicks.
                let travel = raw.stick_travel.map_or_else(
                    || {
                        crate::response::unshape(stick.abs(), crate::response::PAD_CURVE)
                            .copysign(stick)
                    },
                    |t| t.clamp(-1.0, 1.0),
                );
                let converged = (target - self.steer).abs() < FLICK_CONVERGED;
                let sliding = rear_alpha.abs().to_degrees() > SLIDE_FROM && speed > 2.0;
                if self.flick_step(travel, converged, sliding, dt) {
                    let (_, turn_rate, centre_rate) = Self::key_rates(v, lock);
                    let rate = Self::key_rate(self.steer, by_angle, turn_rate, centre_rate);
                    step = approach(self.steer, by_angle, rate, rate, dt) - self.steer;
                }
            } else {
                self.flick_state = Flick::default();
            }
            // Hands, not a thumb: the angle mode's share moves no faster than `HAND_SPEED`.
            let cap = Self::hand_rate_for(self.wheel_turn_deg) * dt;
            step = w * step + (1.0 - w) * step.clamp(-cap, cap);
            self.steer = (self.steer + step).clamp(-1.0, 1.0);
        } else {
            // Keyboard (`key_rates`).
            let lock = self.full_lock_deg.max(5.0);
            let (limit, turn_rate, centre_rate) = Self::key_rates(v, lock);
            let target = raw.steer.clamp(-1.0, 1.0) * limit;
            let rate = Self::key_rate(self.steer, target, turn_rate, centre_rate);
            self.steer = approach(self.steer, target, rate, rate, dt);
        }
        if !raw.analog_steer || raw.direct_steer {
            // Not the stick: a flick does not carry over to it.
            self.flick_state = Flick::default();
        }

        if raw.direct_pedals {
            self.throttle_cap = 1.0;
            self.throttle = raw.throttle.clamp(0.0, 1.0);
            self.brake = raw.brake.clamp(0.0, 1.0);
        } else if raw.analog_pedals {
            // A trigger has ~8 mm of travel where a throttle pedal has ~50 mm: the progressive
            // curve is applied where the pad is read (`response`, default half trigger = 24 %
            // pedal). Here the pedal follows that value with only ~30 ms of smoothing.
            let t = raw.throttle.clamp(0.0, 1.0);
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
        self.handbrake = approach(
            self.handbrake,
            raw.handbrake.clamp(0.0, 1.0),
            10.0,
            10.0,
            dt,
        );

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

    /// Weight of the stick's slide mode: 0 below SLIDE_FROM deg of rear slip angle, 1 from
    /// SLIDE_TO (smooth in between); 0 with the aid off and below walking pace, where slip
    /// angles mean nothing and the stick is a plain steering angle.
    fn slide_weight(&self, speed: f64, rear_alpha: f64) -> f64 {
        let ra = ((rear_alpha.abs().to_degrees() - SLIDE_FROM) / (SLIDE_TO - SLIDE_FROM))
            .clamp(0.0, 1.0);
        let slide = ra * ra * (3.0 - 2.0 * ra);
        if self.traction_aid {
            ((speed - 2.0) / 3.0).clamp(0.0, 1.0) * slide
        } else {
            0.0
        }
    }

    /// The stick position a thumb that knows the law uses (the drift driver model) to ask
    /// for the road-wheel lock fraction `target` while the tail is in, and for the front
    /// slip angle `slip` [deg, positive to the right] while it is out (blended as the law
    /// blends its two modes).
    pub fn stick_for(&self, target: f64, slip: f64, speed: f64, rear_alpha: f64) -> f64 {
        let lock = self.full_lock_deg.max(5.0);
        let extra = if target * rear_alpha < 0.0 {
            rear_alpha
        } else {
            0.0
        };
        let limit = if self.traction_aid {
            Self::stick_steer_limit_wb(speed.abs(), extra, lock, self.wheelbase)
        } else {
            1.0
        };
        let w = self.slide_weight(speed, rear_alpha);
        ((w * slip / lock + (1.0 - w) * target) / (w * STICK_SLIP / lock + (1.0 - w) * limit))
            .clamp(-1.0, 1.0)
    }

    /// Body-slip rate [rad/s] from the yaw rate [rad/s, positive left], the lateral
    /// acceleration [g, positive to the right as in the telemetry] and the speed [m/s].
    pub fn slip_rate_of(yaw_rate: f64, lat_g: f64, speed: f64) -> f64 {
        yaw_rate + lat_g * 9.81 / speed.abs().max(3.0)
    }

    pub fn reset(&mut self) {
        *self = InputShaper {
            traction_aid: self.traction_aid,
            flick: self.flick,
            wheel_turn_deg: self.wheel_turn_deg,
            wheelbase: self.wheelbase,
            ..InputShaper::default()
        };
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
        let raw = RawInput {
            steer: 0.4,
            direct_steer: true,
            throttle: 1.0,
            brake: 0.3,
            direct_pedals: true,
            clutch: 0.5,
            ..Default::default()
        };
        let c = s.update(&raw, 25.0, 0.5, 0.2, 0.001);
        assert_eq!(
            (c.steer, c.throttle, c.brake, c.clutch),
            (0.4, 1.0, 0.3, 0.5)
        );
        assert_eq!(s.throttle_cap, 1.0, "no traction aid");
        // Full lock at speed (the stick and keyboard paths limit it).
        let c = s.update(&RawInput { steer: -1.0, ..raw }, 30.0, 0.0, 0.0, 0.001);
        assert_eq!(c.steer, -1.0);
        // The same values from a stick are shaped.
        let mut p = InputShaper::default();
        let c = p.update(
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
            0.001,
        );
        assert!(c.steer.abs() < 0.1 && c.throttle < 0.1 && c.clutch == 0.0);
    }

    #[test]
    fn limits_are_road_wheel_angles_and_servo_slows_with_speed() {
        // The default rack's lock is the one the limits were calibrated on.
        let lock = m7_physics::Car::new(m7_physics::CarParams::roadster())
            .info()
            .full_lock_deg
            .abs();
        assert!(
            (lock - 24.7).abs() < 0.01 && lock == base_lock(),
            "default lock {lock:.2}"
        );
        // A long rack (the drift setup: 90 mm, 48 deg): full lock when parking, the same
        // road-wheel angles as the default from 50 km/h, keyboard and stick.
        let long = 48.2;
        assert_eq!(InputShaper::key_steer_limit(0.0, long), 1.0);
        for v in [14.0, 20.0, 30.0, 45.0] {
            let (a, b) = (
                InputShaper::key_steer_limit(v, long) * long,
                InputShaper::key_steer_limit(v, lock) * lock,
            );
            assert!(
                (a - b).abs() < 0.01 * b + 0.05,
                "key at {v}: {a:.2} vs {b:.2} deg"
            );
            let (a, b) = (
                InputShaper::stick_steer_limit(v, 0.0, long) * long,
                InputShaper::stick_steer_limit(v, 0.0, lock) * lock,
            );
            assert!((a - b).abs() < 1e-9, "stick at {v}: {a:.2} vs {b:.2} deg");
        }
        // Servo rate: 12 /s to 59 km/h, then (16.5 / v)^2.5.
        assert_eq!(InputShaper::servo_rate(10.0), SERVO_RATE);
        assert!((InputShaper::servo_rate(120.0 / 3.6) - 2.06).abs() < 0.02);
        assert!((InputShaper::servo_rate(160.0 / 3.6) - 1.01).abs() < 0.02);
    }

    #[test]
    fn stick_holds_the_wheel_and_countersteers_only_in_a_slide() {
        let stick = |steer: f64| RawInput {
            steer,
            analog_steer: true,
            ..Default::default()
        };
        let run = |s: &mut InputShaper, raw: &RawInput, v: f64, rear_alpha: f64| {
            for _ in 0..1000 {
                s.update(raw, v, 0.0, rear_alpha, 0.001);
            }
            s.steer
        };
        // Tail in: centred = wheel straight whatever the front slip angle (the slip law
        // used to follow it); held = the limited angle.
        let mut s = InputShaper {
            front_alpha: 0.05,
            steer: 0.1,
            ..Default::default()
        };
        assert!(run(&mut s, &stick(0.0), 25.0, 0.02).abs() < 1e-3);
        let lim = InputShaper::stick_steer_limit(25.0, 0.0, s.full_lock_deg);
        assert!((run(&mut s, &stick(1.0), 25.0, 0.02) - lim).abs() < 1e-3);
        // Tail out 15 deg (a left-hand slide: rear slip angle negative), stick centred: the
        // wheel turns towards the front axle's path (front slip angle to zero: opposite lock).
        let mut s = InputShaper::default();
        for _ in 0..1000 {
            // A crude front axle: its slip angle is the wheel angle minus its path's angle
            // (the path 10 deg to the right of the nose).
            s.front_alpha = (s.steer * s.full_lock_deg - 10.0).to_radians();
            s.update(&stick(0.0), 12.0, 0.0, -15f64.to_radians(), 0.001);
        }
        assert!(
            (s.steer * s.full_lock_deg - 10.0).abs() < 0.2,
            "opposite lock {:.2} deg",
            s.steer * s.full_lock_deg
        );
        // The catch: rotating back towards straight (body-slip rate against the slide)
        // unwinds that countersteer.
        let held = s.steer;
        s.slip_rate = -0.5;
        s.update(&stick(0.0), 12.0, 0.0, -15f64.to_radians(), 0.001);
        s.front_alpha = (s.steer * s.full_lock_deg - 10.0).to_radians();
        let mut t = s;
        run(&mut t, &stick(0.0), 12.0, -15f64.to_radians());
        assert!(t.steer < held, "{} vs {held}", t.steer);
        // The drift driver's inverse: the stick it picks gives the target it asked for.
        let mut s = InputShaper {
            front_alpha: 0.02,
            ..Default::default()
        };
        let k = s.stick_for(0.08, 0.0, 25.0, 0.02);
        assert!((run(&mut s, &stick(k), 25.0, 0.02) - 0.08).abs() < 1e-3);
    }

    /// The stick law before flick steering, verbatim: the reference for "flick off".
    fn legacy_stick(s: &mut InputShaper, raw: &RawInput, speed: f64, rear_alpha: f64, dt: f64) {
        let v = speed.abs();
        let opposite = raw.steer * rear_alpha < 0.0;
        let extra = if opposite { rear_alpha } else { 0.0 };
        let lock = s.full_lock_deg.max(5.0);
        let limit = if s.traction_aid {
            InputShaper::stick_steer_limit(v, extra, lock)
        } else {
            1.0
        };
        let stick = raw.steer.clamp(-1.0, 1.0);
        let gate = if s.traction_aid {
            ((speed - 2.0) / 3.0).clamp(0.0, 1.0)
        } else {
            0.0
        };
        let fast = ((v - CATCH_FROM) / (CATCH_TO - CATCH_FROM)).clamp(0.0, 1.0);
        let by_angle = stick * limit + gate * fast * YAW_CATCH * s.slip_rate / lock;
        let catch = YAW_CATCH * s.slip_rate;
        let by_slip = (s.steer + (stick * STICK_SLIP + catch - s.front_alpha.to_degrees()) / lock)
            .clamp(-1.0, 1.0);
        let w = s.slide_weight(speed, rear_alpha);
        let target = w * by_slip + (1.0 - w) * by_angle;
        let u = v * rear_alpha.cos().max(0.0);
        let k = w * InputShaper::servo_rate(u) + (1.0 - w) * SERVO_RATE;
        let step = ((target - s.steer) * k).clamp(-10.0, 10.0) * dt;
        let cap = InputShaper::hand_rate() * dt;
        let step = w * step + (1.0 - w) * step.clamp(-cap, cap);
        s.steer = (s.steer + step).clamp(-1.0, 1.0);
    }

    /// The keyboard law before `key_rates` was factored out, verbatim.
    fn legacy_key(s: &mut InputShaper, raw: &RawInput, speed: f64, dt: f64) {
        let v = speed.abs();
        let lock = s.full_lock_deg.max(5.0);
        let limit = InputShaper::key_steer_limit(v, lock);
        let scale = limit / InputShaper::key_steer_limit(v, base_lock());
        let target = raw.steer.clamp(-1.0, 1.0) * limit;
        let turn_rate = scale * 2.2 / (1.0 + v / 10.0);
        let centre_rate = scale * 3.5 / (1.0 + v / 25.0);
        let towards_centre = target.abs() < s.steer.abs() || target * s.steer < 0.0;
        let rate = if towards_centre {
            centre_rate.max(turn_rate)
        } else {
            turn_rate
        };
        s.steer = approach(s.steer, target, rate, rate, dt);
    }

    /// A deterministic, busy driving sequence: (stick or key value, speed, rear slip angle,
    /// front slip angle, body-slip rate) per millisecond, with flicks, holds, slow sweeps,
    /// slides both ways and speeds from parking to 200 km/h.
    fn busy(n: usize) -> Vec<(f64, f64, f64, f64, f64)> {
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
                (
                    stick,
                    speed,
                    ra,
                    0.1 * (1.7 * t).sin(),
                    0.6 * (2.3 * t).cos(),
                )
            })
            .collect()
    }

    fn stick_raw(steer: f64) -> RawInput {
        RawInput {
            steer,
            analog_steer: true,
            ..Default::default()
        }
    }

    #[test]
    fn flick_off_is_the_plain_stick_bit_for_bit() {
        for aid in [true, false] {
            let mut s = InputShaper {
                flick: false,
                traction_aid: aid,
                ..Default::default()
            };
            let mut r = s;
            for (k, (x, v, ra, fa, sr)) in busy(60_000).into_iter().enumerate() {
                s.front_alpha = fa;
                s.slip_rate = sr;
                r.front_alpha = fa;
                r.slip_rate = sr;
                let raw = RawInput {
                    stick_travel: Some(x),
                    ..stick_raw(x)
                };
                s.update(&raw, v, 0.0, ra, 0.001);
                legacy_stick(&mut r, &raw, v, ra, 0.001);
                assert_eq!(s.steer.to_bits(), r.steer.to_bits(), "aid {aid}, step {k}");
            }
        }
    }

    #[test]
    fn wheel_and_keyboard_untouched_bit_for_bit() {
        for flick in [true, false] {
            // Keyboard: the same as before `key_rates` was factored out.
            let mut s = InputShaper {
                flick,
                ..Default::default()
            };
            let mut r = s;
            for (k, (x, v, ra, fa, sr)) in busy(60_000).into_iter().enumerate() {
                s.front_alpha = fa;
                s.slip_rate = sr;
                let key = x.round();
                let raw = RawInput {
                    steer: key,
                    ..Default::default()
                };
                s.update(&raw, v, 0.0, ra, 0.001);
                legacy_key(&mut r, &raw, v, 0.001);
                assert_eq!(
                    s.steer.to_bits(),
                    r.steer.to_bits(),
                    "key, flick {flick}, step {k}"
                );
            }
            // Wheel: as is.
            let mut s = InputShaper {
                flick,
                ..Default::default()
            };
            for (x, v, ra, _, _) in busy(5_000) {
                let raw = RawInput {
                    steer: x,
                    direct_steer: true,
                    stick_travel: Some(x),
                    ..Default::default()
                };
                assert_eq!(
                    s.update(&raw, v, 0.0, ra, 0.001).steer.to_bits(),
                    x.to_bits()
                );
            }
        }
    }

    /// Run `raw` for `ms` milliseconds at `v` m/s (tail in); the wheel and whether flicking.
    fn hold(s: &mut InputShaper, raw: &RawInput, v: f64, ms: usize) -> (f64, bool) {
        for _ in 0..ms {
            s.update(raw, v, 0.0, 0.0, 0.001);
        }
        (s.steer, s.flick_state.on)
    }

    fn travel(t: f64) -> RawInput {
        RawInput {
            stick_travel: Some(t),
            ..stick_raw(crate::response::Curve::PAD.apply_signed(t))
        }
    }

    #[test]
    fn flick_enters_at_the_edge_and_steers_at_the_key_rate() {
        let v = 60.0 / 3.6;
        let lock = InputShaper::default().full_lock_deg;
        let (_, turn, centre) = InputShaper::key_rates(v, lock);
        // A slow push (0.5 travel/s) is proportional until the edge.
        let mut s = InputShaper::default();
        let mut off = InputShaper {
            flick: false,
            ..Default::default()
        };
        for i in 0..=1700 {
            let raw = travel(i as f64 * 0.0005);
            s.update(&raw, v, 0.0, 0.0, 0.001);
            off.update(&raw, v, 0.0, 0.0, 0.001);
            let t = i as f64 * 0.0005;
            assert_eq!(s.flick_state.on, t >= FLICK_EDGE, "travel {t}");
            if t < FLICK_EDGE {
                assert_eq!(s.steer, off.steer);
            }
        }
        // A 100 ms flick from the centre: the wheel turns at the keyboard's turn rate
        // (the stick's speed alone starts it), then returns at its centring rate.
        let mut s = InputShaper::default();
        let (a, on) = hold(&mut s, &travel(1.0), v, 100);
        assert!(on && (a - 0.1 * turn).abs() < 1e-9, "{a} vs {}", 0.1 * turn);
        let (b, on) = hold(&mut s, &travel(0.0), v, 10);
        assert!(on && (a - b - 0.01 * centre).abs() < 1e-9);
        // The plain stick would be over half way to the limit (as far as hands get).
        let mut p = InputShaper {
            flick: false,
            ..Default::default()
        };
        let (c, _) = hold(&mut p, &travel(1.0), v, 100);
        let lim = InputShaper::stick_steer_limit(v, 0.0, lock);
        assert!(
            c > 0.5 * lim && a < 0.3 * lim,
            "plain {c}, flick {a}, limit {lim}"
        );
    }

    #[test]
    fn flick_enters_on_fast_motion_and_hands_back_to_the_servo() {
        let v = 60.0 / 3.6;
        // Snapped to 60 % travel (not the edge) and held: rate-limited while it moves, then
        // the plain stick's servo from wherever the wheel is.
        let mut s = InputShaper::default();
        let (_, on) = hold(&mut s, &travel(0.6), v, 1);
        assert!(on, "fast motion starts a flick");
        let mut n = 1;
        while s.flick_state.on {
            hold(&mut s, &travel(0.6), v, 1);
            n += 1;
        }
        // Fast for about STICK_SPEED_TAU ln(0.6 / (FLICK_SPEED STICK_SPEED_TAU)), then FLICK_SETTLE.
        let expect =
            STICK_SPEED_TAU * (0.6f64 / (FLICK_SPEED * STICK_SPEED_TAU)).ln() + FLICK_SETTLE;
        assert!(
            ((n as f64) * 0.001 - expect).abs() < 0.003,
            "{n} ms vs {expect}"
        );
        let (a, _) = hold(&mut s, &travel(0.6), v, 1000);
        let mut p = InputShaper {
            flick: false,
            ..Default::default()
        };
        let (b, _) = hold(&mut p, &travel(0.6), v, 1000);
        assert!((a - b).abs() < 1e-5, "{a} vs {b}");
    }

    #[test]
    fn flick_ends_when_the_wheel_is_back_on_the_stick() {
        let v = 100.0 / 3.6;
        let lock = InputShaper::default().full_lock_deg;
        let (_, turn, centre) = InputShaper::key_rates(v, lock);
        let mut s = InputShaper::default();
        hold(&mut s, &travel(1.0), v, 300);
        let peak = s.steer;
        assert!((peak - 0.3 * turn).abs() < 1e-9);
        // Let go: back at the centring rate, flicking until centred (not when the stick
        // has settled), then the plain stick.
        let mut t = 0;
        while s.flick_state.on {
            hold(&mut s, &travel(0.0), v, 1);
            t += 1;
            assert!(t < 1000);
        }
        let expect = (peak / centre * 1000.0).ceil() as i32;
        assert!((t - expect).abs() <= 1, "{t} ms vs {expect}");
        assert!(s.steer.abs() < FLICK_CONVERGED);
        // Back to centre, then a slow move: proportional again.
        let mut p = InputShaper {
            flick: false,
            ..Default::default()
        };
        hold(&mut s, &travel(0.0), v, 500);
        hold(&mut p, &travel(0.0), v, 500);
        for i in 0..500 {
            let raw = travel(0.4 * i as f64 / 500.0);
            s.update(&raw, v, 0.0, 0.0, 0.001);
            p.update(&raw, v, 0.0, 0.0, 0.001);
            assert!(!s.flick_state.on);
        }
        assert!((s.steer - p.steer).abs() < 1e-6);
        // Held at the edge: the same angle as the plain stick in the end.
        let (a, _) = hold(&mut s, &travel(1.0), v, 3000);
        let (b, _) = hold(&mut p, &travel(1.0), v, 3000);
        assert!((a - b).abs() < 1e-9, "{a} vs {b}");
    }

    #[test]
    fn a_slide_is_caught_exactly_as_without_flicks() {
        // Tail out 15 deg to the right, slowly coming back in (the slide mode fading out
        // past SLIDE_FROM half way): full stick to opposite lock for 0.3 s, a flick back,
        // then held at the edge past the end of the slide and let go. Bit for bit the
        // plain stick, aid on or off: no flick starts or carries on while the tail is out, and a stick
        // still at the edge from the slide is not a flick when the tail comes back in.
        // The same with the aid off (no slide mode: the plain stick is a raw angle).
        let v = 50.0 / 3.6;
        for aid in [true, false] {
            let mut s = InputShaper {
                traction_aid: aid,
                ..Default::default()
            };
            let mut p = InputShaper {
                flick: false,
                ..s
            };
            for i in 0..3000 {
                let ra = (15.0 - 0.01 * i as f64).max(0.0).to_radians();
                let x = match i {
                    0..300 => -1.0,
                    300..340 => 1.0,
                    340..2000 => -1.0,
                    _ => 0.0,
                };
                for q in [&mut s, &mut p] {
                    q.front_alpha = (q.steer * q.full_lock_deg + 10.0).to_radians() * 0.3;
                    q.slip_rate = -0.2;
                    q.update(&travel(x), v, 0.0, ra, 0.001);
                }
                assert_eq!(s.steer.to_bits(), p.steer.to_bits(), "aid {aid}, step {i}");
            }
        }
        // The same flick with the tail in is a flick.
        let mut s = InputShaper::default();
        assert!(hold(&mut s, &travel(-1.0), v, 10).1);
    }

    #[test]
    fn stick_travel_defaults_to_the_pad_curve() {
        // A script's stick value (after the default curve) gives the same as the travel.
        let mut a = InputShaper::default();
        let mut b = InputShaper::default();
        for (x, v, ra, _, _) in busy(20_000) {
            let t = travel(x);
            a.update(&t, v, 0.0, ra, 0.001);
            b.update(&stick_raw(t.steer), v, 0.0, ra, 0.001);
            assert!((a.steer - b.steer).abs() < 1e-9);
        }
    }
    /// The stick turns the wheel no faster than hands can (`HAND_SPEED`), aid on or off,
    /// flick steering on or off; a slow stick is not held back.
    #[test]
    fn stick_is_limited_to_hand_speed() {
        for (aid, flick) in [(false, false), (false, true), (true, false), (true, true)] {
            let mut s = InputShaper {
                traction_aid: aid,
                flick,
                ..Default::default()
            };
            let mut worst = 0.0f64;
            for _ in 0..100 {
                let before = s.steer;
                s.update(&travel(1.0), 5.0, 0.0, 0.0, 0.001);
                worst = worst.max((s.steer - before) / 0.001);
            }
            assert!(worst <= InputShaper::hand_rate() + 1e-9, "aid {aid} flick {flick}: {worst}");
            // 0.1 s of full stick is at most 80 deg of steering wheel.
            assert!(s.steer <= 0.1 * InputShaper::hand_rate() + 1e-9, "{}", s.steer);
        }
        // Aid off, plain stick: the limit is what holds it (it was 70 % of full lock in 0.1 s).
        let mut s = InputShaper {
            traction_aid: false,
            flick: false,
            ..Default::default()
        };
        for _ in 0..100 {
            s.update(&travel(1.0), 5.0, 0.0, 0.0, 0.001);
        }
        assert!((s.steer - 0.1 * InputShaper::hand_rate()).abs() < 1e-6, "{}", s.steer);
        assert!((InputShaper::hand_rate() - 2.614).abs() < 1e-3);
    }

}

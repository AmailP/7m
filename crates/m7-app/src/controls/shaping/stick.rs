//! The gamepad's stick (and a finger on the screen): a steering angle, with caster
//! countersteer when the tail slides, and flick steering. Its figures are data
//! (`ControllerSettings`), the `settings` of the controller's device file
//! (`assets/controls/controller.json`), which holds the triggers' and the controller's
//! handbrake too. (The touch layer has no file: its finger and its pedals go through the same
//! law on the same figures.)

use super::curve::{unshape, PAD_CURVE};
use super::pedals::Triggers;
use super::rate::{hand_rate_for, key_rate, towards, RiseFall};
use super::{Aids, RawInput};
use crate::controls::{figures, CarSide};
use crate::data_file::FileError;
use std::sync::OnceLock;

/// The roadster's wheelbase [m], for the tests and evaluations that drive the stick law
/// without a sim (it gives the car's own, `CarSide::wheelbase_m`).
#[cfg(test)]
pub const STICK_WHEELBASE: f64 = 2.225;

/// How a controller moves the controls. Where a figure's basis is not said with it, the
/// game's own is assumed: carried unchanged from the shaping before this module. (Speeds are in
/// m/s here, in km/h in the file and on screen; the names there are the table's,
/// `figures::CONTROLLER`.)
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct ControllerSettings {
    pub stick: StickLaw,
    pub slide: SlideLaw,
    pub flick: FlickLaw,
    pub triggers: Triggers,
    /// The handbrake, while the triggers give the pedals (`Hands::step`).
    pub handbrake: RiseFall,
}

/// The stick as a steering angle, and how the hands on the wheel follow it.
///
/// Full stick is a little more wheel than the car can use: the kinematic angle of a corner
/// at `grip`, plus a margin that is `margin` up to `margin_speed`, falls linearly to
/// `margin_fast` at `margin_fast_speed` and to `margin_top` at `margin_top_speed`. The game's
/// figures are measured on the default car (constant speed, steer ramped slowly; physics test
/// `steer_angle_at_the_grip_peak`): the cornering grip peaks at 1.19 g at 60-80 km/h falling
/// to 1.09 g at 190, with the road wheels 4.6 to 6.1 deg beyond the kinematic angle of that
/// corner (95 % of the grip is reached 2 to 3 deg earlier). They give 11.4 deg at 60 km/h,
/// 7.9 at 100, 5.7 at 130, 4.3 at 150, 3.2 at 170, 2.5 at 200. The taper is for stability,
/// not grip: with 6 deg at 170 km/h a full-stick pulse swings back by 26 % of its first yaw
/// peak and with 4.5 the wider sweep still fails at 170 and 200
/// (`road_eval::stick_law_damped`, `stick_pendulum_report`); this taper passes both. So full
/// stick is just past the grip peak up to about 110 km/h and short of it above (still over
/// 95 % of the grip to about 170 km/h). (Until 2026-12 the margin fell from 5 deg towards 1.5
/// with speed, which kept full stick below the peak from 60 km/h up.)
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct StickLaw {
    /// The corner whose kinematic angle full stick asks for [g].
    pub grip: f64,
    /// The margin beyond it for the tyres' slip [deg].
    pub margin: f64,
    /// Speed up to which the margin is whole [m/s] (the game's: 100 km/h).
    pub margin_speed: f64,
    /// The margin at a fast speed [deg].
    pub margin_fast: f64,
    /// That fast speed [m/s] (170 km/h).
    pub margin_fast_speed: f64,
    /// The margin at the top [deg].
    pub margin_top: f64,
    /// Speed from which it is that [m/s] (200 km/h).
    pub margin_top_speed: f64,
    /// Slide mode: the front slip angle at full stick [deg].
    pub slip: f64,
    /// The servo: the rate at which the road wheels follow the target [1/s], in the angle
    /// mode always, in the slide mode up to `follow_speed`.
    pub follow: f64,
    /// Speed above which the slide mode's servo slows down [m/s] (59 km/h).
    pub follow_speed: f64,
    /// How steeply it does: as (`follow_speed` / v) to this power [no unit] (`servo_rate`).
    pub follow_fade: f64,
    /// The fastest the servo turns the wheel [lock fractions/s].
    pub follow_limit: f64,
    /// Forward speed at which the slide mode and the catch start to come in with the aid
    /// on [m/s]: below, slip angles mean nothing.
    pub aid_from: f64,
    /// Over how much more speed they come in whole [m/s].
    pub aid_over: f64,
    /// Forward speed above which a tail past `SlideLaw::from` counts as out, so there are no
    /// flicks [m/s].
    pub slide_speed: f64,
    /// How fast hands can turn the steering wheel [deg/s of steering-wheel angle]. A
    /// thumb-stick moves end to end in a few hundredths of a second; a driver's hands do not.
    /// The game's 800 deg/s is a quick, skilled correction (emergency manoeuvres measured on
    /// real drivers peak around 700 to 1000 deg/s). Always applied to the angle mode, with
    /// the aid on or off; the slide mode is the caster turning the wheel through light hands
    /// and keeps its own rate.
    pub hand_speed: f64,
}

/// The slide mode (caster countersteer) and the catch.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct SlideLaw {
    /// Rear slip angle at which the slide mode starts to fade in [deg].
    pub from: f64,
    /// Where it is fully in [deg].
    pub full: f64,
    /// The catch: degrees [road-wheel angle; front slip angle in the slide mode] the hands
    /// steer against the car's rotation relative to its path, per rad/s of body-slip rate.
    /// Fully in the slide mode; in the angle mode only at speed, fading in from `catch_from`
    /// to `catch_full` (the game's are 90 and 180 km/h), where the car's own yaw damping is
    /// low.
    pub catch: f64,
    /// Speed at which it starts to come in with the tail in line [m/s].
    pub catch_from: f64,
    /// Speed at which it is fully in [m/s].
    pub catch_full: f64,
}

/// Flick steering (stick only). Hitting "30 % stick" with a thumb is hard, so players flick
/// the stick to the edge and back, like tapping a key; with the plain stick law a flick
/// is a near-full-limit jab however short it is (the servo is 70 % there in 0.1 s). While
/// the stick flicks, the angle mode's wheel moves towards the same target (stick x the
/// stick limit, so the stick's speed-dependent limit is kept) at the flick's own rates
/// (`flick_rates`: turning in at the turn rate, back towards centre at the centring rate),
/// so a short flick is a small step and a long one a big step.
///
/// A flick starts when the raw stick travel (before the response curve) reaches `edge`, or
/// when the stick moves outwards faster than `speed` (the game's: full travel in 0.1 s; so
/// the way out to the edge does not jump the wheel). It ends when the stick is inside `edge`
/// and has been slower than `speed` for `settle`, and, if it reached the edge, the wheel is
/// back within `converged` of where the proportional law puts it (so letting go returns at
/// the centring rate). A quick but deliberate move to a middle position is therefore
/// rate-limited only while it moves (plus `settle`), and a quick move back towards the
/// centre from a held angle is the plain stick. The stick's speed is
/// |travel − travel low-passed| / `filter`, which is the speed for a steady movement and
/// ignores the steps of a stick read once per frame.
///
/// With the tail out (rear slip angle past `SlideLaw::from`, where the slide mode starts;
/// with the aid on or off) there are no flicks: the stick law is exactly the plain one, so
/// catching a slide is unchanged, and a stick held at the edge through the slide is not
/// taken for a flick when the tail comes back.
///
/// The rates and the reach equal the keyboard's in the game's files today, on purpose
/// figures of their own.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct FlickLaw {
    /// Stick travel that is the edge (0..1].
    pub edge: f64,
    /// Stick speed that starts a flick [travel/s].
    pub speed: f64,
    /// How long the stick has to be slower than that for the flick to end [s].
    pub settle: f64,
    /// Time constant of the low-passed travel the stick's speed is taken from [s].
    pub filter: f64,
    /// How near the wheel has to be to the proportional angle for the flick to end [lock
    /// fraction].
    pub converged: f64,
    /// The wheel's turn rate at a standstill [lock fractions/s, on the lock the rates are
    /// calibrated on].
    pub turn: f64,
    /// Speed at which the turn rate has halved [m/s].
    pub turn_half_speed: f64,
    /// Its centring rate at a standstill [lock fractions/s].
    pub centre: f64,
    /// Speed at which the centring rate has halved [m/s].
    pub centre_half_speed: f64,
    /// Speed at which the road-wheel angle the rates are scaled with (`flick_reach`) has
    /// halved [m/s].
    pub reach_half_speed: f64,
    /// Its least fraction at speed (0..1].
    pub reach_floor: f64,
    /// Speed at which half of a longer rack's extra lock is left in it [m/s].
    pub extra_lock_speed: f64,
}

impl ControllerSettings {
    /// The settings of a controller's file, `file` its name for the errors, by the gamepad's
    /// table (`figures::CONTROLLER`).
    pub fn from_text(file: &str, text: &str) -> Result<ControllerSettings, FileError> {
        figures::CONTROLLER.from_text(file, text)
    }

    /// The game's own settings.
    pub fn built_in() -> &'static ControllerSettings {
        static CONTROLLER: OnceLock<ControllerSettings> = OnceLock::new();
        CONTROLLER.get_or_init(|| figures::CONTROLLER.read_game())
    }
}

/// The lock fraction the flick's rates are scaled with, at forward speed `v` [m/s] with
/// `lock` [deg] at full lock, calibrated on the lock `base` [deg].
fn flick_reach(v: f64, lock: f64, base: f64, k: &FlickLaw) -> f64 {
    let lock = lock.max(5.0);
    let v = v.abs();
    let frac = (1.0 / (1.0 + (v / k.reach_half_speed).powi(2))).max(k.reach_floor);
    let extra = (lock - base).max(0.0) / (1.0 + (v / k.extra_lock_speed).powi(4));
    (frac * (base / lock) + extra / lock).min(1.0)
}

/// The rates the wheel moves at while the stick flicks, at forward speed `v` [m/s] with
/// `lock` [deg] at full lock: (turn rate, centring rate) in lock fractions per second. As
/// road-wheel angles they are those of the lock `base` [deg] they are calibrated on, so more
/// lock changes nothing at speed.
pub fn flick_rates(v: f64, lock: f64, base: f64, k: &FlickLaw) -> (f64, f64) {
    let scale = flick_reach(v, lock, base, k) / flick_reach(v, base, base, k);
    let turn_rate = scale * k.turn / (1.0 + v / k.turn_half_speed);
    let centre_rate = scale * k.centre / (1.0 + v / k.centre_half_speed);
    (turn_rate, centre_rate)
}

/// Flick detector of the stick path.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Flick {
    /// Flicking: the angle mode moves at the flick's rates (`flick_rates`).
    on: bool,
    /// This flick reached the edge (`FlickLaw::edge`): it stays on until the wheel is back on
    /// the proportional angle.
    edge: bool,
    /// Stick travel low-passed with `FlickLaw::filter` (for its speed).
    travel_lp: f64,
    /// Time the stick has been slower than `FlickLaw::speed` [s].
    slow_for: f64,
    /// The stick has been at the edge since the tail was last out (not a flick).
    held_edge: bool,
}

impl Flick {
    /// Flick detector, once per physics step on the stick path: true while the stick
    /// flicks (`FlickLaw`); `converged`: the wheel is on the proportional law's target;
    /// `sliding`: the tail is out, which ends a flick and starts none.
    fn step(&mut self, travel: f64, converged: bool, sliding: bool, k: &FlickLaw, dt: f64) -> bool {
        self.travel_lp += (travel - self.travel_lp) * (dt / k.filter).min(1.0);
        let moved = travel - self.travel_lp;
        // Fast outwards only: snapping back towards the centre from a held angle is the
        // plain stick (a flick's own way back is already a flick).
        let fast = moved.abs() > k.speed * k.filter;
        let outwards = fast && moved * travel > 0.0;
        let edge = travel.abs() >= k.edge;
        self.slow_for = if fast { 0.0 } else { self.slow_for + dt };
        if sliding {
            // Tail out: the plain stick law (the slide mode and its catch exactly as
            // without flicks). A stick still at the edge from the slide is not a new flick.
            self.on = false;
            self.edge = false;
            self.held_edge = edge;
            return false;
        }
        self.held_edge &= edge;
        if (edge && !self.held_edge) || outwards {
            self.on = true;
            self.edge |= edge;
        } else if self.on && !edge && self.slow_for >= k.settle && (!self.edge || converged) {
            self.on = false;
            self.edge = false;
        }
        self.on
    }
}

/// Servo rate of the stick's slide mode at forward speed `v` [m/s] (along the car) [1/s].
///
/// Why it falls with speed (from when the slip law was the whole stick law): it holds the
/// front slip angle where the stick puts it, so within its bandwidth the front axle stops
/// resisting yaw and the car yaws on the rear axle alone. In the linear bicycle model that
/// mode has a natural frequency sqrt(b Cr / Iz), independent of speed (~1.5 Hz here), and a
/// damping rate Cr (1/m + b^2/Iz) / v that falls as 1/v; the servo's lag takes damping away
/// on top. Keeping the servo slower than the mode at speed leaves the wheel effectively
/// held over one yaw swing (close to the fixed-wheel car, which damps it) while the slip
/// angle still settles where the stick asks. The model (rear and front axle stiffness and
/// the tyres' relaxation fitted to this car's measured yaw responses) gives the fastest
/// rate for a damping ratio of 0.5 as about 13 /s at 60 km/h, 5.3 at 80, 3.0 at 100 and 1.8
/// at 120, falling as about v^-2.7; on the simulation 12 (59 km/h / v)^2.5 keeps the stick
/// pulse at a damping ratio of 0.74 or more at every speed tested to 200 km/h (5.7 /s at
/// 80, 2.1 at 120, 1.0 at 160, 0.6 at 200 km/h), and the old fixed 12 /s up to 59 km/h,
/// where it was already well damped.
pub fn servo_rate(v: f64, k: &StickLaw) -> f64 {
    k.follow * (k.follow_speed / v.abs().max(0.1)).powf(k.follow_fade).min(1.0)
}

/// Largest stick steering fraction at speed `v` [m/s] with `lock` [deg] at full lock:
/// the road-wheel angle for a `grip` corner at this speed plus the margin for the
/// tyres' slip (together about the grip peak, see `StickLaw`), plus whatever
/// the tail is already out by so there is always opposite lock available. `wheelbase` [m] is
/// the car's.
pub fn stick_steer_limit_wb(
    v: f64,
    rear_alpha: f64,
    lock: f64,
    wheelbase: f64,
    k: &StickLaw,
) -> f64 {
    let v = v.abs().max(3.0);
    let kinematic = (wheelbase * k.grip * 9.81 / (v * v)).atan().to_degrees();
    let fast_over = k.margin_fast_speed - k.margin_speed;
    let fast = ((v - k.margin_speed) / fast_over).clamp(0.0, 1.0);
    let top_over = k.margin_top_speed - k.margin_fast_speed;
    let top = ((v - k.margin_fast_speed) / top_over).clamp(0.0, 1.0);
    let margin =
        k.margin + (k.margin_fast - k.margin) * fast + (k.margin_top - k.margin_fast) * top;
    let allowed = kinematic + margin + rear_alpha.abs().to_degrees();
    (allowed / lock.max(5.0)).min(1.0)
}

/// Weight of the stick's slide mode: 0 below `SlideLaw::from` of rear slip angle, 1 from
/// `SlideLaw::full` (smooth in between); 0 with the aid off and below walking pace, where slip
/// angles mean nothing and the stick is a plain steering angle.
fn slide_weight(traction: bool, speed: f64, rear_alpha: f64, c: &ControllerSettings) -> f64 {
    let (k, s) = (&c.stick, &c.slide);
    let ra = ((rear_alpha.abs().to_degrees() - s.from) / (s.full - s.from)).clamp(0.0, 1.0);
    let slide = ra * ra * (3.0 - 2.0 * ra);
    if traction {
        ((speed - k.aid_from) / k.aid_over).clamp(0.0, 1.0) * slide
    } else {
        0.0
    }
}

/// The steering after one tick on the stick, from `steer`. `base`: the lock the flick's rates
/// are calibrated on [deg]; `c`: the controller's settings.
#[allow(clippy::too_many_arguments)]
pub fn stick_steer(
    steer: f64,
    flick: &mut Flick,
    raw: &RawInput,
    aids: Aids,
    car: &CarSide,
    base: f64,
    c: &ControllerSettings,
    dt: f64,
) -> f64 {
    let (k, s) = (&c.stick, &c.slide);
    let (speed, rear_alpha) = (car.speed, car.rear_alpha);
    let v = speed.abs();
    // A thumb-stick has ~1 cm of travel where a steering wheel has 1.3 turns, so
    // full stick maps to the lock a driver would actually use at this speed, not
    // to full lock. With the aid off the stick is raw full lock and a plain angle.
    // Extra lock only for opposite lock: the tail's slip angle has the sign of the
    // turn, so it widens the limit when the stick points the other way and never
    // lets the driver wind on more lock into a slide.
    let opposite = raw.steer * rear_alpha < 0.0;
    let extra = if opposite { rear_alpha } else { 0.0 };
    let lock = car.full_lock_deg.max(5.0);
    let limit = if aids.traction {
        stick_steer_limit_wb(v, extra, lock, car.wheelbase_m, k)
    } else {
        1.0
    };
    let stick = raw.steer.clamp(-1.0, 1.0);
    // Hands on the wheel (the tail not sliding): the stick sets the road-wheel angle,
    // stick x limit; centred = wheel held straight, so the front axle keeps its yaw
    // stiffness and damping and the car runs straight hands-off. At speed (fading in
    // from `catch_from` to `catch_full`, where the car's own yaw damping is low) the hands
    // also catch the car's rotation relative to its path: `catch` deg of wheel against
    // each rad/s of body-slip rate.
    let gate = if aids.traction {
        ((speed - k.aid_from) / k.aid_over).clamp(0.0, 1.0)
    } else {
        0.0
    };
    let fast = ((v - s.catch_from) / (s.catch_full - s.catch_from)).clamp(0.0, 1.0);
    let by_angle = stick * limit + gate * fast * s.catch * car.slip_rate / lock;
    // Tail out (rear slip angle fading in from `slide.from` to `slide.full`): the hands go
    // light and the caster turns the wheel towards the front axle's path (opposite
    // lock); the stick then sets how far the front tyres point away from that path
    // (their slip angle, `slip` at full stick), plus the catch at any speed: the
    // hands unwind the countersteer as the car rotates back and add to it while the
    // slide grows (`catch` deg of front slip per rad/s of body-slip rate), which
    // stops the swing back from becoming a tank-slapper. The road-wheel angle d [deg]
    // moves as
    //     dd/dt = servo_rate(u) * (slip * stick + catch - front slip angle).
    let catch = s.catch * car.slip_rate;
    let by_slip = (steer + (stick * k.slip + catch - car.front_alpha.to_degrees()) / lock)
        .clamp(-1.0, 1.0);
    let w = slide_weight(aids.traction, speed, rear_alpha, c);
    let target = w * by_slip + (1.0 - w) * by_angle;
    // The yaw mode's speed is the forward speed along the car (u in the bicycle
    // model): speed x cos(rear slip angle), so in a drift (tail out 35 deg at
    // 60 km/h is 49 km/h forward) the servo stays at its low-speed rate.
    // Stick-to-angle (parking, or the aid off) follows at the low-speed rate.
    let u = v * rear_alpha.cos().max(0.0);
    let rate = w * servo_rate(u, k) + (1.0 - w) * k.follow;
    let mut step = ((target - steer) * rate).clamp(-k.follow_limit, k.follow_limit) * dt;
    if aids.flick {
        // Flick steering (see `FlickLaw`): with the tail in, the wheel moves towards
        // the angle mode's target at the flick's rates instead of the servo's.
        // With the tail out (past `slide.from`, where the slide mode starts; also with
        // the aid off) the law is as above, so catching a slide is exactly as
        // without flicks.
        let travel = raw.stick_travel.map_or_else(
            || unshape(stick.abs(), PAD_CURVE).copysign(stick),
            |t| t.clamp(-1.0, 1.0),
        );
        let converged = (target - steer).abs() < c.flick.converged;
        let sliding = rear_alpha.abs().to_degrees() > s.from && speed > k.slide_speed;
        if flick.step(travel, converged, sliding, &c.flick, dt) {
            let (turn_rate, centre_rate) = flick_rates(v, lock, base, &c.flick);
            let rate = key_rate(steer, by_angle, turn_rate, centre_rate);
            step = towards(steer, by_angle, rate, rate, dt) - steer;
        }
    } else {
        *flick = Flick::default();
    }
    // Hands, not a thumb: the angle mode's share moves no faster than `hand_speed`.
    let cap = hand_rate_for(k.hand_speed, car.wheel_turn_deg) * dt;
    step = w * step + (1.0 - w) * step.clamp(-cap, cap);
    (steer + step).clamp(-1.0, 1.0)
}

/// The stick position a thumb that knows the law uses (the drift driver model) to ask
/// for the road-wheel lock fraction `target` while the tail is in, and for the front
/// slip angle `slip` [deg, positive to the right] while it is out (blended as the law
/// blends its two modes).
#[cfg(test)]
pub fn stick_for(target: f64, slip: f64, aids: Aids, car: &CarSide, c: &ControllerSettings) -> f64 {
    let (speed, rear_alpha) = (car.speed, car.rear_alpha);
    let lock = car.full_lock_deg.max(5.0);
    let extra = if target * rear_alpha < 0.0 {
        rear_alpha
    } else {
        0.0
    };
    let limit = if aids.traction {
        stick_steer_limit_wb(speed.abs(), extra, lock, car.wheelbase_m, &c.stick)
    } else {
        1.0
    };
    let w = slide_weight(aids.traction, speed, rear_alpha, c);
    ((w * slip / lock + (1.0 - w) * target) / (w * c.stick.slip / lock + (1.0 - w) * limit))
        .clamp(-1.0, 1.0)
}

#[cfg(test)]
mod tests {
    use super::super::curve::Curve;
    use super::super::tests::{busy, stick_raw, Rig};
    use super::super::{BASE_LOCK_DEG, TEST_WHEEL_TURN_DEG};
    use super::*;
    use crate::controls::device_file;
    use crate::controls::settings::{Settings, CONTROLLER_FIXTURE};
    use serde_json::{json, Value};

    /// The frozen figures, each written down here and nowhere else in the code. They never
    /// change: a new default is a change of the game's file alone.
    #[test]
    fn the_fixtures_figures() {
        let expected = ControllerSettings {
            stick: StickLaw {
                grip: 1.2,
                margin: 6.0,
                margin_speed: 28.0,
                margin_fast: 2.5,
                margin_fast_speed: 47.0,
                margin_top: 2.0,
                margin_top_speed: 55.5,
                slip: 9.0,
                follow: 12.0,
                follow_speed: 16.5,
                follow_fade: 2.5,
                follow_limit: 10.0,
                aid_from: 2.0,
                aid_over: 3.0,
                slide_speed: 2.0,
                hand_speed: 800.0,
            },
            slide: SlideLaw {
                from: 4.0,
                full: 8.0,
                catch: 4.0,
                catch_from: 25.0,
                catch_full: 50.0,
            },
            flick: FlickLaw {
                edge: 0.85,
                speed: 10.0,
                settle: 0.03,
                filter: 0.02,
                converged: 0.002,
                turn: 2.2,
                turn_half_speed: 10.0,
                centre: 3.5,
                centre_half_speed: 25.0,
                reach_half_speed: 14.0,
                reach_floor: 0.18,
                extra_lock_speed: 4.0,
            },
            triggers: Triggers {
                throttle: RiseFall {
                    rise: 30.0,
                    fall: 40.0,
                },
                brake: RiseFall {
                    rise: 20.0,
                    fall: 20.0,
                },
            },
            handbrake: RiseFall {
                rise: 10.0,
                fall: 10.0,
            },
        };
        let read = ControllerSettings::from_text("controller.json", CONTROLLER_FIXTURE);
        assert_eq!(read, Ok(expected));
        assert_eq!(Settings::fixture().controller, expected);
    }

    #[test]
    fn a_wrong_file_is_refused_with_its_field() {
        let refused = |edit: fn(&mut Value)| {
            let text = device_file::edited(CONTROLLER_FIXTURE, edit);
            ControllerSettings::from_text("controller.json", &text).unwrap_err()
        };
        let e = refused(|v| v["settings"]["brake"] = json!({ "press_speed": 20 }));
        assert_eq!(e.field, "settings.brake");
        assert!(e.what.contains("\"release_speed\" is missing"), "{e}");
        let e = refused(|v| v["settings"]["stick"]["full_stick_corner"] = json!(0));
        assert_eq!(e.field, "settings.stick.full_stick_corner");
        let e = refused(|v| v["settings"]["flick"]["edge"] = json!(1.1));
        assert_eq!(e.field, "settings.flick.edge");
        // The ends of a range in order: from one to the same would divide by nothing.
        let e = refused(|v| v["settings"]["slide"]["whole_at"] = json!(4));
        assert_eq!(e.field, "settings.slide.whole_at");
        assert!(e.what.contains("should be above \"begins_at\", 4, is 4"), "{e}");
        let e = refused(|v| v["settings"]["slide"]["catch_whole_at"] = json!(72));
        assert_eq!(e.field, "settings.slide.catch_whole_at");
        let e = refused(|v| v["settings"]["stick"]["top_allowance_from"] = json!(108));
        assert_eq!(e.field, "settings.stick.top_allowance_from");
        assert_eq!(refused(|v| v["kind"] = json!("keyboard")).field, "kind");
    }

    /// The limit on the frozen figures, for the roadster's wheelbase, the tail in line.
    fn limit(v: f64, lock: f64) -> f64 {
        let k = &Settings::fixture().controller.stick;
        stick_steer_limit_wb(v, 0.0, lock, STICK_WHEELBASE, k)
    }

    /// The hands' limit on the frozen figures, on the roadster's steering wheel.
    fn hand_rate() -> f64 {
        let k = &Settings::fixture().controller.stick;
        hand_rate_for(k.hand_speed, TEST_WHEEL_TURN_DEG)
    }

    #[test]
    fn stick_holds_the_wheel_and_countersteers_only_in_a_slide() {
        let stick = |steer: f64| RawInput {
            steer,
            analog_steer: true,
            ..Default::default()
        };
        let run = |s: &mut Rig, raw: &RawInput, v: f64, rear_alpha: f64| {
            for _ in 0..1000 {
                s.step(raw, v, 0.0, rear_alpha);
            }
            s.hands.steer
        };
        // Tail in: centred = wheel straight whatever the front slip angle (the slip law
        // used to follow it); held = the limited angle.
        let mut s = Rig::default();
        s.car.front_alpha = 0.05;
        s.hands.steer = 0.1;
        assert!(run(&mut s, &stick(0.0), 25.0, 0.02).abs() < 1e-3);
        let lim = limit(25.0, s.car.full_lock_deg);
        assert!((run(&mut s, &stick(1.0), 25.0, 0.02) - lim).abs() < 1e-3);
        // Tail out 15 deg (a left-hand slide: rear slip angle negative), stick centred: the
        // wheel turns towards the front axle's path (front slip angle to zero: opposite lock).
        let mut s = Rig::default();
        for _ in 0..1000 {
            // A crude front axle: its slip angle is the wheel angle minus its path's angle
            // (the path 10 deg to the right of the nose).
            s.car.front_alpha = (s.hands.steer * s.car.full_lock_deg - 10.0).to_radians();
            s.step(&stick(0.0), 12.0, 0.0, -15f64.to_radians());
        }
        assert!(
            (s.hands.steer * s.car.full_lock_deg - 10.0).abs() < 0.2,
            "opposite lock {:.2} deg",
            s.hands.steer * s.car.full_lock_deg
        );
        // The catch: rotating back towards straight (body-slip rate against the slide)
        // unwinds that countersteer.
        let held = s.hands.steer;
        s.car.slip_rate = -0.5;
        s.step(&stick(0.0), 12.0, 0.0, -15f64.to_radians());
        s.car.front_alpha = (s.hands.steer * s.car.full_lock_deg - 10.0).to_radians();
        let mut t = s;
        run(&mut t, &stick(0.0), 12.0, -15f64.to_radians());
        assert!(t.hands.steer < held, "{} vs {held}", t.hands.steer);
        // The drift driver's inverse: the stick it picks gives the target it asked for.
        let mut s = Rig::default();
        s.car.front_alpha = 0.02;
        s.car.speed = 25.0;
        s.car.rear_alpha = 0.02;
        let k = stick_for(0.08, 0.0, s.aids, &s.car, &Settings::fixture().controller);
        assert!((run(&mut s, &stick(k), 25.0, 0.02) - 0.08).abs() < 1e-3);
    }

    /// The stick law before flick steering, its form kept as it was (the figures are the
    /// settings', held by `the_fixtures_figures`): the reference for "flick off".
    fn legacy_stick(s: &mut Rig, raw: &RawInput, speed: f64, rear_alpha: f64, dt: f64) {
        let c = &Settings::fixture().controller;
        let (k, slide) = (&c.stick, &c.slide);
        let v = speed.abs();
        let opposite = raw.steer * rear_alpha < 0.0;
        let extra = if opposite { rear_alpha } else { 0.0 };
        let lock = s.car.full_lock_deg.max(5.0);
        let limit = if s.aids.traction {
            stick_steer_limit_wb(v, extra, lock, STICK_WHEELBASE, k)
        } else {
            1.0
        };
        let stick = raw.steer.clamp(-1.0, 1.0);
        let gate = if s.aids.traction {
            ((speed - k.aid_from) / k.aid_over).clamp(0.0, 1.0)
        } else {
            0.0
        };
        let catch_over = slide.catch_full - slide.catch_from;
        let fast = ((v - slide.catch_from) / catch_over).clamp(0.0, 1.0);
        let by_angle = stick * limit + gate * fast * slide.catch * s.car.slip_rate / lock;
        let catch = slide.catch * s.car.slip_rate;
        let by_slip = (s.hands.steer
            + (stick * k.slip + catch - s.car.front_alpha.to_degrees()) / lock)
            .clamp(-1.0, 1.0);
        let w = slide_weight(s.aids.traction, speed, rear_alpha, c);
        let target = w * by_slip + (1.0 - w) * by_angle;
        let u = v * rear_alpha.cos().max(0.0);
        let rate = w * servo_rate(u, k) + (1.0 - w) * k.follow;
        let most = k.follow_limit;
        let step = ((target - s.hands.steer) * rate).clamp(-most, most) * dt;
        let cap = hand_rate() * dt;
        let step = w * step + (1.0 - w) * step.clamp(-cap, cap);
        s.hands.steer = (s.hands.steer + step).clamp(-1.0, 1.0);
    }

    #[test]
    fn flick_off_is_the_plain_stick_bit_for_bit() {
        for aid in [true, false] {
            let mut s = Rig::with(aid, false);
            let mut r = s;
            for (k, (x, v, ra, fa, sr)) in busy(60_000).into_iter().enumerate() {
                s.car.front_alpha = fa;
                s.car.slip_rate = sr;
                r.car.front_alpha = fa;
                r.car.slip_rate = sr;
                let raw = RawInput {
                    stick_travel: Some(x),
                    ..stick_raw(x)
                };
                s.step(&raw, v, 0.0, ra);
                legacy_stick(&mut r, &raw, v, ra, 0.001);
                assert_eq!(
                    s.hands.steer.to_bits(),
                    r.hands.steer.to_bits(),
                    "aid {aid}, step {k}"
                );
            }
        }
    }

    /// Run `raw` for `ms` milliseconds at `v` m/s (tail in); the wheel and whether flicking.
    fn hold(s: &mut Rig, raw: &RawInput, v: f64, ms: usize) -> (f64, bool) {
        for _ in 0..ms {
            s.step(raw, v, 0.0, 0.0);
        }
        (s.hands.steer, s.hands.flick.on)
    }

    fn travel(t: f64) -> RawInput {
        RawInput {
            stick_travel: Some(t),
            ..stick_raw(Curve::PAD.apply_signed(t))
        }
    }

    #[test]
    fn flick_enters_at_the_edge_and_steers_at_its_own_rates() {
        let game = Settings::fixture().controller.flick;
        let v = 60.0 / 3.6;
        let lock = Rig::default().car.full_lock_deg;
        let (turn, centre) = flick_rates(v, lock, BASE_LOCK_DEG, &game);
        // A slow push (0.5 travel/s) is proportional until the edge.
        let mut s = Rig::default();
        let mut off = Rig::with(true, false);
        for i in 0..=1700 {
            let raw = travel(i as f64 * 0.0005);
            s.step(&raw, v, 0.0, 0.0);
            off.step(&raw, v, 0.0, 0.0);
            let t = i as f64 * 0.0005;
            assert_eq!(s.hands.flick.on, t >= game.edge, "travel {t}");
            if t < game.edge {
                assert_eq!(s.hands.steer, off.hands.steer);
            }
        }
        // A 100 ms flick from the centre: the wheel turns at the flick's turn rate
        // (the stick's speed alone starts it), then returns at its centring rate.
        let mut s = Rig::default();
        let (a, on) = hold(&mut s, &travel(1.0), v, 100);
        assert!(on && (a - 0.1 * turn).abs() < 1e-9, "{a} vs {}", 0.1 * turn);
        let (b, on) = hold(&mut s, &travel(0.0), v, 10);
        assert!(on && (a - b - 0.01 * centre).abs() < 1e-9);
        // The plain stick would be over half way to the limit (as far as hands get).
        let mut p = Rig::with(true, false);
        let (c, _) = hold(&mut p, &travel(1.0), v, 100);
        let lim = limit(v, lock);
        assert!(
            c > 0.5 * lim && a < 0.3 * lim,
            "plain {c}, flick {a}, limit {lim}"
        );
    }

    /// The edge alone changed moves where a slow push becomes a flick; short of both edges and
    /// with flick steering off nothing changes.
    #[test]
    fn the_flicks_edge_is_where_it_begins() {
        let game = Settings::fixture().controller.flick;
        let v = 60.0 / 3.6;
        for flick in [true, false] {
            let mut a = Rig::with(true, flick);
            let mut b = a;
            b.hands.settings.controller.flick.edge = 0.5;
            // 0.5 travel/s: too slow to start a flick by its speed.
            for i in 0..=1600 {
                let t = i as f64 * 0.0005;
                a.step(&travel(t), v, 0.0, 0.0);
                b.step(&travel(t), v, 0.0, 0.0);
                assert!(t < game.edge && !a.hands.flick.on);
                assert_eq!(b.hands.flick.on, flick && t >= 0.5, "travel {t}");
                if t < 0.5 || !flick {
                    assert_eq!(a.hands.steer.to_bits(), b.hands.steer.to_bits());
                }
            }
        }
    }

    #[test]
    fn flick_enters_on_fast_motion_and_hands_back_to_the_servo() {
        let v = 60.0 / 3.6;
        // Snapped to 60 % travel (not the edge) and held: rate-limited while it moves, then
        // the plain stick's servo from wherever the wheel is.
        let mut s = Rig::default();
        let (_, on) = hold(&mut s, &travel(0.6), v, 1);
        assert!(on, "fast motion starts a flick");
        let mut n = 1;
        while s.hands.flick.on {
            hold(&mut s, &travel(0.6), v, 1);
            n += 1;
        }
        // Fast for about filter ln(0.6 / (speed filter)), then settle.
        let k = Settings::fixture().controller.flick;
        let expect = k.filter * (0.6f64 / (k.speed * k.filter)).ln() + k.settle;
        assert!(
            ((n as f64) * 0.001 - expect).abs() < 0.003,
            "{n} ms vs {expect}"
        );
        let (a, _) = hold(&mut s, &travel(0.6), v, 1000);
        let mut p = Rig::with(true, false);
        let (b, _) = hold(&mut p, &travel(0.6), v, 1000);
        assert!((a - b).abs() < 1e-5, "{a} vs {b}");
    }

    #[test]
    fn flick_ends_when_the_wheel_is_back_on_the_stick() {
        let game = Settings::fixture().controller.flick;
        let v = 100.0 / 3.6;
        let lock = Rig::default().car.full_lock_deg;
        let (turn, centre) = flick_rates(v, lock, BASE_LOCK_DEG, &game);
        let mut s = Rig::default();
        hold(&mut s, &travel(1.0), v, 300);
        let peak = s.hands.steer;
        assert!((peak - 0.3 * turn).abs() < 1e-9);
        // Let go: back at the centring rate, flicking until centred (not when the stick
        // has settled), then the plain stick.
        let mut t = 0;
        while s.hands.flick.on {
            hold(&mut s, &travel(0.0), v, 1);
            t += 1;
            assert!(t < 1000);
        }
        let expect = (peak / centre * 1000.0).ceil() as i32;
        assert!((t - expect).abs() <= 1, "{t} ms vs {expect}");
        assert!(s.hands.steer.abs() < game.converged);
        // Back to centre, then a slow move: proportional again.
        let mut p = Rig::with(true, false);
        hold(&mut s, &travel(0.0), v, 500);
        hold(&mut p, &travel(0.0), v, 500);
        for i in 0..500 {
            let raw = travel(0.4 * i as f64 / 500.0);
            s.step(&raw, v, 0.0, 0.0);
            p.step(&raw, v, 0.0, 0.0);
            assert!(!s.hands.flick.on);
        }
        assert!((s.hands.steer - p.hands.steer).abs() < 1e-6);
        // Held at the edge: the same angle as the plain stick in the end.
        let (a, _) = hold(&mut s, &travel(1.0), v, 3000);
        let (b, _) = hold(&mut p, &travel(1.0), v, 3000);
        assert!((a - b).abs() < 1e-9, "{a} vs {b}");
    }

    #[test]
    fn a_slide_is_caught_exactly_as_without_flicks() {
        // Tail out 15 deg to the right, slowly coming back in (the slide mode fading out
        // past `slide.from` half way): full stick to opposite lock for 0.3 s, a flick back,
        // then held at the edge past the end of the slide and let go. Bit for bit the
        // plain stick, aid on or off: no flick starts or carries on while the tail is out,
        // and a stick still at the edge from the slide is not a flick when the tail comes back in.
        // The same with the aid off (no slide mode: the plain stick is a raw angle).
        let v = 50.0 / 3.6;
        for aid in [true, false] {
            let mut s = Rig::with(aid, true);
            let mut p = Rig::with(aid, false);
            for i in 0..3000 {
                let ra = (15.0 - 0.01 * i as f64).max(0.0).to_radians();
                let x = match i {
                    0..300 => -1.0,
                    300..340 => 1.0,
                    340..2000 => -1.0,
                    _ => 0.0,
                };
                for q in [&mut s, &mut p] {
                    q.car.front_alpha =
                        (q.hands.steer * q.car.full_lock_deg + 10.0).to_radians() * 0.3;
                    q.car.slip_rate = -0.2;
                    q.step(&travel(x), v, 0.0, ra);
                }
                assert_eq!(
                    s.hands.steer.to_bits(),
                    p.hands.steer.to_bits(),
                    "aid {aid}, step {i}"
                );
            }
        }
        // The same flick with the tail in is a flick.
        let mut s = Rig::default();
        assert!(hold(&mut s, &travel(-1.0), v, 10).1);
    }

    #[test]
    fn stick_travel_defaults_to_the_pad_curve() {
        // A script's stick value (after the default curve) gives the same as the travel.
        let mut a = Rig::default();
        let mut b = Rig::default();
        for (x, v, ra, _, _) in busy(20_000) {
            let t = travel(x);
            a.step(&t, v, 0.0, ra);
            b.step(&stick_raw(t.steer), v, 0.0, ra);
            assert!((a.hands.steer - b.hands.steer).abs() < 1e-9);
        }
    }

    /// The stick turns the wheel no faster than hands can (`StickLaw::hand_speed`), aid on or off,
    /// flick steering on or off; a slow stick is not held back.
    #[test]
    fn stick_is_limited_to_hand_speed() {
        for (aid, flick) in [(false, false), (false, true), (true, false), (true, true)] {
            let mut s = Rig::with(aid, flick);
            let mut worst = 0.0f64;
            for _ in 0..100 {
                let before = s.hands.steer;
                s.step(&travel(1.0), 5.0, 0.0, 0.0);
                worst = worst.max((s.hands.steer - before) / 0.001);
            }
            assert!(
                worst <= hand_rate() + 1e-9,
                "aid {aid} flick {flick}: {worst}"
            );
            // 0.1 s of full stick is at most 80 deg of steering wheel.
            assert!(
                s.hands.steer <= 0.1 * hand_rate() + 1e-9,
                "{}",
                s.hands.steer
            );
        }
        // Aid off, plain stick: the limit is what holds it (it was 70 % of full lock in 0.1 s).
        let mut s = Rig::with(false, false);
        for _ in 0..100 {
            s.step(&travel(1.0), 5.0, 0.0, 0.0);
        }
        assert!(
            (s.hands.steer - 0.1 * hand_rate()).abs() < 1e-6,
            "{}",
            s.hands.steer
        );
        assert!((hand_rate() - 2.614).abs() < 1e-3);
    }
}

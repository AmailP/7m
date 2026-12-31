//! The gamepad: its stick (and a finger on the screen) as a steering angle, its triggers as pedals.
//! Each is one curve times an end. The stick's end is the angle of the car's best cornering at the speed
//! driven with the aids on, and a share of full lock that falls with the speed with them off; a
//! centred stick is a straight wheel, and countersteering is the player's. The brake's end is the
//! whole pedal, or with the aids on just under a second locked wheel. The figures on the gamepad's
//! page are data (`ControllerSettings`), the `settings` of the controller's device file
//! (`assets/controls/controller.json`). (The touch layer has no file: its finger and its pedals go
//! through the same laws on the same figures.)

use super::rate::{hand_rate_for, towards, RiseFall};
use super::{Aids, RawInput};
use crate::controls::{figures, CarSide, Grip};
use crate::data_file::FileError;
use std::sync::OnceLock;

/// Aids on: the least the whole stick adds to the angle of the bend itself for the tyres' slip [deg].
/// For the cars that lose the rear first, whose own difference is near nothing or below it (a choice).
const LEAST_SLIP: f64 = 1.0;
/// The time the hands take for half a turn of the steering wheel [s]: the only delay. (780 deg/s, a
/// quick, skilled correction: emergency manoeuvres measured on real drivers peak around 700 to 1000.)
const HALF_TURN_S: f64 = 0.23;

/// How a controller moves the controls. The figures are by feel, from trial drives with a real
/// gamepad on 30 December 2026, and named by their table, `figures::CONTROLLER`.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct ControllerSettings {
    pub stick: StickLaw,
    pub throttle: Trigger,
    pub brake: Trigger,
}

/// The stick as a steering angle. Shares are in %.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct StickLaw {
    /// Aids off: what half the stick gives of the whole stick (50: a straight line).
    pub curve: f64,
    /// Aids off: what the whole stick gives of full lock up to `up_to`, and from `from` on; in
    /// between it falls in a straight line with the speed.
    pub most: f64,
    pub least: f64,
    /// [% of the car's top speed]
    pub up_to: f64,
    /// [% of the car's top speed]
    pub from: f64,
    /// Aids on: what half the stick gives of the whole stick, the car's best cornering.
    pub curve_aids: f64,
    /// The stick's travel at the centre that counts as none (the gamepad's alone).
    pub starts_at: f64,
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

impl StickLaw {
    /// What the gamepad's stick counts for at `x`, -1..1: its travel past the start.
    pub fn travel(&self, x: f64) -> f64 {
        spread(x, self.starts_at / 100.0)
    }

    /// The power of the curve up to the end.
    pub fn power(&self, aids: Aids) -> f64 {
        let half = if aids.traction {
            self.curve_aids
        } else {
            self.curve
        };
        power_for(half / 100.0)
    }

    /// Aids off: what the whole stick gives at `speed`, in % of the car's top speed: in % of full
    /// lock.
    pub fn share_at(&self, speed: f64) -> f64 {
        let fast = (speed.abs() - self.up_to) / (self.from - self.up_to);
        self.most + (self.least - self.most) * fast.clamp(0.0, 1.0)
    }
}

/// The road wheels' angle at full lock [deg] (a rack set to nothing still has some).
fn full_lock(car: &CarSide) -> f64 {
    car.full_lock_deg.max(5.0)
}

/// The road-wheel angle [deg] of the car's best cornering at its speed: the angle of the bend
/// itself and what the front tyres slip more than the rear ones. At most full lock.
fn reach(car: &CarSide) -> f64 {
    let v2 = (car.speed * car.speed).max(0.01);
    let bend = (car.wheelbase_m * car.grip.best_g * 9.81 / v2).to_degrees();
    (bend + car.grip.slip_deg.max(LEAST_SLIP)).min(full_lock(car))
}

/// The road-wheel angle [deg] the stick asks for at travel `x`, -1..1. Against a slide its end is
/// further by the angle the tail is out, so that there is always opposite lock left.
pub fn stick_angle(x: f64, aids: Aids, car: &CarSide, k: &StickLaw) -> f64 {
    let end = if aids.traction {
        reach(car)
    } else {
        full_lock(car) * k.share_at(100.0 * car.speed / car.top_speed) / 100.0
    };
    // (Backwards the slip angle has the other sign for the same side of the path.)
    let tail = car.rear_alpha.to_degrees() * car.speed.signum();
    let open = if x * tail < 0.0 { tail.abs() } else { 0.0 };
    let end = (end + open).min(full_lock(car));
    (end * x.abs().min(1.0).powf(k.power(aids))).copysign(x)
}

/// The steering after one tick on the stick, from `steer`: the hands turn towards the asked angle
/// as fast as they can.
pub fn stick_steer(
    steer: f64,
    raw: &RawInput,
    aids: Aids,
    car: &CarSide,
    c: &ControllerSettings,
    dt: f64,
) -> f64 {
    let to = stick_angle(raw.steer, aids, car, &c.stick) / full_lock(car);
    let rate = hand_rate_for(180.0 / HALF_TURN_S, car.wheel_turn_deg);
    towards(steer, to, rate, rate, dt)
}

/// How fast the pedals follow a controller's triggers, and the handbrake its button. (As in the game
/// before: about 30 ms for all of the throttle.)
const THROTTLE: RiseFall = RiseFall {
    rise: 30.0,
    fall: 40.0,
};
const BRAKE: RiseFall = RiseFall {
    rise: 20.0,
    fall: 20.0,
};
pub const HANDBRAKE: RiseFall = RiseFall {
    rise: 10.0,
    fall: 10.0,
};
/// Aids on: the whole brake trigger's share of the pedal that would lock a second wheel now
/// (`Grip::second_lock`). One wheel may lock, two may not (one that hangs in a bend apart: `car_grip`); how far under is a choice, held by the
/// scripted stops (`pad_drive_tests`).
pub const WHOLE_GIVES_AIDS: f64 = 0.93;

/// A trigger as a pedal: one curve from its start to its end. Shares are in %.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Trigger {
    /// The travel that counts as none (the gamepad's alone).
    pub starts_at: f64,
    /// What half the travel gives of the whole trigger (the throttle's: the gamepad's alone).
    pub curve: f64,
    /// What the whole trigger gives of the pedal.
    pub max: f64,
}

impl Trigger {
    /// What the gamepad's trigger counts for at travel `x`, 0..1.
    pub fn travel(&self, x: f64) -> f64 {
        spread(x, self.starts_at / 100.0).max(0.0)
    }

    /// The curve at `x`, 0..1.
    pub fn curved(&self, x: f64) -> f64 {
        x.clamp(0.0, 1.0).powf(power_for(self.curve / 100.0))
    }

    /// The share `x` of the most this pedal gives.
    pub fn of_max(&self, x: f64) -> f64 {
        x.clamp(0.0, 1.0) * self.max / 100.0
    }
}

/// The brake pedal, 0..1, for its trigger at `x`: with the aids (`easing`) the whole trigger is just
/// under the second lock.
pub fn brake_pedal(x: f64, easing: bool, grip: &Grip, k: &Trigger) -> f64 {
    let end = if easing {
        (grip.second_lock * WHOLE_GIVES_AIDS).min(1.0)
    } else {
        1.0
    };
    end * k.of_max(k.curved(x))
}

/// (throttle, brake) after one tick towards the pedals asked for.
pub fn triggers(now: (f64, f64), to: (f64, f64), dt: f64) -> (f64, f64) {
    (
        towards(now.0, to.0, THROTTLE.rise, THROTTLE.fall, dt),
        towards(now.1, to.1, BRAKE.rise, BRAKE.fall, dt),
    )
}

/// The power of the curve `x^p` that gives `half` (0..1) at half the travel.
fn power_for(half: f64) -> f64 {
    half.ln() / 0.5f64.ln()
}

/// The travel past `from` spread evenly over 0..1, both ways of a stick.
fn spread(x: f64, from: f64) -> f64 {
    ((x.abs() - from) / (1.0 - from))
        .clamp(0.0, 1.0)
        .copysign(x)
}

#[cfg(test)]
mod tests {
    use super::super::tests::Rig;
    use super::*;
    use crate::controls::device_file;
    use crate::controls::settings::{Settings, CONTROLLER_FIXTURE};
    use serde_json::{json, Value};

    const ON: Aids = Aids { traction: true };
    const OFF: Aids = Aids { traction: false };

    /// The frozen figures, each written down here and nowhere else in the code. They never
    /// change: a new default is a change of the game's file alone.
    #[test]
    fn the_fixtures_figures() {
        let trigger = |curve| Trigger {
            starts_at: 5.0,
            curve,
            max: 100.0,
        };
        let expected = ControllerSettings {
            stick: StickLaw {
                curve: 31.0,
                most: 100.0,
                up_to: 0.0,
                least: 30.0,
                from: 100.0,
                curve_aids: 44.0,
                starts_at: 5.0,
            },
            throttle: trigger(26.0),
            brake: trigger(30.0),
        };
        assert_eq!(Settings::fixture().controller, expected);
    }

    /// A wrong file of the player's is refused, not driven with, and says which field to mend.
    #[test]
    fn a_wrong_file_is_refused_with_its_field() {
        let refused = |edit: fn(&mut Value)| {
            let text = device_file::edited(CONTROLLER_FIXTURE, edit);
            ControllerSettings::from_text("controller.json", &text).unwrap_err()
        };
        let e = refused(|v| v["settings"]["brake"] = json!({ "starts_at": 5, "curve": 30 }));
        assert_eq!(e.field, "settings.brake");
        assert!(e.what.contains("\"max\" is missing"), "{e}");
        let e = refused(|v| v["settings"]["steering"]["curve"] = json!(0));
        assert_eq!(e.field, "settings.steering.curve");
        // (From one speed to the same would divide by nothing.)
        let e = refused(|v| v["settings"]["steering"]["up_to"] = json!(100));
        assert!(e.field.starts_with("settings.steering."), "{e}");
        assert_eq!(refused(|v| v["kind"] = json!("keyboard")).field, "kind");
    }

    /// Aids off: the most up to a speed, the least from another, half way half of the way.
    #[test]
    fn the_most_holds_up_to_a_speed() {
        let mut k = Settings::fixture().controller.stick;
        (k.most, k.up_to, k.least, k.from) = (90.0, 10.0, 40.0, 50.0);
        for (speed, share) in [
            (0.0, 90.0),
            (10.0, 90.0),
            (30.0, 65.0),
            (50.0, 40.0),
            (-70.0, 40.0),
        ] {
            assert!((k.share_at(speed) - share).abs() < 1e-9, "{speed}");
        }
    }

    /// A slide of `tail` degrees at `kmh`, the car otherwise the rig's.
    fn car(kmh: f64, tail: f64) -> CarSide {
        CarSide {
            speed: kmh / 3.6,
            rear_alpha: tail.to_radians(),
            ..Rig::default().car
        }
    }

    /// Aids off: the ends at a standstill, on the way and at the car's top speed, half the stick's share of
    /// each, the same both ways and in reverse.
    #[test]
    fn without_the_aids_the_end_falls_with_the_speed() {
        let k = &Settings::fixture().controller.stick;
        for (kmh, share) in [
            (0.0, 1.0),
            (100.0, 0.65),
            (200.0, 0.3),
            (250.0, 0.3),
            (-100.0, 0.65),
        ] {
            let (c, lock) = (car(kmh, 0.0), 24.7);
            let at = |x| stick_angle(x, OFF, &c, k);
            assert!((at(1.0) - lock * share).abs() < 1e-4, "{kmh}: {}", at(1.0));
            assert!((at(0.5) - 0.31 * at(1.0)).abs() < 1e-9);
            assert_eq!(at(-0.7), -at(0.7));
            assert_eq!(at(0.0), 0.0);
        }
        // A slower car has it all over its own speeds.
        let slow = CarSide {
            top_speed: 100.0 / 3.6,
            ..car(50.0, 0.0)
        };
        assert!((stick_angle(1.0, OFF, &slow, k) - 24.7 * 0.65).abs() < 1e-9);
    }

    /// Aids on: the end is the best cornering, the bend's angle and the slip on top.
    #[test]
    fn with_the_aids_the_end_is_the_best_cornering() {
        let k = &Settings::fixture().controller.stick;
        let c = car(100.0, 0.0);
        let bend = (c.wheelbase_m * c.grip.best_g * 9.81 / (100.0f64 / 3.6).powi(2)).to_degrees();
        let end = stick_angle(1.0, ON, &c, k);
        assert!((end - bend - c.grip.slip_deg).abs() < 1e-9);
        assert!((stick_angle(0.5, ON, &c, k) - 0.44 * end).abs() < 1e-9);
        assert_eq!(stick_angle(1.0, ON, &car(0.0, 0.0), k), 24.7);
        // A car that loses the rear first still gets the least slip.
        let mut rear_first = c;
        rear_first.grip.slip_deg = -2.0;
        assert!((stick_angle(1.0, ON, &rear_first, k) - bend - 1.0).abs() < 1e-9);
    }

    /// The angle never falls as the stick goes out and takes no step.
    #[test]
    fn the_curve_is_even() {
        let k = &Settings::fixture().controller.stick;
        for aids in [ON, OFF] {
            for (kmh, tail) in [(0.0, 0.0), (60.0, 10.0), (130.0, -4.0), (200.0, 0.0)] {
                let c = car(kmh, tail);
                let at = |i: i32| stick_angle(f64::from(i) / 1000.0, aids, &c, k);
                for i in -1000..1000 {
                    let step = at(i + 1) - at(i);
                    assert!((0.0..0.1).contains(&step), "{kmh} {tail} {i}: {step}");
                }
            }
        }
    }

    /// The hands take 0.23 s for half a turn of the steering wheel, out and back alike.
    #[test]
    fn the_hands_are_the_only_delay() {
        let mut s = Rig {
            aids: OFF,
            ..Default::default()
        };
        let full = RawInput {
            steer: 1.0,
            analog_steer: true,
            ..Default::default()
        };
        // (612 degrees lock to lock: 306 to the stop, 0.391 s.)
        let turned = (0..230).map(|_| s.step(&full, 0.0, 0.0, 0.0).steer).last();
        assert!((turned.unwrap() - 180.0 / 306.0).abs() < 1e-9);
        let at_the_stop = (0..165).map(|_| s.step(&full, 0.0, 0.0, 0.0).steer).last();
        assert_eq!(at_the_stop, Some(1.0));
        let let_go = RawInput { steer: 0.0, ..full };
        let back = (0..230)
            .map(|_| s.step(&let_go, 0.0, 0.0, 0.0).steer)
            .last();
        assert!((back.unwrap() - (1.0 - 180.0 / 306.0)).abs() < 1e-9);
    }

    /// Against a slide the end opens on the side that turns the front wheels along the car's path,
    /// forwards and backwards; the other side is as without it.
    #[test]
    fn a_slide_opens_the_side_against_it() {
        let k = &Settings::fixture().controller.stick;
        for (kmh, tail) in [(60.0, 10.0), (60.0, -10.0), (-60.0, 10.0), (-60.0, -10.0)] {
            let along = if kmh * tail > 0.0 { -1.0 } else { 1.0 };
            for aids in [ON, OFF] {
                let end = |x, tail| stick_angle(x, aids, &car(kmh, tail), k).abs();
                let opened = (end(along, 0.0) + 10.0).min(24.7);
                assert!((end(along, tail) - opened).abs() < 1e-9, "{kmh} {tail}");
                assert_eq!(end(-along, tail), end(-along, 0.0), "{kmh} {tail}");
            }
        }
    }

    const GRIP: Grip = Grip {
        best_g: 1.0,
        slip_deg: 2.0,
        second_lock: 0.4,
    };

    /// Aids off: half the trigger and the whole pedal, whatever the grip of the moment; aids on: the end is just under the second lock now, however little it is.
    #[test]
    fn the_brakes_trigger() {
        let k = &Settings::fixture().controller.brake;
        let near = |a: f64, b: f64| assert!((a - b).abs() < 1e-12, "{a} {b}");
        for second_lock in [0.05, 0.4, 1.0] {
            let grip = Grip {
                second_lock,
                ..GRIP
            };
            let (off, on) = (
                |x| brake_pedal(x, false, &grip, k),
                |x| brake_pedal(x, true, &grip, k),
            );
            near(off(0.5), 0.3);
            near(off(1.0), 1.0);
            near(on(1.0), 0.93 * second_lock);
            near(on(0.5), 0.3 * 0.93 * second_lock);
            for f in [&off as &dyn Fn(f64) -> f64, &on] {
                assert_eq!(f(0.0), 0.0);
                // One curve: it climbs all the way, never less steeply and with no bend in it.
                let step = |i: i32| f(f64::from(i + 1) / 1000.0) - f(f64::from(i) / 1000.0);
                for i in 1..1000 {
                    let more = step(i) - step(i - 1);
                    assert!(step(i) > 0.0 && (0.0..2e-5).contains(&more), "{i}: {more}");
                }
            }
        }
    }

    /// Each pedal follows its own trigger at its own pace, down and up: a hundredth of a second of each.
    #[test]
    fn each_pedal_follows_at_its_own_pace() {
        let near = |a: (f64, f64), b: (f64, f64)| {
            assert!(
                (a.0 - b.0).abs() < 1e-9 && (a.1 - b.1).abs() < 1e-9,
                "{a:?} {b:?}"
            );
        };
        near(triggers((0.0, 0.0), (1.0, 1.0), 0.01), (0.3, 0.2));
        near(triggers((1.0, 1.0), (0.0, 0.0), 0.01), (0.6, 0.8));
        near(triggers((0.95, 0.05), (1.0, 0.0), 0.01), (1.0, 0.0));
    }

    /// A trigger counts from its start to the end of its travel; a lesser `max` takes its share off
    /// every pedal.
    #[test]
    fn a_trigger_has_its_start_and_its_most() {
        let k = Trigger {
            starts_at: 15.0,
            ..Settings::fixture().controller.throttle
        };
        assert_eq!((k.travel(0.15), k.travel(1.0)), (0.0, 1.0));
        assert!(k.travel(0.99) < 0.99);
        assert!((k.curved(k.travel(0.575)) - 0.26).abs() < 1e-12);
        let whole = Settings::fixture().controller.brake;
        let less = Trigger { max: 60.0, ..whole };
        for easing in [false, true] {
            for x in [0.0, 0.4, 0.9, 1.0] {
                let [a, b] = [whole, less].map(|k| brake_pedal(x, easing, &GRIP, &k));
                assert!((b - 0.6 * a).abs() < 1e-12);
            }
        }
    }

    /// The gamepad's curve: half the travel gives what is said, the end the whole; the travel left
    /// past a start is spread evenly, both ways of a stick.
    #[test]
    fn a_power_by_its_half_and_a_spread_travel() {
        for half in [0.1, 0.31, 0.5, 0.6] {
            assert!(
                (0.5f64.powf(power_for(half)) - half).abs() < 1e-12,
                "{half}"
            );
        }
        for (x, y) in [
            (0.0, 0.0),
            (0.05, 0.0),
            (0.525, 0.5),
            (0.905, 0.9),
            (1.0, 1.0),
        ] {
            assert!((spread(x, 0.05) - y).abs() < 1e-12);
            assert!((spread(-x, 0.05) + y).abs() < 1e-12);
        }
    }
}

//! One scripted driver for the cars' runs flat out, so that a sprint says something of the car and not of who drove it.
//!
//! La Piera keeps her own: her gearbox has no synchromesh. La Scheggia's tests are not touched.

use m7_physics::driveline::ShiftPhase;
use m7_physics::nalgebra::Vector3;
use m7_physics::params::CarParams;
use m7_physics::{Car, Controls};

const DT: f64 = 0.001;

/// A driver's whole change of gear, lever and clutch together [s]. Estimate: the average of a university study of drivers with
/// manual gearboxes, as a web page quotes it; the study itself was not found. Fixed before any car was run with it.
pub const CHANGE: f64 = 0.84;
/// The quick and the slow end of the drivers in the same quoted study [s]: printed beside a sprint, held to nothing.
const CHANGES: [f64; 2] = [0.5, 1.4];

/// The car with a driver's change of gear: `whole` seconds from the pull out of one gear to the clutch home in the next. (The
/// game's own take 0.3 to 0.6: 0.5 for most cars, which is the quick end of `CHANGES`.)
pub fn with_change(p: &CarParams, whole: f64) -> CarParams {
    let mut p = p.clone();
    p.driveline.upshift_cut = whole - p.driveline.engage_time;
    p
}

fn heading(car: &Car) -> f64 {
    let x = car.chassis_pose().rotation * Vector3::x();
    (-x.z).atan2(x.x)
}

/// Flat out from where it is, changing up at `up` rpm as far as gear `top`, until `each(car, t)` or `t_end`. The throttle holds the
/// wheel that slips most to 14 %, about the peak of a tyre's grip, and the wheel holds the heading the run started on. Returns the
/// changes: gear, rpm, km/h.
pub fn flat_out(
    car: &mut Car,
    up: f64,
    top: i32,
    t_end: f64,
    mut each: impl FnMut(&Car, f64) -> bool,
) -> Vec<(i32, f64, f64)> {
    let (mut t, mut hold, mut changes) = (0.0, 1.0f64, Vec::new());
    let start = heading(car);
    while t < t_end {
        let l = *car.telemetry();
        let kappa = l.wheels.iter().map(|w| w.kappa).fold(f64::MIN, f64::max);
        // (a slip says little below walking pace)
        let slip = (kappa * l.speed / l.speed.max(3.0)).min(1.0);
        // (the foot settles on what the tyres take, and lifts at once when they pass it)
        hold = (hold + 0.002 * (0.14 - slip)).clamp(0.2, 1.0);
        let throttle = (hold + 6.0 * (0.14 - slip).min(0.0)).clamp(0.0, 1.0);
        let steer = (0.5 * (heading(car) - start) + 0.2 * l.yaw_rate).clamp(-0.1, 0.1);
        let settled = matches!(car.gearbox().phase, ShiftPhase::Engaged);
        let shift_up = l.rpm > up && (1..top).contains(&car.gear()) && settled;
        if shift_up {
            changes.push((car.gear(), l.rpm, 3.6 * l.speed));
        }
        car.step(
            DT,
            &Controls {
                throttle,
                steer,
                shift_up,
                ..Default::default()
            },
        );
        t += DT;
        if each(car, t) {
            break;
        }
    }
    assert_eq!(car.fault(), None);
    changes
}

/// From rest, engine idling, changing up at `up` rpm as far as gear `top`: the time to `speed` [m/s], the time over `metres`, and the
/// speed there.
pub fn from_rest(p: &CarParams, up: f64, top: i32, speed: f64, metres: f64) -> (f64, f64, f64) {
    let (mut to_speed, mut over, mut x) = (None, None, 0.0);
    flat_out(&mut Car::new(p.clone()), up, top, 90.0, |c, t| {
        let v = c.telemetry().speed;
        x += v * DT;
        if to_speed.is_none() && v >= speed {
            to_speed = Some(t);
        }
        if over.is_none() && x >= metres {
            over = Some((t, v));
        }
        to_speed.is_some() && over.is_some()
    });
    let (t, v) = over.expect("never covered the distance");
    (to_speed.expect("never reached the speed"), t, v)
}

/// The time to `speed` [m/s] with the changes of a quick and of a slow driver, in words.
pub fn range(p: &CarParams, up: f64, top: i32, speed: f64) -> String {
    let [quick, slow] =
        CHANGES.map(|whole| from_rest(&with_change(p, whole), up, top, speed, 0.0).0);
    format!(
        "{quick:.1} to {slow:.1} s with changes of {} to {} s",
        CHANGES[0], CHANGES[1]
    )
}

//! The 4x4 lever of a car with a part-time transfer, as its driver works it: its places, the
//! step its control makes, when the low range goes in and out, and the words for each place.
//!
//! A car without a low range has two places, in and out, at any speed. One with it has three:
//! 2WD, 4WD, 4WD low and round. The gears of the low range have no synchromesh, so it goes in and
//! out only nearly at rest and with nothing driving through the clutch.

use m7_physics::TransferPlace::{self, High2, High4, Low4};

use crate::sim_car::SimCar;

/// The low range goes in and out below this speed [km/h] (assumed: a walking pace).
pub const LOW_BELOW_KMH: f64 = 5.0;
/// The clutch counts as open while it can pass no more than this part of its torque (assumed:
/// a pedal to the floor, or an automatic clutch below its bite, passes nothing at all).
pub const CLUTCH_OPEN: f64 = 0.05;

/// The places in the lever's order, each with its key in a setup and on the control channel, and
/// its name on a car with a low range.
const PLACES: [(TransferPlace, &str, &str); 3] =
    [(High2, "2wd", "2WD"), (High4, "4wd", "4WD"), (Low4, "4wd_low", "4WD low")];

pub fn key(place: TransferPlace) -> &'static str {
    PLACES[index(place)].1
}

/// The place named `key`.
pub fn by_key(key: &str) -> Result<TransferPlace, String> {
    PLACES.iter().find(|p| p.1 == key).map(|p| p.0).ok_or_else(|| {
        format!("no place '{key}' of the 4x4 lever: {}", PLACES.map(|p| p.1).join(", "))
    })
}

/// The place's number in `PLACES`: what the replay's record keeps (`rewind::ch::TRANSFER`).
pub fn index(place: TransferPlace) -> usize {
    match place {
        High2 => 0,
        High4 => 1,
        Low4 => 2,
    }
}

/// The place a replay's record names.
pub fn recorded(x: f32) -> TransferPlace {
    PLACES[(x.round().max(0.0) as usize).min(PLACES.len() - 1)].0
}

/// The places of `car`'s lever, in its order (none without a transfer).
pub fn places(car: &SimCar) -> impl Iterator<Item = TransferPlace> {
    let n = match (car.car.params().drive.transfer.is_some(), car.car.has_low_range()) {
        (false, _) => 0,
        (true, false) => 2,
        (true, true) => 3,
    };
    PLACES.into_iter().take(n).map(|p| p.0)
}

/// What the drawer calls `place` on `car`.
pub fn name(car: &SimCar, place: TransferPlace) -> &'static str {
    match place {
        _ if car.car.has_low_range() => PLACES[index(place)].2,
        High2 => "out (front drive)",
        _ => "in (four-wheel drive)",
    }
}

/// What the touch layer's status line says of the lever (None without one).
pub fn status_word(car: &SimCar) -> Option<&'static str> {
    car.car.params().drive.transfer.as_ref()?;
    let place = car.car.transfer_place();
    Some(match place {
        _ if car.car.has_low_range() => name(car, place),
        High2 => "4x4 out",
        _ => "4x4 in",
    })
}

/// What the touch menu's row says.
pub fn menu_line(car: &SimCar) -> String {
    let place = car.car.transfer_place();
    if car.car.has_low_range() {
        format!("4x4 lever: {}", name(car, place))
    } else {
        format!("4x4 lever (rear drive): {}", if place == High2 { "OFF" } else { "ON" })
    }
}

/// The word under the dash's lamp.
pub fn lamp_word(place: TransferPlace) -> &'static str {
    if place == Low4 { "4X4 LOW" } else { "4X4" }
}

/// Why the low range does not go in or out of `car` now (None: it does).
fn held(car: &SimCar) -> Option<String> {
    let v = car.car.velocity();
    if v.x.hypot(v.z) * 3.6 >= LOW_BELOW_KMH {
        Some(format!("only below {LOW_BELOW_KMH} km/h"))
    } else if car.car.clutch_passes(car.controls.clutch) > CLUTCH_OPEN {
        Some("only with the clutch open (stop off the throttle, or neutral)".into())
    } else {
        None
    }
}

/// Move the lever of `car` to `place`; it stays where it is, and the reason comes back, when
/// the car has no such place or the low range does not go in or out now.
pub fn ask(car: &mut SimCar, place: TransferPlace) -> Result<(), String> {
    if places(car).next().is_none() {
        return Err(format!("{} has no 4x4 lever", car.kind.label()));
    }
    if !places(car).any(|p| p == place) {
        return Err(format!("{} has no {} on a 4x4 lever", car.kind.label(), PLACES[index(place)].2));
    }
    let now = car.car.transfer_place();
    if now != place && (now == Low4 || place == Low4) {
        if let Some(why) = held(car) {
            return Err(format!("4WD low goes {} {why}", if place == Low4 { "in" } else { "out" }));
        }
    }
    car.car.set_transfer_place(place);
    Ok(())
}

/// The control's step: to the next place, and round (nothing on a car without a lever). Where
/// the low range does not go in, the step from 4WD is back to 2WD; where it does not come out,
/// the lever stays. What the driver is told then.
pub fn step(car: &mut SimCar) -> Option<String> {
    let n = places(car).count();
    if n == 0 {
        return None;
    }
    let next = PLACES[(index(car.car.transfer_place()) + 1) % n].0;
    let why = ask(car, next).err()?;
    if next == Low4 {
        car.car.set_transfer_place(High2);
        return Some(format!("{why}: back to 2WD"));
    }
    Some(why)
}

/// The key a saved setup keeps the lever's place under.
const SETUP_KEY: &str = "transfer";

/// Put the lever's place into the setup `doc`, for a car with a low range (one without it saves
/// what it always did).
pub fn save(car: &SimCar, doc: &mut serde_json::Value) {
    if car.car.has_low_range() {
        doc[SETUP_KEY] = key(car.car.transfer_place()).into();
    }
}

/// The place the setup `doc` holds: 2WD where it names none.
pub fn saved(doc: &serde_json::Value) -> Result<TransferPlace, String> {
    match doc.get(SETUP_KEY) {
        None => Ok(High2),
        Some(v) => by_key(v.as_str().unwrap_or_default()),
    }
}

/// Move the lever of a car with a low range to the place the loaded setup `doc` holds; what the
/// driver is told where it does not go there now.
pub fn load(car: &mut SimCar, doc: &serde_json::Value) -> Result<(), String> {
    if !car.car.has_low_range() {
        return Ok(());
    }
    ask(car, saved(doc)?)
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use crate::cars::CarKind;
    use crate::controls::shaping::RawInput;
    use crate::sim::Sim;
    use serde_json::json;

    /// A simulation whose car is the physics' own test car with a low range, in the place of the
    /// hatchback 4x4, standing with its engine idling.
    pub(crate) fn low_range_sim() -> Sim {
        let mut sim = Sim::new();
        sim.set_car(0, CarKind::Camoscio);
        let text = include_str!("../../m7-physics/tests/data/steered-axle.ron");
        let p = m7_physics::CarFile::read("steered-axle.ron", text).unwrap().params();
        let at = sim.cars[0].car.chassis_pose().translation.vector;
        sim.cars[0].car = m7_physics::Car::new(p);
        sim.cars[0].car.reset(m7_physics::nalgebra::Vector3::new(at.x, 0.0, at.z), 0.0);
        for _ in 0..1000 {
            sim.tick(&RawInput::default());
        }
        assert!(sim.cars[0].car.has_low_range());
        sim
    }

    fn drive(sim: &mut Sim, secs: f64, raw: RawInput) {
        for _ in 0..(secs / crate::sim::DT) as usize {
            sim.tick(&raw);
        }
    }

    #[test]
    fn it_steps_through_three_places_and_round_at_rest() {
        let mut sim = low_range_sim();
        let car = &mut sim.cars[0];
        assert_eq!(places(car).collect::<Vec<_>>(), [High2, High4, Low4]);
        for (place, word) in [(High4, "4WD"), (Low4, "4WD low"), (High2, "2WD"), (High4, "4WD")] {
            assert_eq!(step(car), None);
            assert_eq!(car.car.transfer_place(), place);
            assert_eq!(status_word(car), Some(word));
            assert_eq!(menu_line(car), format!("4x4 lever: {word}"));
        }
    }

    #[test]
    fn above_the_speed_the_step_from_4wd_is_back_to_2wd() {
        let mut sim = low_range_sim();
        drive(&mut sim, 4.0, RawInput { throttle: 1.0, ..Default::default() });
        let car = &mut sim.cars[0];
        assert!(car.car.telemetry().speed * 3.6 > LOW_BELOW_KMH);
        assert_eq!(step(car), None, "2WD to 4WD goes at any speed");
        let said = step(car).unwrap();
        assert!(said.contains("5 km/h") && said.contains("2WD"), "{said}");
        assert_eq!(car.car.transfer_place(), High2);
        // Asked for by name it stays where it was.
        car.car.set_transfer_place(High4);
        assert!(ask(car, Low4).is_err());
        assert_eq!(car.car.transfer_place(), High4);
        // Out of low: it stays in low.
        car.car.set_transfer_place(Low4);
        let said = step(car).unwrap();
        assert!(said.contains("goes out only below 5 km/h") && !said.contains("back"), "{said}");
        assert_eq!(car.car.transfer_place(), Low4);
        // Backwards, and sideways, it is the speed too; just under it, it goes.
        for (v, goes) in [((-3.0, 0.0), false), ((0.0, 3.0), false), ((-1.0, 0.0), true)] {
            car.car.shift_neutral();
            car.car.set_transfer_place(High4);
            car.car.set_motion(m7_physics::nalgebra::Vector3::new(v.0, 0.0, v.1), m7_physics::nalgebra::Vector3::zeros());
            assert_eq!(ask(car, Low4).is_ok(), goes, "{v:?}");
        }
    }

    /// Below the speed with the clutch gripping it is refused; with the pedal down, or in
    /// neutral, or stopped on the brake, it goes.
    #[test]
    fn it_wants_the_clutch_open() {
        let mut sim = low_range_sim();
        sim.cars[0].car.set_transfer_place(Low4);
        // Crawling in first, low: under the speed, the clutch closed.
        drive(&mut sim, 1.0, RawInput { throttle: 0.5, ..Default::default() });
        drive(&mut sim, 5.0, RawInput::default());
        let kmh = sim.cars[0].car.telemetry().speed * 3.6;
        assert!(kmh > 1.0 && kmh < LOW_BELOW_KMH, "crawls at {kmh:.1} km/h");
        let said = step(&mut sim.cars[0]).unwrap();
        assert!(said.contains("clutch"), "{said}");
        assert_eq!(sim.cars[0].car.transfer_place(), Low4);
        // The same with the pedal down.
        drive(&mut sim, 0.1, RawInput { clutch: 1.0, ..Default::default() });
        assert_eq!(step(&mut sim.cars[0]), None);
        assert_eq!(sim.cars[0].car.transfer_place(), High2);
        // Without a pedal: neutral, still rolling.
        sim.cars[0].car.set_transfer_place(Low4);
        drive(&mut sim, 1.0, RawInput { throttle: 0.5, ..Default::default() });
        drive(&mut sim, 3.0, RawInput::default());
        assert!(step(&mut sim.cars[0]).is_some());
        sim.cars[0].queue_neutral();
        drive(&mut sim, 0.2, RawInput::default());
        assert!(sim.cars[0].car.telemetry().speed * 3.6 > 0.5, "still rolling");
        assert_eq!(step(&mut sim.cars[0]), None);
        sim.cars[0].queue_shift(true);
        // Or the brake to a stop.
        sim.cars[0].car.set_transfer_place(Low4);
        drive(&mut sim, 3.0, RawInput { brake: 1.0, ..Default::default() });
        assert_eq!(step(&mut sim.cars[0]), None);
    }

    /// The hatchback 4x4: two places at any speed, its words as they were, nothing more in a setup.
    #[test]
    fn a_lever_without_a_low_range_is_as_it_was() {
        let mut sim = Sim::new();
        sim.set_car(0, CarKind::Camoscio);
        drive(&mut sim, 4.0, RawInput { throttle: 1.0, ..Default::default() });
        let car = &mut sim.cars[0];
        assert_eq!(places(car).collect::<Vec<_>>(), [High2, High4]);
        assert_eq!((name(car, High2), name(car, High4)), ("out (front drive)", "in (four-wheel drive)"));
        assert_eq!((status_word(car), menu_line(car).as_str()), (Some("4x4 out"), "4x4 lever (rear drive): OFF"));
        assert_eq!(step(car), None);
        assert_eq!((status_word(car), menu_line(car).as_str()), (Some("4x4 in"), "4x4 lever (rear drive): ON"));
        let mut doc = json!({});
        save(car, &mut doc);
        assert_eq!(doc, json!({}));
        assert!(load(car, &json!({"transfer": "2wd"})).is_ok());
        assert_eq!(car.car.transfer_place(), High4, "a setup leaves its lever alone");
        assert!(ask(car, Low4).is_err());
        assert_eq!(step(car), None);
        assert_eq!(car.car.transfer_place(), High2);
        // No lever at all.
        sim.set_car(0, CarKind::Scheggia);
        let car = &mut sim.cars[0];
        assert_eq!((step(car), status_word(car), places(car).count()), (None, None, 0));
        assert!(ask(car, High4).is_err());
    }

    #[test]
    fn a_setup_holds_the_place_and_an_old_one_reads_as_2wd() {
        let mut sim = low_range_sim();
        for (place, _, _) in PLACES {
            sim.cars[0].car.set_transfer_place(place);
            let mut doc = json!({"values": {}});
            save(&sim.cars[0], &mut doc);
            for from in [High2, High4, Low4] {
                sim.cars[0].car.set_transfer_place(from);
                assert_eq!(load(&mut sim.cars[0], &doc), Ok(()));
                assert_eq!(sim.cars[0].car.transfer_place(), place);
            }
        }
        assert_eq!(load(&mut sim.cars[0], &json!({"values": {}})), Ok(()));
        assert_eq!(sim.cars[0].car.transfer_place(), High2);
        assert!(saved(&json!({"transfer": "sideways"})).is_err() && saved(&json!({"transfer": true})).is_err());
    }

    #[test]
    fn a_replay_keeps_the_place() {
        for (place, ..) in PLACES {
            assert_eq!(recorded(index(place) as f32), place);
        }
        assert_eq!(recorded(0.0), High2);
        assert_eq!((lamp_word(High4), lamp_word(Low4)), ("4X4", "4X4 LOW"));
    }
}

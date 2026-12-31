//! One car of the simulation (`sim::Sim::cars`): the car model and what belongs to it
//! alone (its controller, queued shifts, contact memory and figures, force-feedback
//! filters, faults, chosen start, drive log and kept parts). What needs the world (the
//! ground, the obstacles, the cones, putting the car somewhere) is `Sim`'s, by the car's
//! index.

use crate::cars::CarKind;
use crate::contact::{ContactForce, ContactState};
use crate::controls::settings::Settings;
use crate::controls::shaping::{Aids, RawInput};
use crate::controls::{CarSide, Controller, Scripted};
use crate::scene::SceneId;
use crate::sim::{ContactStats, DT, FFB_CUTOFF_HZ};
use m7_physics::nalgebra::{Point3, Vector3};
use m7_physics::{Car, CarParams, Controls, Terrain};
use std::sync::Arc;

/// One car in the simulation: its model and its own state, apart from the world's.
pub struct SimCar {
    pub car: Car,
    /// Which car this is (`Sim::set_car`).
    pub kind: CarKind,
    /// Bumped on every car change (the renderer, HUD, replay buffer and skid marks follow).
    pub car_gen: u32,
    /// What moves this car's controls, with its own shaping state.
    pub controller: Scripted,
    /// What it can do on its tyres, kept while a stick or triggers drive it.
    grip: crate::car_grip::CarGrip,
    /// Controls sent to the physics in the last tick.
    pub controls: Controls,
    pending_up: u32,
    pending_down: u32,
    pending_neutral: bool,
    pub stats: ContactStats,
    /// Number of times the car state went non-finite and was reset (should stay 0).
    pub nan_resets: u32,
    /// Physics faults (steps the car model refused, see `m7_physics::Fault`) since start:
    /// should stay 0. While `fault` is set the car is frozen at its last good state until
    /// it is reset (R, or back to the start).
    pub faults: u32,
    pub fault: Option<String>,
    pub(crate) contacts: Vec<ContactForce>,
    /// The car's crush and its contacts in progress (`contact::resolve`; the rails'
    /// deflection is the world's, `Sim::changes`).
    pub contact_state: ContactState,
    /// The cones' pushes on the car in the last tick (world force, world point).
    pub(crate) cone_forces: Vec<(Vector3<f64>, Point3<f64>)>,
    /// Optional 100 Hz drive log (control channel); off unless enabled.
    pub log: Option<Box<crate::drivelog::DriveLog>>,
    /// Steering-wheel torque from the tie rods [Nm], low-passed at `FFB_CUTOFF_HZ` (force
    /// feedback source; positive pushes the steering towards the right).
    pub steer_torque: f64,
    /// Steering rate [lock fractions / s], low-passed the same way (FFB damping).
    pub steer_rate: f64,
    /// Count of teleports / resets (FFB fades out across them).
    pub resets: u32,
    /// Of those, the resets in place (the reset key, `Sim::reset_in_place`): the coast
    /// road's timed run goes on across one (`course_run`).
    pub resets_in_place: u32,
    /// This run's chosen start (`--at`) and the scene it was chosen in (`Sim::set_start`):
    /// in that scene `Sim::reset_to_start` puts the car there instead of the scene's own
    /// start, so the restart key keeps it.
    pub start_at: Option<(SceneId, String)>,
    /// A gearbox without synchromesh is shifted for the driver (double declutching and
    /// matching the revs, `m7_physics::driveline::CrashBox::assist`); off: the lever does
    /// only what the driver does with it. Kept across setup changes, and for each car that asks
    /// (`cars::options::assist_of`).
    pub shift_assist: bool,
    /// The parts each car keeps from one choice of it to the next (`cars::options::Holder::Kept`:
    /// the cup hatchback's tyres and engine). While a car that keeps parts is driven they
    /// follow what is fitted, however that changed (`apply_params`, `set_engine`), and a
    /// change is marked for saving (`cars::options::save_changed`).
    pub kept: crate::cars::options::KeptParts,
    /// Its lamp switches (they are no part of its motion; kept across a car change).
    pub lamps: crate::lamp_switches::Switches,
}

/// `Car::new`. Building a car takes a fifth to a third of a second (the frame's modes, and the time it settles), more
/// than many a test's drive: so in the tests a car of the same figures is built once, and each caller gets a copy
/// of it as it was built. The same car to the last bit (`tests::a_copy_is_the_car_as_built`).
#[cfg(not(test))]
pub(crate) fn built(p: CarParams) -> Car {
    Car::new(p)
}

#[cfg(test)]
pub(crate) fn built(p: CarParams) -> Car {
    use std::collections::HashMap;
    use std::sync::{Mutex, OnceLock};
    /// So many kinds and setups are kept; what comes after them is built each time.
    const KEPT: usize = 200;
    static CARS: Mutex<Option<HashMap<String, Arc<OnceLock<Car>>>>> = Mutex::new(None);
    // (Every figure, written so that it reads back as the same number.)
    let figures = format!("{p:?}");
    let one = {
        let mut all = CARS.lock().unwrap();
        let all = all.get_or_insert_default();
        if all.len() >= KEPT && !all.contains_key(&figures) {
            None
        } else {
            Some(all.entry(figures).or_default().clone())
        }
    };
    match one {
        Some(one) => one.get_or_init(|| Car::new(p)).clone(),
        None => Car::new(p),
    }
}

impl SimCar {
    /// A car of `kind` on its default setup on `terrain`, at its rest pose (not yet put
    /// anywhere: `Sim::reset_to_start`). `settings`: the figures its controller keeps.
    pub fn new(kind: CarKind, terrain: Arc<dyn Terrain>, settings: Settings) -> SimCar {
        let p = kind.params();
        // (As its file has it, until it is chosen.)
        let shift_assist = p.driveline.crash_box.as_ref().is_none_or(|c| c.assist);
        let mut car = built(p);
        car.set_terrain(terrain);
        SimCar {
            car,
            kind,
            car_gen: 0,
            controller: Scripted::new(crate::controls::shaping::BASE_LOCK_DEG, settings),
            grip: Default::default(),
            controls: Controls::default(),
            pending_up: 0,
            pending_down: 0,
            pending_neutral: false,
            stats: ContactStats::default(),
            nan_resets: 0,
            faults: 0,
            fault: None,
            contacts: Vec::new(),
            contact_state: ContactState::default(),
            cone_forces: Vec::new(),
            log: None,
            steer_torque: 0.0,
            steer_rate: 0.0,
            resets: 0,
            resets_in_place: 0,
            start_at: None,
            shift_assist,
            kept: Default::default(),
            lamps: Default::default(),
        }
    }

    /// Its contact outline as it is fitted now.
    pub fn outline(&self) -> &'static crate::contact::CarShape {
        self.kind.shape_on(self.car.params())
    }

    pub fn queue_shift(&mut self, up: bool) {
        if up {
            self.pending_up += 1;
        } else {
            self.pending_down += 1;
        }
    }

    /// Whether a change of a gearbox without synchromesh is in progress.
    pub fn shift_busy(&self) -> bool {
        matches!(
            self.car.gearbox().phase,
            m7_physics::driveline::ShiftPhase::Dog { .. }
        )
    }

    /// Neutral on the next tick; drops any shifts still queued.
    pub fn queue_neutral(&mut self) {
        self.pending_neutral = true;
        self.pending_up = 0;
        self.pending_down = 0;
    }

    /// Swap the engine by code (one of the car's, `cars::CarKind::engines`); a car that
    /// keeps its engine keeps this one.
    pub fn set_engine(&mut self, code: &str) -> Result<(), String> {
        let e = self.kind.engine(code)?;
        self.car.set_engine(e);
        self.follow_kept();
        Ok(())
    }

    /// While a car that keeps parts is driven: they follow what is fitted now
    /// (`cars::options::follow`).
    fn follow_kept(&mut self) {
        crate::cars::options::follow(self);
    }

    /// Move the 4x4 lever in or out whatever the car does, never to a low range (the driver's own
    /// step is `transfer_lever::step`). Returns whether it is in now.
    #[cfg(test)]
    pub fn toggle_transfer(&mut self) -> bool {
        if self.car.params().drive.transfer.is_some() {
            let on = !self.car.transfer_engaged();
            self.car.set_transfer(on);
        }
        self.car.transfer_engaged()
    }

    /// Replace the car parameters (setup change). The one place that depends on how the
    /// physics crate swaps parameters. Returns whether the car kept its motion. On error the
    /// car is unchanged.
    pub fn apply_params(&mut self, p: CarParams) -> Result<bool, String> {
        // In-place swap in the physics: the motion state carries over (geometry changes
        // rebuild the model, a brief hitch). On error the car is unchanged.
        let mut p = p;
        // (The shift assist is the driver's option, not part of a setup.)
        if let Some(cb) = &mut p.driveline.crash_box {
            cb.assist = self.shift_assist;
        }
        self.car.apply_params(p)?;
        self.follow_kept();
        Ok(true)
    }

    /// Turn the shift assist of a gearbox without synchromesh on or off (each car that asks who
    /// changes gear holds its own; one with synchromesh keeps the choice for the others). A change in progress is finished
    /// as it began.
    pub fn set_shift_assist(&mut self, on: bool) {
        self.shift_assist = on;
        crate::cars::options::hold_assist(self);
        if self.car.params().driveline.crash_box.is_some() {
            let p = self.car.params().clone();
            let _ = self.apply_params(p);
        }
    }

    pub fn car_is_finite(&self) -> bool {
        self.car.state().iter().all(|v| v.is_finite())
    }

    /// The contacts applied in the last tick.
    pub fn contacts_debug(&self) -> &[ContactForce] {
        &self.contacts
    }

    /// The on-screen message while the car is frozen by a physics fault.
    pub fn fault_message(&self) -> Option<&str> {
        self.fault.as_deref()
    }

    /// The car just put down somewhere (`Sim::teleport_level`): no crush (bent rails stay
    /// bent), no fault, no input or shift carried over, the force-feedback filters at rest.
    pub(crate) fn after_reset(&mut self) {
        self.contact_state.reset_car();
        self.fault = None;
        self.controller.reset();
        self.pending_up = 0;
        self.pending_down = 0;
        self.pending_neutral = false;
        self.controls = Controls::default();
        self.steer_torque = 0.0;
        self.steer_rate = 0.0;
        self.resets = self.resets.wrapping_add(1);
    }

    /// The car as its driver feels it now: what the controller reads in a step.
    fn car_side(&self) -> CarSide {
        let t = self.car.telemetry();
        // The traction aid watches the spin of the wheels of the car's own axle
        // (`CarKind::traction_axle`).
        let driven = self.kind.traction_axle().wheels();
        let rear_slip = driven
            .map(|i| t.wheels[i].kappa)
            .fold(f64::NEG_INFINITY, f64::max);
        let rear_alpha = 0.5 * (t.wheels[2].alpha + t.wheels[3].alpha);
        CarSide {
            wheel_turn_deg: self.kind.wheel_turn_deg(self.car.params()),
            full_lock_deg: self.car.info().full_lock_deg.abs(),
            top_speed: self.kind.game().top_speed(),
            wheelbase_m: self.car.params().wheelbase,
            speed: t.speed,
            rear_alpha,
            rear_slip,
            grip: self.grip.now(),
        }
    }

    /// A tick's first part: the driver's input shaped by the car's controller into this
    /// tick's controls, with the shifts queued (`Sim::tick`).
    pub(crate) fn shape_input(&mut self, raw: &RawInput, aids: Aids) -> Controls {
        self.controller.set(raw, aids);
        if raw.analog_steer || raw.analog_pedals {
            // (A stick at rest gives exactly none: its travel starts past what is ignored.)
            let (hand, bend) = (raw.handbrake > 0.0, raw.steer != 0.0);
            self.grip.feel(&self.car, hand, bend, DT);
        }
        let car = self.car_side();
        let mut c = self.controller.step(&car, DT);
        if self.pending_neutral {
            self.pending_neutral = false;
            self.car.shift_neutral();
        }
        // A gearbox without synchromesh makes one change at a time: the lever is busy until
        // it is done (a second press would start it again from the beginning). Not so while it goes into
        // reverse: a press up takes it back to neutral, a press down begins the push anew, as in the other cars.
        if self.shift_busy() && self.car.gearbox().target != -1 {
            self.pending_up = 0;
            self.pending_down = 0;
        }
        // Edge-triggered shifts: true for exactly one physics call each.
        if self.pending_up > 0 {
            c.shift_up = true;
            self.pending_up -= 1;
        } else if self.pending_down > 0 {
            c.shift_down = true;
            self.pending_down -= 1;
        }
        c
    }

    /// The static world contacts of this tick (`contacts`, from `contact::resolve`)
    /// applied to the car, and their figures.
    pub(crate) fn apply_contacts(&mut self) {
        let mut total = Vector3::zeros();
        for cf in &self.contacts {
            self.car.add_external_force(cf.force, cf.point);
            total += cf.force;
            self.stats.peak_depth = self.stats.peak_depth.max(cf.depth);
            self.stats.peak_crush = self.stats.peak_crush.max(cf.crush);
            self.stats.peak_deflection = self.stats.peak_deflection.max(cf.deflection);
        }
        self.stats.active = self.contacts.len();
        // (The body's two parts push with one strength between them: `contact::body_share`.)
        let mut faces: Vec<(usize, u8)> = (self.contacts.iter())
            .map(|c| (crate::contact::structure(c.piece as usize), c.face))
            .collect();
        faces.sort_unstable();
        faces.dedup();
        self.stats.force_bound = faces
            .iter()
            .map(|&(p, f)| crate::contact::face_force_bound(p, f as usize))
            .sum();
        self.stats.force = total.norm();
        self.stats.peak_force = self.stats.peak_force.max(self.stats.force);
        self.stats.frame_peak = self.stats.frame_peak.max(self.stats.force);
    }

    /// A tick's last part: the cones' pushes (`cone_forces`) applied, the car stepped with
    /// the controls `c`, the force-feedback filters followed.
    pub(crate) fn step(&mut self, c: Controls) {
        for (f, p) in &self.cone_forces {
            self.car.add_external_force(*f, *p);
        }
        self.car.step(DT, &c);
        let k = 1.0 - (-2.0 * std::f64::consts::PI * FFB_CUTOFF_HZ * DT).exp();
        let rate = (c.steer - self.controls.steer) / DT;
        self.steer_rate += (rate - self.steer_rate) * k;
        self.steer_torque += (self.car.telemetry().rack_torque - self.steer_torque) * k;
        self.controls = c;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Every figure of a car as she stands, written so that two that differ in a bit differ here.
    fn figures(car: &Car) -> String {
        let wheels: [_; 4] = std::array::from_fn(|w| car.wheel_pose(w));
        format!(
            "{:?} {wheels:?} {:?} {:?} {:?} {:?}",
            car.chassis_pose(),
            car.velocity(),
            car.energy(),
            car.telemetry(),
            car.info()
        )
    }

    /// Two seconds of driving that ask something of every part: away under full throttle, a change of gear, a turn,
    /// the brakes and the handbrake.
    fn drive(car: &mut Car) -> Vec<String> {
        let mut out = vec![figures(car)];
        for i in 0..2000 {
            let t = f64::from(i) * 0.001;
            car.step(
                0.001,
                &Controls {
                    throttle: if t < 1.4 { 1.0 } else { 0.0 },
                    steer: (4.0 * t).sin(),
                    brake: if t > 1.5 { 0.8 } else { 0.0 },
                    handbrake: if t > 1.8 { 1.0 } else { 0.0 },
                    shift_up: i == 900,
                    ..Default::default()
                },
            );
            if i % 20 == 19 {
                out.push(figures(car));
            }
        }
        out
    }

    /// The tests drive copies of cars built once (`built`): each is the car a new build gives, to the last bit, as she stands
    /// and all through a drive, and what one copy goes through leaves the next as it was. Every car.
    #[test]
    fn a_copy_is_the_car_as_built() {
        crate::par::par_map(&CarKind::ALL, |&kind| {
            let new = drive(&mut Car::new(kind.params()));
            let mut first = built(kind.params());
            let mut second = built(kind.params());
            assert_eq!(drive(&mut first), new, "{kind:?}, the first copy");
            assert_eq!(drive(&mut second), new, "{kind:?}, one that waited while the first drove");
            assert_eq!(drive(&mut built(kind.params())), new, "{kind:?}, one taken after");
            assert_ne!(new[0], new[100], "{kind:?} did not move");
        });
    }
}

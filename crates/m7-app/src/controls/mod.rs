//! What drives a car: the player's devices shaped into the positions of its controls.
//!
//! Nothing here knows a car: what the shaping needs of the one it drives comes as numbers
//! in a [`CarSide`].
//!
//! Two clocks run through it. Once a drawn frame a player's [`Seat`] is filled with what
//! they ask for ([`actions::Actions`]), which the game reads, and the game fills a
//! [`CarFeel`]. (The keyboard's layouts are given to their players and merged by [`driver`];
//! the other devices are read straight into player 1's seat.) Once a physics step the sim gives a
//! car's [`Controller`] the [`CarSide`] and takes the positions of its controls.

pub mod actions;
pub mod bindings;
pub mod device_file;
pub mod driver;
pub mod figures;
pub mod function;
pub mod keymap;
pub mod own_keys;
pub mod players;
#[cfg(test)]
mod rules;
pub mod saved_keys;
pub mod scripted;
pub mod seat;
pub mod settings;
pub mod shaping;
pub mod wheel_functions;

pub use actions::{CarFeel, DeviceKind, Source};
pub use function::Function;
pub use scripted::Scripted;
pub use seat::Seat;

/// What moves a car's controls. Each car of the sim owns one, with its own shaping state: a
/// player who drives several cars has one in each. The player's side, once a drawn frame, is
/// [`actions::Actions`]; everything here runs on the physics clock, called by the sim.
pub trait Controller: Send {
    /// Once a physics step of `dt` seconds: the positions of this car's controls. `car` is
    /// the sim's, filled for this step.
    fn step(&mut self, car: &CarSide, dt: f64) -> m7_physics::Controls;
    /// The car was put somewhere else: the shaping starts from rest. Called by the sim
    /// between two steps, when it happens.
    fn reset(&mut self);
}

/// The car as its driver's hands and feet feel it: what the shaping reads of it in one
/// physics tick. Filled by whoever steps the car.
#[derive(Clone, Copy, Debug)]
pub struct CarSide {
    /// Steering-wheel rotation lock to lock [deg], from the car's file (the hands'
    /// speed limit is in steering-wheel degrees).
    pub wheel_turn_deg: f64,
    /// Road-wheel angle at full lock [deg, positive] for the current rack travel, from the
    /// physics.
    pub full_lock_deg: f64,
    /// Its top speed [m/s], from the car's file (`Game::top_speed`).
    pub top_speed: f64,
    /// Wheelbase [m], from the car's parameters (the stick's corner is the car's own).
    pub wheelbase_m: f64,
    /// Forward speed [m/s], negative in reverse, from the telemetry.
    pub speed: f64,
    /// Mean rear slip angle [rad], from the telemetry: how far the tail is out.
    pub rear_alpha: f64,
    /// The larger slip ratio of the driven wheels (positive = wheelspin), from the
    /// telemetry.
    pub rear_slip: f64,
    /// What it can do on its tyres. Worked out while a gamepad or a finger drives (`car_grip`); at
    /// rest for the others, which do not read it.
    pub grip: Grip,
}

/// What a car can do on its tyres, as the stick and the triggers use it.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Grip {
    /// Its best cornering on a dry road [g].
    pub best_g: f64,
    /// The front tyres' slip angle less the rear ones' at it [deg].
    pub slip_deg: f64,
    /// The pedal at which a second wheel would lock now, 0..1: on this ground, in this bend.
    pub second_lock: f64,
}

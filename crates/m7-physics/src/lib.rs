//! Sim-level physics of a lightweight open-wheel roadster: FEM spaceframe reduced to rigid body + elastic modes
//! (mean axis), linkage suspension, Pacejka tyres, engine/driveline, RK4 at 1 kHz.
//!
//! Coordinates: SI, right-handed, X forward, Y up, Z right. The road is a [`terrain::Terrain`] height field (flat Y = 0 by default).

pub mod axle;
pub mod car;
pub mod car_file;
pub mod chassis;
pub mod driveline;
pub mod engine;
pub mod fem;
pub mod frame;
pub mod integrate;
pub mod knuckle;
pub mod occupants;
pub mod params;
pub mod soil;
pub mod springs;
pub mod standing;
pub mod suspension;
pub mod terrain;
pub mod turbo;
pub mod twist;
pub mod tyre;

pub use car_file::CarFile;
pub use car::{Car, CarInfo, Controls, Fault, Telemetry, WheelTelemetry, STATE_LEN};
pub use frame::{Tube, TubeKind};
pub use driveline::TransferPlace;
pub use occupants::{Occupants, Seat};
pub use params::CarParams;
pub use terrain::{BumpProfile, Composite, Edge, Feature, Flat, Ground, Moisture, Soil, SoilKind, Terrain};
pub use tyre::Slide;
pub use nalgebra;

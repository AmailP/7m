//! Reusing a built car instead of building another for the next run.

use m7_physics::nalgebra::Vector3;
use m7_physics::{Car, Flat};
use std::sync::Arc;

/// Put `car` back as `Car::new` left it: at rest on flat asphalt, the transfer lever
/// where its parameters put it (`Car::reset` restores the settled state and clears ruts,
/// permanent set and any fault). Much cheaper than building it again (0.2-0.35 s: the
/// frame's modes and the build's own 3.2 s settle). What differs from a fresh car: the
/// last residual motion of the settle (under 0.3 mm/s) is zeroed, the chassis stands at
/// x = z = 0 exactly (a fresh car keeps its settle's drift of a fraction of a millimetre)
/// and the gearbox is new. The same on every call, so a run's result does not depend on
/// what the car ran before. Assumes the parameters were not changed (`apply_params`).
pub fn as_built(car: &mut Car) {
    car.set_terrain(Arc::new(Flat::default()));
    car.set_transfer(
        car.params()
            .drive
            .transfer
            .as_ref()
            .is_some_and(|t| t.engaged),
    );
    car.reset(Vector3::zeros(), 0.0);
}

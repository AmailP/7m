//! The place what is drawn is kept round: the car shown (`telemetry::Rewind::place`), or,
//! while somebody holds it, a place of their own (the course map's camera). The render
//! origin, the scene's streaming and the near detail go by it, so a held place far from the
//! car has its ground read, drawn and kept in memory as the car's own is.
//!
//! Nobody holding it, it is the car's place of this frame, to the bit.

use crate::telemetry::Rewind;
use bevy::prelude::*;

/// A place (world: x east, y up, z south [m]) and its velocity [m/s].
pub type At = ([f64; 3], [f64; 3]);

#[derive(Resource, Default)]
pub struct ViewPlace {
    at: At,
    holder: Option<&'static str>,
}

impl ViewPlace {
    pub fn at(&self) -> At {
        self.at
    }

    /// `who` has the place: it is `pos`, moving with `vel`, until they let go. Somebody else
    /// holding it keeps it. Whether `who` has it.
    pub fn hold(&mut self, who: &'static str, pos: [f64; 3], vel: [f64; 3]) -> bool {
        if self.holder.is_some_and(|h| h != who) {
            return false;
        }
        self.holder = Some(who);
        self.at = (pos, vel);
        true
    }

    /// `who` lets go: from the next `follow` on it is the car's place again.
    pub fn release(&mut self, who: &'static str) {
        if self.holder == Some(who) {
            self.holder = None;
        }
    }

    pub fn held(&self) -> Option<&'static str> {
        self.holder
    }

    /// The place of the car shown, taken when nobody holds it.
    fn take(&mut self, car: At) {
        if self.holder.is_none() {
            self.at = car;
        }
    }
}

/// The place this frame is drawn round: the held one, else that of the car shown as it is at
/// this moment. (`None`: an app built without the place, as some tests are.)
pub fn at(place: Option<&ViewPlace>, rewind: &Rewind, sim: &crate::sim::Sim) -> At {
    match place.filter(|p| p.held().is_some()) {
        Some(p) => p.at(),
        None => rewind.place(sim),
    }
}

/// A held place on the ground (x, z), for what goes by the cars' places besides.
pub fn held(place: Option<&ViewPlace>) -> Option<[f64; 2]> {
    let p = place.filter(|p| p.held().is_some())?;
    Some([p.at.0[0], p.at.0[2]])
}

/// Every frame, after the cars and the replay moved and before the origin follows: the car's
/// place, or, held, the bricks read round the held place and round the live car. (The game
/// holds still under whoever holds the place, so neither the simulation nor the replay asks
/// for any.)
pub fn follow(mut place: ResMut<ViewPlace>, rewind: Res<Rewind>, mut sim: ResMut<crate::SimRes>) {
    if place.held().is_none() {
        let car = rewind.place(&sim.0);
        place.take(car);
        return;
    }
    let ([x, _, z], _) = place.at();
    let sim = &mut sim.0;
    if let Some(w) = sim.world.clone() {
        let live = sim.ground_place();
        w.pump_round(&[[x, z], live], &mut sim.layout);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::sim::Sim;

    /// Unheld it is the car's place; held, the holder's, whatever the car does; let go, the
    /// car's again.
    #[test]
    fn it_is_the_cars_unless_held() {
        let mut w = World::new();
        w.init_resource::<ViewPlace>();
        w.init_resource::<Rewind>();
        w.insert_resource(crate::SimRes(Sim::new()));
        let car = w
            .resource::<Rewind>()
            .place(&w.resource::<crate::SimRes>().0);
        w.run_system_cached(follow).unwrap();
        assert_eq!(w.resource::<ViewPlace>().at(), car);
        assert_eq!(held(w.get_resource()), None);

        let far = ([5000.0, 120.0, -300.0], [3.0, 0.0, 4.0]);
        assert!(w.resource_mut::<ViewPlace>().hold("map", far.0, far.1));
        w.run_system_cached(follow).unwrap();
        assert_eq!(w.resource::<ViewPlace>().at(), far);
        assert_eq!(held(w.get_resource()), Some([5000.0, -300.0]));

        w.resource_mut::<ViewPlace>().release("map");
        w.run_system_cached(follow).unwrap();
        assert_eq!(w.resource::<ViewPlace>().at(), car);
    }

    /// A second holder neither takes the place nor lets it go.
    #[test]
    fn a_second_holder_does_not_steal() {
        let mut p = ViewPlace::default();
        let mine = ([1.0, 2.0, 3.0], [0.0; 3]);
        assert!(p.hold("one", mine.0, mine.1));
        assert!(!p.hold("two", [9.0; 3], [9.0; 3]));
        p.release("two");
        assert_eq!((p.at(), p.held()), (mine, Some("one")));
        p.take(([7.0; 3], [7.0; 3]));
        assert_eq!(p.at(), mine);
        assert!(p.hold("one", [4.0; 3], [0.0; 3]));
        assert_eq!(p.at().0, [4.0; 3]);
        p.release("one");
        assert!(p.hold("two", [9.0; 3], [9.0; 3]));
    }
}

//! The messages shown on the screen for a few seconds, whoever has one to say.

use crate::setups::road_setup_hint;
use crate::SimRes;
use bevy::prelude::*;

/// How long a message shows that says nothing else [s].
pub const TOAST_SECS: f64 = 4.0;

/// The messages showing now.
#[derive(Resource, Default)]
pub struct Toasts {
    /// (message, expiry time [s, app clock]), the oldest first.
    pub shown: Vec<(String, f64)>,
}

impl Toasts {
    /// Shows `text` until `until`; one already showing stays that long instead of coming a
    /// second time (a key pressed again and again).
    pub fn toast(&mut self, text: String, until: f64) {
        match self.shown.iter_mut().find(|t| t.0 == text) {
            Some(t) => t.1 = t.1.max(until),
            None => self.shown.push((text, until)),
        }
    }
}

/// Takes away the messages whose time is over.
pub fn drop_ended(mut toasts: ResMut<Toasts>, time: Res<Time>) {
    let now = time.elapsed_secs_f64();
    toasts.shown.retain(|(_, until)| *until > now);
}

/// A road scene entered on the default setup: one hint toast that the built-in `road`
/// setup exists (the setup is never switched automatically; not again when the scene is
/// only read again, `--watch-challenges`). Raised again while it still shows (G to another area
/// of the world, two seconds later), it stays one line, shown for its full time from then.
pub fn setup_hint_system(
    sim: Res<SimRes>,
    mut toasts: ResMut<Toasts>,
    time: Res<Time>,
    mut seen: Local<Option<u32>>,
) {
    let gen = sim.0.scene_gen;
    // (In the world: once the car is put down where it goes, so the ground under it says.)
    if *seen == Some(gen) || sim.0.world_place.is_some() {
        return;
    }
    *seen = Some(gen);
    if let Some(h) = road_setup_hint(&sim.0) {
        info!("{h}");
        let (now, until) = (time.elapsed_secs_f64(), time.elapsed_secs_f64() + 2.0 * TOAST_SECS);
        match toasts.shown.iter_mut().find(|t| t.0 == h && t.1 > now) {
            Some(shown) => shown.1 = shown.1.max(until),
            None => toasts.shown.push((h, until)),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The road setup's hint raised for a new scene while it still shows (G from one area
    /// of the world to another, two seconds apart) stays one line, kept for its full time
    /// from the second; raised after it has gone, it shows again; a third scene (world ->
    /// area -> world) still one line.
    #[test]
    fn the_road_hint_shows_once_while_it_shows() {
        use bevy::ecs::system::RunSystemOnce;
        let mut s = crate::sim::Sim::new();
        s.scene = crate::scene::SceneId::World;
        assert!(road_setup_hint(&s).is_some());
        let mut w = World::new();
        w.insert_resource(SimRes(s));
        w.insert_resource(Toasts::default());
        w.insert_resource(Time::<()>::default());
        let step = |w: &mut World, secs: f64| {
            w.resource_mut::<Time>()
                .advance_by(std::time::Duration::from_secs_f64(secs));
            w.resource_mut::<SimRes>().0.scene_gen += 1;
            w.run_system_once(setup_hint_system).unwrap();
        };
        let hints = |w: &World| {
            let now = w.resource::<Time>().elapsed_secs_f64();
            let toasts = w.resource::<Toasts>();
            toasts.shown
                .iter()
                .filter(|t| t.0.contains("'road'") && t.1 > now)
                .map(|t| t.1 - now)
                .collect::<Vec<_>>()
        };
        step(&mut w, 1.0);
        assert_eq!(hints(&w), vec![2.0 * TOAST_SECS]);
        for _ in 0..2 {
            step(&mut w, 2.0);
            assert_eq!(
                hints(&w),
                vec![2.0 * TOAST_SECS],
                "raised again while it shows"
            );
        }
        step(&mut w, 3.0 * TOAST_SECS);
        assert_eq!(hints(&w), vec![2.0 * TOAST_SECS], "gone, then raised anew");
    }
}

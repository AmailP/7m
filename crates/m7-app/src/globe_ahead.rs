//! The ground of the place chosen on the globe, read ahead of the jump.
//!
//! From the moment a place is chosen (a click, or the crosshair's button) what the car will
//! need there is read beside the globe, from the source the globe shows and no other:
//!
//! 1. the area that holds the place is opened, unless it is open already;
//! 2. the ground within [`ROAD_REACH`] of the place, and the distant ground the view
//!    reaches from there, are read into memory;
//! 3. the pictures round the point the car will be put down on are built.
//!
//! Another place chosen drops the one before. The car, its scene and its ground are not
//! touched: Enter asks to go ([`Ahead::go`]), and the jump begins once all of it is there
//! (`globe_jump::ask`). What cannot be read is said on the globe, which stays as it is.

use crate::brick_pictures::{self, Pictures};
use crate::globe::{Globe, GlobeTiles};
use crate::globe_jump::Jump;
use crate::landing::{ground_is_there, landing, ROAD_REACH};
use crate::layout::Layout;
use crate::world_store::World;
use crate::world_view::ReadAhead;
use bevy::platform::time::Instant;
use bevy::prelude::Resource;
use m7_scene::s2cell::{self, Cell};
use std::collections::BTreeSet;
use std::path::PathBuf;
use std::sync::mpsc::{channel, Receiver, TryRecvError};
use std::sync::{Arc, Mutex};

/// An object of the place's ground that could not be read this many times is given up: about
/// 7 s after the first (`world_store::RETRY_WAITS`; a download is tried three times each).
const TRIES: u32 = 3;

/// A place to drive to: the bricks it is read from, where [deg], and at a challenge's start
/// box the compass bearing [deg] the car faces.
#[derive(Clone, Debug, PartialEq)]
pub struct Place {
    pub root: PathBuf,
    pub latlon: [f64; 2],
    pub heading: Option<f64>,
}

/// A world and its pictures kept round the place chosen, until they are let go of.
struct Kept {
    w: Arc<World>,
    pictures: Arc<Pictures>,
    p: [f64; 2],
}

impl Kept {
    fn round(w: Arc<World>, p: [f64; 2]) -> Kept {
        let pictures = brick_pictures::of(w.region());
        w.keep_round(Some(p));
        pictures.keep_round(Some(p));
        Kept { w, pictures, p }
    }
}

impl Drop for Kept {
    fn drop(&mut self) {
        self.w.keep_round(None);
        self.pictures.keep_round(None);
    }
}

enum Step {
    Opening(Mutex<Receiver<Result<World, String>>>),
    Ground(Kept),
    Pictures(Kept, ReadAhead),
    Ready(Kept),
    Failed,
}

/// The place chosen and how far its reading has come.
#[derive(Resource, Default)]
pub struct Ahead {
    chosen: Option<(Place, Instant, Step)>,
    /// Enter was pressed, and when: the jump begins once all is there.
    go: Option<Instant>,
    /// The pictures of the place gone to last: the view takes them over as it shows that world.
    gone_to: Option<Arc<Pictures>>,
    /// The obstacles of a world that is not the car's (made anew when it becomes that).
    layout: Layout,
}

/// The world of `place` if one of `open` is it, with the place in its metres.
fn found(place: &Place, open: impl IntoIterator<Item = Arc<World>>) -> Option<Kept> {
    open.into_iter().filter(|w| w.root == place.root).find_map(|w| {
        let (_, p) = crate::landing::area_for(&w.areas, place.latlon).filter(|(a, _)| *a == w.area)?;
        Some(Kept::round(w, p))
    })
}

impl Ahead {
    /// The place chosen now (None: none, or not to be driven to): one other than before is
    /// begun, the one before dropped.
    pub fn choose(&mut self, place: Option<Place>) {
        if self.chosen.as_ref().map(|c| &c.0) == place.as_ref() {
            return;
        }
        let before = self.chosen.take();
        self.go = None;
        let Some(place) = place else {
            return;
        };
        let begun = match before {
            Some((_, _, Step::Ground(k) | Step::Pictures(k, _) | Step::Ready(k))) => {
                // (its pictures too stay until the next place has them)
                let (w, _pictures) = (k.w.clone(), k.pictures.clone());
                drop(k);
                Self::begin(&place, Some(w))
            }
            _ => Self::begin(&place, None),
        };
        self.chosen = Some((place, Instant::now(), begun));
    }

    fn begin(place: &Place, had: Option<Arc<World>>) -> Step {
        if let Some(k) = found(place, had.into_iter().chain(crate::world_store::opened(&place.root))) {
            // (what was given up before this place was chosen is asked for anew)
            if k.w.lost(k.p, ROAD_REACH, TRIES).is_some() {
                k.w.try_again();
            }
            return Step::Ground(k);
        }
        let (tx, rx) = channel();
        let (root, latlon) = (place.root.clone(), place.latlon);
        std::thread::spawn(move || {
            let _ = tx.send(World::open_for(&root, latlon));
        });
        Step::Opening(Mutex::new(rx))
    }

    /// Enter: the jump to the place chosen begins once it is ready. One that failed is tried
    /// again.
    pub fn go(&mut self) {
        self.go.get_or_insert_with(Instant::now);
        if let Some((place, _, step)) = &mut self.chosen {
            if matches!(step, Step::Failed) {
                *step = Self::begin(place, None);
            }
        }
    }

    /// Whether Enter was pressed and the ground is waited for.
    pub fn going(&self) -> bool {
        self.go.is_some()
    }

    /// One step further, called every frame. `there`: the tiles that can be had. `replay`: a
    /// replay is open, which reads the car's world round its own car, the live one and the
    /// place kept (`telemetry`). Err: why the place cannot be driven to, said once.
    pub fn read(&mut self, sim: &mut crate::sim::Sim, there: &BTreeSet<Cell>, replay: bool) -> Result<(), String> {
        let Some((place, since, step)) = &mut self.chosen else {
            return Ok(());
        };
        // (the store's loaders ask nothing by themselves, and the game holds still)
        if let Step::Ground(k) | Step::Pictures(k, _) | Step::Ready(k) = &*step {
            // (half the machine reads the pictures, as `ReadAhead`)
            let half = std::thread::available_parallelism().map_or(1, |n| n.get() / 2).max(brick_pictures::READERS);
            let own = sim.world.as_ref().is_some_and(|w| Arc::ptr_eq(w, &k.w));
            if !(own && replay) {
                let (p, layout) = if own { (sim.ground_place(), &mut sim.layout) } else { (k.p, &mut self.layout) };
                k.w.pump(p, layout);
                k.pictures.tend(&[p], half);
            }
        }
        let next = match std::mem::replace(step, Step::Failed) {
            Step::Opening(r) => {
                let got = r.lock().unwrap().try_recv();
                match got {
                    Err(TryRecvError::Empty) => Ok(Step::Opening(r)),
                    Err(TryRecvError::Disconnected) => Err("the bricks there could not be opened".into()),
                    Ok(Err(e)) => Err(e),
                    Ok(Ok(w)) => Ok(Self::begin(place, Some(Arc::new(w)))),
                }
            }
            Step::Ground(k) => match k.w.lost(k.p, ROAD_REACH, TRIES) {
                Some(why) => Err(format!("the ground there could not be read: {why}")),
                None if !ground_is_there(&k.w, there, k.p) || !k.pictures.there(k.p) => Ok(Step::Ground(k)),
                None => {
                    // (where the jump will put the car: `globe_jump::land`)
                    let on_road = place.heading.is_none().then(|| landing(&k.w, k.p, None)).flatten();
                    match on_road {
                        Some((q, ..)) => Ok(q),
                        None => k.w.no_ground(k.p).map_or(Ok(k.p), Err),
                    }
                    .map(|q| {
                        let r = ReadAhead::start(&k.w, k.pictures.clone(), q);
                        Step::Pictures(k, r)
                    })
                    .map_err(|why| format!("no ground to drive on there: {why}"))
                }
            },
            Step::Pictures(k, r) => match r.done() {
                Ok(true) => {
                    bevy::log::info!("globe: the ground of the place chosen is ready, {:.2} s after it was chosen", since.elapsed().as_secs_f64());
                    Ok(Step::Ready(k))
                }
                Ok(false) => Ok(Step::Pictures(k, r)),
                Err(why) => Err(format!("the ground there could not be drawn: {why}")),
            },
            same => Ok(same),
        };
        match next {
            Ok(s) => {
                *step = s;
                Ok(())
            }
            Err(why) => {
                *step = Step::Failed;
                self.go = None;
                Err(why)
            }
        }
    }

    /// The bricks (the pieces a scene is published in, some 4 km a side) round the place that
    /// are still to come, once the area is open.
    pub fn left(&self, there: &BTreeSet<Cell>) -> Option<usize> {
        let Some((_, _, Step::Ground(k))) = &self.chosen else {
            return None;
        };
        let near = k.w.terrain.cells_near(k.p[0], k.p[1], ROAD_REACH).into_iter();
        let missing = near.filter(|c| there.contains(c) && !k.w.terrain.has(*c));
        Some(missing.map(|c| c.parent(crate::world_bricks::BRICK_LEVEL)).collect::<BTreeSet<_>>().len())
    }

    /// The view holds these pictures itself now.
    pub fn taken_over(&mut self, shown: &Arc<Pictures>) {
        self.gone_to.take_if(|p| Arc::ptr_eq(p, shown));
    }

    /// Enter was pressed and all is there: the jump asked for, its world the open one.
    /// None: not yet.
    pub fn set_off(&mut self, sim: &mut crate::sim::Sim, jump: &mut Jump, now: f64) -> Option<Result<(), String>> {
        let asked = self.go?;
        if !matches!(self.chosen, Some((_, _, Step::Ready(_)))) {
            return None;
        }
        let Some((place, since, Step::Ready(k))) = self.chosen.take() else {
            return None;
        };
        *self = Ahead { gone_to: Some(k.pictures.clone()), ..Ahead::default() };
        crate::world_store::take_in(k.w.clone());
        let done = crate::globe_jump::ask(sim, jump, &place.root, place.latlon, place.heading, now);
        bevy::log::info!(
            "globe: the jump asked for {:.2} s after Enter, {:.2} s after the place was chosen",
            asked.elapsed().as_secs_f64(),
            since.elapsed().as_secs_f64()
        );
        Some(done)
    }
}

/// What the globe says while the ground is waited for.
pub fn waiting_words(tiles: &GlobeTiles, globe: &Globe, left: Option<usize>) -> String {
    let fetched = globe.pin.is_some_and(|p| !tiles.disk.contains(&Cell::of_xyz(p, crate::globe::TILE)));
    match (fetched && tiles.fetches, left) {
        (false, _) => "reading the ground there...".into(),
        (true, Some(n)) if n > 0 => format!("fetching the ground there: {n} brick{} left", if n == 1 { "" } else { "s" }),
        (true, _) => "fetching the ground there...".into(),
    }
}

/// The place chosen on the globe, as `Ahead` wants it.
pub fn place(root: PathBuf, pin: [f64; 3], box_at: Option<([f64; 2], f64)>) -> Place {
    match box_at {
        Some((at, deg)) => Place { root, latlon: at, heading: Some(deg) },
        None => Place { root, latlon: s2cell::latlon_of_xyz(pin), heading: None },
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::globe_jump::tests::{apart, sim_in, standing, two_areas};

    fn at(root: &std::path::Path, latlon: [f64; 2]) -> Option<Place> {
        Some(Place { root: root.to_path_buf(), latlon, heading: None })
    }

    /// The tiles round the places, as the globe lists them.
    fn listed(root: &std::path::Path) -> BTreeSet<Cell> {
        let regions = crate::world_bricks::regions(root).unwrap();
        let cells = regions.iter().flat_map(|r| r.brick_cells()).filter_map(Cell::from_id);
        cells.flat_map(|c| c.children(crate::globe::TILE - c.level).collect::<Vec<_>>()).collect()
    }

    /// Frames until the place chosen is ready, or why it is not to be had.
    fn wait(ahead: &mut Ahead, sim: &mut crate::sim::Sim, there: &BTreeSet<Cell>) -> Result<(), String> {
        let t0 = Instant::now();
        while !matches!(ahead.chosen, Some((_, _, Step::Ready(_)))) {
            assert!(t0.elapsed().as_secs() < 120, "never ready");
            ahead.read(sim, there, false)?;
            std::thread::sleep(std::time::Duration::from_millis(2));
        }
        Ok(())
    }

    /// A place chosen in another area is read while the car stays where it is, on its own
    /// ground; another place chosen drops it; Enter waits until all is there, and the car is
    /// then put down at once, its pictures' bricks read.
    #[test]
    fn a_place_chosen_is_read_before_the_car_goes() {
        let base = crate::world_bricks::tests::scratch("ahead");
        let (root, [south, north]) = two_areas(&base);
        let there = listed(&root);
        let mut sim = sim_in(&root);
        sim.set_start(0, "South Town").unwrap();
        standing(&mut sim).unwrap();
        let before = (sim.scene_gen, sim.ground_place());
        let (mut ahead, mut jump) = (Ahead::default(), Jump::default());

        ahead.choose(at(&root, north));
        ahead.go();
        assert!(ahead.set_off(&mut sim, &mut jump, 0.0).is_none() && !jump.pending(), "Enter at once: it waits");
        wait(&mut ahead, &mut sim, &there).unwrap();
        assert_eq!((sim.scene_gen, sim.ground_place()), before, "the car moved while the ground was read");
        let Some((_, _, Step::Ready(k))) = &ahead.chosen else { panic!("not ready") };
        assert!(k.pictures.there(k.p) && !k.pictures.of_level(crate::world_bake::MID_LEVEL).is_empty(), "ready without what is seen from far");
        let car = sim.world.clone().unwrap();
        assert!(car.ready_near(before.1), "the car's ground was let go of");

        // Chosen elsewhere: Enter counts for the place it was pressed on alone.
        ahead.choose(at(&root, south));
        assert!(!ahead.going());
        // (the car's own area: a replay open reads it, and this asks nothing of its own)
        ahead.read(&mut sim, &there, true).unwrap();
        wait(&mut ahead, &mut sim, &there).unwrap();
        ahead.choose(at(&root, north));
        wait(&mut ahead, &mut sim, &there).unwrap();
        assert!(ahead.set_off(&mut sim, &mut jump, 0.0).is_none(), "Enter was not pressed again");
        ahead.go();
        ahead.set_off(&mut sim, &mut jump, 0.0).unwrap().unwrap();
        assert!(jump.pending() && ahead.chosen.is_none());
        let w = sim.world.clone().unwrap();
        assert!(!Arc::ptr_eq(&w, &car));
        assert!(ground_is_there(&w, &there, sim.ground_place()) && sim.world_place.is_none(), "put down on ground read already");
        // What is seen from far there is in memory for the view's first frame, held by nobody but what went there.
        let pictures = brick_pictures::of(w.region());
        assert!(!pictures.of_level(crate::world_bake::MID_LEVEL).is_empty(), "read again for the view");
        let left = Arc::downgrade(&pictures);
        drop(pictures);
        ahead.taken_over(&brick_pictures::of(w.region()));
        let t0 = Instant::now();
        while left.strong_count() > 0 {
            assert!(t0.elapsed().as_secs() < 120, "held on to once the view has them");
            std::thread::sleep(std::time::Duration::from_millis(2));
        }
        assert!(apart(standing(&mut sim).unwrap(), north) < ROAD_REACH);
        std::fs::remove_dir_all(&base).ok();
    }

    /// Another place chosen while the first one's area is still being opened: it has an opening
    /// of its own, and what comes of the first is nothing to it.
    #[test]
    fn another_place_does_not_wait_for_the_first() {
        let base = crate::world_bricks::tests::scratch("ahead-second");
        let (root, [south, north]) = two_areas(&base);
        let there = listed(&root);
        let mut sim = crate::sim::Sim::new();
        let mut ahead = Ahead::default();
        ahead.choose(at(&root.join("nowhere"), south));
        assert!(matches!(ahead.chosen, Some((_, _, Step::Opening(_)))));
        ahead.choose(at(&root, [0.0, 0.0]));
        ahead.choose(at(&root, north));
        wait(&mut ahead, &mut sim, &there).unwrap();
        let Some((_, _, Step::Ready(k))) = &ahead.chosen else { unreachable!() };
        assert!(crate::landing::area_for(&k.w.areas, north).unwrap().0 == k.w.area);
        std::fs::remove_dir_all(&base).ok();
    }

    /// A place whose bricks cannot be read: why is said, once, the car and its world as they
    /// were; Enter tries again, and it is had when the bricks are back.
    #[test]
    fn a_place_that_cannot_be_read_says_why() {
        let base = crate::world_bricks::tests::scratch("ahead-lost");
        let (root, [_, north]) = two_areas(&base);
        let there = listed(&root);
        let mut sim = sim_in(&root);
        sim.set_start(0, "South Town").unwrap();
        standing(&mut sim).unwrap();
        let before = (sim.scene_gen, sim.ground_place(), sim.cars[0].start_at.clone());
        // (the north's ground: its bricks' heights put aside)
        let brick = Cell::of_latlon(north[0], north[1], crate::world_bricks::BRICK_LEVEL);
        let heights = |on: bool| {
            let dir = root.join(m7_open_format::FOLDER).join(brick.level.to_string());
            let mut n = 0;
            for f in std::fs::read_dir(dir).unwrap().flatten().map(|e| e.path()) {
                let name = f.to_string_lossy().to_string();
                let to = if on { name.strip_suffix(".away").map(String::from) } else { Some(format!("{name}.away")) };
                if let Some(to) = to {
                    std::fs::rename(&f, to).unwrap();
                    n += 1;
                }
            }
            assert!(n > 0);
        };
        heights(false);
        let (mut ahead, mut jump) = (Ahead::default(), Jump::default());
        ahead.choose(at(&root, north));
        ahead.go();
        let why = wait(&mut ahead, &mut sim, &there).unwrap_err();
        assert!(!why.is_empty() && !ahead.going(), "{why}");
        assert!(ahead.read(&mut sim, &there, false).is_ok(), "said once");
        assert!(ahead.set_off(&mut sim, &mut jump, 0.0).is_none() && !jump.pending());
        assert_eq!((sim.scene_gen, sim.ground_place(), sim.cars[0].start_at.clone()), before);
        heights(true);
        ahead.go();
        wait(&mut ahead, &mut sim, &there).unwrap();
        ahead.set_off(&mut sim, &mut jump, 0.0).unwrap().unwrap();
        assert!(apart(standing(&mut sim).unwrap(), north) < ROAD_REACH);
        std::fs::remove_dir_all(&base).ok();
    }
}

//! The simulation: the world (ground, obstacles, cones) and a list of cars
//! (`sim_car::SimCar`: physics, controller, contacts), advanced in fixed 1 ms ticks.
//! Plain Rust (no Bevy), shared by the windowed app and the self-test.

use crate::cli::Where;
use crate::cars::CarKind;
use crate::changes::{At, Changes, Id, Rest, What};
use crate::cones::Cone;
use crate::contact::{resolve_among, CarKin, ContactState};
use crate::pushed::{Others, Pushed};
use crate::controls::settings::Settings;
use crate::controls::shaping::{Aids, RawInput};
use crate::layout::Layout;
#[cfg(test)]
use crate::scene::RoadScene;
use crate::scene::SceneId;
use crate::world_store::AreaFrame;
pub use crate::sim_car::SimCar;
use m7_physics::nalgebra::Vector3;
use m7_physics::Terrain;
use m7_scene::roads::{Roads, Spot, Which, AROUND};
use std::sync::Arc;

/// Fixed physics tick [s].
pub const DT: f64 = 0.001;
/// Most physics time simulated per rendered frame; beyond this the sim slows down instead
/// of spiralling.
pub const MAX_CATCH_UP: f64 = 0.05;

#[derive(Clone, Copy, Debug, Default)]
pub struct ContactStats {
    /// Contacts active in the last tick.
    pub active: usize,
    /// Largest total static contact force seen since the last `clear` [N].
    pub peak_force: f64,
    /// Deepest elastic penetration (beyond crush and rail deflection) since the last
    /// `clear` [m].
    pub peak_depth: f64,
    /// Largest permanent crush of a car piece face / deflection of a guard rail at a
    /// contact since the last `clear` [m].
    pub peak_crush: f64,
    pub peak_deflection: f64,
    /// Total static contact force in the last tick [N].
    pub force: f64,
    /// Largest per-tick total since the last `advance` began [N] (one value per rendered
    /// frame for the recorders, so short impacts are not missed between frames).
    pub frame_peak: f64,
    /// What the structure model allows in the last tick: the sum of
    /// `contact::face_force_bound` over the car piece faces in contact [N]; `force` never
    /// exceeds it.
    pub force_bound: f64,
}

/// The simulation: the world and the cars in it.
pub struct Sim {
    /// The cars, player 1's first (`cars[0]`); always at least one.
    pub cars: Vec<SimCar>,
    pub layout: Layout,
    /// Ground under the cars (also handed to each car): the lot's `layout.terrain()`, or
    /// the world's.
    pub terrain: Arc<dyn Terrain>,
    pub scene: SceneId,
    /// The world scene's baked objects when it is the scene (`world_store`).
    pub world: Option<Arc<crate::world_store::World>>,
    /// The world scene: the simulation is holding, the ground round player 1's car not
    /// read yet.
    pub world_hold: bool,
    /// While holding: why, when an object near the car could not be read (for the screen;
    /// `World::hold_note`).
    pub world_note: Option<String>,
    /// The world scene: a place asked for player 1's car (`place`, `X,Z...` words) whose
    /// ground is not read yet. The simulation holds, the store reads round it, and the car
    /// is put there once the ground is there (as a jump lands, `globe_jump::land`), and
    /// since when it waits. Any other move of the car drops it (`place`,
    /// `teleport_level`).
    pub world_place: Option<(String, Goal, bevy::platform::time::Instant)>,
    /// The place waited for is a reset in place's (`reset_in_place`): it counts once the car is put there.
    reset_waits: bool,
    /// The world scene: another region was opened and player 1's car is not put down in it
    /// yet: where it stands is in the metres of the region it left.
    pub world_left: bool,
    /// Where G last went in a scene of bricks (`globe_jump::go_to`).
    pub went: Option<crate::globe_jump::Went>,
    /// How long a place asked for waits for the bricks the nearest road is looked for in
    /// (`globe_jump::ROAD_REACH`) before it makes do with those round the place itself
    /// (`HOLD_REACH`) [s]: `globe_jump::GIVE_UP` (the tests shorten it).
    pub world_give_up: f64,
    /// A place asked for in the world scene that has no ground (out at sea, beyond the
    /// bricks): why, and since when, for the screen (`hud`) for a few seconds.
    pub world_said: Option<(String, bevy::platform::time::Instant)>,
    /// Bumped on every scene change (the renderer, replay buffer and skid marks follow).
    pub scene_gen: u32,
    pub cones: Vec<Cone>,
    /// Per cone: whether it is out. The lot's training cones always are; a challenge's
    /// (the loop's, the yard's) only from the start of its run until the run is left
    /// (`course_run`). A cone that is not out is neither stepped nor touched by a car.
    pub cones_out: Vec<bool>,
    /// A race's route hints: cones across the side roads' mouths while its
    /// clock is going (`course_run`), with their spots; they
    /// are hit as the lot's cones are. Empty otherwise.
    pub hint_cones: Vec<Cone>,
    hint_spots: Vec<[f64; 2]>,
    /// Per hint cone: whether it stands, its ground in memory (`stand_hint_cones`).
    hint_out: Vec<bool>,
    /// Bumped when the hint cones are put out or taken in (the view follows).
    pub hint_gen: u32,
    /// What the drive has changed in this scene, by any car: bent rails, tyre marks, cones
    /// come to rest (`changes`).
    pub changes: Changes,
    /// The parked cars that were touched.
    pub pushed: Pushed,
    /// The driver's aids that are on: one pair, the player's, handed to every car's
    /// controller each tick, as `raw` is (`tick`).
    pub aids: Aids,
    /// Ticks simulated since start.
    pub ticks: u64,
    /// Physics-time accumulator for the windowed app.
    accumulator: f64,
}

/// Low-pass cutoff for the force-feedback signals [Hz].
pub const FFB_CUTOFF_HZ: f64 = 35.0;

/// A name as `--at` compares it.
fn place_name(n: &str) -> String {
    n.trim().to_lowercase().replace(['-', '_'], " ")
}

/// The place of `list` that `at` names, whole or by its beginning; of several, one in the
/// area `open` of `areas`.
fn listed<'a>(areas: &[AreaFrame], open: &str, list: &'a [m7_scene::places::Place], at: &str) -> Option<&'a m7_scene::places::Place> {
    let low = place_name(at);
    let named = list.iter().filter(|p| place_name(&p.name).starts_with(&low));
    named.min_by_key(|p| (place_name(&p.name) != low, crate::world_store::area_of(areas, p.brick).is_none_or(|a| a.name != open)))
}

/// The area of the bricks at `root` that the place called `at` (or the timed run that starts
/// there) is in, none of them open yet; None where their lists do not say (a challenge's box, metres).
pub fn area_named(root: &std::path::Path, at: &str) -> Option<String> {
    let areas = crate::world_store::areas_of(root).ok()?;
    if let Some(a) = crate::races::named(at).and_then(|l| crate::road_course::region_of(&areas, "", &l)) {
        return Some(a);
    }
    let first = crate::world_store::default_area(&areas)?;
    // (a header names places round its brick too, some where the folder has no brick)
    let mut list = crate::scene::listed(root)?;
    list.retain(|p| crate::world_store::area_of(&areas, p.brick).is_some());
    crate::world_store::area_of(&areas, listed(&areas, &first, &list, at)?.brick).map(|a| a.name.clone())
}

/// The names `--at` takes in scene `id` without building it (`--help`): the lot's named
/// start points, the world's places.
pub fn start_names(id: SceneId) -> Result<Vec<String>, String> {
    match id {
        SceneId::Lot => Ok(Layout::parking_lot()
            .starts
            .into_iter()
            .map(|s| s.0)
            .collect()),
        // (an address given to the run is not asked for its names here)
        SceneId::World if crate::world_fetch::own_side() == crate::world_fetch::Side::Online => {
            Err("the bricks are read from an address".into())
        }
        SceneId::World => {
            let w = crate::world_store::world()?;
            Ok(crate::scene::places(&w).unwrap_or_default().into_iter().map(|p| p.name).collect())
        }
    }
}

/// Writes that the cone of `spot` is back on it as `cone`, if it was ever knocked off.
fn put_back(changes: &mut Changes, spot: [f64; 2], cone: &Cone) {
    let (id, back) = (Id::cone(spot), What::Rest(cone.rest()));
    if changes.get(id, At::Now).is_some_and(|w| *w != back) {
        changes.put(id, back);
    }
}

impl Sim {
    /// A test's: one car on the lot, driven on the frozen figures (`Settings::fixture`).
    #[cfg(test)]
    pub fn new() -> Sim {
        Sim::with_settings(Settings::fixture())
    }

    /// The default car at the start of the lot. `settings`: the devices' and the aids' figures
    /// its controller keeps; the caller says which (the game its own with the player's files,
    /// the self-test the frozen ones).
    pub fn with_settings(settings: Settings) -> Sim {
        let layout = Layout::parking_lot();
        let terrain: Arc<dyn Terrain> = Arc::new(layout.terrain());
        let cones: Vec<Cone> = layout
            .cones
            .iter()
            .map(|&c| Cone::on_spot(c, terrain.as_ref()))
            .collect();
        let car = SimCar::new(CarKind::default(), terrain.clone(), settings);
        let cones_out = (0..cones.len()).map(|i| i < layout.lot_cones).collect();
        let mut sim = Sim {
            cars: vec![car],
            layout,
            terrain,
            scene: SceneId::Lot,
            world: None,
            world_hold: false,
            world_note: None,
            world_place: None,
            reset_waits: false,
            world_left: false,
            went: None,
            world_give_up: crate::globe_jump::GIVE_UP,
            world_said: None,
            scene_gen: 0,
            cones_out,
            cones,
            hint_cones: Vec::new(),
            hint_spots: Vec::new(),
            hint_out: Vec::new(),
            hint_gen: 0,
            changes: Changes::default(),
            pushed: Pushed::default(),
            aids: Aids::default(),
            ticks: 0,
            accumulator: 0.0,
        };
        sim.reset_to_start(0);
        sim
    }

    /// Other figures for the devices and the aids, for every car from the next tick on; no
    /// hand moves by it.
    pub fn set_settings(&mut self, settings: Settings) {
        for c in &mut self.cars {
            c.controller.set_settings(settings);
        }
    }

    /// Switch worlds. Every car goes to the new scene's start; cones exist on the lot only.
    /// On error (no bricks) nothing changes.
    pub fn set_scene(&mut self, id: SceneId) -> Result<(), String> {
        self.enter_scene(id, None)
    }

    /// Switch to scene `id` for a car that is to be placed at `at` next: the world opens in the
    /// area that place is in, and reads no other's ground first.
    pub fn set_scene_for(&mut self, id: SceneId, at: Option<&str>) -> Result<(), String> {
        let root = (id == SceneId::World).then(crate::world_store::folder).flatten();
        match at.zip(root.as_ref()).and_then(|(at, root)| area_named(root, at)) {
            Some(area) => self.set_world_at(&root.unwrap(), &area),
            None => self.set_scene(id),
        }
    }

    /// The world scene in its area `area` (a jump to a place of another area than the one
    /// open: `globe_jump`): that area's frame, ground and obstacles, as on a scene switch.
    /// The cars' starts in the area before are dropped: they are in its metres.
    pub fn set_world_area(&mut self, area: &str) -> Result<(), String> {
        let root = self.world.as_ref().ok_or("the world scene is not open")?.root.clone();
        self.set_world_at(&root, area)
    }

    /// The same, of the bricks at `root`: the globe's other source has areas of the same names.
    pub fn set_world_at(&mut self, root: &std::path::Path, area: &str) -> Result<(), String> {
        let world = |s: &(SceneId, String)| s.0 == SceneId::World;
        let before: Vec<_> = self.cars.iter_mut().map(|c| c.start_at.take_if(|s| world(s))).collect();
        self.enter_scene(SceneId::World, Some((root, area))).inspect_err(|_| {
            for (c, s) in self.cars.iter_mut().zip(before) {
                c.start_at = s.or(c.start_at.take());
            }
        })
    }

    /// The area of the open folder of bricks that the place called `at` (or the timed run
    /// that starts there) is in, when it is another than the one open.
    fn other_area(&self, at: &str) -> Option<String> {
        let w = self.world.as_ref().filter(|w| w.areas.len() > 1)?;
        if let Some(a) = crate::races::named(at).and_then(|l| crate::road_course::region(w, &l)) {
            return (a != w.area).then_some(a);
        }
        let list = crate::scene::places(w)?;
        let a = w.area_of(listed(&w.areas, &w.area, &list, at)?.brick)?;
        (a.name != w.area).then(|| a.name.clone())
    }

    fn enter_scene(&mut self, id: SceneId, area: Option<(&std::path::Path, &str)>) -> Result<(), String> {
        match id {
            SceneId::Lot => {
                self.layout = Layout::parking_lot();
                self.terrain = Arc::new(self.layout.terrain());
                self.world = None;
            }
            SceneId::World => {
                let w = match area {
                    Some((root, a)) => crate::world_store::open_at(root, Some(a))?,
                    None => crate::world_store::world()?,
                };
                self.layout = w.layout();
                self.terrain = w.terrain.clone();
                self.world = Some(w);
            }
        }
        self.scene = id;
        self.drop_world_place();
        self.world_left = id == SceneId::World;
        self.world_said = None;
        self.take_in_hint_cones();
        self.changes.clear();
        self.pushed = Pushed::default();
        for c in &mut self.cars {
            c.contact_state = ContactState::default();
        }
        self.scene_gen = self.scene_gen.wrapping_add(1);
        for c in &mut self.cars {
            c.car.set_terrain(self.terrain.clone());
        }
        self.reset_cones();
        for i in 0..self.cars.len() {
            self.reset_to_start(i);
        }
        Ok(())
    }

    /// The cars on the ground of `road` among its obstacles, with no scene of their own.
    #[cfg(test)]
    pub(crate) fn on(road: &RoadScene) -> Sim {
        let mut s = Sim::new();
        s.layout = Layout::road_scene(road);
        s.terrain = road.terrain.clone();
        s.cones.clear();
        for c in &mut s.cars {
            c.car.set_terrain(s.terrain.clone());
        }
        s
    }

    /// Switch car `i`: a new car model of that kind on its default setup, at the current
    /// scene's start (cones back, rails stay bent). Nothing happens for the same kind.
    /// (Runs and tests that build a car to start from; the player's car change is
    /// `change_car_in_place`.)
    pub fn set_car(&mut self, i: usize, kind: CarKind) {
        if !self.rebuild_car(i, kind) {
            return;
        }
        self.reset_cones();
        self.reset_parked();
        self.reset_to_start(i);
    }

    /// The player's car change (O, the drawer's Car row, the touch menu): a new car model
    /// of that kind on its default setup where the old one stands, with its heading,
    /// stopped and put down on the ground there (`teleport_level` on the level the old
    /// car was on: a bridge deck, a tunnel floor; the road scenes' and the places' reset
    /// lift). The chassis origin is mid-wheelbase on every car, so the new car is centred
    /// on the old one's footprint. Cones and rails stay as they are. Nothing happens for
    /// the same kind.
    pub fn change_car_in_place(&mut self, i: usize, kind: CarKind) {
        let pose = self.cars[i].car.chassis_pose();
        let fwd = pose.rotation * Vector3::x();
        let yaw = (-fwd.z).atan2(fwd.x);
        let (p, level) = ([pose.translation.x, pose.translation.z], pose.translation.y);
        if self.rebuild_car(i, kind) {
            self.teleport_level(i, p, yaw, level);
        }
    }

    /// A new car model of `kind` in place of car `i` (at its rest pose, not yet put
    /// anywhere). False, and nothing changed, for the same kind.
    fn rebuild_car(&mut self, i: usize, kind: CarKind) -> bool {
        let sc = &mut self.cars[i];
        if kind == sc.kind {
            return false;
        }
        // (A car comes with who changes its gears, and with the parts it keeps.)
        sc.shift_assist = crate::cars::options::assist_of(kind, sc);
        let mut p = crate::cars::options::kept_params(kind, sc);
        if let Some(cb) = &mut p.driveline.crash_box {
            cb.assist = sc.shift_assist;
        }
        let mut car = m7_physics::Car::new(p);
        car.set_terrain(self.terrain.clone());
        sc.car = car;
        sc.kind = kind;
        sc.car_gen = sc.car_gen.wrapping_add(1);
        sc.contacts.clear();
        true
    }

    /// Whether the scene is the parking lot (with its places: the training area, the Scrub
    /// Loop, the Test Yard). Not the same as having no road scene: the world scene has none
    /// either.
    pub fn in_lot(&self) -> bool {
        self.scene == SceneId::Lot
    }

    /// Car `i` back to the start: its chosen start when there is one for this scene
    /// (`set_start`), else the scene's own.
    pub fn reset_to_start(&mut self, i: usize) {
        if let Some((scene, at)) = self.cars[i].start_at.clone() {
            if scene == self.scene && self.place(i, &at).is_ok() {
                return;
            }
        }
        let (p, yaw) = self.layout.spawn;
        self.teleport(i, p, yaw);
    }

    /// Put car `i` at `at` (`place`) and keep it as its start in this scene: the restart
    /// key, a return to this scene and `set_car` bring the car back to it (the player's car
    /// change keeps the car where it is).
    pub fn set_start(&mut self, i: usize, at: &str) -> Result<String, String> {
        let what = self.place(i, at)?;
        self.cars[i].start_at = Some((self.scene, at.to_string()));
        Ok(what)
    }

    /// Car `i` put in a challenge's start box: exactly at `p`, facing `yaw`, stopped, and
    /// kept as its start in this scene (`set_start`: the restart key brings it back here).
    /// The drawer's Go (`course_run::go`) and the globe's landing in a box (`globe_jump`).
    pub fn put_in_box(&mut self, i: usize, p: [f64; 2], yaw: f64) -> Result<String, String> {
        let at = format!("{:.3},{:.3},{:.3},free", p[0], p[1], yaw.to_degrees());
        self.set_start(i, &at)
    }

    /// `--at`: put car `i` at `X,Z[,YAW_DEG][,free]` (on a road scene on the nearest
    /// right-hand lane facing the way of travel closest to YAW_DEG, unless `,free`), at a
    /// station of the route or a place on a road scene (`place_at`), or at one of the
    /// scene's named start points (`Layout::starts`). Returns what was done, or why not
    /// with the names this scene knows: the car then stays where it was, or goes to the
    /// start of a region just opened (`off_the_left_region`).
    pub fn place(&mut self, i: usize, at: &str) -> Result<String, String> {
        let put = self.place_or_not(i, at);
        if i == 0 && put.is_err() {
            self.off_the_left_region();
        }
        put
    }

    /// Player 1's car to the region's own start, if it still stands in the metres of the
    /// region it left (`world_left`). Whether it did.
    fn off_the_left_region(&mut self) -> bool {
        if !self.world_left {
            return false;
        }
        let here = self.scene;
        self.cars[0].start_at.take_if(|s| s.0 == here);
        self.reset_to_start(0);
        true
    }

    fn place_or_not(&mut self, i: usize, at: &str) -> Result<String, String> {
        // (a place still waiting for its ground is dropped: this one is where the car goes)
        if i == 0 {
            self.drop_world_place();
        }
        // (a place by name in another area of the folder: that one opened first, for player 1,
        // round whom the world is read)
        if let Some(area) = self.other_area(at) {
            if i != 0 {
                return Err(format!("{at}: too far away for this car: only player 1's goes there"));
            }
            self.set_world_area(&area)?;
        }
        let (label, goal) = self.goal(at)?;
        // The world scene: its ground there may not be read yet (it is read round the car):
        // put the car there once it is (`advance`). (It reads its ground round player 1's
        // car: the others are put down at once.)
        // (A start point waits by itself: `teleport_level`.)
        let waits = matches!(goal, Goal::At { .. } | Goal::Route { .. });
        if let Some(w) = self.world.clone().filter(|_| waits) {
            let p = goal.point();
            let mut layout = std::mem::take(&mut self.layout);
            w.pump(p, &mut layout);
            self.layout = layout;
            if i == 0 && !w.ready_within(p, goal.reach()) {
                self.world_place = Some((at.to_string(), goal, bevy::platform::time::Instant::now()));
                return Ok(format!("{label}, once the ground there is read"));
            }
        }
        self.put(i, &label, goal)
    }

    /// What `--at`'s words ask for in this scene, and what to call it.
    fn goal(&self, at: &str) -> Result<(String, Goal), String> {
        if let Some(c) = crate::cli::at_coords(at) {
            let (x, z, yaw, put) = c?;
            let goal = Goal::At { p: [x, z], yaw: yaw.map(f64::to_radians), put };
            return Ok((format!("at {x:.0}, {z:.0}"), goal));
        }
        let norm = place_name;
        let low = norm(at);
        let starts = &self.layout.starts;
        if let Some((name, p, yaw)) = starts.iter().find(|(n, _, _)| norm(n) == low) {
            return Ok((name.clone(), Goal::Start { p: *p, yaw: *yaw }));
        }
        let unknown = || {
            let names = self.start_names();
            let known = match names.is_empty() {
                true => "it has no named ones: give X,Z[,YAW_DEG] in metres".to_string(),
                false => format!("known: {}; or X,Z[,YAW_DEG] in metres", names.join(", ")),
            };
            if self.world.as_ref().is_some_and(|w| crate::lot_brick::is_place(at) && crate::lot_brick::region(w).is_none()) {
                return format!("the parking lot, with its start '{at}', stands nowhere in these scene bricks; {known}");
            }
            format!("no start point '{at}' in the {}; {known}", self.scene.label())
        };
        let roads = self.roads().ok_or_else(unknown)?;
        // A race's start, by the start's name or the race's id: its box.
        let race = crate::races::named(at);
        if let Some((l, (p, yaw))) = race.and_then(|l| Some((l.clone(), crate::road_course::box_in(self.world.as_ref()?, &l)?))) {
            let label = format!("the start of {}, {}", l.race.name, l.race.start);
            return Ok((label, Goal::At { p, yaw: Some(yaw), put: Where::Free }));
        }
        // A station of the route (of several, the one it is nearest to the car on), or a
        // place: its own start, else the route at its station.
        let car = self.cars[0].car.cg_position();
        let (label, s, on) = match low.parse::<f64>() {
            Ok(s) if s.is_finite() => {
                (format!("station {s:.0} m"), s, roads.route_point(None, s, [car.x, car.z]))
            }
            _ => {
                // (bricks with their places listed: those alone, each with its own start)
                if let Some((w, list)) = self.world.as_ref().and_then(|w| Some((w, crate::scene::places(w)?))) {
                    let p = listed(&w.areas, &w.area, &list, at).ok_or_else(unknown)?;
                    return Ok((p.name.clone(), self.goal(&crate::globe_jump::place_words(w, p))?.1));
                }
                let full = named_places(roads).find(|p| norm(&p.name) == low);
                let p = full
                    .or_else(|| named_places(roads).find(|p| norm(&p.name).starts_with(&low)))
                    .ok_or_else(unknown)?;
                // (a brick header gives a place near a road itself as its start: none of its own)
                if let Some([x, z, yaw]) = p.start.filter(|q| *q != [p.p[0], p.p[1], 0.0]) {
                    let goal = Goal::At { p: [x, z], yaw: Some(yaw), put: Where::Free };
                    return Ok((format!("{} (at {x:.0}, {z:.0})", p.name), goal));
                }
                let on = roads.route_of(p);
                if on.is_none() {
                    // (bricks cut before their headers held the routes' outline: the road
                    // nearest the place)
                    let goal = Goal::At { p: p.p, yaw: None, put: Where::Through };
                    return Ok((format!("{} (the nearest road)", p.name), goal));
                }
                (format!("{} (station {:.0} m)", p.name, p.s), p.s, on)
            }
        };
        let (route, near) = on.ok_or("this scene lists no route to count stations along")?;
        Ok((format!("{label}, facing west"), Goal::Route { route, s, near }))
    }

    /// Car `i` at a goal, whose ground (on scene bricks) has been waited for.
    fn put(&mut self, i: usize, label: &str, goal: Goal) -> Result<String, String> {
        if let (Goal::Start { p, .. } | Goal::Spot((p, _, _)), Some(w)) = (&goal, &self.world) {
            if i == 0 && w.ready_near(*p) && w.terrain.tile_at(p[0], p[1]).is_none() {
                return Err(format!("no ground at {:.0}, {:.0}: there is none in the world's bricks", p[0], p[1]));
            }
        }
        match goal {
            Goal::At { p, yaw, put } => match self.world.clone() {
                // (as a jump lands: on the nearest road of the bricks round it)
                Some(w) => self.put_in_world(i, &w, p, yaw, put)?,
                None => match (put == Where::Free, self.road_reset_point(p, yaw.unwrap_or(0.0))) {
                    (false, Some((p, y, level))) => self.teleport_level(i, p, y, level),
                    _ => self.teleport(i, p, yaw.unwrap_or(0.0)),
                },
            },
            Goal::Start { p, yaw } => self.teleport(i, p, yaw),
            Goal::Spot((p, yaw, level)) => self.teleport_level(i, p, yaw, level),
            Goal::Route { route, s, near } => {
                let roads = self.roads().ok_or("not on a road scene")?;
                let on = roads.road_at(route, s, near).ok_or("no ground of the route there")?;
                let (p, yaw, level) = roads.lane(&on, false);
                self.teleport_level(i, p, yaw, level);
            }
        }
        Ok(label.to_string())
    }

    /// The names `--at` takes in this scene: its named start points and, on a road scene,
    /// its places.
    pub fn start_names(&self) -> Vec<String> {
        let mut v: Vec<String> = self.layout.starts.iter().map(|s| s.0.clone()).collect();
        // (The races' starts, in the region that holds them.)
        if let Some(w) = &self.world {
            let races = crate::races::races();
            let here = races.iter().filter(|l| crate::road_course::box_in(w, l).is_some());
            v.extend(here.map(|l| l.race.start.clone()));
        }
        if let Some(list) = self.world.as_ref().and_then(|w| crate::scene::places(w)) {
            v.extend(list.into_iter().map(|p| p.name));
        } else if let Some(r) = self.roads() {
            v.extend(named_places(r).map(|p| p.name.clone()));
        }
        v
    }

    /// Put car `i` back on its wheels where it is, same heading, stopped. On a road scene:
    /// at the nearest road point instead, in the right-hand lane for the direction the car
    /// was facing (on that road's own level: a bridge deck, a tunnel floor).
    /// Nothing while player 1's car waits for its ground (`world_place`): it is on its way
    /// to a place already, and where it still stands is the place it left. (Ground that has
    /// not come in `world_give_up` may never: then the key takes the car back there, or to
    /// the region's start if it left another region.)
    pub fn reset_in_place(&mut self, i: usize) {
        if let Some((_, _, since)) = self.world_place.as_ref().filter(|_| i == 0) {
            if since.elapsed().as_secs_f64() <= self.world_give_up || self.off_the_left_region() {
                return;
            }
        }
        let pose = self.cars[i].car.chassis_pose();
        let fwd = pose.rotation * Vector3::x();
        let yaw = (-fwd.z).atan2(fwd.x);
        let p = [pose.translation.x, pose.translation.z];
        match self.road_reset_point(p, yaw) {
            Some((q, y, level)) => self.teleport_level(i, q, y, level),
            None => self.teleport(i, p, yaw),
        }
        self.count_reset_in_place(i);
    }

    /// Car `i` was reset in place: counted beside its `resets`, now, or once the ground it waits for is read and it is put
    /// down.
    fn count_reset_in_place(&mut self, i: usize) {
        if i == 0 && self.world_place.is_some() {
            self.reset_waits = true;
        } else {
            let c = &mut self.cars[i];
            c.resets_in_place = c.resets_in_place.wrapping_add(1);
        }
    }

    /// The place player 1's car waits for is no longer asked for, nor a reset that was to end there.
    fn drop_world_place(&mut self) {
        self.world_place = None;
        self.reset_waits = false;
    }

    /// The roads of the scene bricks in memory (None on the lot).
    pub fn roads(&self) -> Option<&dyn Roads> {
        self.world.as_deref().map(|w| w as &dyn Roads)
    }

    /// Nearest right-hand lane point, heading and the height of that road's own level there
    /// (None on the lot).
    pub fn road_reset_point(&self, p: [f64; 2], yaw: f64) -> Option<Spot> {
        let roads = self.roads()?;
        let on = roads.street_at(p[0], p[1], AROUND, Which::Any)?;
        // Same way as the road or against it?
        Some(roads.lane(&on, (yaw - on.yaw).cos() >= 0.0))
    }

    /// On a road scene: where car `i` is along the route and what lies ahead in the direction
    /// it faces: "km 12.3 | 8.6 km to Cefalù | next Finale 1.2 km". The far end is the
    /// last town (else any place) along the route that way.
    pub fn route_readout(&self, i: usize) -> Option<String> {
        let car = &self.cars[i].car;
        let cg = car.cg_position();
        let f = car.chassis_pose().rotation * m7_physics::nalgebra::Vector3::x();
        self.route_readout_at([cg.x, cg.z], (-f.z).atan2(f.x))
    }

    /// `route_readout` for a car at `at` (x, z) facing `yaw` (a replayed one).
    pub fn route_readout_at(&self, at: [f64; 2], yaw: f64) -> Option<String> {
        // (none on the lot's deck, whose region's routes may lie hundreds of km off)
        if self.lot_here(at[0], at[1]).is_some() {
            return None;
        }
        let roads = self.roads()?;
        let (route, s, route_yaw) = roads.along_route(at[0], at[1])?;
        let dir = if (yaw - route_yaw).cos() >= 0.0 { 1.0 } else { -1.0 };
        let mut out = format!("km {:.1}", s / 1000.0);
        // Off the route on a named street of a village: its name first.
        if let Some(on) = roads.street_at(at[0], at[1], AROUND, Which::Any) {
            let r = on.road();
            if r.kind == m7_scene::format::RoadKind::Street
                && on.d.abs() < 8.0
                && !r.name.is_empty()
                && !r.name.ends_with(" street")
            {
                out = format!("{} | {out}", r.name);
            }
        }
        // (the places whose station is counted along this route)
        let here = |p: &&m7_scene::format::Place| roads.route_of(p).is_some_and(|o| o.0 == route);
        let places: Vec<_> = named_places(roads).filter(here).collect();
        let ahead = |p: &&m7_scene::format::Place| (p.s - s) * dir > 30.0;
        let towns = places.iter().copied().filter(|p| p.kind == "town").filter(ahead);
        let end = towns
            .max_by(|a, b| (a.s * dir).total_cmp(&(b.s * dir)))
            .or_else(|| {
                places
                    .iter()
                    .copied()
                    .filter(ahead)
                    .max_by(|a, b| (a.s * dir).total_cmp(&(b.s * dir)))
            });
        if let Some(e) = end {
            out += &format!(" | {:.1} km to {}", (e.s - s).abs() / 1000.0, e.name);
        }
        if let Some(n) = places
            .iter()
            .copied()
            .filter(ahead)
            .min_by(|a, b| (a.s - s).abs().total_cmp(&(b.s - s).abs()))
        {
            if end.is_none_or(|e| e.name != n.name) {
                out += &format!(" | next {} {:.1} km", n.name, (n.s - s).abs() / 1000.0);
            }
        }
        Some(out)
    }

    /// The world scene, its bricks round `p` read: car `i` on the nearest road within
    /// `globe_jump::ROAD_REACH` (unless `free`), else on the ground at `p` itself, on the
    /// level of a road there (a deck, a tunnel's floor: a jump's landing, kept as `,free`
    /// words). A place with no ground (beyond the area's bricks, or the seabed under the
    /// area's sea) is refused, the car left where it is.
    fn put_in_world(
        &mut self,
        i: usize,
        w: &crate::world_store::World,
        p: [f64; 2],
        yaw: Option<f64>,
        put: Where,
    ) -> Result<(), String> {
        let free = put == Where::Free;
        let landing = match put {
            Where::Through => crate::globe_jump::start_road(w, p, yaw),
            _ => crate::globe_jump::landing(w, p, yaw),
        };
        if let (false, Some((q, y, level, _))) = (free, landing) {
            self.teleport_level(i, q, y, level);
            return Ok(());
        }
        let yaw = yaw.unwrap_or(0.0);
        let road = if free { "" } else { ", and no road within 1500 m" };
        if let Some(why) = w.no_ground(p) {
            return Err(format!("no ground at {:.0}, {:.0}: {why}{road}", p[0], p[1]));
        }
        // (or of its other lane, the one a listed place's start is in)
        let lanes = [landing.map(|l| (l.0, l.1, l.2)), self.road_reset_point(p, yaw)];
        let level = lanes
            .into_iter()
            .flatten()
            .find(|l| (l.0[0] - p[0]).hypot(l.0[1] - p[1]) < 0.5)
            .map_or(f64::INFINITY, |l| l.2);
        self.teleport_level(i, p, yaw, level);
        Ok(())
    }

    /// Place car `i` at (x, z) facing `yaw`, stopped. On a road scene it goes onto the level
    /// of the nearest road when it is on or next to that road's formation (the floor in a
    /// tunnel, not the hill above it), else onto the top level.
    pub fn teleport(&mut self, i: usize, p: [f64; 2], yaw: f64) {
        let level = self
            .roads()
            .and_then(|r| {
                let on = r.street_at(p[0], p[1], AROUND, Which::Any)?;
                let edge = if on.d < 0.0 { on.at.hw[0] } else { on.at.hw[1] } + on.at.verge;
                let (t, ri) = on.on_part();
                (on.d.abs() <= edge + 2.0).then(|| t.design_y(ri, on.s, on.d.clamp(-edge, edge)))
            })
            .unwrap_or(f64::INFINITY);
        self.teleport_level(i, p, yaw, level);
    }

    /// Where the world scene's ground is needed for player 1's car: the place it waits to
    /// be put at, else where it is.
    pub fn ground_place(&self) -> [f64; 2] {
        match &self.world_place {
            Some((_, goal, _)) => goal.point(),
            None => {
                let p = self.cars[0].car.cg_position();
                [p.x, p.z]
            }
        }
    }

    /// `teleport` onto the terrain level nearest `level` (world Y).
    pub fn teleport_level(&mut self, i: usize, p: [f64; 2], yaw: f64, level: f64) {
        // (a place still waiting for its ground is dropped: the car is put here instead)
        if i == 0 {
            self.drop_world_place();
        }
        // The world scene, the ground at `p` not read (the area's start after a far place,
        // say): player 1's car goes there once it is (`advance`, on the spot), not into the
        // void under it.
        if let Some(w) = self.world.clone().filter(|w| i == 0 && !w.ready_near(p)) {
            let mut layout = std::mem::take(&mut self.layout);
            w.pump(p, &mut layout);
            self.layout = layout;
            let at = format!("{:.3},{:.3},{:.3},free", p[0], p[1], yaw.to_degrees());
            // (put down as it would have been with the ground there: `put`)
            let goal = match level.is_finite() {
                true => Goal::Spot((p, yaw, level)),
                false => Goal::Start { p, yaw },
            };
            self.world_place = Some((at, goal, bevy::platform::time::Instant::now()));
            return;
        }
        // Road scenes are not flat: drop the car from a little higher so no wheel starts
        // below a sloping surface.
        // In a place outside the lot (the training area, the Scrub Loop, the Test Yard):
        // high enough that no wheel starts below a slope or a hump (the highest ground in
        // a square of 2.6 m half side, past the cars' half wheelbase and half track).
        // (On a brick's exact piece, the platform's lot: as in the lot, at the point in its
        // own metres.)
        let here = self.lot_here(p[0], p[1]);
        let q = here.unwrap_or(p);
        let lift = if self.world.is_some() && here.is_none() {
            0.12
        } else if let Some(area) = crate::training::place_at(q[0], q[1]) {
            let h0 = area.height(q[0], q[1]);
            let top = area.highest_near(q[0], q[1], 2.6);
            if top > h0 {
                top - h0 + 0.05
            } else {
                0.0
            }
        } else {
            0.0
        };
        if i == 0 {
            self.world_left = false;
        }
        let c = &mut self.cars[i];
        c.car.reset_near(Vector3::new(p[0], lift, p[1]), yaw, level);
        // A fresh car: no crush (bent rails stay bent), no fault.
        c.after_reset();
        // (A parked car that was pushed to where the car is put goes back to its place.)
        let corners = self.outline_corners(i);
        self.pushed.make_room(&corners, &mut self.layout, &mut self.changes);
    }

    /// The corners over the ground of the rectangle round car `i`'s outline.
    fn outline_corners(&self, i: usize) -> [[f64; 2]; 4] {
        let c = &self.cars[i];
        let (kin, shape) = (CarKin::with_shape(&c.car, c.outline()), c.outline());
        let ends = |of: fn(&(f64, f64, f64, f64, f64)) -> f64| shape.pieces.iter().map(of).fold((f64::MAX, f64::MIN), |(l, h), v| (l.min(v), h.max(v)));
        let ((x0, _), (_, x1), (z0, _), (_, z1)) = (ends(|p| p.0), ends(|p| p.1), ends(|p| p.2), ends(|p| p.3));
        [(x0, z0), (x1, z0), (x1, z1), (x0, z1)].map(|(x, z)| {
            let p = kin.to_world(x, 0.0, z);
            [p.x, p.z]
        })
    }

    /// `outline_corners` of every driven car.
    pub(crate) fn driven_corners(&self) -> Vec<[[f64; 2]; 4]> {
        (0..self.cars.len()).map(|i| self.outline_corners(i)).collect()
    }

    /// Put out the route hints' cones, upright on their spots (`hint_cones`).
    pub fn put_out_hint_cones(&mut self, spots: &[[f64; 2]]) {
        self.hint_spots = spots.to_vec();
        self.hint_cones = spots.iter().map(|c| Cone::on_road(*c, 0.0)).collect();
        self.hint_out = vec![false; spots.len()];
        self.stand_hint_cones();
        self.hint_gen = self.hint_gen.wrapping_add(1);
    }

    /// Whether hint cone `i` stands (or lies) on ground in memory.
    pub fn hint_is_out(&self, i: usize) -> bool {
        self.hint_out.get(i).copied().unwrap_or(false)
    }

    /// The hint cones follow the ground: each is put up on its spot when the ground there
    /// is in memory, and is gone when the ground under it goes (scene bricks; a scene
    /// file's ground is all there).
    fn stand_hint_cones(&mut self) {
        for i in 0..self.hint_cones.len() {
            let (out, spot) = (self.hint_out[i], self.hint_spots[i]);
            let at = match out {
                true => [self.hint_cones[i].x.x, self.hint_cones[i].x.z],
                false => spot,
            };
            let ground = self.world.as_ref().is_none_or(|w| w.terrain.tile_at(at[0], at[1]).is_some());
            if ground && !out {
                self.hint_cones[i] = Cone::on_road(spot, self.terrain.height(spot[0], spot[1]));
                put_back(&mut self.changes, spot, &self.hint_cones[i]);
            }
            self.hint_out[i] = ground;
        }
    }

    /// What a step of the cars does for the cones of the ground just read, while the cars hold
    /// still and the view is somewhere else (`view_place::follow`): the cones the layout gained
    /// and the hint cones stand on their spots.
    pub fn stand_cones(&mut self) {
        self.sync_cones();
        self.stand_hint_cones();
    }

    /// Take the route hints' cones in (none out: nothing happens).
    pub fn take_in_hint_cones(&mut self) {
        if !self.hint_cones.is_empty() {
            self.hint_cones.clear();
            self.hint_spots.clear();
            self.hint_out.clear();
            self.hint_gen = self.hint_gen.wrapping_add(1);
        }
    }

    /// The parked cars that were pushed stand where they were parked again.
    pub fn reset_parked(&mut self) {
        self.pushed.reset(&mut self.layout, &mut self.changes);
    }

    /// The same with the cars left where they are, as a run starts: a parked car whose place is taken
    /// stays where it was pushed.
    pub fn reset_parked_free(&mut self) {
        if !self.pushed.cars.is_empty() {
            let driven = self.driven_corners();
            self.pushed.reset_free(&driven, &mut self.layout, &mut self.changes);
        }
    }

    /// Put all cones back where they started (which of them are out stays as it is; in
    /// a new scene only the lot's are).
    pub fn reset_cones(&mut self) {
        self.cones = (0..self.layout.cones.len())
            .map(|i| self.layout.cone_on_spot(i, self.terrain.as_ref()))
            .collect();
        for (cone, &spot) in self.cones.iter().zip(&self.layout.cones) {
            put_back(&mut self.changes, spot, cone);
        }
        if self.cones_out.len() != self.cones.len() {
            self.cones_out = (0..self.cones.len()).map(|i| self.layout.cone_out(i)).collect();
        }
    }

    /// The cones the layout gained since (the props of the lot placed on its brick, as the
    /// world scene reads it: `world_store`), each standing on its spot, out as its props
    /// list says.
    fn sync_cones(&mut self) {
        for i in self.cones.len()..self.layout.cones.len() {
            let cone = self.layout.cone_on_spot(i, self.terrain.as_ref());
            put_back(&mut self.changes, self.layout.cones[i], &cone);
            self.cones.push(cone);
            self.cones_out.push(self.layout.cone_out(i));
        }
    }

    /// Where the world scene's (x, z) is on an exact piece that carries the lot (named
    /// `lot_brick::LOT`, the platform's): that point in the piece's own metres (the lot's);
    /// None elsewhere, and in every other scene.
    pub fn lot_here(&self, x: f64, z: f64) -> Option<[f64; 2]> {
        let e = self.world.as_ref()?.terrain.exact_at(x, z)?;
        (e.name == crate::lot_brick::LOT).then(|| e.own(x, z))
    }

    /// The lot's own (x, z) under the scene's (x, z): as it is on the lot scene, on its
    /// deck at sea in the world (`lot_here`); None elsewhere.
    pub fn lot_point(&self, x: f64, z: f64) -> Option<[f64; 2]> {
        if self.in_lot() {
            return Some([x, z]);
        }
        self.lot_here(x, z)
    }

    /// Brings the cones `range` (of the layout's list) out, each fresh on its spot, or
    /// takes them away as they lie (not stepped, not touched; `reset_cones_in` puts
    /// them back).
    pub fn set_cones_out(&mut self, range: std::ops::Range<usize>, out: bool) {
        for i in range {
            let (Some(&c), Some(flag)) = (self.layout.cones.get(i), self.cones_out.get_mut(i))
            else {
                continue;
            };
            *flag = out;
            if out && i < self.cones.len() {
                self.cones[i] = self.layout.cone_on_spot(i, self.terrain.as_ref());
                put_back(&mut self.changes, c, &self.cones[i]);
            }
        }
    }

    /// Stands the cones `range` (of the layout's list) up on their spots again, except
    /// those within `keep` [m] of `near` (x, z): a cone under or beside the car stays.
    pub fn reset_cones_in(&mut self, range: std::ops::Range<usize>, near: [f64; 2], keep: f64) {
        for i in range {
            let (Some(&c), Some(cone)) = (self.layout.cones.get(i), self.cones.get(i)) else {
                continue;
            };
            let close = |p: [f64; 2]| (p[0] - near[0]).hypot(p[1] - near[1]) < keep;
            if close(c) || close([cone.x.x, cone.x.z]) {
                continue;
            }
            self.cones[i] = self.layout.cone_on_spot(i, self.terrain.as_ref());
            put_back(&mut self.changes, c, &self.cones[i]);
        }
    }

    /// How cone `i` of the layout's list (of the route hints: `hint`) stands or lies at that
    /// moment: now, the body itself; earlier, as it last lay still before.
    pub fn cone_at(&self, i: usize, hint: bool, at: At) -> Option<Rest> {
        let (cones, spots) = match hint {
            false => (&self.cones, &self.layout.cones),
            true => (&self.hint_cones, &self.hint_spots),
        };
        let (cone, &spot) = (cones.get(i)?, spots.get(i)?);
        if at == At::Now {
            return Some(cone.rest());
        }
        Some(match self.changes.get(Id::cone(spot), at) {
            Some(What::Rest(r)) => *r,
            _ => Cone::on_road(spot, self.terrain.height(spot[0], spot[1])).rest(),
        })
    }

    /// A step the physics refused (or a non-finite state): car `i` stays frozen at its
    /// last good state; the message goes on screen and the state to stderr once, with
    /// enough to set the situation up again.
    fn on_fault(&mut self, i: usize, why: String) {
        let road = self.road_position(i);
        let (ticks, scene) = (self.ticks, self.scene);
        let sc = &mut self.cars[i];
        sc.faults += 1;
        // (The HUD adds the reset and back-to-start keys as bound now.)
        sc.fault = Some(format!("physics fault ({why})"));
        let car = &sc.car;
        let pose = car.chassis_pose();
        let q = pose.rotation.quaternion();
        let v = car.velocity();
        let w = car.angular_velocity();
        let cg = car.cg_position();
        let mut msg = format!(
            "PHYSICS FAULT at tick {} (car {i}, car time {:.3} s): {why}\n  scene {:?} road position {:?}\n  CG {:.4} {:.4} {:.4}  chassis origin {:.4} {:.4} {:.4}\n  orientation (w, i, j, k) {:.6} {:.6} {:.6} {:.6}  up {:?}\n  velocity (world) {:.4} {:.4} {:.4} m/s  angular velocity (chassis) {:.4} {:.4} {:.4} rad/s\n  gear {}  wheel travel {:?}\n  contacts last tick: {} totalling {:.1} kN",
            ticks, car.time(), scene, road, cg.x, cg.y, cg.z, pose.translation.x, pose.translation.y, pose.translation.z,
            q.w, q.i, q.j, q.k, (pose.rotation * Vector3::y()).as_slice(), v.x, v.y, v.z, w.x, w.y, w.z, car.gear(),
            car.telemetry().wheels.map(|t| t.travel), sc.contacts.len(), sc.stats.force / 1e3
        );
        for c in &sc.contacts {
            msg += &format!("\n    at {:.3} {:.3} {:.3} force {:.1} {:.1} {:.1} kN depth {:.3} crush {:.3} deflection {:.3}", c.point.x, c.point.y, c.point.z, c.force.x / 1e3, c.force.y / 1e3, c.force.z / 1e3, c.depth, c.crush, c.deflection);
        }
        msg += &format!(
            "\n  crush (front, rear, right, left, top, bottom) of the body, the wheel corners fl fr rl rr, the body above its cut {:?}",
            sc.contact_state.crush
        );
        eprintln!("{msg}");
    }

    /// Advance one fixed tick. A car stands frozen while a physics fault stands; with every
    /// car frozen, nothing moves. Every car is driven by the one `raw` input and the one set
    /// of aids, player 1's (input per player is a later step), through its own controller.
    pub fn tick(&mut self, raw: &RawInput) {
        // (The cars not frozen, in order.)
        let mut live = Vec::with_capacity(self.cars.len());
        for (i, c) in self.cars.iter_mut().enumerate() {
            if c.fault.is_some() {
                c.stats.active = 0;
                c.stats.force = 0.0;
            } else {
                live.push(i);
            }
        }
        if live.is_empty() {
            return;
        }
        self.changes.from_tick(self.ticks + 1);
        // Each car: its controls, then the static world contacts against its outline (the
        // rails bent by the cars before it this tick are bent for it).
        let mut controls = Vec::with_capacity(live.len());
        let mut kins = Vec::with_capacity(live.len());
        for &i in &live {
            let sc = &mut self.cars[i];
            controls.push(sc.shape_input(raw, self.aids));
            let kin = CarKin::with_shape(&sc.car, sc.outline());
            resolve_among(
                &kin,
                &self.layout,
                &[],
                &mut Others { pushed: &mut self.pushed, world: self.world.as_deref(), terrain: self.terrain.as_ref() },
                &mut self.changes,
                &mut sc.contact_state,
                &mut sc.contacts,
            );
            sc.apply_contacts();
            self.pushed.push_back(&sc.contacts);
            kins.push(kin);
        }
        // The parked cars they push, and what those push in turn.
        self.pushed.step(&mut self.layout, &mut self.changes, self.world.as_deref(), self.terrain.as_ref(), self.ticks, DT);

        // Cones (they also push back on the cars).
        let mut cone_forces: Vec<_> = live
            .iter()
            .map(|&i| {
                let mut f = std::mem::take(&mut self.cars[i].cone_forces);
                f.clear();
                f
            })
            .collect();
        let out = self
            .cones
            .iter_mut()
            .zip(&self.layout.cones)
            .zip(&self.cones_out)
            .filter(|(_, out)| **out);
        let hints = self.hint_cones.iter_mut().zip(&self.hint_spots).zip(&self.hint_out);
        let hints = hints.filter(|(_, out)| **out).map(|(c, _)| c);
        for (cone, &spot) in out.map(|(c, _)| c).chain(hints) {
            let (moving, awake) = (!cone.resting(), !cone.asleep);
            cone.step_among(DT, &kins, self.terrain.as_ref(), &mut cone_forces);
            if (moving && cone.resting()) || (awake && cone.asleep) {
                self.changes.put(Id::cone(spot), What::Rest(cone.rest()));
            }
        }
        for ((&i, f), c) in live.iter().zip(cone_forces).zip(controls) {
            let sc = &mut self.cars[i];
            sc.cone_forces = f;
            sc.step(c);
        }
        self.ticks += 1;

        for &i in &live {
            if self.cars[i].log.is_some() && self.ticks % 10 == 0 {
                let sample = self.sample(i, raw);
                if let Some(log) = self.cars[i].log.as_mut() {
                    log.push(sample);
                }
            }
            if let Some(f) = self.cars[i].car.fault() {
                self.on_fault(i, f.to_string());
            } else if !self.cars[i].car_is_finite() {
                // The physics refuses non-finite steps, so this should never happen; keep
                // the app alive and count it (the self-test fails on it).
                self.cars[i].nan_resets += 1;
                self.reset_to_start(i);
                self.on_fault(i, "non-finite state; car put back at the start".into());
            }
        }
        for (i, cone) in self.cones.iter_mut().enumerate() {
            if !cone.is_finite() {
                *cone = self.layout.cone_on_spot(i, self.terrain.as_ref());
            }
        }
        for (cone, c) in self.hint_cones.iter_mut().zip(&self.hint_spots) {
            if !cone.is_finite() {
                *cone = Cone::on_road(*c, self.terrain.height(c[0], c[1]));
            }
        }
    }

    /// One drive-log sample of car `i`'s current state (channel order:
    /// `drivelog::CHANNELS`).
    pub fn sample(&self, i: usize, raw: &RawInput) -> crate::drivelog::Sample {
        let sc = &self.cars[i];
        let t = sc.car.telemetry();
        let c = &sc.controls;
        let pose = sc.car.chassis_pose();
        let v = pose.rotation.inverse() * sc.car.velocity();
        let speed = (v.x * v.x + v.z * v.z).sqrt();
        let beta = if speed > 1.0 {
            let b = v.z.atan2(v.x.abs()).to_degrees();
            if v.x < 0.0 {
                (180.0 - b.abs()) * b.signum()
            } else {
                b
            }
        } else {
            0.0
        };
        let w = &t.wheels;
        let d = f64::to_degrees;
        let road = self.road_position(i);
        let vals: [f64; crate::drivelog::NCH] = [
            self.ticks as f64 * DT,
            t.speed * 3.6,
            t.gear as f64,
            t.rpm,
            c.throttle,
            c.brake,
            c.steer,
            c.handbrake,
            raw.throttle,
            raw.steer,
            t.lat_g,
            t.long_g,
            d(t.yaw_rate),
            beta,
            w[0].fz,
            w[1].fz,
            w[2].fz,
            w[3].fz,
            w[0].kappa,
            w[1].kappa,
            w[2].kappa,
            w[3].kappa,
            d(w[0].alpha),
            d(w[1].alpha),
            d(w[2].alpha),
            d(w[3].alpha),
            w[0].sliding,
            w[1].sliding,
            w[2].sliding,
            w[3].sliding,
            d(w[0].camber),
            d(w[1].camber),
            d(w[2].camber),
            d(w[3].camber),
            t.frame_twist_deg,
            t.lsd_torque,
            pose.translation.x,
            pose.translation.z,
            pose.translation.y,
            road.map_or(f64::NAN, |r| r.0 as f64),
            road.map_or(f64::NAN, |r| r.1),
            road.map_or(f64::NAN, |r| r.2),
            sc.stats.force,
        ];
        vals.map(|x| x as f32)
    }

    /// Where car `i`'s CG is on the road scene: (the road's number (`RoadPiece::number`), station s [m],
    /// lateral offset d from the centre line [m], positive to the right looking along s).
    /// None on the lot.
    pub fn road_position(&self, i: usize) -> Option<(u32, f64, f64)> {
        let p = self.cars[i].car.cg_position();
        let on = self.roads()?.street_at(p.x, p.z, AROUND, Which::Any)?;
        Some((on.whole().number(), on.s, on.d))
    }

    /// Physics time not yet stepped [s] (`advance`).
    pub fn accumulator(&self) -> f64 {
        self.accumulator
    }

    /// Advance by real elapsed time `dt` using the accumulator. Returns ticks run.
    pub fn advance(&mut self, dt: f64, raw: &RawInput) -> u32 {
        for c in &mut self.cars {
            c.stats.frame_peak = 0.0;
        }
        // The world scene: its tiles come and go round player 1's car; the simulation holds
        // while the ground round it is not read yet (time stops; nothing is lost).
        if let Some(w) = self.world.clone() {
            // (a place asked for whose ground is not read yet: the store reads round it, and
            // the car is put there once it is)
            let target = self.world_place.as_ref().map(|(_, goal, since)| (goal.clone(), since.elapsed().as_secs_f64()));
            // (the reach waited for: a road's, until the wait gives up on the bricks beyond
            // the place's own, one that could not be read)
            let mut reach = match &target {
                Some((goal, waited)) if *waited <= self.world_give_up => goal.reach(),
                _ => crate::world_store::HOLD_REACH,
            };
            let mut p = self.ground_place();
            w.pump(p, &mut self.layout);
            let mut ready = w.ready_within(p, reach);
            if let (true, Some((goal, waited))) = (ready, target) {
                let (at, _, _) = self.world_place.take().unwrap();
                let reset = std::mem::take(&mut self.reset_waits);
                if waited > self.world_give_up && goal.reach() > crate::world_store::HOLD_REACH {
                    bevy::log::warn!("world: {at}: the bricks within {:.0} m could not all be read in {:.0} s: the nearest road among those that were", goal.reach(), self.world_give_up);
                }
                match self.put(0, &at, goal) {
                    Ok(_) => {
                        bevy::log::info!("world: the ground at {at} is read: the car is there");
                        if reset {
                            self.count_reset_in_place(0);
                        }
                    }
                    Err(e) => {
                        // (the car stays where it was, or goes to the start of a region just
                        // opened; the restart key goes to the area's start)
                        bevy::log::warn!("world: {at}: {e}");
                        if self.cars[0].start_at.as_ref().is_some_and(|s| s.1 == at) {
                            self.cars[0].start_at = None;
                        }
                        self.off_the_left_region();
                        self.world_said = Some((e, bevy::platform::time::Instant::now()));
                    }
                }
                let q = self.cars[0].car.cg_position();
                (p, reach) = ([q.x, q.z], crate::world_store::HOLD_REACH);
                w.pump(p, &mut self.layout);
                ready = w.ready_near(p);
            }
            if ready != !self.world_hold {
                bevy::log::info!("world: {}", if ready { "the ground is there, driving on" } else { "holding: the ground round the car is not read yet" });
            }
            self.world_hold = !ready;
            self.world_note = if ready { None } else { w.hold_note(p, reach) };
            // (the lot's props, placed with its brick)
            self.sync_cones();
            self.stand_hint_cones();
            if !ready {
                self.accumulator = 0.0;
                return 0;
            }
        }
        self.accumulator += dt.min(MAX_CATCH_UP);
        let mut n = 0;
        while self.accumulator >= DT {
            self.tick(raw);
            self.accumulator -= DT;
            n += 1;
        }
        n
    }
}

/// Where `--at`'s words put a car.
#[derive(Clone, Debug)]
pub enum Goal {
    /// At a point: on the nearest road, the nearest that leads through, or on the spot.
    /// `yaw`: the way it is to face, if any was asked for.
    At { p: [f64; 2], yaw: Option<f64>, put: Where },
    /// One of the scene's start points.
    Start { p: [f64; 2], yaw: f64 },
    /// A place on a road's own level.
    Spot(Spot),
    /// On a route at a station, facing west (decreasing station); `near`: about where.
    Route { route: u32, s: f64, near: [f64; 2] },
}

impl Goal {
    fn point(&self) -> [f64; 2] {
        match self {
            Goal::At { p, .. } | Goal::Start { p, .. } => *p,
            Goal::Spot((p, _, _)) => *p,
            Goal::Route { near, .. } => *near,
        }
    }

    /// How far round it the bricks of the world scene must be read before the car is put
    /// there: on the spot, the car's own reach; else the reach a road is looked for in, so
    /// the nearest road is the same whatever was read first.
    fn reach(&self) -> f64 {
        match self {
            Goal::At { put: Where::Lane | Where::Through, .. } | Goal::Route { .. } => crate::globe_jump::ROAD_REACH,
            _ => crate::world_store::HOLD_REACH,
        }
    }
}

/// The scene's named places (the bricks' list also holds each start again as a jump point
/// of the globe's).
pub(crate) fn named_places(r: &dyn Roads) -> impl Iterator<Item = &m7_scene::format::Place> {
    r.places().iter().filter(|p| p.kind != "start")
}

#[cfg(test)]
mod tests {
    use super::*;
    use m7_physics::nalgebra::Point3;

    /// Two cars on the one input, one rolling at 12 m/s and one standing: each controller
    /// has its own state. The keys turn the wheel less in the fast car, and a car that is
    /// frozen, or put somewhere else, leaves the other's hands alone.
    #[test]
    fn every_car_has_its_own_hands() {
        let mut sim = Sim::new();
        let second = SimCar::new(sim.cars[0].kind, sim.terrain.clone(), Settings::fixture());
        sim.cars.push(second);
        let (p, yaw) = sim.layout.spawn;
        // (Beside the first, clear of it: cars do not touch each other.)
        sim.teleport(1, [p[0], p[1] + 6.0], yaw);
        // (In the car's axes: straight ahead.)
        sim.cars[0]
            .car
            .set_motion(Vector3::new(12.0, 0.0, 0.0), Vector3::zeros());
        let raw = RawInput {
            steer: 1.0,
            throttle: 1.0,
            ..Default::default()
        };
        let hands = |sim: &Sim, i: usize| {
            let h = sim.cars[i].controller.hands();
            (h.steer(), h.throttle())
        };
        for _ in 0..200 {
            sim.tick(&raw);
        }
        let (fast, slow) = (hands(&sim, 0), hands(&sim, 1));
        assert!(
            fast.0 > 0.0 && slow.0 > 1.5 * fast.0,
            "steering at 12 m/s {}, standing {}",
            fast.0,
            slow.0
        );
        // The second car frozen: its hands stay, the first's go on.
        sim.cars[1].fault = Some("test".to_string());
        for _ in 0..50 {
            sim.tick(&raw);
        }
        assert_eq!(hands(&sim, 1), slow);
        assert_ne!(hands(&sim, 0), fast);
        // The first put somewhere else: its hands start from rest, the second's stay.
        sim.reset_to_start(0);
        assert_eq!(hands(&sim, 0), (0.0, 0.0));
        assert_eq!(hands(&sim, 1), slow);
    }

    /// A knocked cone keeps to its own place: a yard cone is not thrown back to the lot's
    /// walls (the owner's "cones fly away!"). (The Scrub Loop has no cones.)
    #[test]
    fn knocked_cones_stay_in_their_place() {
        let sim = Sim::new();
        let kin = crate::contact::CarKin::of(&sim.cars[0].car); // the car in the lot, far from these cones
        for (what, i) in [("lot", 0), ("yard", sim.layout.lot_cones)] {
            let spot = sim.layout.cones[i];
            let mut c = sim.cones[i].clone();
            c.asleep = false;
            c.v.x = 1.0;
            c.v.z = 1.0;
            let mut f = Vec::new();
            for _ in 0..1000 {
                c.step(DT, &kin, sim.terrain.as_ref(), &mut f);
            }
            let d = (c.x.x - spot[0]).hypot(c.x.z - spot[1]);
            assert!(d < 2.0, "{what} cone {i} ended {d:.1} m from its spot");
        }
    }

    /// A yard or loop cone thrown hard at its own place's edge bounces off it and stays
    /// inside the place (`layout::place_bounds`), not in the neighbouring one.
    #[test]
    fn cones_thrown_at_their_place_edge_stay_inside() {
        let sim = Sim::new();
        // The car in the lot, far away; each cone just inside an edge, going towards it.
        let kin = crate::contact::CarKin::of(&sim.cars[0].car);
        for (what, at, v) in [
            ("yard east", [100.3, 150.0], [6.0, 0.0]),
            ("yard south", [0.0, 60.9], [0.0, -6.0]),
            ("loop west", [100.9, 0.0], [-6.0, 0.0]),
            ("loop north", [200.0, 149.7], [0.0, 6.0]),
        ] {
            let b = crate::layout::place_bounds(at);
            let mut c = Cone::on_spot(at, sim.terrain.as_ref());
            c.asleep = false;
            (c.v.x, c.v.z) = (v[0], v[1]);
            let mut f = Vec::new();
            for _ in 0..3000 {
                c.step(DT, &kin, sim.terrain.as_ref(), &mut f);
                assert!(
                    c.x.x >= b[0] && c.x.x <= b[1] && c.x.z >= b[2] && c.x.z <= b[3],
                    "{what} cone left its place: at ({:.2}, {:.2}), place {b:?}",
                    c.x.x,
                    c.x.z
                );
                assert_eq!(crate::layout::place_bounds([c.x.x, c.x.z]), b, "{what}");
            }
            assert!(c.is_finite());
        }
    }

    /// What one square hit does, for `cone_hit_square_figures`.
    struct ConeHit {
        /// The car's speed at the first contact [m/s].
        v_car: f64,
        /// The cone's peak horizontal speed after it [m/s].
        v_peak: f64,
        /// The peak height of the cone's lowest point above the ground [m].
        h_peak: f64,
        /// Its peak spin [rad/s].
        w_peak: f64,
        /// How far from its spot it came to rest [m].
        rest: f64,
        /// The most the car's vertical speed [m/s] and yaw rate [rad/s] differ from the same
        /// run without the cone, and the largest force the cone put on it [N].
        car_vy: f64,
        car_yaw: f64,
        car_force: f64,
        /// The cone's peak speed across the car's way (in the car's frame) [m/s].
        v_side: f64,
        /// The furthest the cone's base centre came behind the car's nose while within
        /// the car's width (in its frame) [m]: past its own base radius, it went into the
        /// outline.
        into: f64,
        /// Where it came to rest against the car stopped: ahead of the nose (`> 0`),
        /// beside or behind it (in its frame, x from the nose) [m]; and off its centre
        /// line [m].
        rest_ahead: f64,
        rest_side: f64,
        /// The most the cone sat inside the car's outline beyond what its wall can fold
        /// there [m] (`Cone::overlap_past_fold`).
        past_fold: f64,
    }

    /// The car (clutch in, coasting) hits the yard's first slalom cone square at
    /// `kmh`, then brakes hard 0.3 s after the first contact.
    fn cone_hit(kind: CarKind, kmh: f64) -> ConeHit {
        // The same run twice, with the cones and without: what the car does differently is
        // the cone's doing.
        let start = |cones: bool| {
            let mut sim = Sim::new();
            sim.set_car(0, kind);
            // (The yard's cones out, as with its run started: `course_run`.)
            sim.set_cones_out(sim.layout.lot_cones..sim.cones.len(), true);
            let spot = sim.layout.cones[sim.layout.lot_cones]; // the slalom's first
            if !cones {
                sim.cones.clear();
            }
            let south = crate::test_yard::yaw_of(0.0, 1.0);
            sim.teleport(0, [spot[0], spot[1] - 8.0], south);
            sim.cars[0]
                .car
                .set_motion(Vector3::new(kmh / 3.6, 0.0, 0.0), Vector3::zeros());
            (sim, spot)
        };
        let ((mut sim, spot), (mut twin, _)) = (start(true), start(false));
        let i = sim.layout.lot_cones;
        let mut h = ConeHit {
            v_car: 0.0,
            v_peak: 0.0,
            h_peak: 0.0,
            w_peak: 0.0,
            rest: 0.0,
            car_vy: 0.0,
            car_yaw: 0.0,
            car_force: 0.0,
            v_side: 0.0,
            into: f64::NEG_INFINITY,
            rest_ahead: 0.0,
            rest_side: 0.0,
            past_fold: 0.0,
        };
        // The car's frame: x forward from the nose (the outline's foremost face), z across.
        let shape = sim.cars[0].outline();
        let nose = shape.nose();
        let half_w = shape
            .pieces
            .iter()
            .map(|p| p.2.abs().max(p.3.abs()))
            .fold(0.0, f64::max);
        let in_car = |sim: &Sim, c: &Cone| {
            let inv = sim.cars[0].car.chassis_pose().inverse();
            let b = inv.transform_point(&Point3::from(c.base_position())).coords;
            let v = inv.rotation * c.v;
            (b.x - nose, b.z, v.z)
        };
        let mut hit_at = None;
        for k in 0..20_000 {
            let brake = matches!(hit_at, Some(t) if k > t + 300);
            let input = RawInput {
                clutch: 1.0,
                brake: if brake { 1.0 } else { 0.0 },
                ..Default::default()
            };
            sim.tick(&input);
            twin.tick(&input);
            let c = &sim.cones[i];
            if c.hit && hit_at.is_none() {
                hit_at = Some(k);
                h.v_car = sim.cars[0].car.velocity().norm();
            }
            let (v, vt) = (sim.cars[0].car.velocity(), twin.cars[0].car.velocity());
            let (w, wt) = (
                sim.cars[0].car.angular_velocity(),
                twin.cars[0].car.angular_velocity(),
            );
            h.car_vy = h.car_vy.max((v.y - vt.y).abs());
            h.car_yaw = h.car_yaw.max((w.y - wt.y).abs());
            let f: Vector3<f64> = sim.cars[0].cone_forces.iter().map(|x| x.0).sum();
            h.car_force = h.car_force.max(f.norm());
            if let (Some(t), true) = (hit_at, std::env::var("CONE_TRACE").is_ok()) {
                if k < t + 600 && (k - t) % 10 == 0 {
                    eprintln!(
                        "  t+{:3} ms touch {} v ({:5.2},{:5.2},{:5.2}) w {:5.1} y {:.2} low {:.2} car vy {:.2}",
                        k - t,
                        sim.cars[0].cone_forces.len(),
                        c.v.x,
                        c.v.y,
                        c.v.z,
                        c.w.norm(),
                        c.x.y,
                        c.min_height(),
                        sim.cars[0].car.velocity().y
                    );
                }
            }
            if hit_at.is_some() {
                let (ahead, side, v_side) = in_car(&sim, c);
                let kin = CarKin::with_shape(&sim.cars[0].car, shape);
                h.past_fold = h.past_fold.max(c.overlap_past_fold(&kin));
                h.v_side = h.v_side.max(v_side.abs());
                if side.abs() < half_w {
                    h.into = h.into.max(-ahead);
                }
                h.v_peak = h.v_peak.max(c.v.x.hypot(c.v.z));
                h.h_peak = h.h_peak.max(c.min_height());
                h.w_peak = h.w_peak.max(c.w.norm());
                if c.asleep {
                    break;
                }
            }
        }
        assert!(
            hit_at.is_some(),
            "the car never touched the cone at {kmh} km/h"
        );
        let c = &sim.cones[i];
        h.rest = (c.x.x - spot[0]).hypot(c.x.z - spot[1]);
        (h.rest_ahead, h.rest_side, _) = in_car(&sim, c);
        h
    }

    /// The roadster hits a cone square at 20, 40, 60, 90 and 120 km/h: prints how fast, how
    /// high and how far the cone goes, whether it went into the car's outline, and what it
    /// does to the car (`cargo test --release -p m7-app cone_hit_square_figures -- --ignored
    /// --nocapture`; `CONE_TRACE=1` traces each hit, `CONE_CARS=1` runs every car).
    #[test]
    #[ignore]
    fn cone_hit_square_figures() {
        let kinds: Vec<CarKind> = match std::env::var("CONE_CARS") {
            Ok(_) => CarKind::ALL.to_vec(),
            Err(_) => vec![CarKind::default()],
        };
        for kind in kinds {
            for kmh in [20.0, 40.0, 60.0, 90.0, 120.0] {
                let h = cone_hit(kind, kmh);
                eprintln!(
                    "{kind:?} {kmh} km/h: car {:.1} km/h at contact, cone peak {:.2} x car speed, \
                 sideways {:.2} x, peak height {:.2} m, spin {:.0} rad/s, base centre at most \
                 {:.2} m behind the nose within the width, rest {:.1} m from its spot, \
                 {:.1} m ahead of the stopped nose, {:.1} m off its line, at most {:.2} m inside \
                 the car past its fold; the car's vertical speed \
                 {:.3} m/s and yaw rate {:.3} rad/s off the run without it, cone force {:.0} N",
                    h.v_car * 3.6,
                    h.v_peak / h.v_car,
                    h.v_side / h.v_car,
                    h.h_peak,
                    h.w_peak,
                    h.into,
                    h.rest,
                    h.rest_ahead,
                    h.rest_side,
                    h.past_fold,
                    h.car_vy,
                    h.car_yaw,
                    h.car_force,
                );
            }
        }
    }

    /// A cone knocked off and come to rest is written, once; at a moment before it stands on
    /// its spot, and put back it stands there again.
    #[test]
    fn a_cones_rest_is_written_and_seen_at_its_time() {
        let mut sim = Sim::new();
        sim.reset_cones();
        assert_eq!(sim.changes.seq(), 0, "cones never moved write nothing");
        let stood = sim.cone_at(0, false, At::Now).unwrap();
        let p = sim.layout.cones[0];
        sim.cones[0].asleep = false;
        sim.cones[0].v = Vector3::new(1.5, 0.0, 0.0);
        sim.cones[0].w = Vector3::new(0.0, 0.0, -6.0);
        let mut ticks = 0;
        while !sim.cones[0].asleep && ticks < 20_000 {
            sim.tick(&RawInput::default());
            ticks += 1;
        }
        let lies = sim.cone_at(0, false, At::Now).unwrap();
        assert!(sim.cones[0].asleep && lies != stood);
        let id = Id::cone(p);
        assert_eq!(
            sim.changes.since(0).unwrap().filter(|i| *i == id).count(),
            1
        );
        assert_eq!(sim.cone_at(0, false, At::Tick(sim.ticks)), Some(lies));
        assert_eq!(sim.cone_at(0, false, At::Tick(sim.ticks / 4)), Some(stood));
        for _ in 0..100 {
            sim.tick(&RawInput::default());
        }
        sim.reset_cones();
        assert_eq!(sim.cone_at(0, false, At::Tick(sim.ticks)), Some(stood));
        assert_eq!(sim.cone_at(0, false, At::Tick(sim.ticks - 1)), Some(lies));
        assert_eq!(sim.cone_at(0, false, At::Now), Some(stood));
    }

    /// A cone lying still beside a stopped car, which keeps it awake, is written too.
    #[test]
    fn a_cone_still_beside_a_car_is_written() {
        let mut sim = Sim::new();
        let p = sim.layout.cones[0];
        sim.teleport(0, [p[0] + 1.8, p[1]], std::f64::consts::FRAC_PI_2);
        sim.cones[0].asleep = false;
        let raw = RawInput {
            brake: 1.0,
            ..Default::default()
        };
        for _ in 0..3000 {
            sim.tick(&raw);
        }
        assert!(
            !sim.cones[0].asleep && sim.cones[0].resting(),
            "the car keeps it awake"
        );
        assert!(sim.changes.get(Id::cone(p), At::Now).is_some());
    }

    /// So is one held between two cars nose to nose, which touch it at every tick.
    #[test]
    fn a_cone_held_by_cars_is_written() {
        let mut sim = Sim::new();
        // (Each nose 8 cm short of the spot: inside the cone's base.)
        let d = sim.cars[0].outline().nose() + 0.08;
        let p = sim.layout.cones[0];
        let second = SimCar::new(sim.cars[0].kind, sim.terrain.clone(), Settings::fixture());
        sim.cars.push(second);
        sim.teleport(0, [p[0] - d, p[1]], 0.0);
        sim.teleport(1, [p[0] + d, p[1]], std::f64::consts::PI);
        let raw = RawInput {
            brake: 1.0,
            ..Default::default()
        };
        let mut touching = 0;
        for _ in 0..4000 {
            sim.tick(&raw);
            let touched = sim.cars.iter().any(|c| !c.cone_forces.is_empty());
            touching = if touched { touching + 1 } else { 0 };
        }
        assert!(touching > 1000 && !sim.cones[0].asleep, "the cars hold it");
        assert!(sim.changes.get(Id::cone(p), At::Now).is_some());
    }

    /// Bends, marks and cones over the resets: R, back to the start, a jump, another car and
    /// the cones put back (as a run does) leave the bends and the marks; a scene chosen, or
    /// read again, clears all.
    #[test]
    fn what_each_reset_leaves() {
        use bevy::math::DVec3;
        let mut sim = Sim::new();
        let rail = crate::changes::RailId::of(&crate::layout::Obstacle {
            shape: crate::layout::Shape::Segment {
                a: [0.0; 2],
                b: [1.0, 0.0],
                r: 0.1,
                y: [0.4, 0.8],
            },
            kind: crate::layout::ObstacleKind::Rail,
        });
        sim.changes.put(Id::Node(rail.unwrap(), 0), What::Bend(0.3));
        let mark = crate::effects::Mark {
            a: DVec3::ZERO,
            b: DVec3::X,
            half: 0.1,
            colour: [0.0; 4],
            lines: 1,
            print: false,
        };
        sim.changes.lay(mark, 100);
        let kept = |sim: &Sim| {
            (
                sim.changes.bends().count(),
                sim.changes.marks(At::Now).count(),
            )
        };
        let (p, yaw) = sim.layout.spawn;
        let resets: [(&str, fn(&mut Sim, [f64; 2], f64)); 6] = [
            ("R", |s, _, _| s.reset_in_place(0)),
            ("back to the start", |s, _, _| s.reset_to_start(0)),
            ("a jump", |s, p, yaw| s.teleport(0, p, yaw)),
            ("another car", |s, _, _| s.set_car(0, CarKind::Piera)),
            ("another car where it stands", |s, _, _| {
                s.change_car_in_place(0, CarKind::Scheggia)
            }),
            ("the cones", |s, _, _| s.reset_cones()),
        ];
        let spot = sim.layout.cones[0];
        for (name, reset) in resets {
            reset(&mut sim, p, yaw);
            sim.tick(&RawInput::default());
            assert_eq!(kept(&sim), (1, 1), "{name}");
        }
        // The hint cones and the lot's are written the same way when put back.
        let lies = What::Rest(Rest {
            base: [1.0; 3],
            q: [0.0, 0.0, 0.0, 1.0],
        });
        sim.changes.put(Id::cone(spot), lies);
        sim.changes.put(Id::cone([5.0, 5.0]), lies);
        sim.reset_cones();
        sim.put_out_hint_cones(&[[5.0, 5.0]]);
        assert_eq!(
            sim.changes.get(Id::cone(spot), At::Now),
            Some(&What::Rest(sim.cones[0].rest()))
        );
        assert_eq!(
            sim.changes.get(Id::cone([5.0, 5.0]), At::Now),
            Some(&What::Rest(sim.hint_cones[0].rest()))
        );
        sim.set_scene(crate::scene::SceneId::Lot).unwrap();
        assert_eq!(kept(&sim), (0, 0), "a scene chosen");
    }

    /// A square hit does not throw the cone up (the owner's "cones fly away!"). At 40 km/h the cone's lowest point stays
    /// under 0.2 m: to rise that far it would need sqrt(2 g h) = 2.0 m/s upwards, 18 % of
    /// the car's speed, where the bumper's push on the flank has no upward part (the flank
    /// normal presses the cone down by sin 18.8 deg = 0.32 of the push, friction up the
    /// flank, 0.28, almost cancels it: `cones` module doc) and a cone tipping over about its
    /// rim raises no point of it; 0.2 m is also about the front lower edges' height
    /// (`contact::CarShape`), so a cone under it has not flown over the bumper.
    #[test]
    fn a_square_hit_does_not_lift_the_cone() {
        for kind in [CarKind::Scheggia, CarKind::Piera] {
            let h = cone_hit(kind, 40.0);
            assert!(
                h.h_peak < 0.2,
                "{kind:?} at 40 km/h: the cone up {:.2} m",
                h.h_peak
            );
        }
    }

    /// The cost of one awake cone's step beside the car, touching it and not (`cargo test
    /// --release -p m7-app cone_step_cost -- --ignored --nocapture`).
    #[test]
    #[ignore]
    fn cone_step_cost() {
        let sim = Sim::new();
        let kin = crate::contact::CarKin::of(&sim.cars[0].car);
        let p = sim.cars[0].car.chassis_pose().translation.vector;
        let ahead = kin.to_world(kin.shape.nose() + 0.13, 0.0, 0.0);
        for (what, at) in [
            ("touching", [ahead.x, ahead.z]),
            ("beside, apart", [p.x + 2.0, p.z + 1.6]),
        ] {
            let c0 = Cone::on_spot(at, sim.terrain.as_ref());
            let mut f = Vec::new();
            let n = 200_000;
            let t = std::time::Instant::now();
            for _ in 0..n / 100 {
                let mut c = c0.clone();
                c.asleep = false;
                for _ in 0..100 {
                    f.clear();
                    c.step(DT, &kin, sim.terrain.as_ref(), &mut f);
                }
                std::hint::black_box(&c);
            }
            let ns = t.elapsed().as_secs_f64() / n as f64 * 1e9;
            eprintln!("cone step, {what}: {ns:.0} ns");
        }
    }

    /// A made-up country's bricks opened (`world_folders`), the car put down at its first village.
    /// The guard is held for as long as the test drives there: a region open twice is one world, and what
    /// stands about goes to the simulation that asks first.
    #[must_use]
    fn to_the_country(sim: &mut Sim) -> std::sync::MutexGuard<'static, ()> {
        static ONE: std::sync::Mutex<()> = std::sync::Mutex::new(());
        let one = ONE.lock().unwrap_or_else(|e| e.into_inner());
        let root = crate::world_folders::country();
        let region = area_named(root, crate::world_folders::VILLAGES[0]).expect("the region with the village");
        sim.set_world_at(root, &region).unwrap();
        crate::lot_brick::settle(sim);
        one
    }

    /// The lot, a world of bricks, the lot again. A folder that is not there is refused, and
    /// leaves the lot as it was.
    #[test]
    fn scene_switch_round_trip() {
        let mut sim = Sim::new();
        let cones = sim.cones.len();
        assert!(cones > 0);
        assert!(sim.set_world_at(std::path::Path::new("/no/such/folder"), "nowhere").is_err());
        assert_eq!((sim.scene, sim.cones.len()), (SceneId::Lot, cones));
        let _one = to_the_country(&mut sim);
        assert_eq!(sim.scene, SceneId::World);
        assert!(sim.cones.is_empty(), "no cones on the road");
        assert!(!sim.layout.obstacles.is_empty(), "guard rails and barriers");
        // Drive off from the start: 3 s of throttle, the car stays finite and on the asphalt.
        let raw = RawInput {
            throttle: 0.6,
            ..Default::default()
        };
        for _ in 0..3000 {
            sim.tick(&raw);
        }
        assert!(sim.cars[0].car_is_finite());
        assert_eq!(sim.cars[0].nan_resets, 0);
        let p = sim.cars[0].car.cg_position();
        let on = sim.roads().unwrap().street_at(p.x, p.z, 20.0, m7_scene::roads::Which::Any).expect("a road under the car");
        assert!(on.d.abs() < on.at.hw[usize::from(on.d > 0.0)], "{} m off the middle", on.d);
        assert!(sim.cars[0].car.telemetry().speed > 5.0);
        // Reset in place puts it back in a lane.
        sim.reset_in_place(0);
        assert!(sim.cars[0].car_is_finite());
        sim.set_scene(SceneId::Lot).unwrap();
        assert_eq!(sim.cones.len(), cones);
        assert_eq!(sim.layout.spawn, Layout::parking_lot().spawn);
    }

    /// The player's car change keeps the car where it stands, facing the same way, and
    /// puts it down clear of the ground: every wheel centre over the ground under it, no
    /// body contact point under it, and it settles without a jump. Checked in the lot, at
    /// every named start point outside it (the training area, the Scrub Loop, the Test
    /// Yard) and 6 m on into the piece there (on its slope, ramp, ruts or steps), with
    /// and without a chosen start (`--at`), for every car in turn; back to the start still goes to
    /// the start.
    #[test]
    fn a_car_change_keeps_the_car_in_place() {
        let mut spots: Vec<(String, [f64; 2], f64)> = vec![("lot".into(), [10.0, -20.0], 0.7)];
        let lot = Sim::new();
        for (n, p, yaw) in &lot.layout.starts {
            spots.push((n.clone(), *p, *yaw));
            let on = [p[0] + 6.0 * yaw.cos(), p[1] - 6.0 * yaw.sin()];
            spots.push((format!("{n} +6 m"), on, *yaw));
        }
        // (Held on the brake: a car put down on a slope stays there.)
        let hold = RawInput {
            brake: 1.0,
            direct_pedals: true,
            ..Default::default()
        };
        // (With and without the chosen start in their own threads: the runs are independent.)
        crate::par::par_map(&[None, Some("-60,12,90")], |&chosen| {
            let mut sim = Sim::new();
            if let Some(at) = chosen {
                sim.set_start(0, at).unwrap();
            }
            let start = pose(&sim);
            for (name, p, yaw) in &spots {
                sim.teleport(0, *p, *yaw);
                for _ in 0..100 {
                    sim.tick(&hold);
                }
                let was = pose(&sim);
                let kind = sim.cars[0].kind.next();
                sim.change_car_in_place(0, kind);
                assert_eq!(sim.cars[0].kind, kind);
                let now = pose(&sim);
                assert!(
                    (now.0 - was.0).hypot(now.1 - was.1) < 1e-9
                        && (now.2 - was.2).sin().abs() < 1e-3,
                    "{name}, {kind:?}: {now:?} vs {was:?}"
                );
                assert_clear(&sim, &format!("{name}, {kind:?}"));
                for _ in 0..200 {
                    sim.tick(&hold);
                }
                assert!(sim.cars[0].car_is_finite(), "{name}, {kind:?}");
                assert!(
                    sim.cars[0].fault.is_none(),
                    "{name}, {kind:?}: {:?}",
                    sim.cars[0].fault
                );
                assert!(
                    sim.cars[0].car.telemetry().speed < 4.0,
                    "{name}, {kind:?}: {} m/s after 2 s",
                    sim.cars[0].car.telemetry().speed
                );
            }
            // Back to the start: the start (the chosen one when there is one).
            sim.reset_to_start(0);
            assert!(near(pose(&sim), start), "{chosen:?}: {:?}", pose(&sim));
        });
    }

    /// Every wheel centre over the ground under it, and no body contact point under it.
    fn assert_clear(sim: &Sim, what: &str) {
        let t = &sim.terrain;
        for i in 0..4 {
            let w = sim.cars[0].car.wheel_pose(i).translation.vector;
            let g = t.height_near(w.x, w.z, w.y);
            assert!(
                w.y > g + 0.1,
                "{what}: wheel {i} centre {:.3} over ground {g:.3}",
                w.y
            );
        }
        // (The physics' own check, `reset_lift`, asks nothing more of a car just put down.)
        let pose = sim.cars[0].car.chassis_pose();
        let p = sim.cars[0].car.params();
        let f = &p.body.frame;
        for (n, dy) in &p.body.contact.points {
            for right in [false, true] {
                let name = format!("{n}_{}", if right { "r" } else { "l" });
                let Some(i) = f.try_index(&name) else {
                    continue;
                };
                let q = pose * Point3::from(f.nodes[i] + Vector3::new(0.0, *dy, 0.0));
                let g = t.height_near(q.x, q.z, q.y);
                assert!(
                    q.y >= g - 1e-6,
                    "{what}: {name} at {:.3} under ground {g:.3}",
                    q.y
                );
            }
        }
    }

    /// In a world: a car change keeps the car where it is, off the lane too, on the level it
    /// was on (the road's, a bridge's over its valley, a tunnel's under its hill); back to the
    /// start goes to the start.
    #[test]
    fn a_car_change_in_place_in_a_world() {
        let mut sim = Sim::new();
        let _one = to_the_country(&mut sim);
        let hold = RawInput {
            brake: 1.0,
            direct_pedals: true,
            ..Default::default()
        };
        for chosen in [None, Some(crate::world_folders::VILLAGES[1])] {
            if let Some(at) = chosen {
                sim.set_start(0, at).unwrap();
                crate::lot_brick::settle(&mut sim);
            }
            let start = {
                sim.reset_to_start(0);
                crate::lot_brick::settle(&mut sim);
                pose(&sim)
            };
            let m = crate::made::middle(crate::made::cell());
            for (station, x, up) in [("the road", -700.0, 30.0), ("the bridge", -240.0, 30.0), ("the tunnel", 340.0, 30.0)] {
                // (twice: the first may have to wait for its ground, and then asks for no level)
                for _ in 0..2 {
                    sim.teleport_level(0, [m[0] + x, m[1] + 1.75], 0.0, up);
                    crate::lot_brick::settle(&mut sim);
                }
                // Off the lane by a metre, turned a little: kept as it is, not snapped.
                let (x, z, yaw) = pose(&sim);
                let y = sim.cars[0].car.chassis_pose().translation.y;
                assert!((up..up + 1.5).contains(&y), "{station}: {y} m up");
                sim.teleport_level(0, [x + 1.0 * yaw.sin(), z + 1.0 * yaw.cos()], yaw + 0.2, y);
                for _ in 0..100 {
                    sim.tick(&hold);
                }
                let was = pose(&sim);
                let y = sim.cars[0].car.chassis_pose().translation.y;
                let kind = sim.cars[0].kind.next();
                sim.change_car_in_place(0, kind);
                let now = pose(&sim);
                assert!(
                    (now.0 - was.0).hypot(now.1 - was.1) < 1e-9
                        && (now.2 - was.2).sin().abs() < 1e-3,
                    "{station}, {kind:?}: {now:?} vs {was:?}"
                );
                // On the level it was on: the same ground under its centre, not dropped in
                // from high up, and not set down lower than the car stood by more than 5 cm.
                let y1 = sim.cars[0].car.chassis_pose().translation.y;
                let level = |y: f64| sim.terrain.height_near(was.0, was.1, y);
                assert_eq!(level(y1), level(y), "{station}, {kind:?}: another level");
                assert!(
                    (-0.05..0.5).contains(&(y1 - y)),
                    "{station}, {kind:?}: {} m up",
                    y1 - y
                );
                assert_clear(&sim, &format!("{station}, {kind:?}"));
                for _ in 0..200 {
                    sim.tick(&hold);
                }
                assert!(
                    sim.cars[0].car_is_finite() && sim.cars[0].fault.is_none(),
                    "{station}, {kind:?}"
                );
            }
            sim.reset_to_start(0);
            crate::lot_brick::settle(&mut sim);
            assert!(near(pose(&sim), start), "{chosen:?}");
        }
    }

    /// Where the car is (x, z) and which way it faces [rad].
    fn pose(sim: &Sim) -> (f64, f64, f64) {
        let p = sim.cars[0].car.chassis_pose();
        let f = p.rotation * Vector3::x();
        (p.translation.x, p.translation.z, (-f.z).atan2(f.x))
    }

    fn near(a: (f64, f64, f64), b: (f64, f64, f64)) -> bool {
        (a.0 - b.0).hypot(a.1 - b.1) < 0.3
            && (a.2 - b.2).sin().abs() < 0.02
            && (a.2 - b.2).cos() > 0.0
    }

    /// `--at` is this run's start: `set_car` (a run's car built at the start), the restart
    /// key and a return to its scene bring the car back there, not to the scene's own
    /// start; another scene has its own. (The player's car change keeps the car where it
    /// is: `a_car_change_keeps_the_car_in_place`.)
    #[test]
    fn the_chosen_start_survives_a_car_change() {
        let mut sim = Sim::new();
        let spawn = pose(&sim);
        sim.set_start(0, "-60,12,90").unwrap();
        let chosen = pose(&sim);
        assert!(
            near(chosen, (-60.0, 12.0, 90f64.to_radians())),
            "{chosen:?}"
        );
        assert!(!near(chosen, spawn));
        // Driven away, then every car in turn: each starts at the chosen start.
        for kind in CarKind::ALL.into_iter().skip(1).chain([CarKind::Scheggia]) {
            sim.teleport(0, [10.0, -20.0], 0.0);
            sim.set_car(0, kind);
            assert_eq!(sim.cars[0].kind, kind);
            assert!(near(pose(&sim), chosen), "{kind:?} at {:?}", pose(&sim));
        }
        // The restart key: the chosen start too.
        sim.teleport(0, [10.0, -20.0], 0.0);
        sim.reset_to_start(0);
        assert!(near(pose(&sim), chosen));
        // A start chosen in another scene does not apply here: the lot's own start.
        sim.cars[0].start_at = Some((SceneId::World, "-60,12,90".into()));
        sim.set_car(0, CarKind::Piera);
        assert!(near(pose(&sim), spawn), "{:?}", pose(&sim));
    }

    /// A named start point of the scene (`Layout::starts`) is kept the same way; an
    /// unknown name is an error that names what the scene has, and changes nothing.
    #[test]
    fn named_start_points_and_unknown_names() {
        let mut sim = Sim::new();
        let e = sim.set_start(0, "nowhere").unwrap_err();
        assert!(
            e.contains("no start point 'nowhere' in the parking lot"),
            "{e}"
        );
        assert!(e.contains("X,Z[,YAW_DEG]"), "{e}");
        assert!(sim.cars[0].start_at.is_none());
        // The lot's own names are the training area's start points.
        assert!(e.contains("offroad"), "{e}");
        assert_eq!(sim.set_start(0, "twister").unwrap(), "twister");
        // A list of one, to check the error names exactly what the scene knows.
        sim.layout.starts.clear();
        sim.layout
            .starts
            .push(("North Corner".into(), [40.0, 30.0], 1.0));
        let e = sim.set_start(0, "south").unwrap_err();
        assert!(e.contains("known: North Corner"), "{e}");
        assert_eq!(sim.set_start(0, "north-corner").unwrap(), "North Corner");
        let chosen = pose(&sim);
        assert!(near(chosen, (40.0, 30.0, 1.0)), "{chosen:?}");
        sim.set_car(0, CarKind::Camoscio);
        assert!(near(pose(&sim), chosen));
    }

    /// In a world: a place's start is kept across a car change and a trip to the lot and back.
    #[test]
    fn the_chosen_start_in_a_world() {
        let mut sim = Sim::new();
        let _one = to_the_country(&mut sim);
        let place = crate::world_folders::VILLAGES[1].to_string();
        let mut names = sim.start_names();
        names.sort();
        assert_eq!(names, crate::world_folders::VILLAGES);
        sim.set_start(0, &place).unwrap();
        crate::lot_brick::settle(&mut sim);
        let chosen = pose(&sim);
        sim.set_car(0, CarKind::Peperina);
        crate::lot_brick::settle(&mut sim);
        assert!(near(pose(&sim), chosen), "{:?} vs {chosen:?}", pose(&sim));
        sim.set_scene(SceneId::Lot).unwrap();
        assert!(near(pose(&sim), (-80.0, 0.0, 0.0)), "the lot's own start");
        // (into the bricks again as the game goes back to them, not by a jump to a place)
        let root = crate::world_folders::country();
        let region = area_named(root, &place).unwrap();
        sim.enter_scene(SceneId::World, Some((root, &region))).unwrap();
        crate::lot_brick::settle(&mut sim);
        assert!(near(pose(&sim), chosen), "back on the road: the chosen start");
        let e = sim.place(0, "atlantis").unwrap_err();
        assert!(e.contains(&place), "{e}");
    }
}

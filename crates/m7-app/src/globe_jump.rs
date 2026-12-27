//! The globe's jump: the car put at a place of the world scene chosen on the globe
//! (docs/superpowers/specs/2026-12-19-world-globe-design.md, 7).
//!
//! A jump has two halves, because the ground at the place need not be in memory when it is
//! asked for (from the globe it is: `globe_ahead` has read it):
//!
//! 1. [`start`]: the world scene becomes the scene (if it is not), the place's latitude
//!    and longitude become metres in the world's frame, and the car is put there. The
//!    globe stays open, so the game holds still.
//! 2. [`land`], every frame until it is done: the world's store is asked for the tiles
//!    round the place, and once every tile within [`ROAD_REACH`] is in memory the car goes
//!    onto the nearest road in them, in its right-hand lane, facing the longer part of the
//!    road ([`landing`]); that becomes this run's start in the scene (the restart key comes
//!    back to it). With no road in reach the car stays at the place itself, on the
//!    ground. The globe then comes down to the car in one camera move and closes
//!    (`globe_shot`).
//!
//! A jump to a challenge on the earth (its ring on the globe clicked) lands the car
//! exactly in its start box instead, facing the run's way (the list's compass bearing,
//! `challenge_list::Entry::start`, turned into the world frame's yaw), stopped: the
//! run waits for the start key there, as after a Go (`course_run`).
//!
//! G in a scene of bricks goes from place to place ([`next_stop`], [`go_to`]): the car's start becomes
//! the next listed place, and the simulation waits for its ground (`Sim::place`).
//!
//! The lane is found in the tiles in memory: each tile's surface knows the road pieces in
//! its cell and 128 m round it (`m7_scene::world::MARGIN`).

use crate::scene::SceneId;
use bevy::platform::time::Instant;
use bevy::prelude::*;
use m7_scene::places::Place;
use m7_scene::s2cell;
use m7_scene::roads::{Roads, Which};

/// The car goes onto the nearest road no farther than this from the place [m]: the tiles
/// within it are read before the road is chosen. Inside the store's own reach round the
/// car (`world_store::TILE_WANT`, 2 km), so it reads them all.
pub const ROAD_REACH: f64 = 1500.0;
/// A jump whose ground is not there after this long is given up [s] (of a download the
/// tiles round the place are some megabytes to fetch).
pub const GIVE_UP: f64 = 90.0;

/// Farther than this from the place, the car has been driven off [m] (a choice: about a
/// car's length).
const DRIVEN_OFF: f64 = 5.0;

/// A jump under way: where to (the world frame's metres), and since when [s, real time].
#[derive(Resource, Default)]
pub struct Jump {
    pending: Option<([f64; 2], f64)>,
    /// The scene it was asked in (`Sim::scene_gen`).
    scene: u32,
    /// The jump goes to a challenge's start box: the compass bearing [deg] the car faces
    /// there, put down on the place itself, not on the nearest road.
    heading: Option<f64>,
    /// Where the car of the last jump was put (latitude, longitude [deg]), until the
    /// jump's shot has come down to it (`globe::shot`).
    pub landed: Option<[f64; 2]>,
    /// When the last jump was asked for [s, real time].
    pub asked: f64,
}

impl Jump {
    pub fn pending(&self) -> bool {
        self.pending.is_some()
    }
}

/// A place for the car, and how far it is from the place asked for.
pub type Landing = ([f64; 2], f64, f64, f64);

/// `--at`'s words for a position and heading, exactly there.
fn at_words(p: [f64; 2], yaw: f64) -> String {
    format!("{:.3},{:.3},{:.3},free", p[0], p[1], yaw.to_degrees())
}

/// `--at`'s words for a listed place, in the metres of the area that holds it: exactly there
/// with its heading, else on the nearest road that leads through (`start_road`).
pub fn place_words(w: &crate::world_store::World, p: &Place) -> String {
    let frame = w.area_of(p.brick).map_or(w.frame, |a| a.frame);
    let to_local = |la: f64, lo: f64| frame.local_of(s2cell::xyz_of_latlon(la, lo));
    let q = to_local(p.at[0], p.at[1]);
    match p.heading_deg {
        Some(deg) => at_words(q, crate::challenge_file::bearing_yaw(&to_local, p.at[0], p.at[1], deg)),
        None => format!("{:.3},{:.3},through", q[0], q[1]),
    }
}

/// Where G went last (`Sim::went`): the words of the place and those of the car's start
/// before it.
pub type Went = (String, Option<String>);

/// A place G goes to: the words of the car's start there, its area and its name.
#[derive(Clone, Debug, PartialEq)]
pub struct Stop {
    words: String,
    pub area: String,
    pub name: String,
}

/// A place G goes to in another area of the folder: opening it holds the frame for up to some
/// seconds, so the screen says where to first ([`Going::ask`]) and [`arrive`] goes there
/// once that has been drawn.
#[derive(Resource, Default)]
pub struct Going(Option<OnTheWay>);

/// Where to, the updates left before the area is opened, and the scene G was pressed in
/// (`Sim::scene_gen`): changed in between, the newer choice stands.
struct OnTheWay {
    stop: Stop,
    wait: u8,
    scene: u32,
}

/// The area is opened this many updates after G: the words are drawn in G's own, and that
/// frame and the next are through the renderer (a frame behind the simulation) by then.
const SHOWN_AFTER: u8 = 3;

impl Going {
    /// Goes to `stop` in a moment; what the screen says until then.
    pub fn ask(&mut self, sim: &crate::sim::Sim, stop: Stop) -> String {
        let words = going_words(&stop);
        self.0 = Some(OnTheWay { stop, wait: SHOWN_AFTER, scene: sim.scene_gen });
        words
    }

    pub fn pending(&self) -> bool {
        self.0.is_some()
    }
}

fn going_words(stop: &Stop) -> String {
    crate::hud::ascii(&format!("{}: loading the ground...", stop.name))
}

/// The second half of G's way to another area: the area opened, the car at the place, and
/// the place's name on the screen instead of the words before it (or why it is not there).
/// A timed run started in between keeps the scene, as ever.
pub fn arrive(
    mut going: ResMut<Going>,
    mut sim: ResMut<crate::SimRes>,
    runs: Res<crate::course_run::Runs>,
    mut ui: ResMut<crate::control::ControlUi>,
    time: Res<Time>,
) {
    let Some(OnTheWay { stop, wait, scene }) = going.0.take() else {
        return;
    };
    let before = going_words(&stop);
    if sim.0.scene_gen != scene {
        ui.toasts.retain(|t| t.0 != before);
        return;
    }
    if wait > 0 {
        going.0 = Some(OnTheWay { stop, wait: wait - 1, scene });
        return;
    }
    let t0 = Instant::now();
    let put = match crate::course_run::scene_held(&runs) {
        Some(why) => Err(crate::course_run::held_text(&runs, why)),
        None => go_to(&mut sim.0, &stop),
    };
    match &put {
        Ok(_) => info!("G: {} in {}, opened in {:.2} s", stop.name, stop.area, t0.elapsed().as_secs_f64()),
        Err(e) => warn!("G: {} in {}: {e}", stop.name, stop.area),
    }
    ui.toasts.retain(|t| t.0 != before);
    let (text, seconds) = match put {
        Ok(name) => (crate::hud::ascii(&name), 3.0),
        Err(e) => (e, 6.0),
    };
    ui.toast(text, time.elapsed_secs_f64() + seconds);
}

/// G in a scene of bricks: the next place G stops at (`scene::stops`). Next after the one G went to last, also when the car could not be
/// put there, unless the car has been given another start since: then after the one
/// nearest the car. None: no scene of bricks, or one with no such place (G then goes to
/// the next scene).
pub fn next_stop(sim: &crate::sim::Sim) -> Option<Stop> {
    let w = sim.world.clone()?;
    // (the car's start there, its area, its name)
    let stop = |p: &Place| Some((place_words(&w, p), w.area_of(p.brick)?.name.clone(), p.name.clone()));
    let mut stops: Vec<(String, String, String)> = crate::scene::stops(&w)?.iter().filter_map(stop).collect();
    // (two places with one start are one stop)
    let mut seen = std::collections::HashSet::new();
    stops.retain(|s| seen.insert((s.0.clone(), s.1.clone())));
    let start = sim.cars[0].start_at.as_ref().filter(|s| s.0 == SceneId::World).map(|s| s.1.clone());
    let went = sim.went.as_ref().filter(|(to, before)| start.is_none() || start.as_ref() == Some(to) || start == *before);
    let last = went.map(|g| g.0.clone()).or(start);
    let car = sim.ground_place();
    // (in the car's own area: another's metres are its own)
    let far = |s: &(String, String, String)| crate::cli::at_coords(&s.0).filter(|_| s.1 == w.area).and_then(Result::ok).map_or(f64::INFINITY, |(x, z, ..)| (x - car[0]).hypot(z - car[1]));
    let near = || (0..stops.len()).filter(|&k| far(&stops[k]).is_finite()).min_by(|&a, &b| far(&stops[a]).total_cmp(&far(&stops[b])));
    let here = stops.iter().position(|s| Some(&s.0) == last.as_ref()).or_else(near);
    if stops.is_empty() {
        return None;
    }
    let (words, area, name) = stops.swap_remove(here.map_or(0, |k| (k + 1) % stops.len()));
    Some(Stop { words, area, name })
}

/// The car at `stop`, which becomes its start; a place in another area of the folder (its
/// bricks in a frame of their own) opens that one first. Returns the place's name.
pub fn go_to(sim: &mut crate::sim::Sim, stop: &Stop) -> Result<String, String> {
    let start = sim.cars[0].start_at.as_ref().filter(|s| s.0 == SceneId::World).map(|s| s.1.clone());
    let here = sim.world.as_ref().is_some_and(|w| w.area == stop.area);
    let there = if here { Ok(()) } else { sim.set_world_area(&stop.area) };
    let put = there.and_then(|_| sim.set_start(0, &stop.words));
    sim.went = Some((stop.words.clone(), start));
    put.map(|_| stop.name.clone())
}

/// G at once, also to another area (the tests').
#[cfg(test)]
pub fn next_place(sim: &mut crate::sim::Sim) -> Option<Result<String, String>> {
    let stop = next_stop(sim)?;
    Some(go_to(sim, &stop))
}

/// The first half: the world scene of the bricks at `root` (the source the globe shows), the
/// car at the place (latitude, longitude [deg]).
/// Returns the place in the world frame's metres, or why not (nothing has changed then,
/// except that the world scene may have become the scene).
pub fn start(sim: &mut crate::sim::Sim, root: &std::path::Path, latlon: [f64; 2]) -> Result<[f64; 2], String> {
    // The area the place is in, found from the folder's directories alone; only that area
    // is opened (as the scene, on its own frame), not first another one.
    let open = sim.world.as_ref().filter(|w| sim.scene == SceneId::World && w.root == root);
    let areas = match open {
        Some(w) => w.areas.clone(),
        None => crate::world_store::areas_of(root)?,
    };
    let (area, _) = area_of_place(&areas, latlon)?;
    if open.is_none_or(|w| w.area != area) {
        info!("globe: the place is in {area} of {}: its frame and ground", root.display());
        sim.set_world_at(root, &area)?;
        info!("scene: {} ({area})", SceneId::World.label());
    }
    let w = sim.world.clone().ok_or("the world scene is not open")?;
    let Some(p) = w.areas.iter().find(|a| a.name == w.area).and_then(|a| a.holds(s2cell::xyz_of_latlon(latlon[0], latlon[1]))) else {
        return Err(format!("that place is not in this area's ground ({})", w.area));
    };
    sim.set_start(0, &at_words(p, 0.0))?;
    Ok(p)
}

/// The area a place is in: of the world's areas with a brick there
/// (`world_store::AreaFrame::holds`) the one whose frame's point is nearest, with the place
/// in that frame's metres.
pub fn area_for(
    areas: &[crate::world_store::AreaFrame],
    latlon: [f64; 2],
) -> Option<(String, [f64; 2])> {
    let xyz = s2cell::xyz_of_latlon(latlon[0], latlon[1]);
    areas
        .iter()
        .filter_map(|a| a.holds(xyz).map(|p| (a.name.clone(), p)))
        .min_by(|a, b| a.1[0].hypot(a.1[1]).total_cmp(&b.1[0].hypot(b.1[1])))
}

/// `area_for`, or that the place is in none.
pub fn area_of_place(areas: &[crate::world_store::AreaFrame], latlon: [f64; 2]) -> Result<(String, [f64; 2]), String> {
    area_for(areas, latlon).ok_or_else(|| "that place is in no area of the world: no ground of the world there".into())
}

/// The yaw in the world's frame of a car at `p` that faces the compass bearing `deg`.
fn box_yaw(w: &crate::world_store::World, p: [f64; 2], deg: f64) -> f64 {
    let [lat, lon] = s2cell::latlon_of_xyz(w.frame.xyz(p[0], p[1]));
    let to_local = |la: f64, lo: f64| w.frame.local_of(s2cell::xyz_of_latlon(la, lo));
    crate::challenge_file::bearing_yaw(&to_local, lat, lon, deg)
}

/// Ask for a jump: [`start`], and the second half left for [`land`].
/// `heading`: a challenge's start box at the place, the car to face this compass bearing
/// [deg] exactly there (else the nearest road).
pub fn ask(
    sim: &mut crate::sim::Sim,
    jump: &mut Jump,
    root: &std::path::Path,
    latlon: [f64; 2],
    heading: Option<f64>,
    now: f64,
) -> Result<(), String> {
    let p = start(sim, root, latlon)?;
    // (facing the run's way from the first: a run may be started before `land` has come)
    if let (Some(deg), Some(w)) = (heading, sim.world.clone()) {
        sim.put_in_box(0, p, box_yaw(&w, p, deg))?;
    }
    jump.pending = Some((p, now));
    jump.scene = sim.scene_gen;
    jump.heading = heading;
    jump.landed = None;
    jump.asked = now;
    info!(
        "globe: jump to N {:.5} E {:.5}, the world frame's ({:.0}, {:.0})",
        latlon[0], latlon[1], p[0], p[1]
    );
    Ok(())
}

/// Where the car lands for a place, once the ground round it is in memory: the lane of the
/// nearest road within [`ROAD_REACH`], facing the way nearest to `yaw` or, without one, the longer
/// part of the road; else None (the place itself).
pub fn landing(w: &crate::world_store::World, p: [f64; 2], yaw: Option<f64>) -> Option<Landing> {
    land_on(w, p, Which::Any, yaw)
}

/// Where the car starts for a place of the map: on the nearest road that leads through, where there is
/// room to drive off (a place's own point lies in an old town's lanes, in a courtyard); on the nearest
/// of any kind where none is in reach.
pub fn start_road(w: &crate::world_store::World, p: [f64; 2], yaw: Option<f64>) -> Option<Landing> {
    land_on(w, p, Which::Through, yaw).or_else(|| landing(w, p, yaw))
}

/// Whether a car put on a road faces along it: on a one-way road as its traffic goes, else the way
/// nearest to the one asked for, else where more of the road lies. `lane`: the yaw along the road.
fn faces_along(oneway: bool, longer: bool, lane: f64, asked: Option<f64>) -> bool {
    oneway || asked.map_or(longer, |a| (a - lane).cos() >= 0.0)
}

fn land_on(w: &crate::world_store::World, p: [f64; 2], which: Which, yaw: Option<f64>) -> Option<Landing> {
    let on = w.street_at(p[0], p[1], ROAD_REACH, which)?;
    let along = faces_along(on.road().oneway, on.whole().s1 - on.s >= on.s - on.whole().s0, w.lane(&on, true).1, yaw);
    let (q, yaw, level) = w.lane(&on, along);
    Some((q, yaw, level, (q[0] - p[0]).hypot(q[1] - p[1])))
}

/// Whether every tile round `p` that the road is looked for in is in memory: the tiles
/// within [`ROAD_REACH`] that can be had (`there`: the globe's list of those on this disk,
/// or of all listed when they are fetched; a tile not on it is not waited for), and the
/// ground under the car itself.
pub fn ground_is_there(
    w: &crate::world_store::World,
    there: &std::collections::BTreeSet<s2cell::Cell>,
    p: [f64; 2],
) -> bool {
    w.ready_near(p)
        && w.terrain
            .cells_near(p[0], p[1], ROAD_REACH)
            .into_iter()
            .all(|c| w.terrain.has(c) || !there.contains(&c))
}

/// The second half (see the module's words).
pub fn land(
    mut jump: ResMut<Jump>,
    mut globe: ResMut<crate::globe::Globe>,
    tiles: Res<crate::globe::GlobeTiles>,
    mut sim: ResMut<crate::SimRes>,
    time: Res<Time<Real>>,
    runs: Option<Res<crate::course_run::Runs>>,
) {
    let Some((p, since)) = jump.pending else {
        return;
    };
    let sim = &mut sim.0;
    // The globe closed on the way (Esc), the game runs: once the player has gone elsewhere
    // (another scene, another place, or driven off) or has started the run in the box they
    // were put in, the car is no more the jump's.
    let car = sim.ground_place();
    let started = !globe.open && runs.is_some_and(|r| crate::course_run::scene_held(&r).is_some());
    let gone = started || sim.scene_gen != jump.scene || (car[0] - p[0]).hypot(car[1] - p[1]) > DRIVEN_OFF;
    let Some(w) = sim.world.clone().filter(|_| !gone) else {
        jump.pending = None;
        return;
    };
    let now = time.elapsed_secs_f64();
    // The store reads round the car as the simulation asks; the game holds still under
    // the globe and nobody asks, so ask here.
    w.pump(p, &mut sim.layout);
    // (of a download every tile listed is to be had, fetched as the store asks for it)
    let there = if tiles.fetches {
        &tiles.cloud
    } else {
        &tiles.disk
    };
    if !ground_is_there(&w, there, p) {
        if now - since > GIVE_UP {
            jump.pending = None;
            let m =
                "the ground at that place could not be read: the car is back at the area's start";
            warn!("globe: {m}");
            globe.said = Some(m.into());
            globe.shot = None;
            sim.cars[0].start_at = None;
            sim.reset_to_start(0);
        }
        return;
    }
    jump.pending = None;
    // A challenge's start box: the car exactly there, facing the run's way (the bearing
    // turned through the world's own frame, as the scene's georeference turns it).
    if let Some(deg) = jump.heading.take() {
        let [lat, lon] = s2cell::latlon_of_xyz(w.frame.xyz(p[0], p[1]));
        let yaw = box_yaw(&w, p, deg);
        if let Err(e) = sim.put_in_box(0, p, yaw) {
            let m = format!("{e}: the car is back at the area's start");
            warn!("globe: {m}");
            globe.said = Some(m);
            globe.shot = None;
            sim.cars[0].start_at = None;
            sim.reset_to_start(0);
            return;
        }
        info!(
            "globe: landed in the challenge's start box at ({:.1}, {:.1}), facing {deg:.1} deg, {:.1} s after the jump",
            p[0],
            p[1],
            now - since
        );
        jump.landed = Some([lat, lon]);
        return;
    }
    let at = match landing(&w, p, None) {
        Some((q, yaw, level, far)) => {
            // The start for this run (the restart key), then the car on the road's own
            // level (a deck, a tunnel's floor).
            let _ = sim.set_start(0, &at_words(q, yaw));
            sim.teleport_level(0, q, yaw, level);
            info!(
                "globe: landed on the road {far:.0} m from the place, at ({:.1}, {:.1}), {:.1} s after the jump ({} tiles in memory)",
                q[0],
                q[1],
                now - since,
                w.terrain.loaded().len()
            );
            q
        }
        None => {
            // (no road, and no ground there either: out at sea)
            if let Err(e) = sim.set_start(0, &at_words(p, 0.0)) {
                let m = format!("{e}: the car is back at the area's start");
                warn!("globe: {m}");
                globe.said = Some(m);
                globe.shot = None;
                sim.cars[0].start_at = None;
                sim.reset_to_start(0);
                return;
            }
            info!(
                "globe: no road within {ROAD_REACH:.0} m of the place: the car is on the ground there, {:.1} s after the jump",
                now - since
            );
            p
        }
    };
    // The globe stays open: its shot comes down to the car (`globe::shot`), then closes
    // it. Closed meanwhile (Esc), there is no shot and nothing more to do.
    jump.landed = Some(s2cell::latlon_of_xyz(w.frame.xyz(at[0], at[1])));
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    /// The region that holds Riva, of the baked world of the tests (`M7_WORLD`), if set:
    /// found by the place, as a jump finds it (a folder may hold several). None
    /// without `M7_WORLD`.
    fn world() -> Option<std::sync::Arc<crate::world_store::World>> {
        std::env::var_os("M7_WORLD")?;
        let root = crate::world_store::folder()?;
        let areas = crate::world_store::areas_of(&root).ok()?;
        let (area, _) = area_for(&areas, [45.885, 10.842]).expect("$M7_WORLD holds no Riva: this test's place is there");
        crate::world_store::open_at(&root, Some(&area)).ok()
    }

    /// A place goes to the area with bricks there, of two the one whose frame's point is
    /// nearest; a place no area has bricks at to none.
    #[test]
    fn a_place_goes_to_its_own_area() {
        use crate::world_store::tests::area_round;
        let areas = [area_round("coast", [38.02, 14.137]), area_round("hills", [37.95, 14.3]), area_round("etna", [37.7, 15.0]), area_round("busa", [45.885, 10.842])];
        let (a, p) = area_for(&areas, [38.03, 14.2]).unwrap();
        assert_eq!(a, "coast");
        assert!(p[0] > 5000.0 && p[0] < 6000.0 && p[1].abs() < 2000.0, "{p:?}");
        assert_eq!(area_for(&areas, [37.96, 14.29]).unwrap().0, "hills");
        assert_eq!(area_for(&areas, [37.72, 14.98]).unwrap().0, "etna");
        assert_eq!(area_for(&areas, [45.9, 10.85]).unwrap().0, "busa");
        // Rome is no area's; nor is the other side of the earth.
        assert!(area_for(&areas, [41.9, 12.5]).is_none());
        assert!(area_for(&areas, [-38.0, -166.0]).is_none());
    }

    #[test]
    fn at_words_are_read_back() {
        let s = at_words([123.4567, -89.0], 1.5);
        let (x, z, yaw, put) = crate::cli::at_coords(&s).unwrap().unwrap();
        assert_eq!(put, crate::cli::Where::Free);
        assert!((x - 123.457).abs() < 1e-9 && (z + 89.0).abs() < 1e-9);
        assert!((yaw.unwrap().to_radians() - 1.5).abs() < 1e-4);
    }

    #[test]
    fn a_car_put_on_a_road_faces_the_way_asked_for() {
        let west = std::f64::consts::PI;
        // (a road that leads east, the longer part of it ahead)
        assert!(faces_along(false, true, 0.0, None) && !faces_along(false, false, 0.0, None));
        assert!(!faces_along(false, true, 0.0, Some(west - 0.4)));
        assert!(faces_along(false, false, 0.0, Some(0.4 - 2.0 * west)));
        assert!(faces_along(true, false, 0.0, Some(west)), "against the traffic");
    }

    use m7_scene::roads::END_CLEAR;

    /// With a baked world (`M7_WORLD`, one that holds Riva: any other is an error): a jump to a
    /// place near its start puts the car on a road, in a lane, on the road's level, and that
    /// is the run's start.
    #[test]
    fn a_jump_lands_on_the_nearest_road() {
        let Some(w) = world() else {
            eprintln!("no baked world: M7_WORLD is not set or not readable (the test never reads the network): the jump's test is skipped");
            return;
        };
        let mut sim = crate::sim::Sim::new();
        let busa = w.directory.places.iter().any(|p| p.name.starts_with("Riva"));
        assert!(busa, "$M7_WORLD holds no Riva: this test's place is in the Busa's bricks ({})", w.root.display());
        // A place 300 m north-east of the area's start, as latitude and longitude.
        let s = w.directory.start;
        let want = [s[0] + 200.0, s[1] - 220.0];
        let latlon = s2cell::latlon_of_xyz(w.frame.xyz(want[0], want[1]));
        let p = start(&mut sim, &w.root, latlon).unwrap();
        assert!(
            (p[0] - want[0]).hypot(p[1] - want[1]) < 0.01,
            "{p:?} for {want:?}"
        );
        assert_eq!(sim.scene, SceneId::World);
        // The store reads the ground round the place (every tile in the road's reach:
        // the globe's list of what is on disk is the folder's own).
        let disk = crate::globe_world::list(&crate::globe_world::Fetched(crate::world_fetch::side(crate::world_fetch::own_side()).unwrap())).on_disk;
        assert!(!ground_is_there(&w, &disk, p) || w.terrain.loaded().len() > 4);
        let t0 = std::time::Instant::now();
        while !ground_is_there(&w, &disk, p) {
            w.pump(p, &mut sim.layout);
            assert!(
                t0.elapsed().as_secs_f64() < GIVE_UP,
                "the ground was not read"
            );
            std::thread::sleep(std::time::Duration::from_millis(5));
        }
        let near: Vec<_> = w.terrain.cells_near(p[0], p[1], ROAD_REACH);
        assert!(near.len() >= 9 && near.iter().all(|c| w.terrain.has(*c) || !disk.contains(c)));
        let (q, yaw, level, far) = landing(&w, p, None).expect("a road within reach of Riva's streets");
        assert!(far <= ROAD_REACH);
        // The point is on the road's paving, at its height, and the lane is to the right of
        // the road's middle for the way the car faces.
        let tile = w.terrain.tile_at(q[0], q[1]).unwrap();
        let (srf, _) = tile.terrain.surface_near(q[0], q[1], level + 0.3);
        assert!(
            matches!(srf, m7_scene::Surface::Asphalt | m7_scene::Surface::Paint | m7_scene::Surface::Stone),
            "{srf:?}"
        );
        let (ri, st, d, ryaw) = tile.terrain.nearest_section(q[0], q[1]).unwrap();
        let along = (yaw - ryaw).cos();
        assert!(along.abs() > 0.99, "{yaw} against the road's {ryaw}");
        let ss = tile.terrain.samples(ri);
        let smp = ss
            .iter()
            .min_by(|a, b| (a.s - st).abs().total_cmp(&(b.s - st).abs()))
            .unwrap();
        // (setts only where the road is one of setts)
        assert!(srf != m7_scene::Surface::Stone || smp.surf == m7_scene::format::surf::STONE, "setts on road {ri} ({q:?})");
        // (to the right of the paving's middle, for the way the car faces)
        let right = (d - 0.5 * (smp.hw[1] - smp.hw[0])) * along.signum();
        assert!(right >= -0.05, "the car is {right} m right of the middle");
        // No landing sits within 8 m of a road's own end: places every 700 m over the
        // tiles in memory.
        let closed = m7_scene::format::flags::CLOSED;
        let mut tried = 0;
        for a in -3..=3 {
            for b in -3..=3 {
                let at = [p[0] + 700.0 * a as f64, p[1] + 700.0 * b as f64];
                let Some((q, _, _, _)) = landing(&w, at, None) else {
                    continue;
                };
                let Some(t) = w.terrain.tile_at(q[0], q[1]) else {
                    continue;
                };
                let (ri, s, _, _) = t.terrain.nearest_section(q[0], q[1]).unwrap();
                let (ss, piece) = (t.terrain.samples(ri), t.scene.world.roads[ri]);
                let open: Vec<f64> = ss
                    .iter()
                    .filter(|x| x.flags & closed == 0)
                    .map(|x| x.s)
                    .collect();
                if open.len() < 2 * END_CLEAR as usize + 4 {
                    continue;
                }
                if piece.cut & m7_scene::format::cut::FIRST == 0 {
                    assert!(
                        s >= open[0] + END_CLEAR - 1.0,
                        "{at:?}: station {s}, the road starts at {}",
                        open[0]
                    );
                }
                if piece.cut & m7_scene::format::cut::LAST == 0 {
                    assert!(
                        s <= open[open.len() - 1] - END_CLEAR + 1.0,
                        "{at:?}: station {s}, the road ends at {}",
                        open[open.len() - 1]
                    );
                }
                tried += 1;
            }
        }
        assert!(tried >= 10, "{tried} landings tried");
        // Any place of the frame beyond its reach is refused.
        let far_away = s2cell::latlon_of_xyz(w.frame.xyz(40_000.0, 0.0));
        assert!(start(&mut sim, &w.root, far_away).is_err());
    }

    /// Bricks round Riva and Arco cut from the Busa's scene file (its ground as measured
    /// taken as finished: nothing here looks at the ground's shape), without and with their
    /// places listed: G goes round the towns and villages whose brick is there, always the
    /// same way, the car on a road at each; `--at` takes the listed names, and only those.
    #[test]
    fn g_goes_from_place_to_place_in_a_scene_of_bricks() {
        use crate::world_bricks as wb;
        use crate::world_store::World;
        use m7_scene::{bricks::List as Rows, places::{self, List}};
        use std::sync::Arc;
        assert_eq!(places::BRICK_LEVEL, wb::BRICK_LEVEL);
        assert_eq!(places::REACH, ROAD_REACH);
        let road = crate::scene::road(SceneId::Busa).unwrap();
        let f = m7_scene::world::s2frame(&road.scene).unwrap();
        // What the whole scene lists, and the two bricks of it that are baked.
        let all = std::env::temp_dir().join(format!("m7-places-{}", std::process::id()));
        std::fs::remove_dir_all(&all).ok();
        let every = wb::brick_cells(&road, &f);
        let put = |root: &std::path::Path, bricks: &[m7_scene::s2cell::Cell]| {
            let (files, said) = places::lists(root, &f, &road.scene, &road.terrain, bricks).unwrap();
            println!("{said}");
            for (rel, b) in files {
                std::fs::create_dir_all(root.join(&rel).parent().unwrap()).unwrap();
                std::fs::write(root.join(&rel), b).unwrap();
            }
        };
        put(&all, &every);
        let list = List::path(every[0].parent(m7_scene::bricks::LIST_LEVEL));
        let whole = List::from_bytes(&std::fs::read(all.join(&list)).unwrap()).unwrap().places(&[]);
        let of = |n: &str| whole.iter().find(|p| p.name == n).unwrap();
        let bricks = [of("Riva del Garda").brick, of("Arco").brick];
        assert_ne!(bricks[0], bricks[1]);
        let here: Vec<&Place> = whole.iter().filter(|p| bricks.contains(&p.brick)).collect();
        let towns: Vec<&str> = here.iter().filter(|p| p.stop).map(|p| p.name.as_str()).collect();
        let absent = whole.iter().find(|p| p.stop && !bricks.contains(&p.brick)).expect("a place in another brick");
        assert!(towns.len() >= 2, "{towns:?}");

        let sim_of = |root: &std::path::Path| {
            let w = Arc::new(World::open(root, None).unwrap());
            let mut sim = crate::sim::Sim::new();
            (sim.layout, sim.terrain, sim.scene, sim.world) = (w.layout(), w.terrain.clone(), SceneId::World, Some(w));
            sim.cars[0].car.set_terrain(sim.terrain.clone());
            sim.reset_to_start(0);
            sim
        };
        let settle = |sim: &mut crate::sim::Sim| {
            let t0 = std::time::Instant::now();
            while sim.world_place.is_some() || sim.world_hold {
                assert!(t0.elapsed().as_secs() < 120, "the ground was not read");
                sim.advance(0.0, &Default::default());
                std::thread::sleep(std::time::Duration::from_millis(2));
            }
            assert!(sim.world_said.is_none(), "{:?}", sim.world_said);
            let p = sim.cars[0].car.cg_position();
            (sim.world.as_ref().unwrap().street_at(p.x, p.z, 50.0, Which::Any).expect("a road by the car"), [p.x, p.z])
        };
        let round = |sim: &mut crate::sim::Sim| -> Vec<String> {
            (0..crate::scene::stops(sim.world.as_ref().unwrap()).unwrap().len())
                .map(|_| {
                    let name = next_place(sim).expect("a place to go to").unwrap();
                    let (on, _) = settle(sim);
                    assert!(on.d.abs() < on.at.hw[0].max(on.at.hw[1]), "{name}: {} m off the road's middle", on.d);
                    name
                })
                .collect()
        };

        // Not listed (baked before the lists): the headers' places.
        let root = all.join("before");
        wb::bake_road(&road, &road.scene, &f, &root, Some(&bricks)).unwrap();
        let baked = all.join("baked.places");
        std::fs::rename(root.join(&list), &baked).unwrap();
        let mut sim = sim_of(&root);
        assert!(crate::scene::places(sim.world.as_ref().unwrap()).is_none());
        // (those near a road: fewer than the list has)
        let first = round(&mut sim);
        assert!(first.iter().any(|n| n == "Riva del Garda") && first.iter().any(|n| n == "Arco"), "{first:?}");
        assert_eq!(round(&mut sim), first);
        drop(sim);

        // Listed, as the bake of the bricks lists them.
        let listed = all.join("listed");
        std::fs::rename(&root, &listed).unwrap();
        assert!(listed.join(Rows::path(every[0].parent(5))).is_file());
        std::fs::rename(&baked, listed.join(&list)).unwrap();
        let mut sim = sim_of(&listed);
        let names = sim.start_names();
        assert_eq!(names, here.iter().map(|p| p.name.clone()).collect::<Vec<_>>());
        let a = round(&mut sim);
        // (every one once, in the list's order from where it began; the same again)
        let k = towns.iter().position(|t| *t == a[0]).unwrap();
        assert_eq!(a, towns.iter().cycle().skip(k).take(towns.len()).map(|t| t.to_string()).collect::<Vec<_>>());
        assert_eq!(round(&mut sim), a);
        // By name: where the scene file puts the car, facing the same way.
        let mut pack = crate::sim::Sim::new();
        pack.set_scene(SceneId::Busa).unwrap();
        for p in &here {
            sim.set_start(0, &p.name.to_uppercase()).unwrap();
            pack.set_start(0, &p.name).unwrap();
            let (_, q) = settle(&mut sim);
            let (a, b) = (sim.cars[0].car.chassis_pose(), pack.cars[0].car.chassis_pose());
            assert!((a.translation.vector - b.translation.vector).norm() < 0.01, "{}: {q:?} against {:?}", p.name, b.translation);
            assert!(a.rotation.angle_to(&b.rotation) < 1e-3, "{}", p.name);
        }
        // A place the car could not be put at (its start dropped, the car where it was), or
        // one refused at once: G goes on from it, not to it again.
        let gone = next_place(&mut sim).unwrap().unwrap();
        settle(&mut sim);
        let k = towns.iter().position(|t| *t == gone).unwrap();
        sim.cars[0].start_at = None;
        let q = m7_scene::s2cell::xyz_of_latlon(of(&a[0]).at[0], of(&a[0]).at[1]);
        let q = f.local_of(q);
        sim.teleport(0, q, 0.0);
        assert_eq!(next_place(&mut sim).unwrap().unwrap(), towns[(k + 1) % towns.len()]);
        settle(&mut sim);
        let e = sim.set_start(0, &absent.name).unwrap_err();
        assert!(e.contains("Arco") && !e.contains(&format!("{},", absent.name)), "{e}");
        assert!(sim.set_start(0, "1000").is_ok(), "a station still");
        drop(sim);

        // Listed for one brick only (the other baked before the lists): both are offered.
        let part = all.join("part");
        std::fs::rename(&listed, &part).unwrap();
        std::fs::remove_file(part.join(&list)).unwrap();
        put(&part, &bricks[..1]);
        let mut sim = sim_of(&part);
        let mut got = round(&mut sim);
        let mut want = first.clone();
        (got.sort(), want.sort());
        assert_eq!(got, want);
        drop(sim);
        std::fs::remove_dir_all(&all).ok();
    }

    /// A simulation in the first area of the bricks at `root`.
    pub(crate) fn sim_in(root: &std::path::Path) -> crate::sim::Sim {
        let w = std::sync::Arc::new(crate::world_store::World::open(root, None).unwrap());
        let mut sim = crate::sim::Sim::new();
        (sim.layout, sim.terrain, sim.scene, sim.world) = (w.layout(), w.terrain.clone(), SceneId::World, Some(w));
        sim.cars[0].car.set_terrain(sim.terrain.clone());
        sim.reset_to_start(0);
        sim
    }

    /// The ground round the car read, then the car where it was put: at latitude and
    /// longitude, or why it is not on the ground.
    pub(crate) fn standing(sim: &mut crate::sim::Sim) -> Result<[f64; 2], String> {
        let t0 = std::time::Instant::now();
        while sim.world_place.is_some() || sim.world_hold {
            if t0.elapsed().as_secs() > 120 {
                return Err("the ground was not read in 120 s".into());
            }
            sim.advance(0.0, &Default::default());
            std::thread::sleep(std::time::Duration::from_millis(2));
        }
        if let Some((e, _)) = &sim.world_said {
            return Err(e.clone());
        }
        let w = sim.world.clone().unwrap();
        let p = sim.cars[0].car.cg_position();
        if !w.ready_near([p.x, p.z]) {
            return Err(format!("no ground at {:.0}, {:.0}", p.x, p.z));
        }
        // (a second on its wheels: on the ground, a deck or a tunnel's floor)
        for _ in 0..60 {
            sim.advance(1.0 / 60.0, &Default::default());
        }
        let q = sim.cars[0].car.cg_position();
        if !((q.y - p.y).abs() < 1.0) {
            return Err(format!("the car fell from {:.1} m to {:.1} m", p.y, q.y));
        }
        Ok(s2cell::latlon_of_xyz(w.frame.xyz(p.x, p.z)))
    }

    /// The distance between two places on the earth [m].
    pub(crate) fn apart(a: [f64; 2], b: [f64; 2]) -> f64 {
        let (a, b) = (s2cell::xyz_of_latlon(a[0], a[1]), s2cell::xyz_of_latlon(b[0], b[1]));
        6_371_000.0 * (0..3).map(|k| (a[k] - b[k]).powi(2)).sum::<f64>().sqrt()
    }

    /// Every place the folder at `root` lists, reached by its `--at` name or as G puts the
    /// car there, has ground under the car, within `ROAD_REACH` of the place; G alone goes to
    /// each stop once and comes back round. Returns the faults, and the places and stops.
    fn round_trip(root: &std::path::Path) -> (Vec<String>, usize, usize) {
        let mut sim = sim_in(root);
        let mut faults = Vec::new();
        let places = crate::scene::places(sim.world.as_ref().unwrap()).expect("places listed");
        for p in &places {
            // (a name two places share is the first one's)
            let first = places.iter().find(|q| q.name == p.name).unwrap();
            match sim.set_start(0, &p.name).and_then(|_| standing(&mut sim)) {
                Ok(q) if apart(q, first.at) <= ROAD_REACH + 1.0 => {}
                Ok(q) => faults.push(format!("{}: the car {:.0} m from it", p.name, apart(q, first.at))),
                Err(e) => faults.push(format!("{}: {e}", p.name)),
            }
            sim.world_said = None;
        }
        let w = sim.world.clone().unwrap();
        let words: std::collections::BTreeSet<String> = crate::scene::stops(&w).unwrap().iter().map(|p| place_words(&w, p)).collect();
        let mut went = Vec::new();
        let mut slowest = (0.0, String::new());
        for _ in 0..=words.len() {
            let (t0, area) = (std::time::Instant::now(), sim.world.as_ref().unwrap().area.clone());
            let put = next_place(&mut sim);
            let took = t0.elapsed().as_secs_f64();
            if sim.world.as_ref().unwrap().area != area && took > slowest.0 {
                slowest = (took, sim.world.as_ref().unwrap().area.clone());
            }
            match put.expect("a place to go to").and_then(|n| standing(&mut sim).map(|_| n)) {
                Ok(n) => went.push((n, sim.cars[0].start_at.clone().unwrap().1)),
                Err(e) => faults.push(format!("G after {:?}: {e}", went.last())),
            }
            sim.world_said = None;
        }
        if slowest.0 > 0.0 {
            println!("the slowest change of region: {:.2} s, to {}", slowest.0, slowest.1);
        }
        if went.first() != went.last() || went.iter().map(|w| w.1.clone()).collect::<std::collections::BTreeSet<_>>() != words {
            faults.push(format!("G's round: {went:?}"));
        }
        (faults, places.len(), words.len())
    }

    /// Two made-up scenes far apart, "South Town" and "North Town", each baked in its own
    /// level-5 cell's frame, in one folder under `base`: the folder and the two places.
    pub(crate) fn two_areas(base: &std::path::Path) -> (std::path::PathBuf, [[f64; 2]; 2]) {
        let root = base.join("both").join(m7_scene::bricks::FOLDER);
        let at = [[37.98, 14.23], [45.9, 10.85]];
        for (name, [lat, lon]) in ["South Town", "North Town"].into_iter().zip(at) {
            let t = m7_scene::geo::Tangent::cells(lat, lon);
            let q = t.latlon_to_local(lat, lon);
            let (road, h, f) = crate::world_bricks::tests::made_up_area(t, q, 1024.0, false, (q, [1.0, 0.0], 400.0));
            let mut scene = (*road.scene).clone();
            scene.places.truncate(1);
            scene.places[0] = m7_scene::format::Place { name: name.into(), kind: "town".into(), s: 40_000.0, p: q, start: Some([q[0], q[1], 0.0]) };
            let road = crate::scene::RoadScene { terrain: std::sync::Arc::new(m7_scene::SceneTerrain::new(&scene)), scene: scene.into(), path: Default::default(), file: Default::default() };
            crate::world_bricks::bake_road(&road, &h, &f, &root, None).unwrap();
        }
        (root, at)
    }

    /// Two made-up scenes far apart, each baked in its own level-5 cell's frame, put in one
    /// folder: G and `--at` go to the places of both, each on its own ground, and the restart
    /// key keeps the car there; a jump by latitude and longitude too.
    #[test]
    fn one_folder_holds_scenes_of_several_frames() {
        use m7_scene::bricks;
        let base = crate::world_bricks::tests::scratch("frames");
        let (root, at) = two_areas(&base);

        let mut sim = sim_in(&root);
        assert_eq!(sim.world.as_ref().unwrap().areas.len(), 2);
        let (faults, places, stops) = round_trip(&root);
        assert!(faults.is_empty(), "{faults:#?}");
        assert_eq!((places, stops), (2, 2));
        // By the key: to the other area the place is named first, the area opened
        // `SHOWN_AFTER` updates later; then the place's name alone. Another scene chosen in
        // between stands.
        {
            use bevy::ecs::system::RunSystemOnce;
            let mut held = sim_in(&root);
            held.set_start(0, "South Town").unwrap();
            standing(&mut held).unwrap();
            let (area, runs, mut going) = (held.world.as_ref().unwrap().area.clone(), crate::course_run::Runs::for_tests(), Going::default());
            let mut other = Going::default();
            crate::input::next_scene(&mut held, &runs, &mut other).unwrap();
            held.scene_gen += 1;
            let said = crate::input::next_scene(&mut held, &runs, &mut going).unwrap().unwrap();
            assert_eq!(said, "North Town: loading the ground...");
            assert_eq!(crate::input::next_scene(&mut held, &runs, &mut going), Ok(None), "G again: on its way");
            let mut ui = crate::control::ControlUi::default();
            ui.toast(said.clone(), 3.0);
            let mut w = World::new();
            w.insert_resource(crate::SimRes(held));
            w.insert_resource(runs);
            w.insert_resource(other);
            w.insert_resource(ui);
            w.insert_resource(Time::<()>::default());
            w.run_system_once(arrive).unwrap();
            assert!(!w.resource::<Going>().pending() && w.resource::<crate::control::ControlUi>().toasts.is_empty());
            w.resource_mut::<crate::control::ControlUi>().toast(said.clone(), 3.0);
            w.insert_resource(going);
            for _ in 0..SHOWN_AFTER {
                w.run_system_once(arrive).unwrap();
                assert_eq!(w.resource::<crate::SimRes>().0.world.as_ref().unwrap().area, area);
                assert_eq!(w.resource::<crate::control::ControlUi>().toasts[0].0, said);
            }
            w.run_system_once(arrive).unwrap();
            assert_ne!(w.resource::<crate::SimRes>().0.world.as_ref().unwrap().area, area);
            let toasts = &w.resource::<crate::control::ControlUi>().toasts;
            assert_eq!(toasts.iter().map(|t| t.0.as_str()).collect::<Vec<_>>(), ["North Town"]);
            assert!(!w.resource::<Going>().pending());
        }
        for (name, at) in ["North Town", "south-town", "north"].iter().zip([at[1], at[0], at[1]]) {
            sim.set_start(0, name).unwrap();
            let there = standing(&mut sim).unwrap();
            assert!(apart(there, at) < ROAD_REACH, "{name}");
            sim.reset_to_start(0);
            assert!(apart(standing(&mut sim).unwrap(), at) < ROAD_REACH, "{name}, started again");
        }
        start(&mut sim, &root, at[0]).unwrap();
        assert!(apart(standing(&mut sim).unwrap(), at[0]) < ROAD_REACH, "a jump");
        // (nowhere: refused, the car and its start as they were)
        let kept = sim.cars[0].start_at.clone();
        assert!(sim.set_start(0, "East Town").is_err() && start(&mut sim, &root, [41.9, 12.5]).is_err());
        assert_eq!(sim.cars[0].start_at, kept);

        // The north's far heights gone: it cannot be opened, and the car, its start and the
        // area stay as they were, by name and with G.
        let files = |root: &std::path::Path, set: &str| -> Vec<std::path::PathBuf> { ["5", "9", "11"].iter().filter_map(|l| std::fs::read_dir(root.join(set).join(l)).ok()).flatten().flatten().map(|e| e.path()).collect() };
        let north = |p: &std::path::Path| {
            let n = p.file_name().unwrap().to_string_lossy();
            s2cell::latlon_of_xyz(s2cell::Cell::from_token(n.split('.').next().unwrap()).unwrap().corners_xyz()[0])[0] > 42.0
        };
        let copy = |name: &str| {
            let to = base.join(name).join(bricks::FOLDER);
            for f in files(&root, bricks::OSM).into_iter().chain(files(&root, bricks::OPEN)).chain([root.join(bricks::INDEX)]) {
                let t = to.join(f.strip_prefix(&root).unwrap());
                std::fs::create_dir_all(t.parent().unwrap()).unwrap();
                std::fs::copy(&f, t).unwrap();
            }
            to
        };
        let broken = copy("broken");
        for f in files(&broken, bricks::OPEN).iter().filter(|f| north(f)) {
            std::fs::remove_file(f).unwrap();
        }
        let mut sim = sim_in(&broken);
        sim.set_start(0, "South Town").unwrap();
        standing(&mut sim).unwrap();
        let state = |s: &crate::sim::Sim| (s.cars[0].start_at.clone(), s.world.as_ref().unwrap().area.clone(), s.cars[0].car.cg_position());
        let before = state(&sim);
        assert!(before.0.is_some());
        assert!(sim.set_start(0, "North Town").is_err() && state(&sim) == before);
        assert!(next_place(&mut sim).unwrap().is_err() && state(&sim) == before);

        // The north's list gone: the south is there without it, and G stays in it.
        let part = copy("part");
        for f in files(&part, bricks::OSM).iter().filter(|f| north(f) && f.parent().unwrap().ends_with("5")) {
            std::fs::remove_file(f).unwrap();
        }
        let mut sim = sim_in(&part);
        assert_eq!(sim.world.as_ref().unwrap().areas.len(), 1);
        assert_eq!(next_place(&mut sim).unwrap().unwrap(), "South Town");
        std::fs::remove_dir_all(&base).ok();
    }

    /// Every start of the bricks at `$M7_BRICKS`: the car stands in a lane of its road, along it, on its
    /// surface, and nothing solid is in a car's way over the next `AHEAD` of that lane, or up to the
    /// road's end, nor straight before the car. (A challenge's start box faces its own way.)
    #[test]
    #[ignore = "needs folders of scene bricks in $M7_BRICKS; a minute"]
    fn every_start_has_a_free_way_ahead() {
        use crate::layout::Shape;
        use m7_physics::Terrain as _;
        /// How far the way is looked at, along the lane and straight on; half a car's width and
        /// the heights of its body over the road [m].
        const AHEAD: usize = 60;
        const STRAIGHT: usize = 8;
        const CAR: f64 = 0.85;
        const BODY: [f64; 2] = [0.25, 1.3];
        let mut faults = Vec::new();
        for root in std::env::var("M7_BRICKS").expect("M7_BRICKS").split(',') {
            let mut sim = sim_in(std::path::Path::new(root));
            // (where a region begins with no place asked for)
            for area in sim.world.as_ref().unwrap().areas.clone() {
                sim.set_world_area(&area.name).unwrap();
                sim.reset_to_start(0);
                let at = standing(&mut sim).unwrap();
                let (w, c) = (sim.world.clone().unwrap(), sim.cars[0].car.cg_position());
                let on = w.street_at(c.x, c.z, 8.0, Which::Through);
                println!("REGION {}: {:.6}, {:.6}; {:?}", area.name, at[0], at[1], on.as_ref().map(|o| (&o.road().name, o.d)));
                if on.is_none_or(|o| o.d.abs() > o.at.hw[(o.d > 0.0) as usize]) {
                    faults.push(format!("the region {} begins off the road", area.name));
                }
            }
            for p in crate::scene::places(sim.world.as_ref().unwrap()).expect("places listed") {
                if p.kind.starts_with("lot") {
                    continue; // (the platform has no road)
                }
                let w = sim.world.clone().unwrap();
                let stop = Stop { words: place_words(&w, &p), area: w.area_of(p.brick).unwrap().name.clone(), name: p.name.clone() };
                let mut wrong = Vec::new();
                let at = match go_to(&mut sim, &stop).and_then(|_| standing(&mut sim)) {
                    Ok(at) => at,
                    Err(e) => {
                        faults.push(format!("{}: {e}", p.name));
                        sim.world_said = None;
                        continue;
                    }
                };
                let w = sim.world.clone().unwrap();
                let pose = sim.cars[0].car.chassis_pose();
                let f = pose.rotation * m7_physics::nalgebra::Vector3::x();
                let (c, yaw) = ([pose.translation.x, pose.translation.z], (-f.z).atan2(f.x));
                let solid = |q: [f64; 2], y: f64| {
                    sim.layout.obstacles.iter().find(|o| {
                        let (away, h) = match o.shape {
                            Shape::Segment { a, b, r, y } => {
                                let (ab, ap) = ([b[0] - a[0], b[1] - a[1]], [q[0] - a[0], q[1] - a[1]]);
                                let t = ((ab[0] * ap[0] + ab[1] * ap[1]) / (ab[0] * ab[0] + ab[1] * ab[1]).max(1e-12)).clamp(0.0, 1.0);
                                ((ap[0] - t * ab[0]).hypot(ap[1] - t * ab[1]) - r, y)
                            }
                            Shape::Circle { c, r } => ((q[0] - c[0]).hypot(q[1] - c[1]) - r, [f64::MIN, f64::MAX]),
                            Shape::Aabb { c, half } => (((q[0] - c[0]).abs() - half[0]).max(0.0).hypot(((q[1] - c[1]).abs() - half[1]).max(0.0)), [f64::MIN, f64::MAX]),
                        };
                        away < CAR && h[0] < y + BODY[1] && h[1] > y + BODY[0]
                    })
                };
                for u in 0..=STRAIGHT {
                    let q = [c[0] + u as f64 * yaw.cos(), c[1] - u as f64 * yaw.sin()];
                    if let Some(o) = solid(q, w.terrain.height_near(q[0], q[1], pose.translation.y)) {
                        wrong.push(format!("{:?} {u} m straight ahead: {:.2?}", o.kind, o.shape));
                        break;
                    }
                }
                let mut road = "no road".to_string();
                if let Some(on) = w.street_at(c[0], c[1], 8.0, Which::Any) {
                    let along = (yaw - on.yaw).cos() >= 0.0;
                    let off = (yaw - on.yaw).sin().asin().to_degrees();
                    let [lo, hi] = on.open_ends();
                    let left = if along { hi - on.s } else { on.s - lo };
                    road = format!("{:?} \"{}\", {:+.1} m off its middle, {off:+.0} deg, {left:.0} m of it ahead", on.road().kind, on.road().name, on.d);
                    if p.kind != "challenge" && on.d.abs() > on.at.hw[(on.d > 0.0) as usize] {
                        wrong.push("off its road".into());
                    }
                    if p.kind != "challenge" && off.abs() > 5.0 {
                        wrong.push("not along its road".into());
                    }
                    if p.kind != "challenge" && left < 30.0 && hi - lo > 60.0 {
                        wrong.push("facing its road's near end".into());
                    }
                    let mut by = c;
                    for u in 0..=AHEAD.min(left as usize) {
                        let Some(next) = w.road_at(on.whole().id, on.s + if along { u as f64 } else { -(u as f64) }, by) else { break };
                        let (q, _, level) = w.lane(&next, along);
                        by = q;
                        if let Some(o) = solid(q, level) {
                            wrong.push(format!("{:?} in the lane {u} m ahead: {:.2?}", o.kind, o.shape));
                            break;
                        }
                    }
                } else if p.kind != "challenge" {
                    wrong.push("not on a road".into());
                }
                let compass = (90.0 - yaw.to_degrees()).rem_euclid(360.0);
                println!("START {}{} ({}): {:.6}, {:.6}, heading {compass:.0}; {road}; {}", if p.stop { "G " } else { "" }, p.name, p.kind, at[0], at[1], if wrong.is_empty() { "free".into() } else { wrong.join(", ") });
                faults.extend((!wrong.is_empty()).then(|| format!("{}: {}", p.name, wrong.join(", "))));
            }
        }
        assert!(faults.is_empty(), "{} starts:\n{}", faults.len(), faults.join("\n"));
    }

    /// Every pack's list: each place it names has ground under the car, and G goes round
    /// them all (`M7_BRICKS`: folders or zips of scene bricks, comma separated).
    #[test]
    #[ignore = "needs folders or zips of scene bricks in $M7_BRICKS; minutes"]
    fn every_listed_place_has_ground_under_the_car() {
        let mut faults = Vec::new();
        for root in std::env::var("M7_BRICKS").expect("M7_BRICKS").split(',') {
            let (f, places, stops) = round_trip(std::path::Path::new(root));
            println!("{root}: {places} places, {stops} stops of G, {} faults", f.len());
            faults.extend(f.into_iter().map(|f| format!("{root}: {f}")));
        }
        assert!(faults.is_empty(), "{}", faults.join("\n"));
    }
}

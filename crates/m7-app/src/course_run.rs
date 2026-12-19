//! The timed runs on the circuit, in the yard and on the coast road, on the Bevy side:
//! watches the car after each physics step (`courses::Run`), says what the run HUD shows
//! (`readout`, and the queue of pop-ups and cards, `HudEvent`; `run_hud` draws them),
//! keeps the best times (`courses::Bests`; the coast road's records, `road_records`; both
//! saved in game runs only) and a visit's laps on the loop (`laps::Session`), arms a run
//! in the yard or on the loop from its start box (`start_pressed` opens "Who's
//! driving?", `name_prompt`; its answer arms the run, `answer`), restarts a run on its
//! key, and has each place's cones out only for a run that was started (`cones_out`).
//!
//! Held outside the physics: it reads the car and the cones and never writes them, except
//! on the restart key (which puts the car at the run's start and stands the cones up, as
//! the back-to-start key does), at a lap's or run's start (the cones up again), when
//! a place's cones come out or go (`sync_cones`) and when the coast road's route hints
//! are put out or taken in. The clock is sim time, so it holds still while paused or
//! replaying, and a rewind cannot leave a run with a wrong time.
//!
//! The coast road has no start box and no "Who's driving?": its clock starts as the car
//! crosses the start line (`Course::one_way`), and its records are kept under the
//! game's one driver's name (`Runs::driver`, `--driver`): the name "Who's driving?"
//! asks for in the yard and on the loop, also set in the drawer's Records tab
//! (`prompt_name`). Its fair-run
//! rules (`coast_verdict`): a teleport (the back-to-start key among them), a new car or a
//! new scene ends the run. For the first three the readout says so and why for
//! `ENDED_NOTE_S`; a new scene has no coast readout, and the log says why (on the lot a
//! run ends as before, without a word). The reset key does not end it: the car is put
//! down beside where it was, stopped, and the clock goes on (the time lost is the cost;
//! no line counts across the move, `Run::forget_last`). Nor does leaving the route: a
//! wrong turn costs the time it takes to come back, the readout says the car is off the
//! route, and a split's line missed on the way makes the run no record (`coast_verdict`).
//! A finished run is a record only with every split passed, no autodrive, the car's
//! parameters, options and road as at the start on every frame of the run (no setup
//! change on the way), and the clock not slowed: sim time at least `SLOWED` of the real
//! time the run took while not paused and no more than `MAX_LOST` behind it (a frame
//! slower than `sim::MAX_CATCH_UP` slows the sim, and the driver would get more time than
//! the clock shows). Pausing, and rewind (which only replays), do not touch the run.

use crate::courses::{self, Course, Entrant, Event, Obs, Penalty, Phase, Place, Run};
use crate::laps::{Lap, Session};
use crate::results::{self, CardLine};
use crate::road_course::{self, Resolved};
use crate::road_records::{self, Class, Records, Split};
use crate::SimRes;
use bevy::prelude::*;

/// A run's sim time below this share of the real time it took (not paused) is a slowed
/// clock (a choice: 2 % for the frame-time jitter between the two clocks).
pub const SLOWED: f64 = 0.98;
/// ... and at most this much real time lost in all [s] (a choice: a few streaming hitches
/// of a tenth of a second pass, slow motion through the hard corners does not).
pub const MAX_LOST: f64 = 3.0;
/// How long a split's and a finish's note stays on the readout [s] (a choice: long enough
/// to read at speed, gone before the next split).
const SPLIT_NOTE_S: f64 = 8.0;
const FINISH_NOTE_S: f64 = 12.0;
/// How long the readout says that a coast run ended, and why [s] (a choice: long enough to
/// notice after a crash or a menu, then the readout goes as before).
pub const ENDED_NOTE_S: f64 = 30.0;
/// Nearer the finish than this the readout calls the finish line and its distance [m] (a
/// choice: about a minute at the road's speeds, and the last split lies farther back).
pub const FINISH_CALL: f64 = 1500.0;
/// A reset in place that moves the car farther than this along the route is a jump (it
/// put the car down on another leg of the route) and ends the run [m] (a choice: a reset
/// puts the car on the nearest road point, within a car length or two along of where it
/// stood; a hairpin's next leg is farther along than this).
pub const RESET_ALONG: f64 = 30.0;
/// The first words of the readout's note when a coast run ended without a finish.
pub const ENDED: &str = "RUN ENDED";

pub struct CourseRunPlugin {
    /// Load and save the best times and records (game runs; not tool runs).
    pub persist: bool,
    /// `--driver` for this run (None: the saved name): the coast road's records.
    pub driver: Option<String>,
}

impl Plugin for CourseRunPlugin {
    fn build(&self, app: &mut App) {
        let mut runs = Runs::for_tests_or_tools();
        runs.persist = self.persist;
        if self.persist {
            runs.bests = courses::Bests::load(&courses::Bests::file());
            runs.records = Records::load(&Records::file());
            runs.driver = road_records::load_driver();
            // (The prompt's last answer, from the game run before: the same name in its
            // prompt form, `prompt_name`.)
            runs.last_name = crate::name_prompt::load_last(&crate::name_prompt::file());
        }
        if let Some(d) = &self.driver {
            runs.driver = road_records::clean_name(d);
            runs.last_name = prompt_name(&runs.driver);
        }
        app.insert_resource(runs)
            .init_resource::<RestartAsk>()
            .init_resource::<StartAsk>()
            // (`NamePromptPlugin` puts its own in; this one for an app without it.)
            .init_resource::<crate::name_prompt::NamePrompt>()
            .init_resource::<ResetAsk>()
            .add_systems(
                Update,
                update_runs
                    .in_set(crate::Stage::Physics)
                    .after(crate::step_physics),
            )
            .add_systems(Update, note_keys.in_set(crate::Stage::Hud))
            .add_systems(
                Update,
                crate::course_view::show_hint_cones.in_set(crate::Stage::View),
            );
    }
}

/// The restart key was pressed (set by `input`, taken here).
#[derive(Resource, Default)]
pub struct RestartAsk(pub bool);

/// The start was asked for (set by the start's key and the touch menu, taken here): with
/// the car stopped in a start box it opens "Who's driving?".
#[derive(Resource, Default)]
pub struct StartAsk(pub bool);

/// What the run HUD is to show, in the order it happened (`run_hud` takes them).
#[derive(Clone, Debug, PartialEq)]
pub enum HudEvent {
    /// A penalty, as it happens: its pop-up.
    Penalty(Penalty),
    /// The yard's run finished: its card.
    Finish(Vec<CardLine>),
    /// A lap of the loop finished: its card.
    Lap(Vec<CardLine>),
    /// A visit to the loop, summed up.
    Summary(Vec<CardLine>),
    /// A start or a restart: the cards showing go (the ones queued after it stay).
    Clear,
}

/// Standing still this long on the loop with laps done shows the visit's summary [s].
/// Design choice, assumed: longer than a stop to look at something or a stall and its
/// restart, short enough to come while the driver is still looking at the screen.
pub const SUMMARY_STILL_S: f64 = 3.0;

/// The reset key (R) was pressed with the car on the Scrub Loop's or the Test Yard's
/// ground (set by `input`, taken here): the car goes to a safe spot nearby
/// (`courses::Course::safe_spot`), a penalty if the clock runs, and the run goes on.
#[derive(Resource, Default)]
pub struct ResetAsk(pub bool);

/// Whether the car at `p` is on a place with a timed run (where R asks `ResetAsk`).
pub fn in_a_place(p: [f64; 2]) -> bool {
    crate::circuit::Circuit::shared().area.holds(p[0], p[1])
        || crate::test_yard::TestYard::shared().area.holds(p[0], p[1])
}

#[derive(Resource)]
pub struct Runs {
    pub courses: Vec<Course>,
    /// The run in the place the car is in.
    pub run: Option<(usize, Run)>,
    pub bests: courses::Bests,
    pub persist: bool,
    /// The last physics tick seen: ticks, resets, car and scene generations, resets in
    /// place.
    last_tick: Option<(u64, u32, u32, u32, u32)>,
    /// Where the car was at the last tick seen (x, z).
    last_pos: Option<[f64; 2]>,
    /// The line the car was last on in a place (`Course::line_at`; R from the land puts
    /// it back on that one), with the car's resets, car and scene counts then: any
    /// teleport, reset, new car or scene since forgets it.
    was_on: Option<(&'static str, (u32, u32, u32))>,
    /// Since when the car has been out of its run's place (sim time).
    out_since: Option<f64>,
    /// The cones' states (kept to fill each frame without allocating).
    cones: Vec<(f64, f64)>,
    /// What happened that the run HUD shows, oldest first; `run_hud` empties it.
    pub hud: Vec<HudEvent>,
    /// The visit to the loop under way: its laps, from the first start to the restart
    /// or to leaving.
    pub session: Option<Session>,
    /// Since when the car has stood still on the loop (sim time; `note_still`).
    still_since: Option<f64>,
    /// The last name a run was armed under (the start prompt's default; kept when a run
    /// is armed with no name).
    pub last_name: Option<String>,
    /// Per course: whether its cones are out (`sync_cones`).
    shown: Vec<ConesShown>,
    /// Sim time at the last step [s] (the fades and the coast road's notes are read
    /// against it).
    now: f64,
    /// A line the coast road's readout shows for a while (a split, the finish, a run
    /// ended): (text, until sim time).
    note: Option<(String, f64)>,
    /// The scene the courses were built for (`Sim::scene_gen`).
    built: Option<u32>,
    /// The coast road's course as found in the scene (None off it).
    pub coast: Option<Resolved>,
    /// The coast road's records and the driver's name they are kept under.
    pub records: Records,
    pub driver: String,
    /// The coast run under way: what it started with and what it met.
    live: Option<Live>,
    /// Where the car is along the coast course [m from the start] (None off it).
    pub(crate) along: Option<f64>,
    /// The coast course's best of the car as it is now, and the course's record.
    coast_best: Option<road_records::Record>,
    coast_record: Option<road_records::Record>,
    /// The gap to the reference run at the last split passed [s] (the coast road).
    split_gap: Option<f64>,
    /// How far the car is from the coast route when farther than `OFF_ROUTE` [m].
    off_route: Option<f64>,
    /// The restart key's name for the readout (the key map's, set by `note_keys`).
    pub restart_key: Option<String>,
    /// The next-scene key's name, for the Records tab (the key map's, set by `note_keys`).
    pub next_scene_key: Option<String>,
    /// The route hints' cones of the coast course (`road_course::mouths`): put out when a
    /// run's clock starts, taken in when it stops.
    hint_spots: Vec<[f64; 2]>,
}

/// A place's challenge cones, as `sync_cones` last left them.
#[derive(Clone, Copy, Debug, PartialEq)]
enum ConesShown {
    /// Not there: not drawn, not stepped, not touched.
    Away,
    /// Out since this time [s], coming out for the first `CONE_FADE_S` (the restart's:
    /// out at once, since ever).
    Out(f64),
    /// Going since this time [s], for `CONE_FADE_S`: drawn as they lie, out of reach.
    Going(f64),
}

/// A coast run under way: the car's class and parameters at the start, the splits
/// passed, the real time it took, what happened on the way.
#[derive(Clone, Debug)]
struct Live {
    /// The set-up at the start line (the splits compare against its records).
    class: Class,
    params: String,
    splits: Vec<Split>,
    wall: f64,
    autodrive: bool,
    /// The input aid was on at some time of the run.
    aids: bool,
    /// The car's parameters, options or road differed from the start's on some frame.
    changed: bool,
}

/// What a frame brings beside the physics (the game; the tests pass `Frame::default()`).
#[derive(Clone, Copy, Debug, Default)]
pub struct Frame {
    /// Autodrive is on.
    pub autodrive: bool,
    /// Real time of this frame while not paused [s] (0: not counted).
    pub wall_dt: f64,
    /// The reset key (R) was pressed on a place (`ResetAsk`).
    pub reset: bool,
}

impl Runs {
    /// An empty set, not saving, the default driver, no last name (tests and tool runs).
    pub fn for_tests_or_tools() -> Runs {
        let keys = crate::keymap::KeyMap::default();
        Runs {
            courses: Vec::new(),
            run: None,
            bests: courses::Bests::default(),
            persist: false,
            last_tick: None,
            last_pos: None,
            was_on: None,
            out_since: None,
            cones: Vec::new(),
            hud: Vec::new(),
            session: None,
            still_since: None,
            last_name: None,
            shown: Vec::new(),
            now: 0.0,
            note: None,
            built: None,
            coast: None,
            records: Records::default(),
            driver: road_records::DEFAULT_DRIVER.to_string(),
            live: None,
            along: None,
            coast_best: None,
            coast_record: None,
            split_gap: None,
            off_route: None,
            restart_key: keys.first(crate::keymap::Action::RestartRun),
            next_scene_key: keys.first(crate::keymap::Action::NextScene),
            hint_spots: Vec::new(),
        }
    }

    #[cfg(test)]
    pub fn for_tests() -> Runs {
        Runs::for_tests_or_tools()
    }

    /// The driver's name from the drawer: used from now on for the coast road's records
    /// and offered by the next "Who's driving?" (one name, one file), and saved (game
    /// runs).
    pub fn set_driver(&mut self, name: &str) -> Result<(), String> {
        self.driver = road_records::clean_name(name);
        self.last_name = prompt_name(&self.driver);
        if self.persist {
            road_records::save_driver(&self.driver)?;
        }
        Ok(())
    }
}

/// The driver's name as "Who's driving?" offers it: its prompt form (one line, at most
/// the prompt's 12 characters, `name_prompt::clean_name`), none for the records'
/// placeholder (`road_records::DEFAULT_DRIVER`, "Player": no name given).
///
/// One name, two rules: the name kept (`Runs::driver`, `driver.json`) follows the
/// records' rule (one line, up to 24 characters); the prompt shows and gives back at
/// most 12. A longer name from the Records tab is offered cut, and kept whole when the
/// prompt is confirmed unchanged (`answer`); a changed answer is the name from then on.
pub fn prompt_name(driver: &str) -> Option<String> {
    if driver == road_records::DEFAULT_DRIVER {
        None
    } else {
        crate::name_prompt::clean_name(driver)
    }
}

/// The car's class for the records: its key and name, what is fitted (its options but
/// paint and roof, in the drawer's words), the input aid, the road's state.
pub fn class_of(sim: &crate::sim::Sim) -> Class {
    use crate::cars::options::{self, Role};
    let kind = sim.kind;
    let fit: Vec<String> = kind
        .def()
        .options
        .iter()
        .enumerate()
        .filter(|(_, o)| !matches!(o.role, Role::Paint | Role::Roof))
        .filter_map(|(i, o)| {
            let c = options::current(sim, i)?;
            let name = options::choices(sim, i).get(c)?.0.clone();
            Some(format!("{} {}", o.label.to_lowercase(), name))
        })
        .collect();
    let mut road = Vec::new();
    if let Some(r) = &sim.road {
        let k = r.terrain.roughness_scale();
        if (k - 1.0).abs() > 1e-9 {
            road.push(format!("roughness {k:.2}"));
        }
        if r.terrain.moisture() == m7_physics::Moisture::Wet {
            road.push("wet".to_string());
        }
    }
    Class {
        car: kind.key().to_string(),
        car_label: kind.label().to_string(),
        fit: fit.join(", "),
        aids: sim.shaper.traction_aid,
        road: road.join(", "),
    }
}

/// A fingerprint of the car's parameters (a setup change on the way shows as a change).
fn params_print(sim: &crate::sim::Sim) -> String {
    let mut h = road_course::Fnv::default();
    h.str(&format!("{:?}", sim.car.params()));
    h.hex()
}

/// Why a finished coast run is not a record (None: it is one). `skipped`: splits never
/// crossed; `clock`: its time [s].
pub fn coast_verdict(
    skipped: u32,
    autodrive: bool,
    same_car: bool,
    clock: f64,
    wall: f64,
) -> Option<String> {
    if skipped > 0 {
        let s = if skipped == 1 { "" } else { "S" };
        return Some(format!("{skipped} SPLIT{s} MISSED"));
    }
    if autodrive {
        return Some("AUTODRIVE".into());
    }
    if !same_car {
        return Some("SETUP CHANGED ON THE WAY".into());
    }
    if wall > 0.0 && (clock < SLOWED * wall || wall - clock > MAX_LOST) {
        return Some(format!(
            "CLOCK SLOWED ({:.0} % of real time: frame rate too low)",
            100.0 * clock / wall
        ));
    }
    None
}

/// What the run sees of the car now.
pub fn observe(sim: &crate::sim::Sim) -> Obs {
    let pose = sim.car.chassis_pose();
    let f = pose.rotation * m7_physics::nalgebra::Vector3::x();
    let h = f.x.hypot(f.z).max(1e-9);
    let fwd = [f.x / h, f.z / h];
    let nose_x = sim
        .kind
        .shape()
        .pieces
        .iter()
        .map(|p| p.1)
        .fold(f64::MIN, f64::max);
    let p = [pose.translation.x, pose.translation.z];
    let v = sim.car.velocity();
    Obs {
        t: sim.ticks as f64 * crate::sim::DT,
        pos: p,
        nose: [p[0] + fwd[0] * nose_x, p[1] + fwd[1] * nose_x],
        fwd,
        speed: v.x.hypot(v.z),
    }
}

/// The course's cones as the run sees them, into `out`: moved from the spot [m], axis up
/// component (a cone that is not out: on its spot, upright).
pub fn cone_states(sim: &crate::sim::Sim, c: &Course, out: &mut Vec<(f64, f64)>) {
    out.clear();
    out.extend(c.cones.iter().enumerate().map(|(k, spot)| {
        let i = c.cone_offset + k;
        match sim.cones.get(i).filter(|_| sim.cones_out[i]) {
            Some(cone) => {
                let moved = (cone.x.x - spot[0]).hypot(cone.x.z - spot[1]);
                let up = (cone.q * m7_physics::nalgebra::Vector3::y()).y;
                (moved, up)
            }
            None => (0.0, 1.0),
        }
    }));
}

/// How long the car may be out of its place (in the lot, or between places) before its
/// run ends [s] (a choice: long enough to run wide off the track and come back).
pub const OUT_S: f64 = 10.0;
/// Cones nearer the car than this are left as they lie when a run or lap starts [m] (a
/// choice: clear of any car's body and wheels).
pub const KEEP_CONES: f64 = 5.0;

/// Which run follows: `None` to keep the one there is, `Some(place)` for a fresh run in
/// that place or none. `here`: the place the car is in; `now`: the run's place; `busy`:
/// the run's clock is going; `jumped`: a teleport, reset or new car; `out_since`: since
/// when the car has been out of the run's place; `t`: sim time.
///
/// Out of the run's place (in the lot, or in the other place while the clock is going:
/// a wide line past the yard's slalom can touch the loop's ground) the run goes on for
/// `OUT_S`, then ends, and a run in the place the car is in, if any, starts.
pub fn follow(
    here: Option<usize>,
    now: Option<usize>,
    busy: bool,
    jumped: bool,
    out_since: &mut Option<f64>,
    t: f64,
) -> Option<Option<usize>> {
    if jumped {
        *out_since = None;
        return Some(here);
    }
    match now {
        None => here.map(Some),
        Some(k) if here == Some(k) => {
            *out_since = None;
            None
        }
        // Into the other place, the clock not going: a run there at once.
        Some(_) if here.is_some() && !busy => {
            *out_since = None;
            Some(here)
        }
        Some(_) => {
            let since = *out_since.get_or_insert(t);
            (t - since > OUT_S).then(|| {
                *out_since = None;
                here
            })
        }
    }
}

/// Whether a place's challenge cones are out, and how far they have faded in (0..1: 1
/// out and standing in full; falling again while they go). `None`: not there.
pub fn cones_out(runs: &Runs, place: Place) -> Option<f64> {
    let k = runs.courses.iter().position(|c| c.place == place)?;
    let part = |since: f64| ((runs.now - since) / courses::CONE_FADE_S).clamp(0.0, 1.0);
    match *runs.shown.get(k)? {
        ConesShown::Away => None,
        ConesShown::Out(t) => Some(part(t)),
        ConesShown::Going(t) => Some(1.0 - part(t)),
    }
}

/// A place's start marker (the light over its start box and the board beside it): how
/// much of it shows (0..1) and whether it pulses. It shows while no run is under way
/// there, pulses with the car stopped in the box, goes as the cones come out after the
/// start, and is back after the finish.
pub fn start_marker(runs: &Runs, place: Place) -> (f64, bool) {
    let run = runs
        .run
        .as_ref()
        .filter(|(k, _)| runs.courses[*k].place == place)
        .map(|r| &r.1);
    match run.map(|r| (r.phase, r.arming)) {
        None | Some((Phase::Idle | Phase::Done, _)) => (1.0, false),
        Some((Phase::Ready, None)) => (1.0, true),
        Some((Phase::Ready, Some(t))) => (
            1.0 - ((runs.now - t) / courses::CONE_FADE_S).clamp(0.0, 1.0),
            false,
        ),
        Some((Phase::Armed | Phase::Running, _)) => (0.0, false),
    }
}

/// Brings each place's cones out or takes them away, after a step. They come out, fresh
/// on their spots, when the start is pressed (`Run::arming`), and stay while the run
/// that was started goes on, and after its finish for as long as the car is in the
/// place; then (the car out of the place's bounds, or the run ended: a teleport, a new
/// car, too long away) they go over `CONE_FADE_S`, out of reach from its beginning, and
/// are put back on their spots at its end. A new start with cones still lying from the
/// run before puts them back at once and brings them out afresh.
fn sync_cones(runs: &mut Runs, sim: &mut crate::sim::Sim, pos: [f64; 2]) {
    runs.shown.resize(runs.courses.len(), ConesShown::Away);
    for (k, c) in runs.courses.iter().enumerate() {
        let range = c.cone_offset..c.cone_offset + c.cones.len();
        let run = runs.run.as_ref().filter(|r| r.0 == k).map(|r| &r.1);
        let keep = run.is_some_and(|r| {
            r.entrant.is_some()
                && (c.holds(pos) || matches!(r.phase, Phase::Armed | Phase::Running))
        });
        let shown = &mut runs.shown[k];
        match (*shown, run.and_then(|r| r.arming)) {
            (s, Some(t)) if s != ConesShown::Out(t) => {
                sim.set_cones_out(range, true);
                *shown = ConesShown::Out(t);
            }
            (ConesShown::Out(_), None) if !keep => {
                sim.set_cones_out(range, false);
                *shown = ConesShown::Going(runs.now);
            }
            (ConesShown::Going(t), None) if runs.now - t >= courses::CONE_FADE_S => {
                sim.reset_cones_in(range, [f64::INFINITY; 2], 0.0);
                *shown = ConesShown::Away;
            }
            _ => {}
        }
    }
}

fn new_run(runs: &Runs, k: usize) -> Option<(usize, Run)> {
    Some((k, Run::new(&runs.courses[k])))
}

/// The start pressed: the place whose prompt to open, only with a run standing in its
/// start box (`Ready`, or `Armed` to give a new name) and the car still.
pub fn start_pressed(runs: &Runs) -> Option<Place> {
    let (k, run) = runs.run.as_ref()?;
    (matches!(run.phase, Phase::Ready | Phase::Armed) && run.speed() < courses::STOPPED)
        .then(|| runs.courses[*k].place)
}

/// Arms the run under `name` (`None`: no name). False, and nothing changed, without a run
/// in `Ready` or `Armed`. The last name is not touched: that is the prompt's (`answer`).
pub fn arm(runs: &mut Runs, name: Option<String>) -> bool {
    let Some((_, run)) = runs.run.as_mut() else {
        return false;
    };
    if !run.arm(Entrant { name }) {
        return false;
    }
    // A start: the cards of the run before go.
    runs.hud.push(HudEvent::Clear);
    true
}

/// The prompt's answer: the run armed under `name` (`arm`, so the cones fade in from
/// now), and `name` the last name, none too after a name blanked (as `driver.json` then
/// says), so the next prompt offers it. False, and nothing changed, if the run cannot be
/// armed.
pub fn answer(runs: &mut Runs, name: Option<String>) -> bool {
    if !arm(runs, name.clone()) {
        return false;
    }
    // (One driver's name: the coast road's records go under it too. Confirmed as offered,
    // a longer name from the Records tab stays whole: `prompt_name`.)
    if name.is_none() || name != prompt_name(&runs.driver) {
        runs.driver = road_records::clean_name(name.as_deref().unwrap_or(""));
    }
    runs.last_name = name;
    true
}

/// One update after the physics (or a restart): pure apart from the resource (the tests;
/// the game passes its frame, `step_with`).
#[cfg(test)]
pub fn step(runs: &mut Runs, sim: &mut crate::sim::Sim, restart: bool) {
    step_with(runs, sim, restart, Frame::default());
}

/// The courses of the scene the car is in: the lot's two, the coast road's when the
/// scene has it, else none. What the scene before left goes with it: the run, its cones'
/// state, the visit with no summary, and the cards on screen (once, if a run was seen:
/// the pop-ups are gone within their 1.5 s).
fn build_courses(runs: &mut Runs, sim: &crate::sim::Sim) {
    if runs.live.is_some() && runs.built.is_some() {
        info!("timed run: ended, the scene changed");
    }
    runs.built = Some(sim.scene_gen);
    runs.run = None;
    runs.was_on = None;
    runs.note = None;
    runs.live = None;
    runs.coast = None;
    runs.coast_best = None;
    runs.coast_record = None;
    runs.split_gap = None;
    runs.along = None;
    runs.off_route = None;
    runs.hint_spots.clear();
    runs.courses.clear();
    runs.shown.clear();
    runs.session = None;
    runs.still_since = None;
    runs.out_since = None;
    runs.last_pos = None;
    runs.hud.clear();
    if runs.last_tick.take().is_some() {
        runs.hud.push(HudEvent::Clear);
    }
    match &sim.road {
        // (the world scene has no road scene and no courses yet)
        None if !sim.in_lot() => {}
        None => runs.courses = courses::courses(sim.layout.lot_cones),
        Some(road) => match road_course::resolve(&road.scene, &road.terrain) {
            Ok(r) => {
                info!("timed run: {}", r.describe());
                for (n, why) in &r.dropped {
                    info!("timed run: split {n} left out: {why}");
                }
                runs.courses = vec![road_course::course(&r, &road.terrain)];
                runs.hint_spots = r.mouths.iter().flat_map(|m| m.cones.clone()).collect();
                info!(
                    "timed run: {} side roads meet the route, {} cones across them while a run is going ({} ends beside the route left open)",
                    r.mouths.len(),
                    runs.hint_spots.len(),
                    r.beside
                );
                runs.coast = Some(r);
                note_coast_bests(runs, sim);
            }
            Err(e) => debug!("no timed run on this scene: {e}"),
        },
    }
}

/// One update after the physics (or a restart), with what the frame brings (the reset
/// key (R) pressed on a place among it: `ResetAsk`).
pub fn step_with(runs: &mut Runs, sim: &mut crate::sim::Sim, restart: bool, frame: Frame) {
    if runs.built != Some(sim.scene_gen) {
        build_courses(runs, sim);
        // (debug and pictures: `M7_HINT_CONES=1` puts the route hints out with no run
        // going, until a run starts and ends)
        if std::env::var("M7_HINT_CONES").is_ok_and(|v| v.trim() == "1") {
            sim.put_out_hint_cones(&runs.hint_spots);
        }
    }
    if runs.courses.is_empty() {
        runs.run = None;
        if frame.reset {
            sim.reset_in_place();
        }
        return;
    }
    let o = observe(sim);
    let coast = runs.coast.is_some();
    let stamp = (sim.resets, sim.car_gen, sim.scene_gen);
    if runs.was_on.is_some_and(|w| w.1 != stamp) {
        runs.was_on = None;
    }
    if let Some(b) = runs
        .courses
        .iter()
        .find(|c| c.holds(o.pos))
        .and_then(|c| c.line_at(o.pos))
    {
        runs.was_on = Some((b, stamp));
    }
    if frame.reset {
        reset_on_course(runs, sim, o.pos);
        return;
    }
    // On the coast road: how far along the course, and whether on the route at all.
    // (The whole scene is the coast run's place: off the route it goes on.)
    runs.along = None;
    runs.off_route = None;
    if let (Some(c), Some(road)) = (&runs.coast, &sim.road) {
        if let Some((s, d, _)) = road.terrain.nearest_on(0, o.pos[0], o.pos[1]) {
            runs.along = Some(c.along(s));
            runs.off_route = (d.abs() > road_course::OFF_ROUTE).then_some(d.abs());
        }
    }
    if restart {
        runs.now = o.t;
        let k = runs
            .run
            .as_ref()
            .map(|r| r.0)
            .or_else(|| here_of(runs, o.pos));
        if let Some(k) = k {
            // The cards showing go; the visit's laps are summed up once.
            runs.hud.push(HudEvent::Clear);
            end_visit(runs);
            if let (Some(c), Some(road)) = (&runs.coast, sim.road.clone()) {
                let (p, yaw, level) = road_course::home(&road.terrain, c);
                sim.teleport_level(p, yaw, level);
            } else {
                let (p, yaw) = runs.courses[k].home;
                sim.teleport(p, yaw);
            }
            sim.reset_cones();
            if runs.live.is_some() {
                info!("timed run: ended, restarted with the restart key");
            }
            sim.take_in_hint_cones();
            runs.note = None;
            runs.live = None;
            runs.split_gap = None;
            // Back in the box: armed again under the same entrant, if the run had one
            // (the coast road's never has: its line starts it).
            let entrant = runs.run.as_ref().and_then(|r| r.1.entrant.clone());
            runs.run = match entrant {
                Some(e) => Some((k, Run::armed(&runs.courses[k], e))),
                None => new_run(runs, k),
            };
            runs.last_tick = None;
            runs.last_pos = None;
            runs.out_since = None;
            // The cones back at once, no fade: out and standing for a run armed again,
            // away for one nobody started. (The other place's go as for any run left.)
            let c = &runs.courses[k];
            let armed = runs.run.as_ref().is_some_and(|r| r.1.phase == Phase::Armed);
            sim.set_cones_out(c.cone_offset..c.cone_offset + c.cones.len(), armed);
            runs.shown.resize(runs.courses.len(), ConesShown::Away);
            runs.shown[k] = if armed {
                ConesShown::Out(f64::NEG_INFINITY)
            } else {
                ConesShown::Away
            };
            sync_cones(runs, sim, o.pos);
            if coast {
                note_coast_bests(runs, sim);
            }
            runs.was_on = None;
        }
        return;
    }
    // New physics only (paused, replaying, frozen: nothing to see).
    let key = (
        sim.ticks,
        sim.resets,
        sim.car_gen,
        sim.scene_gen,
        sim.resets_in_place,
    );
    if runs.last_tick.is_some_and(|l| l.0 == key.0) {
        return;
    }
    // A teleport, a reset or a new car ends the run (the restart key starts a new one);
    // on the coast road a reset in place does not (`coast_reset`).
    let prev = runs.last_tick.replace(key);
    let last_pos = runs.last_pos.replace(o.pos);
    let moved = prev.is_some_and(|l| l.1 != key.1 || l.2 != key.2 || l.3 != key.3);
    runs.now = o.t;
    if runs.note.as_ref().is_some_and(|n| o.t > n.1) {
        runs.note = None;
    }
    let in_place = coast
        && moved
        && prev.is_some_and(|l| {
            coast_reset(
                key.1.wrapping_sub(l.1),
                key.4.wrapping_sub(l.4),
                l.2 != key.2 || l.3 != key.3,
            )
        })
        // (Put down on another leg of the route, a hairpin's next one: a jump, not a reset.)
        && runs
            .along
            .is_some_and(|a| (a - along_at(runs, sim, last_pos)).abs() <= RESET_ALONG);
    if in_place {
        let along = runs.along.unwrap_or(0.0);
        if let Some((_, run)) = runs.run.as_mut() {
            run.forget_last();
            if run.phase == Phase::Running {
                info!(
                    "timed run: car reset at km {:.2} of the run, {}: the clock goes on",
                    along / 1000.0,
                    courses::clock_text(run.clock())
                );
            }
        }
    }
    let jumped = moved && !in_place;
    advance(runs, sim, o, jumped, prev, last_pos, frame);
    sync_cones(runs, sim, o.pos);
}

/// The course the car is in: on the coast road the whole scene is the coast run's.
fn here_of(runs: &Runs, pos: [f64; 2]) -> Option<usize> {
    if runs.coast.is_some() {
        Some(0)
    } else {
        runs.courses.iter().position(|c| c.holds(pos))
    }
}

/// The run followed and updated for one observation (`step_with`). `prev`: the tick seen
/// before; `last_pos`: where the car was then.
fn advance(
    runs: &mut Runs,
    sim: &mut crate::sim::Sim,
    o: Obs,
    jumped: bool,
    prev: Option<(u64, u32, u32, u32, u32)>,
    last_pos: Option<[f64; 2]>,
    frame: Frame,
) {
    let coast = runs.coast.is_some();
    let here = here_of(runs, o.pos);
    let now = runs.run.as_ref().map(|r| r.0);
    let busy = runs
        .run
        .as_ref()
        .is_some_and(|r| r.1.phase == Phase::Running);
    if jumped {
        // Back to the start, a reset or a new car: the cards showing (a yard finish card
        // up to 20 s) go at once, before any summary this queues, which then shows.
        runs.hud.push(HudEvent::Clear);
    }
    // Why a coast run under way ends here (None: it goes on).
    let ended = (coast && busy && jumped).then(|| {
        // (The back-to-start key puts the car at the run's start or the scene's, both
        // before the start line.)
        let home = runs.along.is_some_and(|a| a <= 0.0);
        if prev.is_some_and(|l| l.2 != sim.car_gen) {
            "car changed"
        } else if home {
            "car put back at the start"
        } else {
            "car moved"
        }
    });
    if let Some(next) = follow(here, now, busy, jumped, &mut runs.out_since, o.t) {
        if let (Some(why), Some((_, run))) = (ended, runs.run.as_ref()) {
            info!(
                "timed run: ended at km {:.2} of the run after {}: {why}",
                along_at(runs, sim, last_pos) / 1000.0,
                courses::clock_text(run.now - run.t0)
            );
        }
        if coast {
            runs.note = ended.map(|why| (format!("{ENDED}: {why}"), o.t + ENDED_NOTE_S));
            runs.live = None;
            runs.split_gap = None;
            if busy {
                sim.take_in_hint_cones();
            }
        }
        // The run is left (out of its place too long, a teleport, a reset, a new car):
        // the visit's laps are summed up.
        end_visit(runs);
        runs.run = next.and_then(|k| new_run(runs, k));
        if coast {
            note_coast_bests(runs, sim);
        }
    }
    if let Some(live) = runs.live.as_mut() {
        live.wall += frame.wall_dt;
        live.autodrive |= frame.autodrive;
        live.aids |= sim.shaper.traction_aid;
        if !live.changed {
            let now = class_of(sim);
            live.changed = live.params != params_print(sim)
                || now.car != live.class.car
                || now.fit != live.class.fit
                || now.road != live.class.road;
        }
    }
    let Some((k, run)) = runs.run.as_mut() else {
        return;
    };
    let course = &runs.courses[*k];
    let mut cones = std::mem::take(&mut runs.cones);
    cone_states(sim, course, &mut cones);
    let events = run.update(course, o, &cones);
    if events.contains(&Event::Started) {
        // A new run or lap: the place's cones up again, away from the car.
        let r = course.cone_offset..course.cone_offset + course.cones.len();
        sim.reset_cones_in(r, o.pos, KEEP_CONES);
        cone_states(sim, course, &mut cones);
        run.take_cones(&cones);
    }
    runs.cones = cones;
    if coast {
        if coast_events(runs, sim, &events, o, frame) && runs.persist {
            if let Err(e) = runs.records.save(&Records::file()) {
                warn!("{e}");
            }
        }
        return;
    }
    let save = take_events(runs, events, sim.kind.key());
    note_still(runs, o.speed, o.t);
    if save && runs.persist {
        if let Err(e) = runs.bests.save(&courses::Bests::file()) {
            warn!("{e}");
        }
    }
}

/// The coast run's events of one step: its start (the route hints out, what the run
/// starts with noted), its splits (the readout's note and the gap to the reference run)
/// and its finish (judged by `coast_verdict`, noted in the records). Whether the records
/// changed (to save).
fn coast_events(
    runs: &mut Runs,
    sim: &mut crate::sim::Sim,
    events: &[Event],
    o: Obs,
    frame: Frame,
) -> bool {
    if events.is_empty() {
        return false;
    }
    let Some(c) = runs.coast.clone() else {
        return false;
    };
    let mut save = false;
    for e in events {
        match e {
            Event::Started => {
                info!(
                    "timed run: started at {} ({}, {:.2} km, {} splits), {}",
                    c.start.name,
                    c.version,
                    c.length() / 1000.0,
                    c.splits.len(),
                    sim.kind.label()
                );
                sim.put_out_hint_cones(&runs.hint_spots);
                runs.note = None;
                runs.split_gap = None;
                runs.live = Some(Live {
                    class: class_of(sim),
                    params: params_print(sim),
                    splits: Vec::new(),
                    wall: 0.0,
                    autodrive: frame.autodrive,
                    aids: sim.shaper.traction_aid,
                    changed: false,
                });
            }
            Event::Passed { step, time } => {
                let Some(live) = runs.live.as_mut() else {
                    continue;
                };
                let Some(p) = c.splits.get(*step) else {
                    continue;
                };
                let sp = Split {
                    name: p.name.clone(),
                    m: p.m,
                    t: *time,
                };
                let gap = runs
                    .records
                    .reference(&live.class, &c.version, &c.start.name)
                    .and_then(|r| road_records::split_gap(r, &c.start.name, &sp));
                let mut text = format!("{}  {}", p.name.to_uppercase(), courses::clock_text(*time));
                if let Some(g) = gap {
                    text += &format!("  {}", road_records::gap_text(g));
                }
                info!(
                    "timed run: split {}/{} {} at km {:.2}: {}",
                    step + 1,
                    c.splits.len(),
                    p.name,
                    p.m / 1000.0,
                    text
                );
                runs.note = Some((text, o.t + SPLIT_NOTE_S));
                runs.split_gap = gap;
                live.splits.push(sp);
            }
            Event::Finished { time, skipped, .. } => {
                let time = *time;
                sim.take_in_hint_cones();
                runs.split_gap = None;
                let Some(live) = runs.live.take() else {
                    continue;
                };
                let same = !live.changed;
                let text = match coast_verdict(*skipped, live.autodrive, same, time, live.wall) {
                    Some(why) => {
                        format!("FINISH {}  NOT A RECORD: {why}", courses::clock_text(time))
                    }
                    None => {
                        let date = road_records::today();
                        save |= runs.records.note_course(&c, &date);
                        let n = runs.records.note_run(road_records::Record {
                            course: road_course::SCENE_KEY.to_string(),
                            start: c.start.name.clone(),
                            version: c.version.clone(),
                            scene: c.scene.clone(),
                            driver: runs.driver.clone(),
                            class: road_records::Class {
                                aids: live.class.aids || live.aids,
                                ..live.class
                            },
                            time,
                            splits: live.splits,
                            date,
                            game: env!("CARGO_PKG_VERSION").to_string(),
                        });
                        save |= n.kept;
                        let tag = match n.class_best {
                            None => "  FIRST RECORD".to_string(),
                            Some(b) if time < b => {
                                format!("  RECORD  {}", road_records::gap_text(time - b))
                            }
                            Some(b) if n.kept => {
                                format!("  PERSONAL BEST  {}", road_records::gap_text(time - b))
                            }
                            Some(b) => format!("  {}", road_records::gap_text(time - b)),
                        };
                        format!("FINISH {}{tag}", courses::clock_text(time))
                    }
                };
                info!("timed run: finish line at {}: {text}", c.finish.name);
                runs.note = Some((text, o.t + FINISH_NOTE_S));
            }
            Event::Reached(_) | Event::Penalty(_) => {}
        }
    }
    if save {
        note_coast_bests(runs, sim);
    }
    save
}

/// Whether the car's move since the last tick was only resets in place (the reset key),
/// which a coast run goes on across: `resets` teleports and resets, `in_place` resets in
/// place among them, `new_gen` a new car or scene.
pub fn coast_reset(resets: u32, in_place: u32, new_gen: bool) -> bool {
    resets > 0 && resets == in_place && !new_gen
}

/// Along the coast course at `p` [m] (0 off it).
fn along_at(runs: &Runs, sim: &crate::sim::Sim, p: Option<[f64; 2]>) -> f64 {
    let (Some(c), Some(road), Some(p)) = (&runs.coast, &sim.road, p) else {
        return 0.0;
    };
    road.terrain
        .nearest_on(0, p[0], p[1])
        .map_or(0.0, |(s, _, _)| c.along(s))
}

/// The coast course's best for the car as it is now (its class) and the course's record
/// across the classes, on the course as it is now: for the readout.
fn note_coast_bests(runs: &mut Runs, sim: &crate::sim::Sim) {
    let Some(c) = runs.coast.as_ref() else {
        runs.coast_best = None;
        runs.coast_record = None;
        return;
    };
    runs.coast_best = runs.records.best(&class_of(sim), &c.version).cloned();
    runs.coast_record = runs
        .records
        .runs
        .iter()
        .filter(|r| r.version == c.version)
        .min_by(|a, b| a.time.total_cmp(&b.time))
        .cloned();
}

/// R on a place: to the place's safe spot nearest the car (none past a line the run has
/// not crossed), a penalty if its clock runs; the run goes on (the move ends nothing and
/// crosses no line). Off the places: as anywhere else.
fn reset_on_course(runs: &mut Runs, sim: &mut crate::sim::Sim, at: [f64; 2]) {
    let Some(k) = runs.courses.iter().position(|c| c.holds(at)) else {
        sim.reset_in_place();
        return;
    };
    let course = &runs.courses[k];
    let run = runs.run.as_mut().filter(|r| r.0 == k).map(|r| &mut r.1);
    let step = run
        .as_ref()
        .filter(|r| r.phase == Phase::Running)
        .map(|r| r.step);
    // (The cones out: one put away before a start is not in the way.)
    let cones: Vec<[f64; 2]> = (course.cone_offset..course.cone_offset + course.cones.len())
        .filter(|&i| sim.cones_out.get(i).copied().unwrap_or(true))
        .filter_map(|i| sim.cones.get(i))
        .map(|c| [c.x.x, c.x.z])
        .collect();
    let spot = course.safe_spot(at, step, &cones, runs.was_on.map(|w| w.0));
    match spot {
        Some((p, yaw, _)) => sim.teleport(p, yaw),
        None => sim.reset_in_place(),
    }
    let own = run.is_some();
    // (Its penalty's pop-up and the total clock: as any penalty's.)
    if let Some(Event::Penalty(p)) = run.and_then(Run::reset) {
        runs.hud.push(HudEvent::Penalty(p));
    }
    // Not a jump: the run goes on. Its grace timer (the car out of its place) starts
    // again only when the car was put back in the run's own place: a run elsewhere keeps
    // counting, so it still ends.
    runs.last_tick = Some((
        sim.ticks,
        sim.resets,
        sim.car_gen,
        sim.scene_gen,
        sim.resets_in_place,
    ));
    runs.last_pos = Some(observe(sim).pos);
    if own {
        runs.out_since = None;
    }
}

/// For tests: the run of the place the car is in, armed at once under no name (as a
/// start answered, without the prompt and the cones' second); nothing when the car is in
/// no place or the run there is already under way.
#[cfg(test)]
pub fn arm_here(runs: &mut Runs, sim: &mut crate::sim::Sim) {
    step_with(runs, sim, false, Frame::default());
    if let Some((k, run)) = runs.run.as_mut() {
        if matches!(run.phase, Phase::Idle | Phase::Ready) {
            *run = Run::armed(&runs.courses[*k], courses::Entrant::default());
        }
    }
}

/// The run's events of one step taken in: the bests and the furthest station noted, the
/// loop's laps kept in the visit (`Runs::session`, begun at the first start), and what
/// the HUD shows queued (`Runs::hud`): a pop-up per penalty, the yard's finish card, the
/// loop's lap card. A finish is judged once, here, against the bests as they were before
/// it (`results::verdict`); its card shows them as they are after it. Whether the bests
/// changed (to save).
pub fn take_events(runs: &mut Runs, events: Vec<Event>, car: &str) -> bool {
    let Some((k, run)) = runs.run.as_ref() else {
        return false;
    };
    let course = &runs.courses[*k];
    let (place, laps) = (course.place, course.laps);
    let mut save = false;
    for e in events {
        match e {
            Event::Started => {
                if laps && runs.session.is_none() {
                    runs.session = Some(Session::new(place, car));
                    runs.still_since = None;
                }
            }
            Event::Penalty(p) => runs.hud.push(HudEvent::Penalty(p)),
            // (The coast road's splits: `coast_events`.)
            Event::Passed { .. } => {}
            Event::Reached(st) => save |= runs.bests.note_reached(place, car, st),
            Event::Finished {
                time,
                skipped,
                counts,
                ..
            } => {
                let finish = courses::Finish {
                    driving: time,
                    counts,
                    skipped,
                    name: run.entrant.as_ref().and_then(|e| e.name.clone()),
                    date: results::today(),
                };
                let car_before = runs.bests.get(place, car);
                let record_before = runs.bests.record(place);
                let v = results::verdict(&car_before, record_before.as_ref(), &finish);
                save |= runs.bests.note_finish(place, car, &finish, run.furthest);
                if laps {
                    let session = runs.session.get_or_insert_with(|| Session::new(place, car));
                    let visit_best = session.best().map(|l| l.total());
                    let lap = Lap {
                        n: session.laps.len() as u32 + 1,
                        driving: time,
                        counts,
                        skipped,
                        splits: run.last_splits.clone(),
                    };
                    let tag = results::lap_tag(&v, visit_best, lap.total());
                    runs.hud.push(HudEvent::Lap(results::lap_card(&lap, tag)));
                    session.push(lap);
                } else {
                    let card = results::finish_card(
                        place,
                        car,
                        &finish,
                        &v,
                        &runs.bests.get(place, car),
                        runs.bests.record(place).as_ref(),
                    );
                    runs.hud.push(HudEvent::Finish(card));
                }
            }
        }
    }
    save
}

/// The car's speed [m/s] at sim time `t` on the loop: standing still for
/// `SUMMARY_STILL_S` with laps done since the last summary shows the visit's summary
/// (the visit goes on: more laps, another summary at the next stop).
pub fn note_still(runs: &mut Runs, speed: f64, t: f64) {
    if runs.session.is_none() || speed >= courses::STOPPED {
        runs.still_since = None;
        return;
    }
    let since = *runs.still_since.get_or_insert(t);
    if t - since >= SUMMARY_STILL_S {
        push_summary(runs);
    }
}

/// The visit to the loop ends (the run left, restarted or replaced): its summary, if
/// laps were driven since the last one shown.
pub fn end_visit(runs: &mut Runs) {
    push_summary(runs);
    runs.session = None;
    runs.still_since = None;
}

/// Queues the visit's summary card if it has laps not yet summed up.
fn push_summary(runs: &mut Runs) {
    let Some(session) = runs.session.as_mut() else {
        return;
    };
    let Some(sum) = session.take_summary() else {
        return;
    };
    let (place, car) = (session.place, session.car.clone());
    let card = results::summary_card(
        place,
        &sum,
        &car,
        &runs.bests.get(place, &car),
        runs.bests.record(place).as_ref(),
    );
    runs.hud.push(HudEvent::Summary(card));
}

pub(crate) fn update_runs(
    mut runs: ResMut<Runs>,
    mut sim: ResMut<SimRes>,
    mut ask: ResMut<RestartAsk>,
    mut reset_ask: ResMut<ResetAsk>,
    mut start: ResMut<StartAsk>,
    mut prompt: ResMut<crate::name_prompt::NamePrompt>,
    mut flags: ResMut<crate::UiFlags>,
    real: Option<Res<Time<Real>>>,
) {
    let live = !flags.paused && !flags.frozen;
    let restart = std::mem::take(&mut ask.0) && live;
    let frame = Frame {
        autodrive: flags.autodrive,
        wall_dt: match real {
            Some(r) if !flags.paused && !flags.frozen => r.delta_secs_f64(),
            _ => 0.0,
        },
        // (Paused too, as R off the places: the car is put down and, with a clock
        // running, the 5 s counted; the clock stays held. Note mode and replays queue
        // no R: `input`.)
        reset: std::mem::take(&mut reset_ask.0) && !flags.frozen,
    };
    step_with(&mut runs, &mut sim.0, restart, frame);
    // The start: "Who's driving?" for the place whose box the car stands still in (the
    // run is armed when it is answered).
    if std::mem::take(&mut start.0) && !flags.paused && !flags.frozen {
        if let Some(place) = start_pressed(&runs) {
            prompt.open(place, runs.last_name.clone(), &mut flags);
        }
    }
    // For pictures (`M7_ARM_AT`): the start pressed by itself, under no name.
    if arm_at().is_some_and(|t| sim.0.ticks as f64 * crate::sim::DT >= t) {
        let waiting = |r: &(usize, Run)| r.1.phase == Phase::Ready && r.1.arming.is_none();
        if runs.run.as_ref().is_some_and(waiting) {
            arm(&mut runs, None);
        }
    }
}

/// The restart's and the next scene's first keys as the Keyboard tab has them, for the
/// coast road's readout and the Records tab.
fn note_keys(mut runs: ResMut<Runs>, wheel: Option<Res<crate::wheel::WheelState>>) {
    let Some(w) = wheel else {
        return;
    };
    let k = w.keys.first(crate::keymap::Action::RestartRun);
    if runs.restart_key != k {
        runs.restart_key = k;
    }
    let k = w.keys.first(crate::keymap::Action::NextScene);
    if runs.next_scene_key != k {
        runs.next_scene_key = k;
    }
}

/// `M7_ARM_AT=S` (for pictures of a run armed: an offscreen run has nobody to press the
/// start): from `S` seconds of sim time on, a run standing ready in its start box is
/// started under no name, through `arm` as the prompt's answer is. Unset: nothing.
fn arm_at() -> Option<f64> {
    static AT: std::sync::OnceLock<Option<f64>> = std::sync::OnceLock::new();
    *AT.get_or_init(|| std::env::var("M7_ARM_AT").ok()?.trim().parse().ok())
}

/// What the readout at the top says of the run in the place the car is in.
#[derive(Clone, Debug, PartialEq)]
pub struct Readout {
    pub place: &'static str,
    /// The lap being driven (the loop, while the clock runs).
    pub lap: Option<u32>,
    /// The total: driving time plus the penalties so far.
    pub clock: String,
    /// Ahead of (negative) or behind the visit's best lap at the last split [s].
    pub gap: Option<f64>,
    /// The penalties so far by kind, "" when clean.
    pub counts: String,
    /// What to do next, or what the run is doing.
    pub state: String,
    /// This car's best here; with no time yet on the loop, the furthest station reached.
    pub car_best: Option<String>,
    /// The place's record across the cars.
    pub record: Option<String>,
    /// Lines under what to do (the coast road's: off the route, a split's time, the
    /// finish, a run ended and how to start again); none elsewhere.
    pub notes: Vec<String>,
}

#[cfg(test)]
impl Readout {
    /// All its lines as text, one under the other (the tests).
    pub fn text(&self) -> String {
        let mut first = vec![self.place.to_string()];
        first.extend(self.lap.map(|n| format!("lap {n}")));
        first.push(self.clock.clone());
        first.extend(self.gap.map(results::signed_s));
        if !self.counts.is_empty() {
            first.push(self.counts.clone());
        }
        let mut lines = vec![first.join("   "), self.state.clone()];
        lines.extend(self.notes.iter().cloned());
        lines.extend(self.car_best.iter().cloned());
        lines.extend(self.record.iter().cloned());
        lines.join("\n")
    }
}

/// How to start, shown in a place away from its start box. `key`: the start's key as
/// the player's keyboard has it (`None`: not known); `touch`: the touch layer is on.
pub fn start_hint(key: Option<&str>, touch: bool) -> String {
    match (touch, key) {
        (true, _) => "stop in the box, then Start the run in the menu".to_string(),
        (false, Some(k)) => format!("stop in the box, {k} / D-pad down to start"),
        (false, None) => "stop in the box to start".to_string(),
    }
}

/// How to start, shown standing in the start box.
pub fn ready_hint(key: Option<&str>, touch: bool) -> String {
    match (touch, key) {
        (true, _) => "Start the run in the menu".to_string(),
        (false, Some(k)) => format!("{k} / D-pad down to start"),
        (false, None) => "press start".to_string(),
    }
}

/// The readout of the run in the place the car is in (`None`: no run, the car is in
/// the lot or on a road). `car`: the driven car's key.
pub fn readout(runs: &Runs, car: &str, key: Option<&str>, touch: bool) -> Option<Readout> {
    let (k, run) = runs.run.as_ref()?;
    let c = &runs.courses[*k];
    if c.place == Place::Coast {
        return coast_readout(runs, run, touch);
    }
    let row = runs.bests.get(c.place, car);
    let running = run.phase == Phase::Running;
    let name = || results::name_or_dash(run.entrant.as_ref().and_then(|e| e.name.as_deref()));
    let state = match run.phase {
        Phase::Idle => start_hint(key, touch),
        // (While the cones come out after the start: wait for them.)
        Phase::Ready if run.arming.is_some() => "get set".to_string(),
        Phase::Ready => ready_hint(key, touch),
        Phase::Armed => match c.place {
            Place::Circuit => format!("{}: cross the line to start", name()),
            Place::Yard | Place::Coast => format!("{}: go when ready", name()),
        },
        Phase::Running => format!("next: {}", run.next_label(c)),
        Phase::Done => "finished".to_string(),
    };
    let car_best = results::best_line("car best", car, &row).or_else(|| {
        // (No time yet on the loop: how far the car has got.)
        (c.laps && row.furthest > 0).then(|| {
            let st = &c.stations[row.furthest.min(c.stations.len() - 1)];
            format!("{:<10}{st}", "furthest")
        })
    });
    Some(Readout {
        place: c.place.label(),
        lap: (c.laps && running).then_some(run.lap + 1),
        clock: courses::clock_text(run.total()),
        gap: runs
            .session
            .as_ref()
            .filter(|_| c.laps && running)
            .and_then(|s| s.gap(&run.splits)),
        counts: results::counts_text(run.counts()),
        state,
        car_best,
        record: runs
            .bests
            .record(c.place)
            .and_then(|(k, b)| results::best_line("record", &k, &b)),
        notes: Vec::new(),
    })
}

/// The readout with `readout`'s words (tests: the text of what it shows).
#[cfg(test)]
pub fn readout_text(runs: &Runs) -> Option<String> {
    readout(runs, "", Some("Y"), false).map(|r| r.text())
}

/// A distance ahead for the readout: metres under a kilometre, else km to 0.1.
fn distance_text(m: f64) -> String {
    let m = m.max(0.0);
    if m < 1000.0 {
        format!("{:.0} m", (m / 10.0).round() * 10.0)
    } else {
        format!("{:.1} km", m / 1000.0)
    }
}

/// A coast record as a readout line: "car best  21:04.3 · Mia · city car · 17 Dec".
fn record_line(label: &str, r: &road_records::Record) -> String {
    format!(
        "{label:<10}{}",
        [
            courses::clock_text(r.time),
            r.driver.clone(),
            r.class.car_label.clone(),
            results::short_date(Some(&r.date)),
        ]
        .join(" · ")
    )
}

/// The coast road's readout: shown near the start before the run, then all the way.
fn coast_readout(runs: &Runs, run: &Run, touch: bool) -> Option<Readout> {
    let c = runs.coast.as_ref()?;
    let along = runs.along?;
    let note = runs.note.as_ref().filter(|n| n.1 >= runs.now).map(|n| &n.0);
    let mut notes = Vec::new();
    // (The clock: the coast road has no penalty seconds, `Course::one_way`.)
    let mut clock = run.clock();
    let state = match run.phase {
        // Before the line (again, after a finish: back at the start).
        Phase::Idle | Phase::Ready | Phase::Armed | Phase::Done
            if (-road_course::SHOW_BEFORE..=0.0).contains(&along) =>
        {
            // (A run ended by the back-to-start key: its note under this; the car is at
            // the start already, so no word about the restart key.)
            format!(
                "{:.2} km, {} splits: start line at {} in {}",
                c.length() / 1000.0,
                c.splits.len(),
                c.start.name,
                distance_text(-along)
            )
        }
        // A run that ended on the way: the readout says so for a while (`ENDED_NOTE_S`),
        // and how to start again.
        Phase::Idle | Phase::Ready | Phase::Armed => {
            let n = note.filter(|n| n.starts_with(ENDED))?;
            clock = 0.0;
            notes.push(match (&runs.restart_key, touch) {
                (_, true) => "drive back to the start line".to_string(),
                (Some(k), false) => format!("{k} / D-pad up: restart at the start line"),
                (None, false) => "the restart key: restart at the start line".to_string(),
            });
            n.clone()
        }
        Phase::Running => {
            let to_finish = c.finish.m - along;
            match c.splits.get(run.step) {
                None if to_finish < FINISH_CALL => {
                    format!("FINISH {}  ({})", distance_text(to_finish), c.finish.name)
                }
                None => format!(
                    "next: finish at {}  {}",
                    c.finish.name,
                    distance_text(to_finish)
                ),
                Some(next) if to_finish < FINISH_CALL => format!(
                    "next: {}  {}   FINISH {}",
                    next.name,
                    distance_text(next.m - along),
                    distance_text(to_finish)
                ),
                Some(next) => format!("next: {}  {}", next.name, distance_text(next.m - along)),
            }
        }
        Phase::Done => "finished".to_string(),
    };
    if let (Some(d), Phase::Running) = (runs.off_route, run.phase) {
        notes.insert(
            0,
            format!(
                "OFF THE ROUTE ({}): back to the coast road",
                distance_text(d)
            ),
        );
    }
    // (The ended note is the state line itself.)
    if let Some(n) = note.filter(|n| !n.starts_with(ENDED) || *n != &state) {
        notes.push(n.clone());
    }
    Some(Readout {
        place: Place::Coast.label(),
        lap: None,
        clock: courses::clock_text(clock),
        gap: runs.split_gap.filter(|_| run.phase == Phase::Running),
        counts: String::new(),
        state,
        notes,
        car_best: runs.coast_best.as_ref().map(|r| record_line("car best", r)),
        record: runs.coast_record.as_ref().map(|r| record_line("record", r)),
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::courses::{Counts, Penalty, Phase};
    use crate::results::CardLine;

    fn runs() -> Runs {
        Runs::for_tests()
    }

    /// One driver's name: the Records tab's placeholder ("Player") is no name to the
    /// prompt; a Records-tab name longer than the prompt's 12 characters is offered cut
    /// and kept whole when the prompt is confirmed unchanged; a changed answer is the
    /// name from then on; no name is the placeholder again.
    #[test]
    fn the_prompt_and_the_records_share_one_name() {
        let mut r = runs();
        assert_eq!(r.driver, road_records::DEFAULT_DRIVER);
        assert_eq!(r.last_name, None);
        r.set_driver("  ").unwrap();
        assert_eq!(r.driver, road_records::DEFAULT_DRIVER);
        assert_eq!(r.last_name, None, "the placeholder is not offered");
        assert_eq!(prompt_name(road_records::DEFAULT_DRIVER), None);
        let long = "Maria Antonietta Rossi";
        r.set_driver(long).unwrap();
        assert_eq!(r.driver, long);
        let offered = r.last_name.clone().expect("offered");
        assert_eq!(offered, "Maria Antoni");
        let mut sim = crate::sim::Sim::new();
        let (p, yaw) = crate::test_yard::TestYard::shared().start("yard").unwrap();
        sim.teleport(p, yaw);
        run_for(&mut r, &mut sim, 1.0);
        assert!(answer(&mut r, Some(offered.clone())));
        assert_eq!(r.driver, long, "confirmed unchanged: kept whole");
        assert!(answer(&mut r, Some("Bo".into())));
        assert_eq!(
            (r.driver.as_str(), r.last_name.as_deref()),
            ("Bo", Some("Bo"))
        );
        assert!(answer(&mut r, None));
        assert_eq!(r.driver, road_records::DEFAULT_DRIVER);
        assert_eq!(r.last_name, None);
    }

    #[test]
    fn a_run_outlives_a_short_trip_out_of_its_place() {
        let mut out = None;
        // In place 0, running: kept.
        assert_eq!(follow(Some(0), Some(0), true, false, &mut out, 1.0), None);
        // Off the edge, into the lot: kept for `OUT_S`.
        assert_eq!(follow(None, Some(0), true, false, &mut out, 2.0), None);
        assert_eq!(
            follow(None, Some(0), true, false, &mut out, 2.0 + OUT_S),
            None
        );
        // Back in: kept, and the time out starts again next time.
        assert_eq!(follow(Some(0), Some(0), true, false, &mut out, 13.0), None);
        assert_eq!(out, None);
        // Into the other place with the clock going: out, kept for `OUT_S` too.
        assert_eq!(follow(Some(1), Some(0), true, false, &mut out, 14.0), None);
        assert_eq!(
            follow(Some(1), Some(0), true, false, &mut out, 14.0 + OUT_S + 0.1),
            Some(Some(1)),
            "then a run where the car is"
        );
        // In the lot too long: ended.
        let mut out = None;
        assert_eq!(follow(None, Some(0), true, false, &mut out, 20.0), None);
        assert_eq!(
            follow(None, Some(0), true, false, &mut out, 20.0 + OUT_S + 0.1),
            Some(None)
        );
        // Into the other place with no clock going: a run there at once.
        assert_eq!(
            follow(Some(1), Some(0), false, false, &mut out, 40.0),
            Some(Some(1))
        );
        // Into a place from the lot: a run there.
        assert_eq!(
            follow(Some(1), None, false, false, &mut out, 41.0),
            Some(Some(1))
        );
        // A teleport: a fresh run wherever the car is.
        assert_eq!(
            follow(Some(0), Some(0), true, true, &mut out, 42.0),
            Some(Some(0))
        );
    }

    #[test]
    fn the_places_meet_only_on_a_line_clear_of_the_slalom() {
        let (c, y) = (crate::circuit::BOUNDS, crate::test_yard::BOUNDS);
        // Side by side: the yard's east edge the loop's west edge, no ground shared.
        assert!(y[1] <= c[0], "circuit {c:?} yard {y:?}");
        // The slalom's cones and the line past them well clear of the loop.
        let yard = crate::test_yard::TestYard::new();
        let sl = yard.challenges.iter().find(|c| c.key == "slalom").unwrap();
        for ch in &sl.checks {
            let crate::test_yard::Check::Gate { a, b } = ch else {
                panic!()
            };
            assert!(c[0] - a[0].max(b[0]) >= 6.0, "slalom gate {a:?} {b:?}");
        }
    }

    /// The reviewer's probe: a run under way in the yard, the car carried east to the
    /// loop's edge and over it, stays the yard's run.
    #[test]
    fn a_wide_line_by_the_slalom_keeps_the_yard_run() {
        let mut sim = crate::sim::Sim::new();
        let mut r = runs();
        let y = crate::test_yard::TestYard::new();
        let (p, yaw) = y.start("yard-slalom").unwrap();
        sim.teleport(p, yaw);
        sim.tick(&Default::default());
        step(&mut r, &mut sim, false);
        assert_eq!(r.courses[r.run.as_ref().unwrap().0].place, Place::Yard);
        r.run.as_mut().unwrap().1.phase = Phase::Running;
        let carry = |sim: &mut crate::sim::Sim, x: f64, z: f64| {
            let pose = sim.car.chassis_pose();
            let o = m7_physics::nalgebra::Vector3::new(x, pose.translation.y, z);
            sim.car.set_pose(o, pose.rotation);
        };
        for x in [100.0, 101.0] {
            carry(&mut sim, x, 100.0);
            sim.tick(&Default::default());
            step(&mut r, &mut sim, false);
            let (k, run) = r.run.as_ref().unwrap();
            assert_eq!(r.courses[*k].place, Place::Yard, "at x {x}");
            assert_eq!(run.phase, Phase::Running, "at x {x}");
        }
        // Back in the yard: still the same run.
        carry(&mut sim, 97.0, 100.0);
        sim.tick(&Default::default());
        step(&mut r, &mut sim, false);
        assert_eq!(r.run.as_ref().unwrap().1.phase, Phase::Running);
    }

    #[test]
    fn restart_clears_a_run_and_a_teleport_ends_it() {
        let mut sim = crate::sim::Sim::new();
        let mut r = runs();
        // In the lot: no run.
        sim.tick(&Default::default());
        step(&mut r, &mut sim, false);
        assert!(r.run.is_none());
        // On the circuit: a run, waiting for the line.
        let c = crate::circuit::Circuit::new();
        let (p, yaw) = c.start("circuit-climb").unwrap();
        sim.teleport(p, yaw);
        sim.tick(&Default::default());
        step(&mut r, &mut sim, false);
        let (k, run) = r.run.as_mut().unwrap();
        assert_eq!(r.courses[*k].place, Place::Circuit);
        assert_eq!(run.phase, Phase::Idle);
        // Pretend it is under way, with a cone down and a gate missed.
        run.phase = Phase::Running;
        run.cones_hit = 1;
        run.missed = 1;
        let n = sim.layout.lot_cones;
        sim.cones[n].x.x += 3.0;
        // The restart: the car at the line, the cones up, a fresh run.
        step(&mut r, &mut sim, true);
        let (k, run) = r.run.as_ref().unwrap();
        assert_eq!(run.phase, Phase::Idle);
        assert_eq!(run.penalties(), 0.0);
        let home = r.courses[*k].home.0;
        let pose = sim.car.chassis_pose();
        assert!((pose.translation.x - home[0]).hypot(pose.translation.z - home[1]) < 0.5);
        assert!((sim.cones[n].x.x - sim.layout.cones[n][0]).abs() < 1e-9);
        // Driven a little, then teleported: the run starts again from nothing.
        for _ in 0..10 {
            sim.tick(&Default::default());
            step(&mut r, &mut sim, false);
        }
        r.run.as_mut().unwrap().1.phase = Phase::Running;
        sim.teleport(p, yaw);
        sim.tick(&Default::default());
        step(&mut r, &mut sim, false);
        assert_eq!(r.run.as_ref().unwrap().1.phase, Phase::Idle);
        // Back in the lot: no run.
        sim.reset_to_start();
        sim.tick(&Default::default());
        step(&mut r, &mut sim, false);
        assert!(r.run.is_none());
        // The readout follows the run.
        assert!(readout(&r, "roadster", None, false).is_none());
    }

    /// Ticks and steps until the run is `want` (at most 10 s); whether it got there.
    fn tick_until(r: &mut Runs, sim: &mut crate::sim::Sim, want: Phase) -> bool {
        for _ in 0..(10.0 / crate::sim::DT) as usize {
            sim.tick(&Default::default());
            step(r, sim, false);
            if r.run.as_ref().is_some_and(|x| x.1.phase == want) {
                return true;
            }
        }
        false
    }

    #[test]
    fn start_is_asked_only_standing_in_the_box() {
        let mut sim = crate::sim::Sim::new();
        let mut r = runs();
        // In the lot (no run): nothing to start.
        sim.tick(&Default::default());
        step(&mut r, &mut sim, false);
        assert!(r.run.is_none());
        assert_eq!(start_pressed(&r), None, "in the lot");
        // The yard: stopped at the box's centre, ready.
        let y = crate::test_yard::TestYard::shared();
        let b = y.start_box;
        let centre = [0.5 * (b[0] + b[1]), 0.5 * (b[2] + b[3])];
        let (p, yaw) = y.start("yard").unwrap();
        assert!((p[0] - centre[0]).hypot(p[1] - centre[1]) < 1e-9, "{p:?}");
        sim.teleport(p, yaw);
        assert!(
            tick_until(&mut r, &mut sim, Phase::Ready),
            "ready in the box"
        );
        assert_eq!(start_pressed(&r), Some(Place::Yard));
        // Started, the cones coming out: asked again (a new name); and armed.
        assert!(arm(&mut r, None));
        assert_eq!(r.run.as_ref().unwrap().1.phase, Phase::Ready);
        assert_eq!(start_pressed(&r), Some(Place::Yard));
        run_for(&mut r, &mut sim, courses::CONE_FADE_S + 0.01);
        assert_eq!(r.run.as_ref().unwrap().1.phase, Phase::Armed);
        assert_eq!(start_pressed(&r), Some(Place::Yard));
        // Rolling in the box (3 m/s): not asked, and the run as it was.
        sim.teleport(p, yaw);
        assert!(tick_until(&mut r, &mut sim, Phase::Ready));
        let v = m7_physics::nalgebra::Vector3::new(3.0, 0.0, 0.0);
        sim.car
            .set_motion(v, m7_physics::nalgebra::Vector3::zeros());
        sim.tick(&Default::default());
        step(&mut r, &mut sim, false);
        assert_eq!(r.run.as_ref().unwrap().1.phase, Phase::Ready);
        assert_eq!(start_pressed(&r), None, "rolling");
        // The yard finished, standing away from the box: not asked.
        let (p2, yaw2) = y.start("yard-slalom").unwrap();
        sim.teleport(p2, yaw2);
        for _ in 0..200 {
            sim.tick(&Default::default());
            step(&mut r, &mut sim, false);
        }
        r.run.as_mut().unwrap().1.phase = Phase::Done;
        sim.tick(&Default::default());
        step(&mut r, &mut sim, false);
        assert_eq!(r.run.as_ref().unwrap().1.phase, Phase::Done);
        assert_eq!(start_pressed(&r), None, "finished, away from the box");
        // The loop: ready in its box, then mid-lap.
        let c = crate::circuit::Circuit::shared();
        let (p, yaw) = c.start("circuit").unwrap();
        let sb = crate::circuit::START_BOX;
        assert!(p[0] > sb[0] && p[0] < sb[1] && p[1] > sb[2] && p[1] < sb[3]);
        sim.teleport(p, yaw);
        assert!(
            tick_until(&mut r, &mut sim, Phase::Ready),
            "ready on the loop"
        );
        assert_eq!(start_pressed(&r), Some(Place::Circuit));
        r.run.as_mut().unwrap().1.phase = Phase::Running;
        sim.tick(&Default::default());
        step(&mut r, &mut sim, false);
        assert_eq!(start_pressed(&r), None, "mid-lap");
        // Arming does nothing then.
        assert!(!arm(&mut r, Some("Anna".into())));
        assert_eq!(r.run.as_ref().unwrap().1.phase, Phase::Running);
        assert_eq!(r.last_name, None);
    }

    #[test]
    fn the_restart_keeps_the_name_and_goes_back_to_the_box() {
        let mut sim = crate::sim::Sim::new();
        let mut r = runs();
        let y = crate::test_yard::TestYard::shared();
        let b = y.start_box;
        let centre = [0.5 * (b[0] + b[1]), 0.5 * (b[2] + b[3])];
        let (p, yaw) = y.start("yard").unwrap();
        sim.teleport(p, yaw);
        assert!(tick_until(&mut r, &mut sim, Phase::Ready));
        assert!(answer(&mut r, Some("Anna".into())));
        assert_eq!(r.last_name.as_deref(), Some("Anna"));
        // Under way, somewhere else in the yard, a cone down.
        let (p2, yaw2) = y.start("yard-slalom").unwrap();
        {
            let run = &mut r.run.as_mut().unwrap().1;
            run.phase = Phase::Running;
            run.cones_hit = 1;
        }
        sim.teleport(p2, yaw2);
        // The restart: back in the box, armed again under the same name.
        step(&mut r, &mut sim, true);
        let (k, run) = r.run.as_ref().unwrap();
        assert_eq!(r.courses[*k].place, Place::Yard);
        assert_eq!(run.phase, Phase::Armed);
        assert_eq!(
            run.entrant.as_ref().and_then(|e| e.name.as_deref()),
            Some("Anna")
        );
        assert_eq!(run.penalties(), 0.0);
        let t = sim.car.chassis_pose().translation;
        assert!(
            (t.x - centre[0]).hypot(t.z - centre[1]) < 0.5,
            "at {:?}",
            (t.x, t.z)
        );
        assert_eq!(r.last_name.as_deref(), Some("Anna"));
        // Stays armed standing there; off out of the box, the clock starts.
        for _ in 0..60 {
            sim.tick(&Default::default());
            step(&mut r, &mut sim, false);
        }
        assert_eq!(r.run.as_ref().unwrap().1.phase, Phase::Armed);
        // A run with no entrant restarts unarmed.
        r.run.as_mut().unwrap().1.entrant = None;
        step(&mut r, &mut sim, true);
        assert_eq!(r.run.as_ref().unwrap().1.phase, Phase::Idle);
    }

    /// A car change in place during a run under way (on the loop and in the yard) ends
    /// it: the new car is still in the place, on a fresh run that has to start again, so
    /// no run is finished in another car than the one it began in.
    #[test]
    fn a_car_change_in_place_ends_the_run() {
        use crate::cars::CarKind;
        for at in ["circuit-climb", "yard-slalom"] {
            let mut sim = crate::sim::Sim::new();
            let mut r = runs();
            sim.place(at).unwrap();
            sim.tick(&Default::default());
            step(&mut r, &mut sim, false);
            let (k, run) = r.run.as_mut().unwrap();
            let place = r.courses[*k].place;
            run.phase = Phase::Running;
            run.cones_hit = 1;
            let before = sim.car.chassis_pose().translation;
            sim.change_car_in_place(CarKind::CityCar);
            sim.tick(&Default::default());
            step(&mut r, &mut sim, false);
            let t = sim.car.chassis_pose().translation;
            assert!(
                (t.x - before.x).hypot(t.z - before.z) < 0.05,
                "{at}: in place"
            );
            let (k, run) = r.run.as_ref().unwrap();
            assert_eq!(r.courses[*k].place, place, "{at}");
            assert_ne!(run.phase, Phase::Running, "{at}: the run ended");
            assert_eq!(run.penalties(), 0.0, "{at}: a fresh run");
        }
    }

    /// The indices of `place`'s cones in the sim's list.
    fn cone_range(r: &Runs, place: Place) -> std::ops::Range<usize> {
        let c = r.courses.iter().find(|c| c.place == place).unwrap();
        c.cone_offset..c.cone_offset + c.cones.len()
    }

    /// Ticks and steps for `s` seconds of sim time.
    fn run_for(r: &mut Runs, sim: &mut crate::sim::Sim, s: f64) {
        for _ in 0..(s / crate::sim::DT).round() as usize {
            sim.tick(&Default::default());
            step(r, sim, false);
        }
    }

    /// Carries the car to (x, z) as it stands (no teleport: the run goes on).
    fn carry(sim: &mut crate::sim::Sim, x: f64, z: f64) {
        let pose = sim.car.chassis_pose();
        let o = m7_physics::nalgebra::Vector3::new(x, pose.translation.y, z);
        sim.car.set_pose(o, pose.rotation);
    }

    /// In the yard's start box, stopped, the start pressed under a name, the fade over:
    /// armed.
    fn armed_in_the_yard() -> (crate::sim::Sim, Runs) {
        let mut sim = crate::sim::Sim::new();
        let mut r = runs();
        let (p, yaw) = crate::test_yard::TestYard::shared().start("yard").unwrap();
        sim.teleport(p, yaw);
        assert!(tick_until(&mut r, &mut sim, Phase::Ready));
        assert!(arm(&mut r, Some("Anna".into())));
        run_for(&mut r, &mut sim, courses::CONE_FADE_S + 0.01);
        assert_eq!(r.run.as_ref().unwrap().1.phase, Phase::Armed);
        (sim, r)
    }

    /// `update_runs` in a bare world on `r` and `sim`, `StartAsk` as given; the prompt and
    /// the flags after it.
    fn ask_start(r: Runs, sim: crate::sim::Sim, ask: bool) -> bevy::prelude::World {
        use bevy::ecs::system::RunSystemOnce;
        let mut w = bevy::prelude::World::new();
        w.insert_resource(r);
        w.insert_resource(crate::SimRes(sim));
        w.init_resource::<RestartAsk>();
        w.init_resource::<ResetAsk>();
        w.insert_resource(StartAsk(ask));
        w.init_resource::<crate::name_prompt::NamePrompt>();
        w.insert_resource(crate::UiFlags {
            help: false,
            paused: false,
            autodrive: false,
            frozen: false,
        });
        w.run_system_once(update_runs).unwrap();
        w
    }

    /// The start asked for standing in the yard's box opens "Who's driving?" and pauses
    /// the game; rolling, or not asked, it does not; the ask is taken either way.
    #[test]
    fn a_start_ask_in_the_box_opens_the_prompt() {
        let mut sim = crate::sim::Sim::new();
        let mut r = runs();
        let (p, yaw) = crate::test_yard::TestYard::shared().start("yard").unwrap();
        sim.teleport(p, yaw);
        assert!(tick_until(&mut r, &mut sim, Phase::Ready));
        r.last_name = Some("Anna".into());
        let w = ask_start(r, sim, true);
        let prompt = w.resource::<crate::name_prompt::NamePrompt>();
        assert!(prompt.is_open());
        assert_eq!(prompt.place(), Some(Place::Yard));
        assert_eq!(prompt.text(), Some("Anna"), "the last name offered");
        assert!(w.resource::<crate::UiFlags>().paused);
        assert!(!w.resource::<StartAsk>().0, "taken");
        assert_eq!(
            w.resource::<Runs>().run.as_ref().unwrap().1.phase,
            Phase::Ready,
            "nothing armed yet"
        );
        // Not asked: closed.
        let mut sim = crate::sim::Sim::new();
        let mut r = runs();
        sim.teleport(p, yaw);
        assert!(tick_until(&mut r, &mut sim, Phase::Ready));
        let w = ask_start(r, sim, false);
        assert!(!w.resource::<crate::name_prompt::NamePrompt>().is_open());
        assert!(!w.resource::<crate::UiFlags>().paused);
        // Rolling in the box: not opened, the ask taken.
        let mut sim = crate::sim::Sim::new();
        let mut r = runs();
        sim.teleport(p, yaw);
        assert!(tick_until(&mut r, &mut sim, Phase::Ready));
        let v = m7_physics::nalgebra::Vector3::new(3.0, 0.0, 0.0);
        sim.car
            .set_motion(v, m7_physics::nalgebra::Vector3::zeros());
        sim.tick(&Default::default());
        step(&mut r, &mut sim, false);
        let w = ask_start(r, sim, true);
        assert!(!w.resource::<crate::name_prompt::NamePrompt>().is_open());
        assert!(!w.resource::<crate::UiFlags>().paused);
        assert!(!w.resource::<StartAsk>().0, "taken");
    }

    /// The prompt's answer arms the run through `arm`: the cones fade in after the name
    /// is chosen and the run is armed `CONE_FADE_S` later. A name confirmed becomes the
    /// last name, a blanked one clears it (as the file then says), and Keep keeps it.
    #[test]
    fn the_prompt_answer_arms_after_the_fade() {
        let mut sim = crate::sim::Sim::new();
        let mut r = runs();
        let (p, yaw) = crate::test_yard::TestYard::shared().start("yard").unwrap();
        sim.teleport(p, yaw);
        assert!(tick_until(&mut r, &mut sim, Phase::Ready));
        r.last_name = Some("Anna".into());
        assert!(answer(&mut r, Some("Ben".into())));
        assert_eq!(r.last_name.as_deref(), Some("Ben"));
        let run = &r.run.as_ref().unwrap().1;
        assert_eq!(run.phase, Phase::Ready);
        assert!(run.arming.is_some(), "the cones coming out");
        run_for(&mut r, &mut sim, courses::CONE_FADE_S + 0.01);
        let run = &r.run.as_ref().unwrap().1;
        assert_eq!(run.phase, Phase::Armed);
        assert_eq!(
            run.entrant.as_ref().and_then(|e| e.name.as_deref()),
            Some("Ben")
        );
        // Asked again, the name blanked: the run under no name, the last name gone.
        assert!(answer(&mut r, None));
        assert_eq!(r.last_name, None);
        assert_eq!(
            r.run.as_ref().unwrap().1.entrant.as_ref().unwrap().name,
            None
        );
        // Mid-run: nothing changes.
        r.last_name = Some("Cy".into());
        r.run.as_mut().unwrap().1.phase = Phase::Running;
        assert!(!answer(&mut r, Some("Di".into())));
        assert_eq!(r.last_name.as_deref(), Some("Cy"));
    }

    /// Goal 13: a challenge's cones are not there until its run is armed; the start
    /// brings them out over `CONE_FADE_S`, and only then is the run armed.
    #[test]
    fn challenge_cones_wait_for_the_run() {
        use courses::CONE_FADE_S;
        let mut sim = crate::sim::Sim::new();
        let mut r = runs();
        let y = crate::test_yard::TestYard::shared();
        let (p, yaw) = y.start("yard").unwrap();
        sim.teleport(p, yaw);
        sim.tick(&Default::default());
        step(&mut r, &mut sim, false);
        let (yard, lp) = (cone_range(&r, Place::Yard), cone_range(&r, Place::Circuit));
        // (The Scrub Loop has no cones: its range is empty, and stays so.)
        assert!(!yard.is_empty() && lp.is_empty());
        let none_out = |sim: &crate::sim::Sim, r: &Runs| {
            cones_out(r, Place::Yard).is_none()
                && cones_out(r, Place::Circuit).is_none()
                && yard.clone().chain(lp.clone()).all(|i| !sim.cones_out[i])
        };
        // Idle, then ready in the box: no challenge cone is out.
        assert_eq!(r.run.as_ref().unwrap().1.phase, Phase::Idle);
        assert!(none_out(&sim, &r), "idle");
        assert!(tick_until(&mut r, &mut sim, Phase::Ready));
        assert!(none_out(&sim, &r), "ready");
        // The start: the fade begins, the yard's cones are there to touch, the run is
        // not armed yet.
        assert!(arm(&mut r, Some("Anna".into())));
        sim.tick(&Default::default());
        step(&mut r, &mut sim, false);
        assert_eq!(r.run.as_ref().unwrap().1.phase, Phase::Ready);
        let f = cones_out(&r, Place::Yard).expect("fading in");
        assert!(f < 0.05, "just begun: {f}");
        assert!(yard.clone().all(|i| sim.cones_out[i]));
        assert_eq!(cones_out(&r, Place::Circuit), None, "the loop's stay away");
        assert!(lp.clone().all(|i| !sim.cones_out[i]));
        // Half way: still not armed.
        run_for(&mut r, &mut sim, 0.5 * CONE_FADE_S);
        let f = cones_out(&r, Place::Yard).unwrap();
        assert!((f - 0.5).abs() < 0.05, "half way: {f}");
        assert_eq!(r.run.as_ref().unwrap().1.phase, Phase::Ready);
        // The start pressed again meanwhile (a new name) does not begin the fade again.
        assert!(arm(&mut r, Some("Ben".into())));
        run_for(&mut r, &mut sim, 0.5 * CONE_FADE_S - 0.02);
        assert_eq!(
            r.run.as_ref().unwrap().1.phase,
            Phase::Ready,
            "armed only after the whole fade"
        );
        run_for(&mut r, &mut sim, 0.05);
        let run = &r.run.as_ref().unwrap().1;
        assert_eq!(run.phase, Phase::Armed);
        assert_eq!(
            run.entrant.as_ref().and_then(|e| e.name.as_deref()),
            Some("Ben")
        );
        assert_eq!(cones_out(&r, Place::Yard), Some(1.0));
        // No challenge cone stands in or by a start box (one rising under a car).
        for c in &r.courses {
            let b = c.start_box;
            for k in &c.cones {
                assert!(
                    k[0] < b[0] - 2.0
                        || k[0] > b[1] + 2.0
                        || k[1] < b[2] - 2.0
                        || k[1] > b[3] + 2.0,
                    "{:?}: cone {k:?} by the box {b:?}",
                    c.place
                );
            }
        }
    }

    /// Goal 13: with no run armed a car driven over a yard cone's spot meets nothing:
    /// it moves exactly as in a world without cones, and the cone is as it was.
    #[test]
    fn a_cone_not_out_is_not_touched() {
        let start = |cones: bool| {
            let mut sim = crate::sim::Sim::new();
            let i = sim.layout.lot_cones; // the slalom's first (the loop has no cones)
            let spot = sim.layout.cones[i];
            if !cones {
                sim.cones.clear();
            }
            let south = crate::test_yard::yaw_of(0.0, 1.0);
            sim.teleport([spot[0], spot[1] - 6.0], south);
            let v = m7_physics::nalgebra::Vector3::new(8.0, 0.0, 0.0);
            sim.car
                .set_motion(v, m7_physics::nalgebra::Vector3::zeros());
            (sim, i, spot)
        };
        let ((mut sim, i, spot), (mut twin, ..)) = (start(true), start(false));
        let (mut r, mut rt) = (runs(), runs());
        let before = sim.cones[i].clone();
        let input = crate::shaping::RawInput {
            clutch: 1.0,
            ..Default::default()
        };
        let mut nearest = f64::MAX;
        for _ in 0..1500 {
            sim.tick(&input);
            twin.tick(&input);
            step(&mut r, &mut sim, false);
            step(&mut rt, &mut twin, false);
            assert_eq!(sim.car.state(), twin.car.state());
            let t = sim.car.chassis_pose().translation;
            nearest = nearest.min((t.x - spot[0]).hypot(t.z - spot[1]));
        }
        assert!(nearest < 0.2, "the car went over the spot: {nearest:.2} m");
        assert_eq!(r.run.as_ref().unwrap().1.phase, Phase::Idle);
        let c = &sim.cones[i];
        assert!(!c.hit && c.x == before.x && c.q == before.q);
        assert!(!sim.cones_out[i]);
    }

    /// Goal 13: after the finish the knocked cones lie where they fell while the driver
    /// stays in the place; out of its bounds they fade out and are put back; a new start
    /// brings them out again, standing.
    #[test]
    fn knocked_cones_stay_until_you_leave() {
        use courses::CONE_FADE_S;
        let (mut sim, mut r) = armed_in_the_yard();
        let yard = cone_range(&r, Place::Yard);
        let i = yard.start;
        let spot = sim.layout.cones[i];
        // Finished somewhere in the yard, a cone knocked 1 m off its spot.
        let (p2, _) = crate::test_yard::TestYard::shared()
            .start("yard-slalom")
            .unwrap();
        carry(&mut sim, p2[0], p2[1]);
        r.run.as_mut().unwrap().1.phase = Phase::Done;
        sim.cones[i].x.x += 1.0;
        run_for(&mut r, &mut sim, 3.0);
        assert_eq!(r.run.as_ref().unwrap().1.phase, Phase::Done);
        assert_eq!(cones_out(&r, Place::Yard), Some(1.0), "still out");
        assert!(yard.clone().all(|k| sim.cones_out[k]));
        assert!(
            (sim.cones[i].x.x - spot[0] - 1.0).abs() < 0.05,
            "where it fell"
        );
        // Out of the yard's bounds (into the lot): they fade out, at once out of reach.
        assert!(!r.courses.iter().any(|c| c.holds([95.0, 40.0])));
        carry(&mut sim, 95.0, 40.0);
        run_for(&mut r, &mut sim, 0.5 * CONE_FADE_S);
        let f = cones_out(&r, Place::Yard).expect("fading out");
        assert!((f - 0.5).abs() < 0.05, "half gone: {f}");
        assert!(yard.clone().all(|k| !sim.cones_out[k]));
        assert!(
            (sim.cones[i].x.x - spot[0] - 1.0).abs() < 0.05,
            "fading where it fell"
        );
        run_for(&mut r, &mut sim, 0.5 * CONE_FADE_S + 0.01);
        assert_eq!(cones_out(&r, Place::Yard), None, "gone");
        assert!(
            (sim.cones[i].x.x - spot[0]).abs() < 1e-9 && (sim.cones[i].x.z - spot[1]).abs() < 1e-9,
            "put back"
        );
        // Finished and staying in the yard, then a new start from the box: the cones
        // that fell are put back and come out afresh.
        let (mut sim, mut r) = armed_in_the_yard();
        r.run.as_mut().unwrap().1.phase = Phase::Done;
        sim.cones[i].x.x += 1.0;
        run_for(&mut r, &mut sim, 0.5);
        // (Standing in the box: ready for a new start; the cones still lie.)
        assert_eq!(r.run.as_ref().unwrap().1.phase, Phase::Ready);
        assert_eq!(cones_out(&r, Place::Yard), Some(1.0));
        assert!((sim.cones[i].x.x - spot[0] - 1.0).abs() < 0.05);
        assert!(arm(&mut r, None));
        run_for(&mut r, &mut sim, 0.1);
        let f = cones_out(&r, Place::Yard).unwrap();
        assert!(f > 0.05 && f < 0.2, "rising again: {f}");
        assert!((sim.cones[i].x.x - spot[0]).abs() < 1e-9, "standing");
        assert!(sim.cones_out[i]);
    }

    /// Goal 13: the restart key puts the cones back at once: standing and out with the
    /// run armed again (no fade), gone at once for a run nobody started.
    #[test]
    fn restart_puts_cones_back_at_once() {
        let (mut sim, mut r) = armed_in_the_yard();
        let yard = cone_range(&r, Place::Yard);
        let i = yard.start + 2;
        let spot = sim.layout.cones[i];
        r.run.as_mut().unwrap().1.phase = Phase::Running;
        sim.cones[i].x.x += 1.0;
        sim.cones[i].x.y += 0.3;
        step(&mut r, &mut sim, true);
        assert_eq!(r.run.as_ref().unwrap().1.phase, Phase::Armed);
        assert_eq!(cones_out(&r, Place::Yard), Some(1.0), "out at once");
        assert!(yard.clone().all(|k| sim.cones_out[k]));
        let fresh = crate::cones::Cone::on_spot(spot, sim.terrain.as_ref());
        assert!(sim.cones[i].x == fresh.x && sim.cones[i].q == fresh.q);
        // The same again a moment later: nothing fades.
        run_for(&mut r, &mut sim, 0.2);
        assert_eq!(cones_out(&r, Place::Yard), Some(1.0));
        assert_eq!(r.run.as_ref().unwrap().1.phase, Phase::Armed);
        // A run nobody started (no entrant): the restart leaves no cones out.
        r.run.as_mut().unwrap().1.entrant = None;
        sim.cones[i].x.x += 1.0;
        step(&mut r, &mut sim, true);
        assert_eq!(r.run.as_ref().unwrap().1.phase, Phase::Idle);
        assert_eq!(cones_out(&r, Place::Yard), None, "gone at once");
        assert!(yard.clone().all(|k| !sim.cones_out[k]));
        assert!(sim.cones[i].x == fresh.x, "and back on its spot");
    }

    /// Goal 13: the lot's training cones are out whatever the runs do, and only cones
    /// that are out are stepped.
    #[test]
    fn lot_cones_are_always_out() {
        let lot_out = |sim: &crate::sim::Sim| {
            let n = sim.layout.lot_cones;
            n > 0 && sim.cones_out.len() == sim.cones.len() && sim.cones_out[..n].iter().all(|o| *o)
        };
        let mut sim = crate::sim::Sim::new();
        let mut r = runs();
        assert!(lot_out(&sim), "at the start");
        run_for(&mut r, &mut sim, 0.1);
        assert!(r.run.is_none() && lot_out(&sim), "driving in the lot");
        // A lot cone lifted falls; a yard cone (not out) lifted stays where it is put.
        let (a, b) = (0, sim.cones.len() - 1);
        for i in [a, b] {
            sim.cones[i].x.y += 0.5;
            sim.cones[i].asleep = false;
        }
        let (ya, yb) = (sim.cones[a].x.y, sim.cones[b].x.y);
        run_for(&mut r, &mut sim, 0.2);
        assert!(sim.cones[a].x.y < ya - 0.1, "the lot's cone fell");
        assert_eq!(sim.cones[b].x.y, yb, "the yard's is not stepped");
        // Through a yard run armed, restarted, left and faded out: the lot's stay out.
        let (mut sim, mut r) = armed_in_the_yard();
        assert!(lot_out(&sim), "armed");
        step(&mut r, &mut sim, true);
        assert!(lot_out(&sim), "restarted");
        run_for(&mut r, &mut sim, 0.01);
        sim.reset_to_start();
        run_for(&mut r, &mut sim, courses::CONE_FADE_S + 0.1);
        assert!(r.run.is_none());
        assert_eq!(cones_out(&r, Place::Yard), None);
        assert!(lot_out(&sim), "back in the lot");
        // On a road and back: as at the start.
        if sim.set_scene(crate::scene::SceneId::TusaCefalu).is_ok() {
            sim.set_scene(crate::scene::SceneId::Lot).unwrap();
        }
        assert!(lot_out(&sim), "after a scene change");
        let n = sim.layout.lot_cones;
        assert!(sim.cones_out[n..].iter().all(|o| !*o));
    }

    /// Goal 11: the start marker shows while no run is under way, pulses with the car
    /// stopped in the box, goes as the cones come, and is back after the finish.
    #[test]
    fn the_start_marker_goes_when_the_run_is_armed() {
        let mut sim = crate::sim::Sim::new();
        let mut r = runs();
        run_for(&mut r, &mut sim, 0.01);
        for p in [Place::Yard, Place::Circuit] {
            assert_eq!(start_marker(&r, p), (1.0, false), "from the lot: {p:?}");
        }
        let (p, yaw) = crate::test_yard::TestYard::shared().start("yard").unwrap();
        let (p2, yaw2) = crate::test_yard::TestYard::shared()
            .start("yard-slalom")
            .unwrap();
        sim.teleport(p2, yaw2);
        run_for(&mut r, &mut sim, 0.01);
        assert_eq!(r.run.as_ref().unwrap().1.phase, Phase::Idle);
        assert_eq!(start_marker(&r, Place::Yard), (1.0, false), "idle");
        sim.teleport(p, yaw);
        assert!(tick_until(&mut r, &mut sim, Phase::Ready));
        assert_eq!(start_marker(&r, Place::Yard), (1.0, true), "ready: pulsing");
        assert_eq!(start_marker(&r, Place::Circuit), (1.0, false));
        assert!(arm(&mut r, None));
        run_for(&mut r, &mut sim, 0.5 * courses::CONE_FADE_S);
        let (level, pulse) = start_marker(&r, Place::Yard);
        assert!((level - 0.5).abs() < 0.05 && !pulse, "going: {level}");
        run_for(&mut r, &mut sim, 0.5 * courses::CONE_FADE_S + 0.01);
        assert_eq!(r.run.as_ref().unwrap().1.phase, Phase::Armed);
        assert_eq!(start_marker(&r, Place::Yard), (0.0, false), "armed");
        assert_eq!(start_marker(&r, Place::Circuit), (1.0, false));
        r.run.as_mut().unwrap().1.phase = Phase::Running;
        assert_eq!(start_marker(&r, Place::Yard), (0.0, false), "running");
        r.run.as_mut().unwrap().1.phase = Phase::Done;
        assert_eq!(start_marker(&r, Place::Yard), (1.0, false), "finished");
    }

    fn best_row(total: f64, name: &str, date: &str) -> courses::Best {
        courses::Best {
            total: Some(total),
            driving: Some(total),
            counts: Some(Counts::default()),
            name: Some(name.into()),
            date: Some(date.into()),
            furthest: 9,
        }
    }

    fn set_best(r: &mut Runs, place: Place, car: &str, b: courses::Best) {
        r.bests
            .rows
            .insert((place.key().to_string(), car.to_string()), b);
    }

    /// A run in `place`, as `Run::new` leaves it; its index.
    fn run_in(r: &mut Runs, place: Place) -> usize {
        r.courses = courses::courses(0);
        let k = r.courses.iter().position(|c| c.place == place).unwrap();
        r.run = Some((k, Run::new(&r.courses[k])));
        k
    }

    #[test]
    fn the_readout_shows_the_total_and_counts() {
        let mut r = runs();
        run_in(&mut r, Place::Yard);
        {
            let run = &mut r.run.as_mut().unwrap().1;
            run.phase = Phase::Running;
            run.t0 = 0.0;
            run.now = 60.0;
            run.cones_hit = 2;
        }
        let ro = readout(&r, "city-car", None, false).unwrap();
        assert_eq!(ro.place, "TEST YARD");
        assert_eq!(ro.clock, "1:04.0", "driving time plus the cones");
        assert_eq!(ro.counts, "cones 2");
        assert_eq!((ro.lap, ro.gap), (None, None), "the yard has no laps");
        assert!(ro.state.starts_with("next: "), "{}", ro.state);
        assert_eq!((&ro.car_best, &ro.record), (&None, &None));
        // Finished: the result's total.
        {
            let run = &mut r.run.as_mut().unwrap().1;
            run.phase = Phase::Done;
            run.result = Some((74.3, 33.0));
        }
        let ro = readout(&r, "city-car", None, false).unwrap();
        assert_eq!(
            (ro.clock.as_str(), ro.state.as_str()),
            ("1:47.3", "finished")
        );
        // Armed: who drives, and what starts the clock.
        let k = r.run.as_ref().unwrap().0;
        let named = Entrant {
            name: Some("Anna".into()),
        };
        r.run = Some((k, Run::armed(&r.courses[k], named.clone())));
        let ro = readout(&r, "city-car", None, false).unwrap();
        assert_eq!(ro.state, "Anna: go when ready");
        assert_eq!(ro.clock, "0:00.0");
        r.run = Some((k, Run::armed(&r.courses[k], Entrant { name: None })));
        let ro = readout(&r, "city-car", None, false).unwrap();
        assert_eq!(ro.state, "—: go when ready");
        // Before the start: how to start, by what the player holds.
        r.run = Some((k, Run::new(&r.courses[k])));
        let state = |r: &Runs, key, touch| readout(r, "city-car", key, touch).unwrap().state;
        assert_eq!(state(&r, None, false), "stop in the box to start");
        assert_eq!(
            state(&r, Some("Y"), false),
            "stop in the box, Y / D-pad down to start"
        );
        assert_eq!(
            state(&r, Some("Y"), true),
            "stop in the box, then Start the run in the menu"
        );
        r.run.as_mut().unwrap().1.phase = Phase::Ready;
        assert_eq!(state(&r, None, false), "press start");
        assert_eq!(state(&r, Some("Y"), false), "Y / D-pad down to start");
        assert_eq!(state(&r, None, true), "Start the run in the menu");
        // The bests: this car's and the place's record (another car's here).
        set_best(
            &mut r,
            Place::Yard,
            "city-car",
            best_row(107.3, "Anna", "2026-12-17"),
        );
        set_best(
            &mut r,
            Place::Yard,
            "hatchback-4x4",
            best_row(99.0, "Anna", "2026-12-12"),
        );
        let ro = readout(&r, "city-car", None, false).unwrap();
        assert_eq!(
            ro.car_best.as_deref(),
            Some("car best  1:47.3 · Anna · city car · 17 Dec")
        );
        assert_eq!(
            ro.record.as_deref(),
            Some("record    1:39.0 · Anna · hatchback 4x4 · 12 Dec")
        );
        // The loop while armed: the line starts the clock.
        let k = run_in(&mut r, Place::Circuit);
        r.run = Some((k, Run::armed(&r.courses[k], named)));
        let ro = readout(&r, "city-car", None, false).unwrap();
        assert_eq!(ro.state, "Anna: cross the line to start");
        assert_eq!(ro.lap, None, "no lap number before the line");
    }

    #[test]
    fn a_yard_finish_queues_its_card() {
        let mut r = runs();
        r.courses = courses::courses(0);
        let k = r
            .courses
            .iter()
            .position(|c| c.place == Place::Yard)
            .unwrap();
        let anna = Entrant {
            name: Some("Anna".into()),
        };
        r.run = Some((k, Run::armed(&r.courses[k], anna)));
        let counts = Counts {
            cones: 0,
            missed: 3,
            over: 1,
            resets: 0,
        };
        let changed = take_events(
            &mut r,
            vec![
                Event::Started,
                Event::Penalty(Penalty::Missed(3)),
                Event::Penalty(Penalty::Over),
                Event::Finished {
                    time: 74.3,
                    penalties: 33.0,
                    skipped: 0,
                    counts,
                },
            ],
            "city-car",
        );
        assert!(changed, "a best to save");
        assert_eq!(
            &r.hud[..2],
            &[
                HudEvent::Penalty(Penalty::Missed(3)),
                HudEvent::Penalty(Penalty::Over)
            ]
        );
        assert_eq!(r.hud.len(), 3, "{:?}", r.hud);
        let HudEvent::Finish(lines) = &r.hud[2] else {
            panic!("{:?}", r.hud)
        };
        assert_eq!(lines[0].left, "TEST YARD — FINISHED");
        // The verdict was read against the bests before the run (none: a first time and
        // the record), the foot shows them after it.
        let lefts: Vec<&str> = lines.iter().map(|l| l.left.as_str()).collect();
        assert!(lefts.contains(&"FIRST TIME SET"), "{lefts:?}");
        assert!(lefts.contains(&"NEW YARD RECORD!"), "{lefts:?}");
        let foot = lines.iter().find(|l| l.left == "car best").unwrap();
        assert!(
            foot.right.starts_with("1:47.3 · Anna · city car"),
            "{foot:?}"
        );
        let row = r.bests.get(Place::Yard, "city-car");
        assert_eq!(
            (row.total, row.name.as_deref()),
            (Some(107.3), Some("Anna"))
        );
        assert!(r.session.is_none(), "no laps in the yard");
        // A slower run after it: the verdict says how far off, nothing to save.
        r.hud.clear();
        let changed = take_events(
            &mut r,
            vec![Event::Finished {
                time: 110.0,
                penalties: 0.0,
                skipped: 0,
                counts: Counts::default(),
            }],
            "city-car",
        );
        assert!(!changed);
        let HudEvent::Finish(lines) = &r.hud[0] else {
            panic!("{:?}", r.hud)
        };
        assert!(
            lines.iter().any(|l| l.left == "+2.7 s off the car best"),
            "{lines:?}"
        );
    }

    /// The loop's run armed under "Anna", another car holding the loop's record (50 s).
    fn on_the_loop() -> Runs {
        let mut r = runs();
        let k = run_in(&mut r, Place::Circuit);
        let anna = Entrant {
            name: Some("Anna".into()),
        };
        r.run = Some((k, Run::armed(&r.courses[k], anna)));
        set_best(
            &mut r,
            Place::Circuit,
            "hatchback-4x4",
            best_row(50.0, "Bo", "2026-12-12"),
        );
        assert!(!take_events(&mut r, vec![Event::Started], "city-car"));
        r
    }

    /// A lap's splits: one per step, evenly spaced up to `total`.
    fn even_splits(r: &Runs, total: f64) -> Vec<Option<f64>> {
        let n = r.courses[r.run.as_ref().unwrap().0].steps.len();
        (1..=n).map(|i| Some(total * i as f64 / n as f64)).collect()
    }

    /// One lap of `driving` seconds finished (and the next begun), as `Run::update`
    /// reports it.
    fn lap_done(r: &mut Runs, driving: f64) {
        let splits = even_splits(r, driving);
        r.run.as_mut().unwrap().1.last_splits = splits;
        take_events(
            r,
            vec![
                Event::Finished {
                    time: driving,
                    penalties: 0.0,
                    skipped: 0,
                    counts: Counts::default(),
                },
                Event::Started,
            ],
            "city-car",
        );
    }

    fn count(r: &Runs, what: fn(&HudEvent) -> bool) -> usize {
        r.hud.iter().filter(|e| what(e)).count()
    }

    #[test]
    fn laps_fill_the_session_and_queue_lap_cards() {
        let mut r = on_the_loop();
        let s = r.session.as_ref().expect("a visit from the first start");
        assert_eq!(
            (s.place, s.car.as_str(), s.laps.len()),
            (Place::Circuit, "city-car", 0)
        );
        lap_done(&mut r, 60.0);
        lap_done(&mut r, 58.0);
        let s = r.session.as_ref().unwrap();
        assert_eq!(s.laps.len(), 2);
        assert_eq!(s.laps.iter().map(|l| l.n).collect::<Vec<_>>(), vec![1, 2]);
        assert_eq!(s.laps[1].total(), 58.0);
        assert_eq!(s.laps[1].splits, even_splits(&r, 58.0));
        let cards: Vec<&Vec<CardLine>> = r
            .hud
            .iter()
            .filter_map(|e| match e {
                HudEvent::Lap(c) => Some(c),
                _ => None,
            })
            .collect();
        assert_eq!(cards.len(), 2);
        assert_eq!(r.hud.len(), 2, "no finish card on the loop: {:?}", r.hud);
        // The car's first time (not the record: the other car's stands), then its new
        // best with the gain: the car-best tag outranks BEST LAP.
        assert_eq!(cards[0][0].left, "LAP 1");
        assert_eq!(cards[0].last().unwrap().left, "NEW BEST");
        assert_eq!(cards[0].last().unwrap().right_at(1.0), "");
        assert_eq!(cards[1][0].left, "LAP 2");
        assert_eq!(cards[1].last().unwrap().left, "NEW BEST");
        assert_eq!(cards[1].last().unwrap().right_at(1.0), "−2.0 s");
        let row = r.bests.get(Place::Circuit, "city-car");
        assert_eq!((row.total, row.name.as_deref()), (Some(58.0), Some("Anna")));
        // A slower lap that is not the visit's best: no tag.
        lap_done(&mut r, 59.0);
        let Some(HudEvent::Lap(c)) = r.hud.last() else {
            panic!()
        };
        assert!(
            c.iter().all(|l| l.style != crate::results::Style::Verdict),
            "{c:?}"
        );
        // The live gap: against the visit's best lap (lap 2) at the last split passed.
        let mut now = vec![None; even_splits(&r, 58.0).len()];
        now[0] = even_splits(&r, 58.0)[0].map(|t| t - 0.5);
        {
            let run = &mut r.run.as_mut().unwrap().1;
            run.phase = Phase::Running;
            run.splits = now;
        }
        let ro = readout(&r, "city-car", None, false).unwrap();
        assert!((ro.gap.unwrap() + 0.5).abs() < 1e-9, "{:?}", ro.gap);
        assert_eq!(ro.lap, Some(r.run.as_ref().unwrap().1.lap + 1));
        // Not running: no gap, no lap number.
        r.run.as_mut().unwrap().1.phase = Phase::Armed;
        let ro = readout(&r, "city-car", None, false).unwrap();
        assert_eq!((ro.gap, ro.lap), (None, None));
    }

    #[test]
    fn the_summary_shows_once_per_new_laps() {
        let summaries = |r: &Runs| count(r, |e| matches!(e, HudEvent::Summary(_)));
        let mut r = on_the_loop();
        lap_done(&mut r, 60.0);
        lap_done(&mut r, 58.0);
        r.hud.clear();
        // Standing still: the summary after `SUMMARY_STILL_S`, once.
        note_still(&mut r, 0.0, 0.0);
        assert_eq!(summaries(&r), 0, "not at once");
        note_still(&mut r, 0.0, SUMMARY_STILL_S + 0.1);
        assert_eq!(summaries(&r), 1);
        let Some(HudEvent::Summary(c)) = r.hud.last() else {
            panic!()
        };
        assert_eq!(c[0].left, "SCRUB LOOP — 2 LAPS");
        note_still(&mut r, 0.0, SUMMARY_STILL_S + 5.1);
        assert_eq!(summaries(&r), 1, "not again without new laps");
        // Leaving with no new laps: none; the visit is over.
        end_visit(&mut r);
        assert_eq!(summaries(&r), 1);
        assert!(r.session.is_none());
        // A new visit, one lap, then leaving: its summary.
        r.hud.clear();
        take_events(&mut r, vec![Event::Started], "city-car");
        lap_done(&mut r, 61.0);
        end_visit(&mut r);
        assert_eq!(summaries(&r), 1);
        let Some(HudEvent::Summary(c)) = r.hud.last() else {
            panic!()
        };
        assert_eq!(c[0].left, "SCRUB LOOP — 1 LAP");
        // A visit with no lap done: no summary, however it ends.
        r.hud.clear();
        take_events(&mut r, vec![Event::Started], "city-car");
        note_still(&mut r, 0.0, 100.0);
        note_still(&mut r, 0.0, 200.0);
        end_visit(&mut r);
        assert_eq!(summaries(&r), 0);
        // Rolling between two stops: the wait starts again.
        take_events(&mut r, vec![Event::Started], "city-car");
        lap_done(&mut r, 61.0);
        r.hud.clear();
        note_still(&mut r, 0.0, 300.0);
        note_still(&mut r, 5.0, 302.0);
        note_still(&mut r, 0.0, 303.5);
        assert_eq!(summaries(&r), 0, "still for 0 s only");
        note_still(&mut r, 0.0, 303.5 + SUMMARY_STILL_S);
        assert_eq!(summaries(&r), 1);
    }

    /// Off to another scene (a road): the cards on screen go at once (one `Clear`,
    /// whatever was queued dropped), not when their time is up, and only once. A scene
    /// with nothing before it: nothing to clear.
    #[test]
    fn a_road_clears_the_cards_on_screen() {
        let mut sim = crate::sim::Sim::new();
        let mut r = runs();
        run_for(&mut r, &mut sim, 0.05);
        r.hud.push(HudEvent::Penalty(Penalty::Cone));
        build_courses(&mut r, &sim);
        assert_eq!(r.hud, [HudEvent::Clear]);
        assert!(r.run.is_none() && r.session.is_none());
        r.hud.clear();
        build_courses(&mut r, &sim);
        assert!(r.hud.is_empty(), "once");
        let mut fresh = runs();
        build_courses(&mut fresh, &sim);
        assert!(fresh.hud.is_empty());
        // Through `step` on a baked road (skipped without the scene).
        let mut r = runs();
        let mut sim = crate::sim::Sim::new();
        run_for(&mut r, &mut sim, 0.05);
        if sim.set_scene(crate::scene::SceneId::TusaCefalu).is_ok() {
            sim.tick(&Default::default());
            step(&mut r, &mut sim, false);
            assert_eq!(r.hud, [HudEvent::Clear]);
        } else {
            eprintln!("road not baked: the step half skipped");
        }
    }

    /// The restart mid-visit: the cards showing cleared, then the visit's summary, once.
    #[test]
    fn a_restart_mid_visit_summarises_once() {
        let mut sim = crate::sim::Sim::new();
        let c = crate::circuit::Circuit::new();
        let (p, yaw) = c.start("circuit").unwrap();
        sim.teleport(p, yaw);
        let mut r = runs();
        sim.tick(&Default::default());
        step(&mut r, &mut sim, false);
        let k = r.run.as_ref().unwrap().0;
        assert_eq!(r.courses[k].place, Place::Circuit);
        let anna = Entrant {
            name: Some("Anna".into()),
        };
        r.run = Some((k, Run::armed(&r.courses[k], anna)));
        take_events(&mut r, vec![Event::Started], "roadster");
        lap_done(&mut r, 60.0);
        r.hud.clear();
        step(&mut r, &mut sim, true);
        assert!(
            matches!(&r.hud[..], [HudEvent::Clear, HudEvent::Summary(_)]),
            "{:?}",
            r.hud
        );
        assert!(r.session.is_none());
        step(&mut r, &mut sim, true);
        assert_eq!(count(&r, |e| matches!(e, HudEvent::Summary(_))), 1);
        // A teleport away with laps done: the summary too (the visit is left).
        sim.tick(&Default::default());
        step(&mut r, &mut sim, false);
        assert_eq!(
            r.run.as_ref().unwrap().1.phase,
            Phase::Armed,
            "as restarted"
        );
        take_events(&mut r, vec![Event::Started], "roadster");
        lap_done(&mut r, 60.0);
        r.hud.clear();
        sim.reset_to_start();
        sim.tick(&Default::default());
        step(&mut r, &mut sim, false);
        assert!(r.run.is_none(), "in the lot");
        // The cards showing go first, then the summary shows.
        assert!(
            matches!(&r.hud[..], [HudEvent::Clear, HudEvent::Summary(_)]),
            "{:?}",
            r.hud
        );
    }

    /// Back to the start, or a new car, after the yard's finish: its card goes at once,
    /// not after its 20 s over the car standing somewhere else.
    #[test]
    fn a_jump_clears_the_finish_card() {
        let mut sim = crate::sim::Sim::new();
        let mut r = runs();
        let (p, yaw) = crate::test_yard::TestYard::shared().start("yard").unwrap();
        sim.teleport(p, yaw);
        sim.tick(&Default::default());
        step(&mut r, &mut sim, false);
        r.hud.push(HudEvent::Finish(Vec::new()));
        sim.reset_to_start();
        sim.tick(&Default::default());
        step(&mut r, &mut sim, false);
        assert_eq!(r.hud.last(), Some(&HudEvent::Clear), "{:?}", r.hud);
        // A new car where it stands: the same.
        r.hud.clear();
        r.hud.push(HudEvent::Finish(Vec::new()));
        sim.set_car(crate::cars::CarKind::CityCar);
        sim.tick(&Default::default());
        step(&mut r, &mut sim, false);
        assert_eq!(r.hud.last(), Some(&HudEvent::Clear), "{:?}", r.hud);
    }
}

//! The timed runs on the circuit, in the yard and the races on the roads, on the Bevy side:
//! watches the car after each physics step (`courses::Run`), says what the run HUD shows
//! (`readout`, and the queue of pop-ups and cards, `HudEvent`; `run_hud` draws them),
//! keeps the best times (`courses::Bests`; the races' records, `road_records`; both
//! saved in game runs only) and a visit's laps on the loop (`laps::Session`), arms a run
//! in the yard, on the loop or on a road from its start box (`start_pressed`
//! opens "Who's driving?", `name_prompt`; its answer arms the run, `answer`), restarts a run on its
//! key, and has each place's cones out only for a run that was started (`cones_out`).
//!
//! Held outside the physics: it reads the car and the cones and never writes them, except
//! on the restart key (which puts the car at the run's start and stands the cones up, as
//! the back-to-start key does), on the reset key (on a place, to its safe spot,
//! `reset_on_course`; in a race with the clock running, back on the course's
//! streets, `back_on_course`), at a lap's or run's start (the cones up again), when a
//! place's cones come out or go (`sync_cones`) and when a race's route hints are
//! put out or taken in. The clock is sim time, so it holds still while paused or
//! replaying, and a rewind cannot leave a run with a wrong time.
//!
//! A race starts as the loop's run: stopped in its start box, the
//! start asks "Who's driving?", and the clock of the run so armed starts as the car
//! crosses the start line (one way, `Course::one_way`). Its records are kept under the
//! game's one driver's name (`Runs::driver`, `--driver`): the name "Who's driving?"
//! asks for, also set in the records pane (`prompt_name`). Its fair-run
//! rules (`race_verdict`): a teleport (the back-to-start key among them), a new car or a
//! new scene ends the run. For the first three the readout says so and why for
//! `ENDED_NOTE_S`; a new scene has no race readout, and the log says why (on the lot a
//! run ends as before, without a word). The reset key does not end it: the car is put
//! back on the course's own street where it last was on it, in the right-hand lane
//! heading along the run, stopped, the clock goes on and `courses::ROAD_RESET_S` is
//! added (`back_on_course`; no line counts across the move, `Run::road_reset`). Nor does
//! leaving the route: a wrong turn costs the time it takes to come back, the readout says
//! the car is off the route, and a split's line missed on the way makes the run no record
//! (`race_verdict`).
//! A finished run is a record only with every split passed, no autodrive, the car's
//! parameters, options and road as at the start on every frame of the run (no setup
//! change on the way), and the clock not slowed: sim time at least `SLOWED` of the real
//! time the run took while not paused and no more than `MAX_LOST` behind it (a frame
//! slower than `sim::MAX_CATCH_UP` slows the sim, and the driver would get more time than
//! the clock shows). Pausing, and rewind (which only replays), do not touch the run.
//!
//! The records pane (`records_pane`) lists every challenge of the list (`challenge_list`); Go
//! on any one (`go`) opens the world if its ground is not the one open and puts the
//! car in its start box, stopped and facing out, starting nothing.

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
/// How long the readout says that a race ended, and why [s] (a choice: long enough to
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
/// The first words of the readout's note when a race ended without a finish.
pub const ENDED: &str = "RUN ENDED";

pub struct CourseRunPlugin {
    /// Load and save the best times and records (game runs; not tool runs).
    pub persist: bool,
    /// Read them without saving (picture runs, `--screenshot` and `--shots`: the records
    /// pane in a picture shows what the game would, with the saved driver's name and ghost
    /// choice too). Nothing is written, not even a
    /// damaged file's copy (`Records::load`). Other tool runs (`--bench`) and the
    /// self-test, which never builds this plugin, read nothing: their results do not
    /// depend on the player's folder.
    pub read: bool,
    /// `--driver` for this run (None: the saved name): the races' records.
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
            runs.ghost = crate::ghost::Choice::saved();
            // (The prompt's last answer, from the game run before: the same name in its
            // prompt form, `prompt_name`.)
            runs.last_name = crate::name_prompt::load_last(&crate::name_prompt::file());
        } else if self.read {
            let read = |p: &std::path::Path| crate::store::read_to_string(p).ok();
            runs.bests = read(&courses::Bests::file())
                .map(|t| courses::Bests::from_json(&t))
                .unwrap_or_default();
            runs.records = read(&Records::file())
                .map(|t| Records::from_json(&t))
                .unwrap_or_default();
            // (both read only: `load_driver` and `Choice::saved` write nothing)
            runs.driver = road_records::load_driver();
            runs.ghost = crate::ghost::Choice::saved();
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
                (
                    crate::course_view::show_hint_cones,
                    crate::course_view::update_marks,
                    crate::course_view::update_paper,
                )
                    .in_set(crate::Stage::View),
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
    /// A try of a race being made finished: its card, in the readout's place until the driver acts.
    Try(Vec<CardLine>),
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

/// The reset key (R) was pressed with the car on a challenge's ground (`in_a_place`: the
/// lot's challenges in `challenges`' table; set by `input`, taken here): the car goes to a safe spot nearby
/// (`courses::Course::safe_spot`), a penalty if the clock runs, and the run goes on.
#[derive(Resource, Default)]
pub struct ResetAsk(pub bool);

/// Whether the car at `p` is on a place with a timed run (where R asks `ResetAsk`): on
/// the ground of one of the lot's challenges (`challenges::Challenge::area`). `p` in the
/// lot's own metres (`Sim::lot_point`).
pub fn in_a_place(p: [f64; 2]) -> bool {
    Place::lot().any(|(_, c)| (c.area)().holds(p[0], p[1]))
}

/// The lot placed at sea (the world scene's deck, `layout::LotProps`, the piece named
/// `lot_brick::LOT`): its courses are the lot's, in the lot's own metres, and the car, the
/// cones and the car's moves go through this one placement; R's spots are judged on the
/// piece's own ground. (Stage 4a has one platform.)
#[derive(Clone)]
pub struct OnDeck {
    pub at: crate::lot_brick::Placement,
    pub ground: std::sync::Arc<crate::training::LotTerrain>,
}

impl Runs {
    /// The scene's (x, z) in the courses' metres: the lot's own on the deck, as it is
    /// elsewhere.
    pub fn own(&self, p: [f64; 2]) -> [f64; 2] {
        match &self.deck {
            Some(d) => [p[0] - d.at.offset[0], p[1] - d.at.offset[1]],
            None => p,
        }
    }

    /// The courses' (x, z) in the scene's metres (`own`'s way back).
    pub fn scene(&self, p: [f64; 2]) -> [f64; 2] {
        match &self.deck {
            Some(d) => d.at.to_frame(p),
            None => p,
        }
    }
}

/// What a course sees of the car (`o`, in the scene's metres), in its own metres: a lot
/// challenge's on the deck are the lot's (`Runs::own`), a race's the scene's.
fn seen(runs: &Runs, k: usize, mut o: Obs) -> Obs {
    if on_lot(&runs.courses[k]) {
        o.pos = runs.own(o.pos);
        o.nose = runs.own(o.nose);
    }
    o
}

/// Whether a course is one of the lot's challenges (in the lot's metres).
fn on_lot(c: &Course) -> bool {
    c.place.def().lot.is_some()
}

/// The lot's challenge whose ground the scene's (x, z) lies on: its course's index.
fn lot_course_at(runs: &Runs, pos: [f64; 2]) -> Option<usize> {
    let p = runs.own(pos);
    runs.courses.iter().position(|c| on_lot(c) && c.holds(p))
}

/// What the courses were built for: the scene's generation, whether the lot's props were in
/// its layout, the reading of the challenge files, and how often a download's races have been found
/// (`road_course::times_found`).
pub type Built = (u32, bool, u64, u64);

#[derive(Resource)]
pub struct Runs {
    /// The course is looked at from above (`look_at`): its hint cones are out.
    looked_at: bool,
    /// The races' first, as `races` has them: the lot's come after them as their brick is
    /// read, and end no race.
    pub courses: Vec<Course>,
    /// The run in the place the car is in.
    pub run: Option<(usize, Run)>,
    pub bests: courses::Bests,
    pub persist: bool,
    /// The car's model is one on trial (`models::Registry::tried`), which may touch other things
    /// than the game's own: its runs are shown and not kept.
    pub trial: bool,
    /// The last physics tick seen: ticks, resets, car and scene generations, resets in
    /// place.
    last_tick: Option<(u64, u32, u32, u32, u32)>,
    /// Where the car was at the last tick seen (the scene's x, z).
    last_pos: Option<[f64; 2]>,
    /// Where the run put the car (the scene's x, z) while the ground there was not read yet
    /// (`Sim::world_place`): put down elsewhere, the car was moved on the way there
    /// (`LANDED`).
    landing: Option<[f64; 2]>,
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
    /// A run's finish card or lap card is on screen (kept by `run_hud`, which has the
    /// cards; `scene_held` reads it).
    pub card_up: bool,
    /// A run that just finished and counts: whose, and its `result` (`ghost` takes it).
    pub finished: Option<(crate::ghost::Key, serde_json::Value)>,
    /// What a lot run under way started with, and whether the aid was on at any time of it.
    driven: Option<Class>,
    /// Which ghost drives along.
    pub ghost: crate::ghost::Choice,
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
    /// Sim time at the last step [s] (the fades and the races' notes are read
    /// against it).
    now: f64,
    /// A line a race's readout shows for a while (a split, the finish, a run
    /// ended): (text, until sim time).
    note: Option<(String, f64)>,
    /// What the courses were built for (a world scene's deck comes with its brick, after).
    built: Option<Built>,
    /// The lot at sea whose courses these are (the world scene's deck); none on the lot
    /// scene and on a road.
    pub deck: Option<OnDeck>,
    /// The races on the ground open now (`road_course::here`), each the course of its number.
    pub races: Vec<std::sync::Arc<Resolved>>,
    /// The race in hand (`race`): the one last gone to or followed. Where several races are driven
    /// on one road, the start box the car comes to decides (`here_of`).
    chosen: Option<Place>,
    /// The races' records and the driver's name they are kept under.
    pub records: Records,
    pub driver: String,
    /// The race under way: what it started with and what it met.
    live: Option<Live>,
    /// Where the car went in the run of a race being made (`race_draft::ID`), a point each few metres; and
    /// that of one finished, with the race's version, for the editor.
    trace: Vec<[f64; 2]>,
    pub tried: Option<Tried>,
    /// The car stands still.
    pub stands: bool,
    /// The course map's key, and whether a gamepad is there (`note_keys`).
    pub map_key: Option<String>,
    pub pad: bool,
    /// Where the car is along the course of the race in hand [m from the start] (None off it).
    pub(crate) along: Option<f64>,
    /// The best of the race in hand of the car as it is now, and its record.
    race_best: Option<road_records::Record>,
    race_record: Option<road_records::Record>,
    /// The gap to the reference run at the last split passed [s] (a race).
    split_gap: Option<f64>,
    /// How far the car is from the race's route when farther than `OFF_ROUTE` [m].
    off_route: Option<f64>,
    /// Where a race under way last had the car on the course's own streets
    /// (`road_course::Resolved::on_course`): the reset key puts it back there.
    last_on: Option<road_course::OnCourse>,
    /// The restart key's name for the readout (the key map's, set by `note_keys`).
    pub restart_key: Option<String>,
    /// The reset key's name, for the readout's off-the-route hint (as `restart_key`).
    pub reset_key: Option<String>,
    /// The next-scene key's name, for the records pane (the key map's, set by `note_keys`).
    pub next_scene_key: Option<String>,
    /// The back-to-start key's name, for `held_text` (the key map's, set by `note_keys`;
    /// none on the touch layer, whose menu has the row).
    pub back_key: Option<String>,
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

/// A race under way: the car's class and parameters at the start, the splits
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
            looked_at: false,
            courses: Vec::new(),
            run: None,
            bests: courses::Bests::default(),
            trial: false,
            persist: false,
            last_tick: None,
            last_pos: None,
            landing: None,
            was_on: None,
            out_since: None,
            cones: Vec::new(),
            hud: Vec::new(),
            card_up: false,
            finished: None,
            driven: None,
            ghost: Default::default(),
            session: None,
            still_since: None,
            last_name: None,
            shown: Vec::new(),
            now: 0.0,
            note: None,
            built: None,
            deck: None,
            races: Vec::new(),
            chosen: None,
            records: Records::default(),
            driver: road_records::DEFAULT_DRIVER.to_string(),
            live: None,
            trace: Vec::new(),
            tried: None,
            stands: false,
            map_key: keys.first(crate::controls::Function::CourseMap),
            pad: false,
            along: None,
            race_best: None,
            race_record: None,
            split_gap: None,
            off_route: None,
            last_on: None,
            restart_key: keys.first(crate::controls::Function::RestartRun),
            reset_key: keys.first(crate::controls::Function::Reset),
            next_scene_key: keys.first(crate::controls::Function::NextScene),
            back_key: keys.first(crate::controls::Function::BackToStart),
        }
    }

    #[cfg(test)]
    pub fn for_tests() -> Runs {
        Runs::for_tests_or_tools()
    }

    /// For tests: no spot on the course's streets kept (as on the tick a run's clock
    /// starts), so the reset key resets in place (`steady_at`, `RESET_ALONG`).
    #[cfg(test)]
    pub fn forget_last_on(&mut self) {
        self.last_on = None;
    }

    /// The race in hand on the ground open now: the one followed, else the one last gone to or
    /// followed, else the first there; None where there is none.
    pub fn race(&self) -> Option<&std::sync::Arc<Resolved>> {
        let k = match &self.run {
            Some((k, _)) if *k < self.races.len() => Some(*k),
            _ => self.in_hand(),
        };
        self.races.get(k.unwrap_or(0))
    }

    /// The race in hand by its number, where it is one of the ground open now.
    fn in_hand(&self) -> Option<usize> {
        self.races.iter().position(|r| Some(r.place) == self.chosen)
    }

    /// Whether the run followed is a race's (with none followed: whether there is a race here).
    fn on_race(&self) -> bool {
        match &self.run {
            Some((k, _)) => self.courses[*k].place.is_race(),
            None => !self.races.is_empty(),
        }
    }

    /// The middle of the start line of the race followed: where its
    /// ghosts set out (a lot course's are kept in its own metres, the same on any ground).
    pub fn sets_out(&self) -> Option<[f64; 2]> {
        let [a, b] = self.race().filter(|_| self.on_race())?.start_line;
        Some([0.5 * (a[0] + b[0]), 0.5 * (a[1] + b[1])])
    }

    /// Where the followed run's course is placed in the scene: the lot's on its deck.
    pub fn placed(&self) -> Option<crate::lot_brick::Placement> {
        self.deck.as_ref().filter(|_| !self.on_race()).map(|d| d.at)
    }

    /// The spot of the route hints' cone `i` (x, z).
    pub fn hint_spot(&self, i: usize) -> Option<[f64; 2]> {
        self.race()?.hints.get(i).copied()
    }

    /// What a ghost of `sim`'s car in the place of the run is kept under (None: no run).
    pub fn ghost_key(&self, sim: &crate::sim::Sim) -> Option<crate::ghost::Key> {
        let class = self.on_race().then(|| class_of(sim));
        self.key_of(sim.cars[0].kind.key(), class.as_ref())
    }

    /// As `ghost_key`, of the place's best run by any car (None: no best).
    pub fn place_best_key(&self) -> Option<crate::ghost::Key> {
        if self.on_race() {
            let class = &self.race_record.as_ref()?.class;
            return self.key_of(&class.car, Some(class));
        }
        let place = self.courses[self.run.as_ref()?.0].place;
        self.key_of(&self.bests.record(place)?.0, None)
    }

    /// The key for a car, in a race in its record's class.
    fn key_of(&self, car: &str, class: Option<&road_records::Class>) -> Option<crate::ghost::Key> {
        let course = &self.courses[self.run.as_ref()?.0];
        Some(crate::ghost::Key {
            place: course.place.key().into(),
            car: car.into(),
            class: class.map(class_words).unwrap_or_default(),
            course: match self.races.iter().find(|r| r.place == course.place) {
                Some(c) => c.version.clone(),
                None => course.version(),
            },
        })
    }

    /// A run's result as an entry of the leaderboard (`docs/superpowers/specs`, the
    /// challenge files; its fitted parts in today's records' words, the day for the time):
    /// what a ghost's file holds.
    /// (`splits`: the clock at each split on the way, none for one missed; the finish is the
    /// total.)
    fn result(
        key: &crate::ghost::Key,
        driver: Option<&str>,
        class: &road_records::Class,
        [total, penalties]: [f64; 2],
        splits: Vec<Option<f64>>,
    ) -> serde_json::Value {
        serde_json::json!({
            "challenge": key.place,
            "version": key.course,
            "driver": driver,
            "class": { "car": class.car, "fit": class.fit, "aid": class.aids, "road": class.road },
            "total_s": total,
            "splits_s": splits,
            "score": null,
            "penalties_s": penalties,
            "date": road_records::today(),
            "game": env!("CARGO_PKG_VERSION"),
        })
    }

    /// The driver's name from the drawer: used from now on for the races' records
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
/// most 12. A longer name from the records pane is offered cut, and kept whole when the
/// prompt is confirmed unchanged (`answer`); a changed answer is the name from then on.
pub fn prompt_name(driver: &str) -> Option<String> {
    if driver == road_records::DEFAULT_DRIVER {
        None
    } else {
        crate::name_prompt::clean_name(driver)
    }
}

/// A class as a ghost's key says it: part of the name its file is kept under, never changed.
pub(crate) fn class_words(c: &Class) -> String {
    format!("{} | aid {} | {}", c.fit, c.aids, c.road)
}

/// The car's class for the records: its key and name, what is fitted (its options but
/// paint and roof, in the drawer's words), the input aid, the road's state.
pub fn class_of(sim: &crate::sim::Sim) -> Class {
    use crate::cars::options::{self, Role};
    let kind = sim.cars[0].kind;
    let fit: Vec<String> = kind
        .options()
        .iter()
        .enumerate()
        .filter(|(_, o)| !matches!(o.does, Role::Paint | Role::Roof))
        .filter_map(|(i, o)| {
            let c = options::current(&sim.cars[0], i)?;
            let name = options::choices(&sim.cars[0], i).get(c)?.0.clone();
            Some(format!("{} {}", o.label.to_lowercase(), name))
        })
        .collect();
    let mut road = Vec::new();
    // (The road's under the car, or beside it where the car stands on no brick; the lot's
    // own ground has none.)
    let p = sim.cars[0].car.cg_position();
    let roads = sim.roads().filter(|_| sim.lot_point(p.x, p.z).is_none());
    let part = roads.and_then(|r| {
        let near = || r.parts_near(p.x, p.z, m7_scene::roads::AROUND).into_iter().next();
        r.part_at(p.x, p.z).or_else(near)
    });
    if let Some(part) = part {
        let t = part.terrain();
        let k = t.roughness_scale();
        if (k - 1.0).abs() > 1e-9 {
            road.push(format!("roughness {k:.2}"));
        }
        if t.moisture() == m7_physics::Moisture::Wet {
            road.push("wet".to_string());
        }
    }
    Class {
        car: kind.key().to_string(),
        car_label: kind.label().to_string(),
        fit: fit.join(", "),
        aids: sim.aids.traction,
        road: road.join(", "),
    }
}

/// A fingerprint of the car's parameters (a setup change on the way shows as a change).
fn params_print(sim: &crate::sim::Sim) -> String {
    let mut h = road_course::Fnv::default();
    h.str(&format!("{:?}", sim.cars[0].car.params()));
    h.hex()
}

/// Why a finished race is not a record (None: it is one). `skipped`: splits never
/// crossed; `clock`: its time [s].
pub fn race_verdict(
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
    let pose = sim.cars[0].car.chassis_pose();
    let f = pose.rotation * m7_physics::nalgebra::Vector3::x();
    let h = f.x.hypot(f.z).max(1e-9);
    let fwd = [f.x / h, f.z / h];
    let nose_x = sim.cars[0].outline().nose();
    let p = [pose.translation.x, pose.translation.z];
    let v = sim.cars[0].car.velocity();
    Obs {
        t: sim.ticks as f64 * crate::sim::DT,
        pos: p,
        nose: [p[0] + fwd[0] * nose_x, p[1] + fwd[1] * nose_x],
        fwd,
        speed: v.x.hypot(v.z),
    }
}

/// The course's cones as the run sees them, into `out`: moved from the spot [m], axis up
/// component (a cone that is not out: on its spot, upright). `at`: where the course's
/// metres lie in the scene (the deck's placement; none: the scene's own).
pub fn cone_states(
    sim: &crate::sim::Sim,
    c: &Course,
    at: Option<crate::lot_brick::Placement>,
    out: &mut Vec<(f64, f64)>,
) {
    out.clear();
    out.extend(c.cones.iter().enumerate().map(|(k, spot)| {
        let i = c.cone_offset + k;
        let spot = at.map_or(*spot, |a| a.to_frame(*spot));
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

/// A place's start marker (the board beside its start box and the flag by it): how
/// much of it shows (0..1) and whether the car is ready in the box (the flag flaps
/// livelier). It shows while no run is under way there, goes as the cones come out after the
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

/// How far a place's challenge is accepted (0..1): 0 before the start is pressed in its
/// box; from then rising over `CONE_FADE_S`, while the run is being armed (a
/// race's course builds up, `course_view::update_marks`); 1 while it is armed, under way
/// and finished; 0 again once the run is left.
pub fn accepted(runs: &Runs, place: Place) -> f64 {
    let run = runs
        .run
        .as_ref()
        .filter(|(k, _)| runs.courses[*k].place == place)
        .map(|r| &r.1);
    match run.map(|r| (r.phase, r.arming)) {
        None | Some((Phase::Idle, _)) | Some((Phase::Ready, None)) => 0.0,
        Some((Phase::Ready, Some(t))) => ((runs.now - t) / courses::CONE_FADE_S).clamp(0.0, 1.0),
        Some((Phase::Armed | Phase::Running | Phase::Done, _)) => 1.0,
    }
}

/// Why the player's scene changes are held (`scene_held`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Held {
    /// A run started: armed (or being armed) or under way.
    Run,
    /// A run over, its result still showing.
    Result,
}

/// Whether the player's scene changes are held, and why (`input::choose_scene` asks, for
/// the next-scene key, the touch menu's scene rows and Go to another scene): from the
/// start pressed in the box (`Run::arming`) through armed and under way, and while the
/// result shows: a finish card (a try's stays as long as the car stands) or a lap card, or in a race the
/// finish's line on the readout (`FINISH_NOTE_S`). A visit's summary holds nothing: it
/// also comes after the run was left.
pub fn scene_held(runs: &Runs) -> Option<Held> {
    let run = runs.run.as_ref().map(|r| &r.1);
    if run.is_some_and(|r| match r.phase {
        Phase::Armed | Phase::Running => true,
        Phase::Ready => r.arming.is_some(),
        Phase::Idle | Phase::Done => false,
    }) {
        return Some(Held::Run);
    }
    // (A finished run's note is its finish line: only a race has notes.)
    let line = run.is_some_and(|r| r.phase == Phase::Done)
        && runs.note.as_ref().is_some_and(|n| n.1 >= runs.now);
    // (With the cards queued and not yet taken by the run HUD.)
    let card = runs.hud.iter().fold(runs.card_up, |up, e| match e {
        HudEvent::Finish(_) | HudEvent::Try(_) | HudEvent::Lap(_) => true,
        HudEvent::Clear => false,
        HudEvent::Penalty(_) | HudEvent::Summary(_) => up,
    });
    (line || card).then_some(Held::Result)
}

/// What the player is told of a scene change held: why, and what lets go of it, back to the
/// start, which ends the run and takes its result away. (The restart key does not: it arms
/// a started run again.)
pub fn held_text(runs: &Runs, why: Held) -> String {
    let back = match &runs.back_key {
        Some(k) => format!("{k} (back to the start)"),
        None => "back to the start".to_string(),
    };
    match why {
        Held::Run => format!("no scene change during a timed run: {back} ends it"),
        Held::Result => format!("no scene change while a run's result shows: {back} clears it"),
    }
}

/// The route hints' cones of the race in hand are out while its run is accepted (`accepted`)
/// and not yet over: put out fresh when the start is pressed, taken in at the finish
/// (they are real cones on a road the car drives on) and when the run is left.
/// (`M7_HINT_CONES=1` keeps them out with no run, for pictures; the course map has them out
/// while it is open, `look_at`.)
fn sync_hints(runs: &Runs, sim: &mut crate::sim::Sim) {
    let Some(race) = runs.race().filter(|r| !r.hints.is_empty()) else {
        return;
    };
    let done = runs
        .run
        .as_ref()
        .is_some_and(|(k, r)| runs.courses[*k].place == race.place && r.phase == Phase::Done);
    let want = runs.looked_at || accepted(runs, race.place) > 0.0 && !done;
    if want && sim.hint_cones.is_empty() {
        sim.put_out_hint_cones(&race.hints);
    } else if !want && !sim.hint_cones.is_empty() && !hint_cones_env() {
        sim.take_in_hint_cones();
    }
}

/// The course is looked at from above (`on`), or no longer: its hint cones are out meanwhile as an
/// accepted run has them, and taken in at once after, before a car moves; those of a run under
/// way stay as they lie.
pub(crate) fn look_at(runs: &mut Runs, sim: &mut crate::sim::Sim, on: bool) {
    runs.looked_at = on;
    sync_hints(runs, sim);
}

/// `M7_HINT_CONES=1`: the route hints out with no run going (debug and pictures).
fn hint_cones_env() -> bool {
    std::env::var("M7_HINT_CONES").is_ok_and(|v| v.trim() == "1")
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
    // (The cones are the lot's challenges'.)
    let pos = runs.own(pos);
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

/// Whether the race `id` was left for another: the car is away from its box, that one is in hand, and no run
/// or result is held by a change of the races.
pub fn left_for_another(runs: &Runs, sim: &crate::sim::Sim, id: &str) -> bool {
    let p = sim.ground_place();
    let away = |r: &std::sync::Arc<Resolved>| (p[0] - r.box_at.0[0]).hypot(p[1] - r.box_at.0[1]) > road_course::SHOW_NEAR;
    runs.chosen.is_some_and(|c| c.key() != id) && scene_held(runs).is_none() && runs.races.iter().all(|r| r.place.key() != id || away(r))
}

/// The race in whose start box the car stands.
pub fn race_at_box(runs: &Runs) -> Option<std::sync::Arc<crate::races::Loaded>> {
    crate::races::race(start_pressed(runs).filter(|p| p.is_race())?)
}

/// Whether the car stands in a challenge's start box and its start has not been pressed: where
/// and when a gamepad opens the course map (the key opens it anywhere).
pub fn before_the_start(runs: &Runs) -> bool {
    let run = runs.run.as_ref().map(|(_, r)| r);
    start_pressed(runs).is_some()
        && run.is_some_and(|r| r.phase == Phase::Ready && r.arming.is_none())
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
    // (One driver's name: the races' records go under it too. Confirmed as offered,
    // a longer name from the records pane stays whole: `prompt_name`.)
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

/// The courses of the ground the car is on: the races' found there (`road_course::here`), the lot's two (on the lot, or on its deck at sea once its brick is
/// read: `OnDeck`), else none. What the scene before left goes with it: the run, its cones'
/// state, the visit with no summary, and the cards on screen (once, if a run was seen:
/// the pop-ups are gone within their 1.5 s). A lot whose brick was read since, or left,
/// changes the lot's courses alone while no run of them is followed.
fn build_courses(runs: &mut Runs, sim: &crate::sim::Sim) {
    let key = built_key(sim);
    let races = road_course::here(sim);
    let same = races.len() == runs.races.len() && races.iter().zip(&runs.races).all(|(a, b)| std::sync::Arc::ptr_eq(a, b));
    let same_ground = same && runs.built.is_some_and(|b| (b.0, b.2) == (key.0, key.2));
    if same_ground && runs.built.is_some_and(|b| b.1 == key.1) {
        // (a download's races found, on another ground than this)
        runs.built = Some(key);
        return;
    }
    if same_ground && !runs.races.is_empty() && runs.on_race() {
        runs.built = Some(key);
        runs.courses.truncate(runs.races.len());
        runs.shown.truncate(runs.races.len());
        runs.was_on = None;
        add_lot_courses(runs, sim);
        return;
    }
    if runs.live.is_some() && runs.built.is_some() {
        info!("timed run: ended, the scene changed");
    }
    runs.built = Some(key);
    runs.deck = None;
    runs.landing = None;
    runs.run = None;
    runs.was_on = None;
    runs.note = None;
    runs.live = None;
    runs.race_best = None;
    runs.race_record = None;
    runs.split_gap = None;
    runs.along = None;
    runs.off_route = None;
    runs.courses.clear();
    runs.shown.clear();
    runs.session = None;
    runs.still_since = None;
    runs.out_since = None;
    runs.last_pos = None;
    runs.last_on = None;
    runs.hud.clear();
    if runs.last_tick.take().is_some() {
        runs.hud.push(HudEvent::Clear);
    }
    // (One that does not fit is said once, by `road_course::here`.)
    runs.courses.extend(races.iter().map(|r| road_course::course(r)));
    runs.races = races;
    note_race_bests(runs, sim);
    add_lot_courses(runs, sim);
}

/// The courses brought up to the ground open now (the course map opens before the next step).
pub(crate) fn step_build(runs: &mut Runs, sim: &crate::sim::Sim) {
    let key = built_key(sim);
    // (A download's races found while a run is under way wait for its end.)
    let only_found = runs.built.is_some_and(|b| (b.0, b.1, b.2) == (key.0, key.1, key.2));
    if runs.built != Some(key) && !(only_found && scene_held(runs).is_some()) {
        build_courses(runs, sim);
    }
}

/// The lot's courses after those there (`lot_courses`).
fn add_lot_courses(runs: &mut Runs, sim: &crate::sim::Sim) {
    runs.deck = None;
    if let Some((lot, deck)) = lot_courses(sim) {
        if let Some(d) = &deck {
            info!("timed runs: the lot's on its deck at {:?}", d.at.offset);
        }
        runs.courses.extend(lot);
        runs.deck = deck;
    }
}

/// The lot's courses on the ground open now: the lot scene's, or the lot's on its deck at
/// sea in a world scene once its brick is read (with the deck's placement, `OnDeck`, its
/// cones where its props start); none in a world with no lot.
fn lot_courses(sim: &crate::sim::Sim) -> Option<(Vec<Course>, Option<OnDeck>)> {
    if sim.in_lot() {
        return Some((courses::courses(sim.layout.lot_cones), None));
    }
    let lp = sim.layout.lot_props?;
    let (_, ground) = sim.world.as_ref()?.lot_piece(&lp)?;
    Some((
        courses::courses(lp.courses_from()),
        Some(OnDeck { at: lp.at, ground }),
    ))
}

/// The race in hand and the roads it is driven on, where there is one.
fn race_on<'a>(
    runs: &'a Runs,
    sim: &'a crate::sim::Sim,
) -> Option<(&'a Resolved, &'a dyn m7_scene::roads::Roads)> {
    Some((runs.race()?, sim.roads()?))
}

/// One update after the physics (or a restart), with what the frame brings (the reset
/// key (R) pressed on a place among it: `ResetAsk`).
pub fn step_with(runs: &mut Runs, sim: &mut crate::sim::Sim, restart: bool, frame: Frame) {
    step_runs(runs, sim, restart, frame);
    sync_hints(runs, sim);
}

/// Whether `place`'s course is built on the ground open now (`Runs::courses`, the list
/// the run reads). The one rule for what the game offers of a challenge: its start box,
/// flag, START board, minimap dot and start arrow are drawn and its Go offered only for a
/// course built here (`go_refused`); G's and `--at`'s challenge stops ask the same of the
/// world (`world_builds`), the globe's rings of the bricks it shows (`built_in`).
pub fn built(runs: &Runs, place: Place) -> bool {
    runs.courses.iter().any(|c| c.place == place)
}

/// What the courses were built for: what is drawn from them is drawn again when it changes.
pub fn built_for(runs: &Runs) -> Option<Built> {
    runs.built
}

/// The words of a Go refused because the challenge has no run on the ground (the
/// drawer's greyed Go says the same).
pub fn no_run_text(e: &crate::challenge_list::Entry) -> String {
    format!("{}: no run on this ground yet", e.name)
}

/// Why the drawer's Go to `e` is not offered (None: it is). In a world of bricks Go stays
/// in the world: the challenge's course must be built there (the lot's on its deck, from
/// anywhere in a world with the lot; a race's found in the region open now, or in the region that
/// holds it, which Go opens: `region_of`). On the lot scene its own challenges ask the same; for one on the
/// earth Go opens the world. A timed run holding the scene is `go`'s to say (`scene_held`).
pub fn go_refused(
    runs: &Runs,
    sim: &crate::sim::Sim,
    e: &crate::challenge_list::Entry,
) -> Option<String> {
    let Some(place) = place_of(e) else {
        return Some(no_run_text(e));
    };
    if sim.world.is_some() || !e.on_earth() {
        let found = |w: &crate::world_store::World| match region_of(w, place) {
            Some(a) if place.is_race() && a == w.area => road_course::for_world(w).iter().any(|r| r.place == place),
            region => region.is_some(),
        };
        let there = built(runs, place) || sim.world.as_ref().is_some_and(|w| found(w));
        return (!there).then(|| no_run_text(e));
    }
    place.def().lot.is_some().then(|| no_run_text(e))
}

/// The region of a world of bricks that holds `place`'s run, the open one before the others,
/// its ground in memory or not: a race's (`road_course::region`), the lot's
/// challenges' (`lot_brick::region`).
fn region_of(w: &crate::world_store::World, place: Place) -> Option<String> {
    match place.def().lot {
        Some(_) => crate::lot_brick::region(w),
        None => road_course::region(w, &*crate::races::race(place)?),
    }
}

/// Whether the world of bricks `w` builds the course of a list entry on the earth
/// (a race's): one of its regions holds the whole run (`road_course::region`: bricks of
/// its start alone do not). G's stops and an `--at` with a challenge's name land in that
/// world, so they are judged by it, not by the ground open now.
pub fn world_builds(e: &crate::challenge_list::Entry, w: &crate::world_store::World) -> bool {
    e.on_earth()
        && place_of(e).is_some_and(|p| p.is_race() && region_of(w, p).is_some())
}

/// The places whose course the bricks of a folder build, by its `areas` (as `world_builds`
/// of a world opened from it): what the globe's rings are judged by, whose dive lands on the
/// side it shows whatever ground the car is on.
pub fn built_in(areas: &[crate::world_store::AreaFrame]) -> Vec<Place> {
    let races = crate::races::races();
    races.iter().filter(|l| road_course::region_of(areas, "", l).is_some()).map(|l| l.place).collect()
}

/// The drawer's Go: the car put in a challenge's start box, stopped, facing its way out
/// (`Sim::put_in_box`, as the globe puts it in a box), its ground made the scene first
/// when it is another (as the next-scene key makes it: nothing changes if the world
/// cannot be had, or while a timed run holds the scene, `scene_held`). Refused,
/// with nothing changed, where the challenge has no run (`go_refused`). In a world of bricks
/// the region that holds the run is opened the same way (`region_of`). Nothing is
/// started: the start key in the box does that, as everywhere. A run under way ends (its
/// visit summed up, the route hints taken in); the run where the car stands is a fresh
/// one, as after any move. The cones are put back, as the restart key puts them.
pub fn go(
    runs: &mut Runs,
    sim: &mut crate::sim::Sim,
    e: &crate::challenge_list::Entry,
) -> Result<(), String> {
    if let Some(why) = go_refused(runs, sim, e) {
        return Err(why);
    }
    // (The marks are found once the world is open: a failure after the switch says the
    // world was loaded, and the car stands at its start, as after G. A world of bricks is
    // not left: what Go reaches there is built in it, `go_refused`.)
    let switched = sim.world.is_none() && e.on_earth();
    if switched {
        if let Some(why) = scene_held(runs) {
            return Err(held_text(runs, why));
        }
        // (whether its folder holds the run's region, before the scene is changed)
        let w = crate::world_store::world()?;
        if place_of(e).and_then(|p| region_of(&w, p)).is_none() {
            return Err(no_run_text(e));
        }
        crate::input::choose_scene(sim, runs, crate::scene::SceneId::World)?;
    }
    let other = place_of(e).zip(sim.world.as_ref()).and_then(|(p, w)| {
        region_of(w, p).filter(|a| *a != w.area)
    });
    if let Some(region) = other {
        if let Some(why) = scene_held(runs) {
            return Err(held_text(runs, why));
        }
        sim.set_world_area(&region)?;
    }
    let m = marks_here(sim, e).ok_or_else(|| match switched {
        true => format!("{}: the world loaded, but the box is not on its ground: the car is at its start", e.name),
        false => format!("{}: its box is not on this scene's ground", e.name),
    })?;
    if runs.live.is_some() {
        info!("timed run: ended, Go to {} from the drawer", e.id);
    }
    end_visit(runs);
    runs.run = None;
    runs.live = None;
    runs.note = None;
    runs.split_gap = None;
    runs.landing = None;
    sim.take_in_hint_cones();
    sim.reset_parked();
    sim.put_in_box(0, m.box_at, m.box_yaw)?;
    sim.reset_cones();
    if let Some(p) = place_of(e).filter(|p| p.is_race()) {
        runs.chosen = Some(p);
        note_race_bests(runs, sim);
    }
    Ok(())
}

/// A list entry's marks in the metres of the scene open now: on the lot scene the lot's as
/// they are, in the world through its frame where it has ground under the box
/// (`challenge_list::world_marks`); none on another ground.
pub fn marks_here(
    sim: &crate::sim::Sim,
    e: &crate::challenge_list::Entry,
) -> Option<crate::challenge_list::Marks> {
    // (a world scene: wherever the world has ground under the box, `challenge_list::in_world`;
    // the lot's on its deck, placed)
    if let Some(w) = &sim.world {
        if !e.on_earth() {
            // (Its brick not read yet: where it will be.)
            let at = match sim.layout.lot_props {
                Some(l) => l.at,
                None => crate::lot_brick::placement_here(w)?,
            };
            let m = e.marks(None)?;
            return Some(crate::challenge_list::Marks {
                box_at: at.to_frame(m.box_at),
                flag_at: at.to_frame(m.flag_at),
                ..m
            });
        }
        return crate::challenge_list::world_marks(w, e);
    }
    e.marks(None)
}

/// The timed place of a list entry (`challenge_list`: its id is the place's key), if the
/// game runs it: none for an entry with a box and no course yet.
pub fn place_of(e: &crate::challenge_list::Entry) -> Option<Place> {
    let race = || crate::races::races().iter().find(|l| l.race.id == e.id).map(|l| l.place);
    Place::LOT.into_iter().find(|p| p.key() == e.id).or_else(race)
}

/// What the courses are built for (`Runs::built`).
fn built_key(sim: &crate::sim::Sim) -> Built {
    let files = crate::challenge_list::file_generation();
    (sim.scene_gen, sim.layout.lot_props.is_some(), files, road_course::times_found())
}

/// A car put down this far from where the run put it was moved on the way [m]: half a car's
/// length and a frame's settling, less than the start box's half side (a choice).
const LANDED: f64 = 2.5;

fn step_runs(runs: &mut Runs, sim: &mut crate::sim::Sim, restart: bool, frame: Frame) {
    let before = runs.built;
    step_build(runs, sim);
    if runs.built != before {
        // (debug and pictures: `M7_HINT_CONES=1` puts the route hints out with no run
        // going)
        if let Some(r) = runs.race().filter(|_| hint_cones_env()) {
            sim.put_out_hint_cones(&r.hints);
        }
    }
    if runs.courses.is_empty() {
        runs.run = None;
        if frame.reset {
            sim.reset_in_place(0);
        }
        return;
    }
    // (The car waits for the ground it is put on, scene bricks being read: nothing to see
    // yet, and the place it was at is no part of the run.)
    if sim.world_place.is_some() && !restart {
        return;
    }
    let o = observe(sim);
    let coast = runs.on_race();
    let stamp = (sim.cars[0].resets, sim.cars[0].car_gen, sim.scene_gen);
    if runs.was_on.is_some_and(|w| w.1 != stamp) {
        runs.was_on = None;
    }
    if let Some(b) =
        lot_course_at(runs, o.pos).and_then(|k| runs.courses[k].line_at(runs.own(o.pos)))
    {
        runs.was_on = Some((b, stamp));
    }
    if frame.reset {
        reset_on_course(runs, sim, o.pos);
        return;
    }
    // In a race: how far along the course, and whether on the route at all.
    // (All ground but the lot's challenges' is a race's place: off the route it goes
    // on.)
    runs.along = None;
    runs.off_route = None;
    // (On the start's streets, the route or a way in to the finish, whichever is
    // nearer; in a town any of its streets will do, `road_course::Town`.)
    let at = runs.race().and_then(|c| {
        let (m, d) = c.locate(o.pos)?;
        Some((
            m,
            (d > road_course::OFF_ROUTE && c.town_at(o.pos).is_none()).then_some(d),
        ))
    });
    if let Some((m, off)) = at {
        runs.along = Some(m);
        runs.off_route = off;
    }
    if restart {
        runs.now = o.t;
        let k = runs
            .run
            .as_ref()
            .map(|r| r.0)
            .or_else(|| here_of(runs, o.pos));
        let coast = k.is_some_and(|k| runs.courses[k].place.is_race());
        if let Some(k) = k {
            // The cards showing go; the visit's laps are summed up once.
            runs.hud.push(HudEvent::Clear);
            end_visit(runs);
            let (p, yaw) = runs.courses[k].home;
            if let Some((_, roads)) = race_on(runs, sim).filter(|_| coast) {
                let level = roads.height(p[0], p[1]).unwrap_or(f64::INFINITY);
                sim.teleport_level(0, p, yaw, level);
            } else {
                sim.teleport(0, runs.scene(p), yaw);
            }
            sim.reset_cones();
            sim.reset_parked();
            if runs.live.is_some() {
                info!("timed run: ended, restarted with the restart key");
            }
            sim.take_in_hint_cones();
            runs.note = None;
            runs.live = None;
            runs.split_gap = None;
            // Back in the box: armed again under the same entrant, if the run had one.
            let entrant = runs.run.as_ref().and_then(|r| r.1.entrant.clone());
            runs.run = match entrant {
                Some(e) => Some((k, Run::armed(&runs.courses[k], e))),
                None => new_run(runs, k),
            };
            runs.last_tick = None;
            runs.last_pos = None;
            runs.landing = sim.world_place.as_ref().map(|_| runs.scene(p));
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
                note_race_bests(runs, sim);
            }
            runs.was_on = None;
        }
        return;
    }
    // New physics only (paused, replaying, frozen: nothing to see).
    let key = (
        sim.ticks,
        sim.cars[0].resets,
        sim.cars[0].car_gen,
        sim.scene_gen,
        sim.cars[0].resets_in_place,
    );
    if runs.last_tick.is_some_and(|l| l.0 == key.0) {
        return;
    }
    // A teleport, a reset or a new car ends the run (the restart key starts a new one);
    // in a race a reset in place does not (`race_reset`): with the clock running
    // it puts the car back on the course where it last was on it, at a penalty
    // (`back_on_course`).
    let prev = runs.last_tick.replace(key);
    let last_pos = runs.last_pos.replace(o.pos);
    let landing = runs.landing.take();
    let moved = prev.is_some_and(|l| l.1 != key.1 || l.2 != key.2 || l.3 != key.3)
        || landing.is_some_and(|p| (o.pos[0] - p[0]).hypot(o.pos[1] - p[1]) > LANDED);
    runs.now = o.t;
    runs.stands = o.speed < courses::STOPPED;
    if runs.note.as_ref().is_some_and(|n| o.t > n.1) {
        runs.note = None;
    }
    // (How many presses of the reset key: several while paused are one move, each its
    // own penalty.)
    let presses = prev.filter(|_| coast && moved).map_or(0, |l| {
        race_reset(
            key.1.wrapping_sub(l.1),
            key.4.wrapping_sub(l.4),
            l.2 != key.2 || l.3 != key.3,
        )
    });
    let reset = presses > 0;
    let running = runs
        .run
        .as_ref()
        .is_some_and(|r| r.1.phase == Phase::Running);
    if !running {
        runs.last_on = None;
    }
    if let (true, true, Some(spot)) = (reset, running, runs.last_on) {
        back_on_course(runs, sim, spot, presses);
        return;
    }
    if running && !moved {
        if let Some(on) = race_on(runs, sim).and_then(|(c, r)| c.on_course(r, o.pos)) {
            runs.last_on = Some(on);
        }
    }
    let in_place = reset
        // (Put down on another leg of the route, a hairpin's next one: a jump, not a reset.
        // Compared without the jump where a way in leaves the route, `steady_along`.)
        && steady_at(runs, Some(o.pos))
            .zip(steady_at(runs, last_pos))
            .is_some_and(|(a, b)| (a - b).abs() <= RESET_ALONG);
    if in_place {
        let along = runs.along.unwrap_or(0.0);
        if let Some((_, run)) = runs.run.as_mut() {
            // (Under way, not yet on the course's streets: a reset where it stands, the
            // penalty as any reset's.)
            if road_resets(&mut runs.hud, run, presses) {
                info!(
                    "timed run: car reset at km {:.2} of the run, {}: the clock goes on",
                    along / 1000.0,
                    courses::clock_text(run.total())
                );
            }
        }
    }
    let jumped = moved && !in_place;
    advance(runs, sim, o, jumped, prev, last_pos, frame);
    sync_cones(runs, sim, o.pos);
}

/// The course the car is in: the lot's challenge whose ground it is on, else a race, whose place is
/// all the rest: the one whose start box is nearest, if the car is by it (`road_course::SHOW_NEAR`;
/// the one in hand where races start in one box), else the one in hand, else the one that starts
/// nearest.
fn here_of(runs: &Runs, pos: [f64; 2]) -> Option<usize> {
    if let Some(k) = lot_course_at(runs, pos) {
        return Some(k);
    }
    let hand = runs.in_hand();
    let off = |k: usize| {
        let b = runs.races[k].box_at.0;
        (pos[0] - b[0]).hypot(pos[1] - b[1])
    };
    let near = (0..runs.races.len()).min_by(|&a, &b| {
        // (one box: the race in hand)
        let first = |k: usize| u8::from(Some(k) != hand);
        let (da, db) = (off(a), off(b));
        if (da - db).abs() < 0.01 { first(a).cmp(&first(b)) } else { da.total_cmp(&db) }
    })?;
    if off(near) <= road_course::SHOW_NEAR { Some(near) } else { hand.or(Some(near)) }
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
    let coast = runs.on_race();
    let now = runs.run.as_ref().map(|r| r.0);
    let busy = runs
        .run
        .as_ref()
        .is_some_and(|r| r.1.phase == Phase::Running);
    // (A race under way goes on wherever it is driven; one armed, or finished with its time still
    // on the readout, is not taken for another whose start box it passes.)
    let here = here_of(runs, o.pos).map(|k| (k, k < runs.races.len()));
    let result = scene_held(runs) == Some(Held::Result);
    let kept = runs.run.as_ref().is_some_and(|(_, r)| {
        r.arming.is_some() || r.phase == Phase::Armed || r.phase == Phase::Done && (runs.note.is_some() || result)
    });
    let here = match here {
        _ if coast && busy && !jumped => now,
        Some((_, true)) if coast && kept && !jumped => now,
        h => h.map(|h| h.0),
    };
    if jumped {
        // Back to the start, a reset or a new car: the cards showing (a yard finish card
        // up to 20 s) go at once, before any summary this queues, which then shows.
        runs.hud.push(HudEvent::Clear);
    }
    // Why a race under way ends here (None: it goes on).
    let ended = (coast && busy && jumped).then(|| {
        // (The back-to-start key puts the car at the run's start or the scene's, both
        // before the start line.)
        let home = runs.along.is_some_and(|a| a <= 0.0);
        if prev.is_some_and(|l| l.2 != sim.cars[0].car_gen) {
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
                along_at(runs, last_pos) / 1000.0,
                courses::clock_text(run.total())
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
        if let Some(k) = next.filter(|k| *k < runs.races.len()) {
            runs.chosen = Some(runs.races[k].place);
        }
        note_race_bests(runs, sim);
    }
    if runs.live.is_some() && runs.race().is_some_and(|r| is_made(r)) {
        let far = |p: &[f64; 2]| (p[0] - o.pos[0]).hypot(p[1] - o.pos[1]) >= TRACE_STEP;
        if runs.trace.last().is_none_or(far) {
            runs.trace.push(o.pos);
        }
    }
    if let Some(live) = runs.live.as_mut() {
        live.wall += frame.wall_dt;
        live.autodrive |= frame.autodrive;
        live.aids |= sim.aids.traction;
        if !live.changed {
            let now = class_of(sim);
            live.changed = live.params != params_print(sim)
                || now.car != live.class.car
                || now.fit != live.class.fit
                || now.road != live.class.road;
        }
    }
    let Some(k) = runs.run.as_ref().map(|r| r.0) else {
        return;
    };
    let (at, car, own) = (runs.placed(), o.pos, seen(runs, k, o));
    let Some((_, run)) = runs.run.as_mut() else {
        return;
    };
    let course = &runs.courses[k];
    let coast = course.place.is_race();
    let mut cones = std::mem::take(&mut runs.cones);
    cone_states(sim, course, at, &mut cones);
    let events = run.update(course, own, &cones);
    if events.contains(&Event::Started) {
        // A new run or lap: the place's cones up again, away from the car, and the parked cars back.
        let r = course.cone_offset..course.cone_offset + course.cones.len();
        sim.reset_cones_in(r, car, KEEP_CONES);
        sim.reset_parked_free();
        cone_states(sim, course, at, &mut cones);
        run.take_cones(&cones);
    }
    runs.cones = cones;
    if coast {
        if race_events(runs, sim, &events, o, frame) && runs.persist {
            if let Err(e) = runs.records.save(&Records::file()) {
                warn!("{e}");
            }
        }
        return;
    }
    if let Some(d) = &mut runs.driven {
        d.aids |= sim.aids.traction;
    }
    let finished = events.iter().find_map(|e| match e {
        Event::Finished { time, penalties, skipped: 0, .. } => Some([time + penalties, *penalties]),
        _ => None,
    });
    if let (Some(times), Some((_, run))) = (finished, &runs.run) {
        let driver = run.entrant.as_ref().and_then(|e| e.name.as_deref());
        // (The last step is the finish: the total.)
        let splits = run.last_splits.split_last().map_or(Vec::new(), |(_, s)| s.to_vec());
        // (As in a race, a car changed on the way is no one car's run.)
        let now = class_of(sim);
        let driven = runs.driven.as_ref().filter(|d| {
            !runs.trial && (&d.car, &d.fit, &d.road) == (&now.car, &now.fit, &now.road)
        });
        runs.finished = driven.zip(runs.ghost_key(sim)).map(|(class, k)| {
            let entry = Runs::result(&k, driver, class, times, splits);
            (k, entry)
        });
    }
    if events.contains(&Event::Started) {
        runs.driven = Some(class_of(sim));
    }
    let save = take_events(runs, events, sim.cars[0].kind.key());
    note_still(runs, o.speed, o.t);
    if save && runs.persist {
        if let Err(e) = runs.bests.save(&courses::Bests::file()) {
            warn!("{e}");
        }
    }
}

/// The points of a try's trace are this far apart [m] (a choice: some on every street of a block).
const TRACE_STEP: f64 = 4.0;
/// Why the finished run of a race being made is no record.
const A_TRY: &str = "A TRY";

/// A finished try of the race being made.
#[derive(Clone, Debug)]
pub struct Tried {
    /// The version of the race it was, and where the car went.
    pub version: String,
    pub trace: Vec<[f64; 2]>,
    /// The splits it missed, and its time [s], the resets' penalties in it.
    pub missed: u32,
    pub time: f64,
}

/// The try's card goes, and the line of its finish with it: the player went on.
pub fn end_card(runs: &mut Runs) {
    runs.hud.push(HudEvent::Clear);
    runs.note = None;
}

/// Whether the car stands past the finish of a try: there a gamepad opens the course map too.
pub fn try_is_over(runs: &Runs) -> bool {
    runs.stands && try_in_hand(runs)
}

/// Whether the run in hand is a finished try.
pub fn try_in_hand(runs: &Runs) -> bool {
    runs.run.as_ref().is_some_and(|r| r.1.phase == Phase::Done) && runs.race().is_some_and(|c| is_made(c))
}

/// Whether this is the race being made (`race_draft`).
fn is_made(r: &Resolved) -> bool {
    r.place.key() == crate::race_draft::ID
}

/// For pictures (`M7_COURSE_MAP_THEN`): the race being made finished as by a drive along its line, `missed`
/// splits not crossed, the car standing a little past its finish. False until the car is there.
pub fn finish_made(runs: &mut Runs, sim: &mut crate::sim::Sim, missed: u32) -> bool {
    let Some(c) = runs.race().filter(|c| is_made(c)).cloned() else { return false };
    let Some((p, d)) = c.point_at(c.length() + 8.0) else { return false };
    let o = observe(sim);
    if (o.pos[0] - p[0]).hypot(o.pos[1] - p[1]) > 4.0 {
        if let Err(e) = sim.put_in_box(0, p, (-d[1]).atan2(d[0])) {
            warn!("{e}");
        }
        return false;
    }
    let Some(k) = runs.races.iter().position(|r| std::sync::Arc::ptr_eq(r, &c)) else { return false };
    let mut run = Run::armed(&runs.courses[k], Entrant::default());
    (run.phase, run.t0, run.now, run.result) = (Phase::Done, o.t - PICTURE_S, o.t, Some((PICTURE_S, 0.0)));
    runs.run = Some((k, run));
    race_events(runs, sim, &[Event::Started], o, Frame::default());
    let n = (c.length() / TRACE_STEP) as usize;
    runs.trace = (0..=n).filter_map(|i| Some(c.point_at(i as f64 * TRACE_STEP)?.0)).collect();
    let done = Event::Finished { time: PICTURE_S, penalties: 0.0, skipped: missed, counts: courses::Counts::default() };
    race_events(runs, sim, &[done], o, Frame::default());
    true
}

/// The time on `finish_made`'s clock [s] (invented).
const PICTURE_S: f64 = 218.4;

/// A race's events of one step: its start (the route hints out, what the run
/// starts with noted), its splits (the readout's note and the gap to the reference run)
/// and its finish (judged by `race_verdict`, noted in the records). Whether the records
/// changed (to save).
fn race_events(
    runs: &mut Runs,
    sim: &mut crate::sim::Sim,
    events: &[Event],
    o: Obs,
    frame: Frame,
) -> bool {
    if events.is_empty() {
        return false;
    }
    let Some(c) = runs.race().cloned() else {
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
                    sim.cars[0].kind.label()
                );
                sim.put_out_hint_cones(&c.hints);
                runs.note = None;
                runs.split_gap = None;
                runs.trace = vec![o.pos];
                runs.live = Some(Live {
                    class: class_of(sim),
                    params: params_print(sim),
                    splits: Vec::new(),
                    wall: 0.0,
                    autodrive: frame.autodrive,
                    aids: sim.aids.traction,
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
                    .reference(&live.class, &c.runs_key, &c.version, &c.start.name)
                    .and_then(|r| road_records::split_gap(r, &c.version, &c.start.name, &sp));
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
            Event::Finished {
                time,
                penalties,
                skipped,
                counts,
            } => {
                // (The run's time: driving time plus the resets' penalties.)
                let driving = *time;
                let time = driving + *penalties;
                let resets = counts.road_resets;
                let pen = if resets > 0 {
                    format!("  {} +{:.0} s", results::counts_text(*counts), penalties)
                } else {
                    String::new()
                };
                sim.take_in_hint_cones();
                runs.split_gap = None;
                let Some(live) = runs.live.take() else {
                    continue;
                };
                let same = !live.changed;
                let trial = runs.trial.then(|| results::ON_TRIAL.to_string());
                let why = race_verdict(*skipped, live.autodrive, same, driving, live.wall);
                let made = is_made(&c);
                if made {
                    runs.trace.push(o.pos);
                    let trace = std::mem::take(&mut runs.trace);
                    runs.tried = Some(Tried { version: c.version.clone(), trace, missed: *skipped, time });
                }
                let text = match why.or(trial).or(made.then(|| A_TRY.to_string())) {
                    Some(why) => {
                        format!(
                            "FINISH {}{pen}  NOT A RECORD: {why}",
                            courses::clock_text(time)
                        )
                    }
                    None => {
                        let class = road_records::Class {
                            aids: live.class.aids || live.aids,
                            ..live.class
                        };
                        let splits = live.splits.iter().map(|s| Some(s.t)).collect();
                        runs.finished = runs.key_of(&class.car, Some(&class)).map(|k| {
                            let driver = Some(runs.driver.as_str());
                            let entry = Runs::result(&k, driver, &class, [time, *penalties], splits);
                            (k, entry)
                        });
                        let date = road_records::today();
                        save |= runs.records.note_course(&c, &date);
                        let n = runs.records.note_run(road_records::Record {
                            course: c.runs_key.clone(),
                            start: c.start.name.clone(),
                            version: c.version.clone(),
                            scene: c.scene.clone(),
                            driver: runs.driver.clone(),
                            class,
                            time,
                            resets,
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
                        format!("FINISH {}{pen}{tag}", courses::clock_text(time))
                    }
                };
                info!("timed run: finish line at {}: {text}", c.finish.name);
                runs.note = Some((text, o.t + FINISH_NOTE_S));
            }
            Event::Reached(_) | Event::Penalty(_) => {}
        }
    }
    if save {
        note_race_bests(runs, sim);
    }
    save
}

/// How many presses of the reset key the car's move since the last tick was, when it was
/// only resets in place, which a race goes on across (0: something else, or none):
/// `resets` teleports and resets, `in_place` resets in place among them, `new_gen` a new
/// car or scene.
pub fn race_reset(resets: u32, in_place: u32, new_gen: bool) -> u32 {
    if resets > 0 && resets == in_place && !new_gen {
        in_place
    } else {
        0
    }
}

/// `presses` resets of a race (`Run::road_reset`): `courses::ROAD_RESET_S` and a
/// pop-up each while its clock runs. Whether any was charged.
fn road_resets(hud: &mut Vec<HudEvent>, run: &mut Run, presses: u32) -> bool {
    let mut charged = false;
    for _ in 0..presses {
        if let Some(Event::Penalty(p)) = run.road_reset() {
            hud.push(HudEvent::Penalty(p));
            charged = true;
        }
    }
    charged
}

/// The reset key during a race under way: the car back on the course's street
/// where it last was on it (`Runs::last_on`), in the right-hand lane heading along the
/// run (`Roads::lane`), stopped; `courses::ROAD_RESET_S` on the clock for each of the
/// key's `presses` (several while paused), which goes on. The move crosses no line.
fn back_on_course(
    runs: &mut Runs,
    sim: &mut crate::sim::Sim,
    spot: road_course::OnCourse,
    presses: u32,
) {
    let (p, yaw, level) = spot.lane;
    sim.teleport_level(0, p, yaw, level);
    runs.along = runs.race().and_then(|c| c.locate(p)).map(|(m, _)| m);
    runs.off_route = None;
    if let Some((_, run)) = runs.run.as_mut() {
        road_resets(&mut runs.hud, run, presses);
        info!(
            "timed run: car reset, back on the course at km {:.2} of the run, {} with {} \
             resets: the clock goes on",
            runs.along.unwrap_or(0.0) / 1000.0,
            courses::clock_text(run.total()),
            run.road_resets
        );
    }
    // Not a jump: the run goes on from here (from where it is put, once the ground there is
    // read).
    runs.last_pos = Some(p);
    runs.landing = sim.world_place.as_ref().map(|_| p);
    runs.last_tick = sim.world_place.is_none().then_some((
        sim.ticks,
        sim.cars[0].resets,
        sim.cars[0].car_gen,
        sim.scene_gen,
        sim.cars[0].resets_in_place,
    ));
}

/// Along the course of the race in hand at `p` without a jump (`road_course::Resolved::steady_along`).
fn steady_at(runs: &Runs, p: Option<[f64; 2]>) -> Option<f64> {
    runs.race()?.steady_along(p?)
}

/// Along the course of the race in hand at `p` [m] (0 off it).
fn along_at(runs: &Runs, p: Option<[f64; 2]>) -> f64 {
    let at = runs.race().zip(p).and_then(|(c, p)| c.locate(p));
    at.map_or(0.0, |(m, _)| m)
}

/// The best of the race in hand for the car as it is now (its class) and its record
/// across the classes, on its course as it is now: for the readout.
fn note_race_bests(runs: &mut Runs, sim: &crate::sim::Sim) {
    let Some(c) = runs.race().cloned() else {
        runs.race_best = None;
        runs.race_record = None;
        return;
    };
    runs.race_best = runs.records.best(&class_of(sim), &c.runs_key, &c.version).cloned();
    runs.race_record = runs
        .records
        .on(&c.runs_key, &c.version)
        .min_by(|a, b| a.time.total_cmp(&b.time))
        .cloned();
}

/// R on a place: to the place's safe spot nearest the car (none past a line the run has
/// not crossed), a penalty if its clock runs; the run goes on (the move ends nothing and
/// crosses no line). Off the places: as anywhere else.
fn reset_on_course(runs: &mut Runs, sim: &mut crate::sim::Sim, at: [f64; 2]) {
    let Some(k) = lot_course_at(runs, at) else {
        sim.reset_in_place(0);
        return;
    };
    let at = runs.own(at);
    let course = &runs.courses[k];
    // (The cones out: one put away before a start is not in the way. In the courses'
    // metres, on the deck's own ground there.)
    let cones: Vec<[f64; 2]> = (course.cone_offset..course.cone_offset + course.cones.len())
        .filter(|&i| sim.cones_out.get(i).copied().unwrap_or(true))
        .filter_map(|i| sim.cones.get(i))
        .map(|c| runs.own([c.x.x, c.x.z]))
        .collect();
    let run = runs.run.as_mut().filter(|r| r.0 == k).map(|r| &mut r.1);
    let step = run
        .as_ref()
        .filter(|r| r.phase == Phase::Running)
        .map(|r| r.step);
    let was_on = runs.was_on.map(|w| w.0);
    let ground: &dyn m7_physics::Terrain = match &runs.deck {
        Some(d) => d.ground.as_ref(),
        None => sim.terrain.as_ref(),
    };
    let spot = course.safe_spot(ground, at, step, &cones, was_on);
    let at_deck = runs.deck.as_ref().map(|d| d.at);
    match spot {
        Some((p, yaw, _)) => sim.teleport(0, at_deck.map_or(p, |a| a.to_frame(p)), yaw),
        None => sim.reset_in_place(0),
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
        sim.cars[0].resets,
        sim.cars[0].car_gen,
        sim.scene_gen,
        sim.cars[0].resets_in_place,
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
            // (A race's splits: `race_events`.)
            Event::Passed { .. } => {}
            Event::Reached(_) if runs.trial => {}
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
                let v = match runs.trial && skipped == 0 {
                    true => results::Verdict::OnTrial,
                    false => results::verdict(&car_before, record_before.as_ref(), &finish),
                };
                if !runs.trial {
                    save |= runs.bests.note_finish(place, car, &finish, run.furthest);
                }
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
                    runs.hud
                        .push(HudEvent::Lap(results::lap_card(place, &lap, tag)));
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
    let kind = sim.0.cars[0].kind;
    runs.trial = crate::models::in_use().is_some_and(|m| m.tried(kind));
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

/// The first keys of the functions the runs' texts name, as the Keyboard tab has them, for
/// a race's readout, the records pane and a scene change held (`held_text`).
fn note_keys(
    mut runs: ResMut<Runs>,
    wheel: Option<Res<crate::wheel::WheelState>>,
    touch: Option<Res<crate::touch_view::TouchMode>>,
    pads: Query<Entity, With<Gamepad>>,
) {
    let Some(w) = wheel else {
        return;
    };
    let k = w.keys.first(crate::controls::Function::RestartRun);
    if runs.restart_key != k {
        runs.restart_key = k;
    }
    let k = w.keys.first(crate::controls::Function::CourseMap);
    if runs.map_key != k {
        runs.map_key = k;
    }
    let pad = w.pick_pad(pads.iter()).is_some();
    if runs.pad != pad {
        runs.pad = pad;
    }
    let k = w.keys.first(crate::controls::Function::Reset);
    if runs.reset_key != k {
        runs.reset_key = k;
    }
    let k = w.keys.first(crate::controls::Function::NextScene);
    if runs.next_scene_key != k {
        runs.next_scene_key = k;
    }
    let k = w
        .keys
        .first(crate::controls::Function::BackToStart)
        .filter(|_| !touch.is_some_and(|t| t.enabled));
    if runs.back_key != k {
        runs.back_key = k;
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
    /// Lines under what to do (a race's: off the route, a split's time, the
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
    if c.place.is_race() {
        return race_readout(runs, run, key, touch);
    }
    let row = runs.bests.get(c.place, car);
    let running = run.phase == Phase::Running;
    let name = || results::name_or_dash(run.entrant.as_ref().and_then(|e| e.name.as_deref()));
    let state = match run.phase {
        Phase::Idle => start_hint(key, touch),
        // (While the cones come out after the start: wait for them.)
        Phase::Ready if run.arming.is_some() => "get set".to_string(),
        Phase::Ready => ready_hint(key, touch),
        Phase::Armed => format!("{}: {}", name(), c.place.def().armed),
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

/// A race's record as a readout line: "car best  21:04.3 · Mia · la Piera · 17 Dec".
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

/// A race's readout: before a start only at the start box (as the loop's on the
/// loop: what to do there, the course under it), then all the way.
fn race_readout(runs: &Runs, run: &Run, key: Option<&str>, touch: bool) -> Option<Readout> {
    let c = runs.race()?;
    let along = runs.along?;
    let note = runs.note.as_ref().filter(|n| n.1 >= runs.now).map(|n| &n.0);
    let mut notes = Vec::new();
    // (The clock: driving time plus the resets' penalties so far.)
    let mut clock = run.total();
    // At the start box: within `SHOW_NEAR` of its middle.
    let at_box = runs.last_pos.is_some_and(|p| {
        let m = c.box_at.0;
        (p[0] - m[0]).hypot(p[1] - m[1]) <= road_course::SHOW_NEAR
    });
    let course = || {
        format!(
            "{:.2} km, {} splits, start line at {}",
            c.length() / 1000.0,
            c.splits.len(),
            c.start.name
        )
    };
    let name = || results::name_or_dash(run.entrant.as_ref().and_then(|e| e.name.as_deref()));
    let state = match run.phase {
        // In the box, or armed: as on the loop. (A run ended by the back-to-start key:
        // its note under this; the car is in the box already.)
        Phase::Ready if run.arming.is_some() => "get set".to_string(),
        Phase::Ready => {
            notes.push(course());
            ready_hint(key, touch)
        }
        Phase::Armed => format!("{}: {}", name(), c.place.def().armed),
        // Near the box (again, after a finish: back at the start).
        Phase::Idle | Phase::Done if at_box => {
            notes.push(course());
            start_hint(key, touch)
        }
        // A run that ended on the way: the readout says so for a while (`ENDED_NOTE_S`),
        // and how to start again.
        Phase::Idle => {
            let n = note.filter(|n| n.starts_with(ENDED))?;
            clock = 0.0;
            notes.push(match (&runs.restart_key, touch) {
                (_, true) => "drive back to the start box".to_string(),
                (Some(k), false) => format!("{k} / D-pad up: back to the start box"),
                (None, false) => "the restart key: back to the start box".to_string(),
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
        let reset = match (&runs.reset_key, touch) {
            (Some(k), false) => format!("{k}: reset"),
            _ => "reset".to_string(),
        };
        notes.insert(
            0,
            format!(
                "OFF THE ROUTE ({}): back to the course, or {reset} (+{:.0} s)",
                distance_text(d),
                courses::ROAD_RESET_S
            ),
        );
    }
    // (The ended note is the state line itself.)
    if let Some(n) = note.filter(|n| !n.starts_with(ENDED) || *n != &state) {
        notes.push(n.clone());
    }
    Some(Readout {
        place: c.place.label(),
        lap: None,
        clock: courses::clock_text(clock),
        gap: runs.split_gap.filter(|_| run.phase == Phase::Running),
        counts: match run.phase {
            Phase::Running | Phase::Done => results::counts_text(run.counts()),
            _ => String::new(),
        },
        state,
        notes,
        car_best: runs.race_best.as_ref().map(|r| record_line("car best", r)),
        record: runs.race_record.as_ref().map(|r| record_line("record", r)),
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

    /// One driver's name: the records pane's placeholder ("Player") is no name to the
    /// prompt; a name set in the records pane longer than the prompt's 12 characters is offered cut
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
        let (p, yaw) = crate::challenges::lot_start("yard").unwrap();
        sim.teleport(0, p, yaw);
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
        let (p, yaw) = crate::challenges::lot_start("yard-slalom").unwrap();
        sim.teleport(0, p, yaw);
        sim.tick(&Default::default());
        step(&mut r, &mut sim, false);
        assert_eq!(r.courses[r.run.as_ref().unwrap().0].place, Place::Yard);
        r.run.as_mut().unwrap().1.phase = Phase::Running;
        let carry = |sim: &mut crate::sim::Sim, x: f64, z: f64| {
            let pose = sim.cars[0].car.chassis_pose();
            let o = m7_physics::nalgebra::Vector3::new(x, pose.translation.y, z);
            sim.cars[0].car.set_pose(o, pose.rotation);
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
        let (p, yaw) = crate::challenges::lot_start("circuit-climb").unwrap();
        sim.teleport(0, p, yaw);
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
        let pose = sim.cars[0].car.chassis_pose();
        assert!((pose.translation.x - home[0]).hypot(pose.translation.z - home[1]) < 0.5);
        assert!((sim.cones[n].x.x - sim.layout.cones[n][0]).abs() < 1e-9);
        // Driven a little, then teleported: the run starts again from nothing.
        for _ in 0..10 {
            sim.tick(&Default::default());
            step(&mut r, &mut sim, false);
        }
        r.run.as_mut().unwrap().1.phase = Phase::Running;
        sim.teleport(0, p, yaw);
        sim.tick(&Default::default());
        step(&mut r, &mut sim, false);
        assert_eq!(r.run.as_ref().unwrap().1.phase, Phase::Idle);
        // Back in the lot: no run.
        sim.reset_to_start(0);
        sim.tick(&Default::default());
        step(&mut r, &mut sim, false);
        assert!(r.run.is_none());
        // The readout follows the run.
        assert!(readout(&r, "scheggia", None, false).is_none());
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

    /// Before the start, in the box of every challenge of the lot (the road's:
    /// `road_course_tests`): not elsewhere, not rolling, not once the start is pressed.
    #[test]
    fn before_the_start_in_every_box() {
        for (place, _) in Place::lot() {
            let mut sim = crate::sim::Sim::new();
            let mut r = runs();
            sim.tick(&Default::default());
            step(&mut r, &mut sim, false);
            assert!(!before_the_start(&r), "in the lot");
            sim.place(0, place.def().key).unwrap();
            assert!(tick_until(&mut r, &mut sim, Phase::Ready), "{place:?}");
            assert!(before_the_start(&r), "{place:?}");
            assert!(arm(&mut r, None));
            assert!(!before_the_start(&r), "{place:?}: accepted");
            run_for(&mut r, &mut sim, courses::CONE_FADE_S + 0.01);
            for phase in [Phase::Armed, Phase::Running, Phase::Done, Phase::Idle] {
                r.run.as_mut().unwrap().1.phase = phase;
                assert!(!before_the_start(&r), "{place:?}: {phase:?}");
            }
            sim.place(0, place.def().key).unwrap();
            assert!(tick_until(&mut r, &mut sim, Phase::Ready));
            let v = m7_physics::nalgebra::Vector3::new(3.0, 0.0, 0.0);
            let still = m7_physics::nalgebra::Vector3::zeros();
            sim.cars[0].car.set_motion(v, still);
            sim.tick(&Default::default());
            step(&mut r, &mut sim, false);
            assert!(!before_the_start(&r), "{place:?}: rolling");
        }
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
        let (p, yaw) = crate::challenges::lot_start("yard").unwrap();
        assert!((p[0] - centre[0]).hypot(p[1] - centre[1]) < 1e-9, "{p:?}");
        sim.teleport(0, p, yaw);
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
        sim.teleport(0, p, yaw);
        assert!(tick_until(&mut r, &mut sim, Phase::Ready));
        let v = m7_physics::nalgebra::Vector3::new(3.0, 0.0, 0.0);
        sim.cars[0]
            .car
            .set_motion(v, m7_physics::nalgebra::Vector3::zeros());
        sim.tick(&Default::default());
        step(&mut r, &mut sim, false);
        assert_eq!(r.run.as_ref().unwrap().1.phase, Phase::Ready);
        assert_eq!(start_pressed(&r), None, "rolling");
        // The yard finished, standing away from the box: not asked.
        let (p2, yaw2) = crate::challenges::lot_start("yard-slalom").unwrap();
        sim.teleport(0, p2, yaw2);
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
        let (p, yaw) = crate::challenges::lot_start("circuit").unwrap();
        let sb = crate::courses::Course::lot(crate::challenges::Place::Circuit, 0).start_box;
        assert!(p[0] > sb[0] && p[0] < sb[1] && p[1] > sb[2] && p[1] < sb[3]);
        sim.teleport(0, p, yaw);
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
        let (p, yaw) = crate::challenges::lot_start("yard").unwrap();
        sim.teleport(0, p, yaw);
        assert!(tick_until(&mut r, &mut sim, Phase::Ready));
        assert!(answer(&mut r, Some("Anna".into())));
        assert_eq!(r.last_name.as_deref(), Some("Anna"));
        // Under way, somewhere else in the yard, a cone down.
        let (p2, yaw2) = crate::challenges::lot_start("yard-slalom").unwrap();
        {
            let run = &mut r.run.as_mut().unwrap().1;
            run.phase = Phase::Running;
            run.cones_hit = 1;
        }
        sim.teleport(0, p2, yaw2);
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
        let t = sim.cars[0].car.chassis_pose().translation;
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
            sim.place(0, at).unwrap();
            sim.tick(&Default::default());
            step(&mut r, &mut sim, false);
            let (k, run) = r.run.as_mut().unwrap();
            let place = r.courses[*k].place;
            run.phase = Phase::Running;
            run.cones_hit = 1;
            let before = sim.cars[0].car.chassis_pose().translation;
            sim.change_car_in_place(0, CarKind::Piera);
            sim.tick(&Default::default());
            step(&mut r, &mut sim, false);
            let t = sim.cars[0].car.chassis_pose().translation;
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
        let pose = sim.cars[0].car.chassis_pose();
        let o = m7_physics::nalgebra::Vector3::new(x, pose.translation.y, z);
        sim.cars[0].car.set_pose(o, pose.rotation);
    }

    /// In the yard's start box, stopped, the start pressed under a name, the fade over:
    /// armed.
    fn armed_in_the_yard() -> (crate::sim::Sim, Runs) {
        let mut sim = crate::sim::Sim::new();
        let mut r = runs();
        let (p, yaw) = crate::challenges::lot_start("yard").unwrap();
        sim.teleport(0, p, yaw);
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
            waiting: false,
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
        let (p, yaw) = crate::challenges::lot_start("yard").unwrap();
        sim.teleport(0, p, yaw);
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
        sim.teleport(0, p, yaw);
        assert!(tick_until(&mut r, &mut sim, Phase::Ready));
        let w = ask_start(r, sim, false);
        assert!(!w.resource::<crate::name_prompt::NamePrompt>().is_open());
        assert!(!w.resource::<crate::UiFlags>().paused);
        // Rolling in the box: not opened, the ask taken.
        let mut sim = crate::sim::Sim::new();
        let mut r = runs();
        sim.teleport(0, p, yaw);
        assert!(tick_until(&mut r, &mut sim, Phase::Ready));
        let v = m7_physics::nalgebra::Vector3::new(3.0, 0.0, 0.0);
        sim.cars[0]
            .car
            .set_motion(v, m7_physics::nalgebra::Vector3::zeros());
        sim.tick(&Default::default());
        step(&mut r, &mut sim, false);
        let w = ask_start(r, sim, true);
        assert!(!w.resource::<crate::name_prompt::NamePrompt>().is_open());
        assert!(!w.resource::<crate::UiFlags>().paused);
        assert!(!w.resource::<StartAsk>().0, "taken");
    }

    /// The game's list of challenges, as the binary carries it.
    fn the_list() -> Vec<crate::challenge_list::Entry> {
        crate::challenge_list::games()
    }

    /// The drawer's Go in the lot: the car in the yard's start box (where the list puts
    /// it, within the course's own box), stopped, facing out, and nothing started: the run
    /// there is a fresh one, not accepted, until the start key is pressed in the box.
    #[test]
    fn go_puts_the_car_in_the_box_and_starts_nothing() {
        let mut sim = crate::sim::Sim::new();
        let mut r = runs();
        r.last_name = Some("Anna".into());
        step(&mut r, &mut sim, false);
        let list = the_list();
        let yard = list.iter().find(|e| e.id == "yard").unwrap();
        assert!(go(&mut r, &mut sim, yard).is_ok());
        let m = yard.marks(None).unwrap();
        let o = observe(&sim);
        assert!(
            (o.pos[0] - m.box_at[0]).hypot(o.pos[1] - m.box_at[1]) < 0.05,
            "{:?} against {:?}",
            o.pos,
            m.box_at
        );
        let course = r.courses.iter().find(|c| c.place == Place::Yard).unwrap();
        assert!(course.in_start_box(o.pos));
        run_for(&mut r, &mut sim, 1.0 + courses::CONE_FADE_S);
        assert_eq!(accepted(&r, Place::Yard), 0.0, "nothing accepted by Go");
        let run = &r.run.as_ref().unwrap().1;
        assert_eq!(
            run.phase,
            Phase::Ready,
            "standing in the box, waiting for the start key"
        );
        assert!(run.arming.is_none());
    }

    /// Go to the yard's box on the lot, from the start and from beside it. An entry with a box and no
    /// course has no run anywhere: refused in plain words, and nothing moves.
    #[test]
    fn go_takes_the_car_to_any_challenge_s_box() {
        let mut sim = crate::sim::Sim::new();
        let mut r = runs();
        step(&mut r, &mut sim, false);
        let list = the_list();
        let entry = |id: &str| list.iter().find(|e| e.id == id).unwrap().clone();
        let near = |sim: &crate::sim::Sim, e: &crate::challenge_list::Entry| {
            let m = marks_here(sim, e).expect("the box on this ground");
            let o = observe(sim);
            (o.pos[0] - m.box_at[0]).hypot(o.pos[1] - m.box_at[1])
        };
        // In the lot, to the yard.
        go(&mut r, &mut sim, &entry("yard")).unwrap();
        assert!(sim.in_lot());
        assert!(near(&sim, &entry("yard")) < 0.05);
        // A box and no course yet: refused, nothing moves.
        let mut only = entry("coast");
        only.id = "box-only".into();
        assert_eq!(place_of(&only), None);
        let before = observe(&sim).pos;
        assert_eq!(go(&mut r, &mut sim, &only), Err(no_run_text(&only)));
        assert_eq!(go_refused(&r, &sim, &only), Some(no_run_text(&only)));
        assert_eq!(observe(&sim).pos, before);
        // Again to the yard.
        go(&mut r, &mut sim, &entry("yard")).unwrap();
        assert!(sim.in_lot());
        assert!(near(&sim, &entry("yard")) < 0.05);
    }

    /// The prompt's answer arms the run through `arm`: the cones fade in after the name
    /// is chosen and the run is armed `CONE_FADE_S` later. A name confirmed becomes the
    /// last name, a blanked one clears it (as the file then says), and Keep keeps it.
    #[test]
    fn the_prompt_answer_arms_after_the_fade() {
        let mut sim = crate::sim::Sim::new();
        let mut r = runs();
        let (p, yaw) = crate::challenges::lot_start("yard").unwrap();
        sim.teleport(0, p, yaw);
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
        let (p, yaw) = crate::challenges::lot_start("yard").unwrap();
        sim.teleport(0, p, yaw);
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
            sim.teleport(0, [spot[0], spot[1] - 6.0], south);
            let v = m7_physics::nalgebra::Vector3::new(8.0, 0.0, 0.0);
            sim.cars[0]
                .car
                .set_motion(v, m7_physics::nalgebra::Vector3::zeros());
            (sim, i, spot)
        };
        let ((mut sim, i, spot), (mut twin, ..)) = (start(true), start(false));
        let (mut r, mut rt) = (runs(), runs());
        let before = sim.cones[i].clone();
        let input = crate::controls::shaping::RawInput {
            clutch: 1.0,
            ..Default::default()
        };
        let mut nearest = f64::MAX;
        for _ in 0..1500 {
            sim.tick(&input);
            twin.tick(&input);
            step(&mut r, &mut sim, false);
            step(&mut rt, &mut twin, false);
            assert_eq!(sim.cars[0].car.state(), twin.cars[0].car.state());
            let t = sim.cars[0].car.chassis_pose().translation;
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
        let (p2, _) = crate::challenges::lot_start("yard-slalom")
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
        sim.reset_to_start(0);
        run_for(&mut r, &mut sim, courses::CONE_FADE_S + 0.1);
        assert!(r.run.is_none());
        assert_eq!(cones_out(&r, Place::Yard), None);
        assert!(lot_out(&sim), "back in the lot");
        // On a road and back: as at the start.
        to_a_road(&mut sim);
        sim.set_scene(crate::scene::SceneId::Lot).unwrap();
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
        let (p, yaw) = crate::challenges::lot_start("yard").unwrap();
        let (p2, yaw2) = crate::challenges::lot_start("yard-slalom")
            .unwrap();
        sim.teleport(0, p2, yaw2);
        run_for(&mut r, &mut sim, 0.01);
        assert_eq!(r.run.as_ref().unwrap().1.phase, Phase::Idle);
        assert_eq!(start_marker(&r, Place::Yard), (1.0, false), "idle");
        sim.teleport(0, p, yaw);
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
        let ro = readout(&r, "piera", None, false).unwrap();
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
        let ro = readout(&r, "piera", None, false).unwrap();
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
        let ro = readout(&r, "piera", None, false).unwrap();
        assert_eq!(ro.state, "Anna: go when ready");
        assert_eq!(ro.clock, "0:00.0");
        r.run = Some((k, Run::armed(&r.courses[k], Entrant { name: None })));
        let ro = readout(&r, "piera", None, false).unwrap();
        assert_eq!(ro.state, "—: go when ready");
        // Before the start: how to start, by what the player holds.
        r.run = Some((k, Run::new(&r.courses[k])));
        let state = |r: &Runs, key, touch| readout(r, "piera", key, touch).unwrap().state;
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
            "piera",
            best_row(107.3, "Anna", "2026-12-17"),
        );
        set_best(
            &mut r,
            Place::Yard,
            "camoscio",
            best_row(99.0, "Anna", "2026-12-12"),
        );
        let ro = readout(&r, "piera", None, false).unwrap();
        assert_eq!(
            ro.car_best.as_deref(),
            Some("car best  1:47.3 · Anna · la Piera · 17 Dec")
        );
        assert_eq!(
            ro.record.as_deref(),
            Some("record    1:39.0 · Anna · il Camoscio · 12 Dec")
        );
        // The loop while armed: the line starts the clock.
        let k = run_in(&mut r, Place::Circuit);
        r.run = Some((k, Run::armed(&r.courses[k], named)));
        let ro = readout(&r, "piera", None, false).unwrap();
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
            road_resets: 0,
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
            "piera",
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
            foot.right.starts_with("1:47.3 · Anna · la Piera"),
            "{foot:?}"
        );
        let row = r.bests.get(Place::Yard, "piera");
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
            "piera",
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
            "camoscio",
            best_row(50.0, "Bo", "2026-12-12"),
        );
        assert!(!take_events(&mut r, vec![Event::Started], "piera"));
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
            "piera",
        );
    }

    fn count(r: &Runs, what: fn(&HudEvent) -> bool) -> usize {
        r.hud.iter().filter(|e| what(e)).count()
    }

    /// A car model on trial: the yard's finish and the loop's laps are shown with their times,
    /// the card says why nothing is kept, and the bests stay as they were.
    #[test]
    fn a_model_on_trial_sets_no_best() {
        let mut r = runs();
        r.courses = courses::courses(0);
        r.trial = true;
        let before = r.bests.clone();
        let done = || Event::Finished {
            time: 40.0,
            penalties: 0.0,
            skipped: 0,
            counts: Counts::default(),
        };
        for (place, title) in [(Place::Yard, "TEST YARD — FINISHED"), (Place::Circuit, "LAP 1")] {
            let k = r.courses.iter().position(|c| c.place == place).unwrap();
            r.run = Some((k, Run::armed(&r.courses[k], Entrant { name: None })));
            r.hud.clear();
            let events = vec![Event::Started, Event::Reached(3), done()];
            assert!(!take_events(&mut r, events, "piera"), "nothing to save");
            let (HudEvent::Finish(card) | HudEvent::Lap(card)) = &r.hud[0] else {
                panic!("{:?}", r.hud)
            };
            assert_eq!(card[0].left, title);
            assert!(card.iter().any(|l| l.left == "NOT SAVED: MODEL ON TRIAL"), "{card:?}");
            assert!(!card.iter().any(|l| l.left.contains("BEST!") || l.left.contains("FIRST")));
        }
        assert_eq!(r.bests, before);
    }

    #[test]
    fn laps_fill_the_session_and_queue_lap_cards() {
        let mut r = on_the_loop();
        let s = r.session.as_ref().expect("a visit from the first start");
        assert_eq!(
            (s.place, s.car.as_str(), s.laps.len()),
            (Place::Circuit, "piera", 0)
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
        let row = r.bests.get(Place::Circuit, "piera");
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
        let ro = readout(&r, "piera", None, false).unwrap();
        assert!((ro.gap.unwrap() + 0.5).abs() < 1e-9, "{:?}", ro.gap);
        assert_eq!(ro.lap, Some(r.run.as_ref().unwrap().1.lap + 1));
        // Not running: no gap, no lap number.
        r.run.as_mut().unwrap().1.phase = Phase::Armed;
        let ro = readout(&r, "piera", None, false).unwrap();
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
        take_events(&mut r, vec![Event::Started], "piera");
        lap_done(&mut r, 61.0);
        end_visit(&mut r);
        assert_eq!(summaries(&r), 1);
        let Some(HudEvent::Summary(c)) = r.hud.last() else {
            panic!()
        };
        assert_eq!(c[0].left, "SCRUB LOOP — 1 LAP");
        // A visit with no lap done: no summary, however it ends.
        r.hud.clear();
        take_events(&mut r, vec![Event::Started], "piera");
        note_still(&mut r, 0.0, 100.0);
        note_still(&mut r, 0.0, 200.0);
        end_visit(&mut r);
        assert_eq!(summaries(&r), 0);
        // Rolling between two stops: the wait starts again.
        take_events(&mut r, vec![Event::Started], "piera");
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
        // (as if the ground had changed)
        r.built = None;
        build_courses(&mut r, &sim);
        assert_eq!(r.hud, [HudEvent::Clear]);
        assert!(r.run.is_none() && r.session.is_none());
        r.hud.clear();
        r.built = None;
        build_courses(&mut r, &sim);
        assert!(r.hud.is_empty(), "once");
        let mut fresh = runs();
        build_courses(&mut fresh, &sim);
        assert!(fresh.hud.is_empty());
        // Through `step` on a road.
        let mut r = runs();
        let mut sim = crate::sim::Sim::new();
        run_for(&mut r, &mut sim, 0.05);
        to_a_road(&mut sim);
        sim.tick(&Default::default());
        step(&mut r, &mut sim, false);
        assert_eq!(r.hud, [HudEvent::Clear]);
    }

    /// Into a made-up world of bricks, with no run on its ground.
    fn to_a_road(sim: &mut crate::sim::Sim) {
        let root = crate::world_folders::country();
        let region = crate::sim::area_named(root, crate::world_folders::VILLAGES[0]).unwrap();
        sim.set_world_at(root, &region).unwrap();
    }

    /// The restart mid-visit: the cards showing cleared, then the visit's summary, once.
    #[test]
    fn a_restart_mid_visit_summarises_once() {
        let mut sim = crate::sim::Sim::new();
        let (p, yaw) = crate::challenges::lot_start("circuit").unwrap();
        sim.teleport(0, p, yaw);
        let mut r = runs();
        sim.tick(&Default::default());
        step(&mut r, &mut sim, false);
        let k = r.run.as_ref().unwrap().0;
        assert_eq!(r.courses[k].place, Place::Circuit);
        let anna = Entrant {
            name: Some("Anna".into()),
        };
        r.run = Some((k, Run::armed(&r.courses[k], anna)));
        take_events(&mut r, vec![Event::Started], "scheggia");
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
        take_events(&mut r, vec![Event::Started], "scheggia");
        lap_done(&mut r, 60.0);
        r.hud.clear();
        sim.reset_to_start(0);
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
        let (p, yaw) = crate::challenges::lot_start("yard").unwrap();
        sim.teleport(0, p, yaw);
        sim.tick(&Default::default());
        step(&mut r, &mut sim, false);
        r.hud.push(HudEvent::Finish(Vec::new()));
        sim.reset_to_start(0);
        sim.tick(&Default::default());
        step(&mut r, &mut sim, false);
        assert_eq!(r.hud.last(), Some(&HudEvent::Clear), "{:?}", r.hud);
        // A new car where it stands: the same.
        r.hud.clear();
        r.hud.push(HudEvent::Finish(Vec::new()));
        sim.set_car(0, crate::cars::CarKind::Piera);
        sim.tick(&Default::default());
        step(&mut r, &mut sim, false);
        assert_eq!(r.hud.last(), Some(&HudEvent::Clear), "{:?}", r.hud);
    }

    /// A scene change asked for as the player's ways ask (`input::choose_scene`), to the
    /// lot, which can always be had: why it was refused, the scene as it was (none: made).
    fn refused(r: &Runs, sim: &mut crate::sim::Sim) -> Option<Held> {
        let was = (sim.scene, sim.scene_gen);
        let why = scene_held(r);
        if let Some(w) = why {
            // (the next-scene key asks first, before it looks for a place to go to)
            assert_eq!(crate::input::next_scene(sim, r, &mut Default::default()), Err(held_text(r, w)));
        }
        let out = crate::input::choose_scene(sim, r, crate::scene::SceneId::Lot);
        assert_eq!(out.err(), why.map(|w| held_text(r, w)));
        assert_eq!((sim.scene, sim.scene_gen) == was, why.is_some());
        why
    }

    /// A frame of the run HUD, `dt` seconds on, the car at `speed`.
    fn hud_frame(r: &mut Runs, hud: &mut crate::run_hud::RunHud, dt: f64, speed: f64) {
        hud.tick(dt, false);
        hud.frame(r, speed, false);
    }

    /// The car back at the start, as its key puts it, and the step after it.
    fn back(r: &mut Runs, sim: &mut crate::sim::Sim) {
        crate::input::back_to_start(sim);
        sim.tick(&Default::default());
        step(r, sim, false);
    }

    /// The car put at each place of a scripted drive (`courses::yard_seen`, `lap_seen`), at
    /// its heading and speed, the run seeing it there: no physics between.
    fn put_along(r: &mut Runs, sim: &mut crate::sim::Sim, seen: &[Obs]) {
        use m7_physics::nalgebra::{UnitQuaternion, Vector3};
        let t0 = sim.ticks + 1;
        for o in seen {
            let y = sim.cars[0].car.chassis_pose().translation.y;
            let yaw = (-o.fwd[1]).atan2(o.fwd[0]);
            let turn = UnitQuaternion::from_axis_angle(&Vector3::y_axis(), yaw);
            let car = &mut sim.cars[0].car;
            car.set_pose(Vector3::new(o.pos[0], y, o.pos[1]), turn);
            car.set_motion(Vector3::new(o.speed, 0.0, 0.0), Vector3::zeros());
            sim.ticks = t0 + ((o.t - seen[0].t) / crate::sim::DT).round() as u64;
            step(r, sim, false);
        }
    }

    /// One finish (the yard): no scene change from the start pressed until the finish card
    /// is gone; a Go to another scene is refused as well. Back to the start lets go of it.
    /// (The run and its card are the scripted clean drive's, through the run's own checks.)
    #[test]
    fn a_yard_run_holds_the_scene() {
        let mut sim = crate::sim::Sim::new();
        let mut r = runs();
        let mut hud = crate::run_hud::RunHud::default();
        let (p, yaw) = crate::challenges::lot_start("yard").unwrap();
        sim.teleport(0, p, yaw);
        assert!(tick_until(&mut r, &mut sim, Phase::Ready));
        assert_eq!(scene_held(&r), None, "standing in the box, nothing started");
        // The start pressed: get set, then armed.
        assert!(arm(&mut r, Some("Anna".into())));
        assert_eq!(r.run.as_ref().unwrap().1.phase, Phase::Ready);
        assert_eq!(refused(&r, &mut sim), Some(Held::Run), "get set");
        run_for(&mut r, &mut sim, courses::CONE_FADE_S + 0.01);
        assert_eq!(r.run.as_ref().unwrap().1.phase, Phase::Armed);
        assert_eq!(refused(&r, &mut sim), Some(Held::Run), "armed");
        // Out of the box (within the drive's first 30 places, 11 m): under way.
        let seen = courses::yard_seen();
        let from = seen.iter().position(|o| o.speed > 0.0).unwrap();
        let (out, on) = seen[from..].split_at(30);
        put_along(&mut r, &mut sim, out);
        assert_eq!(r.run.as_ref().unwrap().1.phase, Phase::Running);
        assert_eq!(refused(&r, &mut sim), Some(Held::Run), "under way");
        // Go to a challenge on another scene is a scene change; the run goes on.
        let list = the_list();
        let coast = list.iter().find(|e| e.id == "coast").unwrap();
        let gen = sim.scene_gen;
        assert_eq!(go(&mut r, &mut sim, coast), Err(held_text(&r, Held::Run)));
        assert_eq!(sim.scene_gen, gen);
        assert_eq!(r.run.as_ref().unwrap().1.phase, Phase::Running);
        // On to the finish: the card, queued and then on screen.
        put_along(&mut r, &mut sim, on);
        assert_eq!(r.run.as_ref().unwrap().1.phase, Phase::Done);
        let queued = r.hud.clone();
        assert_eq!(count(&r, |e| matches!(e, HudEvent::Finish(_))), 1);
        assert_eq!(refused(&r, &mut sim), Some(Held::Result), "the card queued");
        hud_frame(&mut r, &mut hud, 0.1, 0.0);
        assert!(r.hud.is_empty() && hud.run_card());
        assert_eq!(refused(&r, &mut sim), Some(Held::Result), "on screen");
        assert_eq!(r.run.as_ref().unwrap().1.phase, Phase::Done);
        // Its time over: nothing holds the scene, though the run is still there.
        hud_frame(&mut r, &mut hud, crate::run_hud::CARD_MAX_S + 0.1, 0.0);
        assert!(!hud.run_card() && r.run.is_some());
        assert_eq!(scene_held(&r), None, "finished, the card gone");
        // The card on screen again, then back to the start: the run and its card gone.
        r.hud = queued;
        hud_frame(&mut r, &mut hud, 0.1, 0.0);
        assert_eq!(scene_held(&r), Some(Held::Result));
        back(&mut r, &mut sim);
        hud_frame(&mut r, &mut hud, 0.1, 0.0);
        assert!(r.run.is_none() && !hud.run_card());
        assert_eq!(refused(&r, &mut sim), None, "back at the start");
    }

    /// Laps (the loop): no scene change while armed, on a lap or with a lap's card showing,
    /// nor after a restart, which arms the run again; back to the start lets go of it, the
    /// visit's summary showing or not. (The lap and its card are the scripted lap's, through
    /// the run's own lines.)
    #[test]
    fn a_run_of_laps_holds_the_scene() {
        let mut sim = crate::sim::Sim::new();
        let mut hud = crate::run_hud::RunHud::default();
        let (p, yaw) = crate::challenges::lot_start("circuit").unwrap();
        sim.teleport(0, p, yaw);
        let mut r = runs();
        assert!(tick_until(&mut r, &mut sim, Phase::Ready));
        assert_eq!(scene_held(&r), None);
        assert!(arm(&mut r, Some("Anna".into())));
        run_for(&mut r, &mut sim, courses::CONE_FADE_S + 0.01);
        assert_eq!(r.run.as_ref().unwrap().1.phase, Phase::Armed);
        assert_eq!(refused(&r, &mut sim), Some(Held::Run), "armed");
        // Over the line (9 m on, within the lap's first 40 places), then round: its card.
        let seen = courses::lap_seen();
        let (out, on) = seen.split_at(40);
        put_along(&mut r, &mut sim, out);
        assert_eq!(r.run.as_ref().unwrap().1.phase, Phase::Running);
        assert_eq!(refused(&r, &mut sim), Some(Held::Run), "on a lap");
        put_along(&mut r, &mut sim, on);
        assert_eq!(count(&r, |e| matches!(e, HudEvent::Lap(_))), 1);
        assert_eq!(r.session.as_ref().unwrap().laps.len(), 1);
        hud_frame(&mut r, &mut hud, 0.1, 8.0);
        assert!(hud.run_card());
        assert_eq!(refused(&r, &mut sim), Some(Held::Run), "the next lap");
        // The card alone holds it, for its time.
        let run = r.run.take();
        assert_eq!(refused(&r, &mut sim), Some(Held::Result), "the card alone");
        hud_frame(&mut r, &mut hud, crate::run_hud::LAP_CARD_S + 0.1, 8.0);
        assert_eq!(scene_held(&r), None, "the card gone");
        r.run = run;
        assert_eq!(refused(&r, &mut sim), Some(Held::Run), "the lap goes on");
        // Restarted: armed again under the same name.
        step(&mut r, &mut sim, true);
        run_for(&mut r, &mut sim, 0.01);
        hud_frame(&mut r, &mut hud, 0.1, 0.0);
        assert_eq!(r.run.as_ref().unwrap().1.phase, Phase::Armed);
        assert_eq!(refused(&r, &mut sim), Some(Held::Run), "restarted: armed");
        back(&mut r, &mut sim);
        hud_frame(&mut r, &mut hud, 0.1, 0.0);
        assert!(r.run.is_none());
        assert_eq!(refused(&r, &mut sim), None, "back at the start");
    }

    /// The coast run's rule without its scene (with it: `road_course_tests`): it has no
    /// card, so its finish holds the scene as long as the readout shows the finish's line; a
    /// run ended on the way holds nothing, though the readout says so for a while. (Set by
    /// hand on the yard's course: the rule reads the phase and the note, not the place.)
    #[test]
    fn the_coast_run_s_finish_line_holds_the_scene() {
        let mut sim = crate::sim::Sim::new();
        let mut r = runs();
        run_in(&mut r, Place::Yard);
        for (phase, held) in [
            (Phase::Idle, None),
            (Phase::Ready, None),
            (Phase::Armed, Some(Held::Run)),
            (Phase::Running, Some(Held::Run)),
        ] {
            r.run.as_mut().unwrap().1.phase = phase;
            assert_eq!(scene_held(&r), held, "{phase:?}");
        }
        r.run.as_mut().unwrap().1.phase = Phase::Done;
        r.note = Some(("FINISH 21:04.3".into(), r.now + FINISH_NOTE_S));
        assert_eq!(refused(&r, &mut sim), Some(Held::Result), "its line shows");
        r.now += FINISH_NOTE_S + 0.1;
        assert_eq!(refused(&r, &mut sim), None, "its time over");
        r.run.as_mut().unwrap().1.phase = Phase::Idle;
        r.note = Some((format!("{ENDED}: car moved"), r.now + ENDED_NOTE_S));
        assert_eq!(scene_held(&r), None, "ended");
    }

    /// Why it is held and the way out, with the back-to-start key as the player has it, and
    /// in words alone where it has none (and on the touch layer).
    #[test]
    fn a_held_scene_change_says_the_way_out() {
        let mut r = runs();
        let key = crate::keymap::KeyMap::default()
            .first(crate::controls::Function::BackToStart)
            .expect("it has a key");
        assert_eq!(
            held_text(&r, Held::Run),
            format!("no scene change during a timed run: {key} (back to the start) ends it")
        );
        assert_eq!(
            held_text(&r, Held::Result),
            format!(
                "no scene change while a run's result shows: {key} (back to the start) clears it"
            )
        );
        r.back_key = None;
        assert_eq!(
            held_text(&r, Held::Run),
            "no scene change during a timed run: back to the start ends it"
        );
        assert_eq!(
            held_text(&r, Held::Result),
            "no scene change while a run's result shows: back to the start clears it"
        );
    }

    /// The back-to-start key's name follows the key map, and there is none on the touch
    /// layer.
    #[test]
    fn the_back_key_is_noted_from_the_key_map() {
        use crate::controls::Function;
        use bevy::ecs::system::RunSystemOnce;
        let mut w = bevy::prelude::World::new();
        w.insert_resource(runs());
        w.insert_resource(crate::wheel::WheelState::default());
        let noted = |w: &mut bevy::prelude::World| {
            w.run_system_once(note_keys).unwrap();
            w.resource::<Runs>().back_key.clone()
        };
        let key = crate::keymap::KeyMap::default().first(Function::BackToStart);
        assert!(key.is_some());
        w.resource_mut::<Runs>().back_key = None;
        assert_eq!(noted(&mut w), key, "no touch layer in the app");
        let screen = bevy::math::Vec2::new(1600.0, 900.0);
        let insets = crate::touch::Insets::default();
        w.insert_resource(crate::touch_view::TouchMode {
            enabled: true,
            visible: true,
            insets,
            layout: crate::touch::layout(screen, insets, false),
            scale: 1.0,
        });
        assert_eq!(noted(&mut w), None, "touch");
        w.resource_mut::<crate::touch_view::TouchMode>().enabled = false;
        assert_eq!(noted(&mut w), key, "touch off");
        w.resource_mut::<crate::wheel::WheelState>()
            .keys
            .take_over(Function::BackToStart, 0, bevy::prelude::KeyCode::KeyZ)
            .unwrap();
        assert_eq!(noted(&mut w).as_deref(), Some("Z"), "rebound");
    }
}

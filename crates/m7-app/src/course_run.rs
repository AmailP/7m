//! The timed run on the circuit, in the yard and on the coast road, on the Bevy side:
//! watches the car after each physics step (`courses::Run`), shows the readout in the
//! HUD's top bar, keeps the best times (`courses::Bests`; the coast road's records,
//! `road_records`; saved in game runs only), and restarts a run on its key.
//!
//! Held outside the physics: it reads the car and the cones and never writes them, except
//! on the restart key (which puts the car at the run's start and stands the cones up, as
//! the back-to-start key does). The clock is sim time, so it holds still while paused or
//! replaying, and a rewind cannot leave a run with a wrong time.
//!
//! The coast road's fair-run rules (`coast_verdict`): a teleport, a reset, a new car or a
//! new scene ends the run (as on the lot); so does the car more than
//! `road_course::OFF_ROUTE` from the route for `OUT_S`. A finished run is a record only
//! with every split passed, no autodrive, the car's parameters, options and road as at the
//! start on every frame of the run (no setup change on the way), and the clock not
//! slowed: sim time at least `SLOWED` of the real time the run took while not paused and
//! no more than `MAX_LOST` behind it (a frame slower than
//! `sim::MAX_CATCH_UP` slows the sim, and the driver would get more time than the clock
//! shows). Pausing, and rewind (which only replays), do not touch the run.

use crate::courses::{self, Course, Event, Obs, Phase, Place, Run};
use crate::hud::{RunPanel, RunText};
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
/// How long a split's and a finish's note stays on the panel [s] (a choice: long enough
/// to read at speed, gone before the next split).
const SPLIT_NOTE_S: f64 = 8.0;
const FINISH_NOTE_S: f64 = 12.0;

pub struct CourseRunPlugin {
    /// Load and save the best times and records (game runs; not tool runs).
    pub persist: bool,
    /// `--driver` for this run (None: the saved name).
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
        }
        if let Some(d) = &self.driver {
            runs.driver = road_records::clean_name(d);
        }
        app.insert_resource(runs)
            .init_resource::<RestartAsk>()
            .add_systems(
                Update,
                update_runs
                    .in_set(crate::Stage::Physics)
                    .after(crate::step_physics),
            )
            .add_systems(Update, show_run.in_set(crate::Stage::Hud));
    }
}

/// The restart key was pressed (set by `input`, taken here).
#[derive(Resource, Default)]
pub struct RestartAsk(pub bool);

#[derive(Resource)]
pub struct Runs {
    pub courses: Vec<Course>,
    /// The run in the place the car is in.
    pub run: Option<(usize, Run)>,
    pub bests: courses::Bests,
    pub persist: bool,
    last_tick: Option<(u64, u32, u32, u32)>,
    /// Since when the car has been out of its run's place (sim time).
    out_since: Option<f64>,
    /// The cones' states (kept to fill each frame without allocating).
    cones: Vec<(f64, f64)>,
    /// A line shown for a while after a lap or a run ends: (text, until sim time).
    note: Option<(String, f64)>,
    /// The scene the courses were built for (`Sim::scene_gen`).
    built: Option<u32>,
    /// The coast road's course as found in the scene (None off it).
    pub coast: Option<Resolved>,
    /// The coast road's records and the driver's name.
    pub records: Records,
    pub driver: String,
    /// The coast run under way: what it started with and what it met.
    live: Option<Live>,
    /// Where the car is along the coast course [m from the start] (None off it).
    along: Option<f64>,
    /// The coast course's best of the car as it is now [s] (shown in the readout).
    coast_best: Option<f64>,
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
}

impl Runs {
    /// An empty set, not saving, the default driver (tests and tool runs).
    pub fn for_tests_or_tools() -> Runs {
        Runs {
            courses: Vec::new(),
            run: None,
            bests: courses::Bests::default(),
            persist: false,
            last_tick: None,
            out_since: None,
            cones: Vec::new(),
            note: None,
            built: None,
            coast: None,
            records: Records::default(),
            driver: road_records::DEFAULT_DRIVER.to_string(),
            live: None,
            along: None,
            coast_best: None,
        }
    }

    #[cfg(test)]
    pub fn for_tests() -> Runs {
        Runs::for_tests_or_tools()
    }

    /// The driver's name from the drawer: used from now on, and saved (game runs).
    pub fn set_driver(&mut self, name: &str) -> Result<(), String> {
        self.driver = road_records::clean_name(name);
        if self.persist {
            road_records::save_driver(&self.driver)?;
        }
        Ok(())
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
/// component.
pub fn cone_states(sim: &crate::sim::Sim, c: &Course, out: &mut Vec<(f64, f64)>) {
    out.clear();
    out.extend(c.cones.iter().enumerate().map(
        |(k, spot)| match sim.cones.get(c.cone_offset + k) {
            Some(cone) => {
                let moved = (cone.x.x - spot[0]).hypot(cone.x.z - spot[1]);
                let up = (cone.q * m7_physics::nalgebra::Vector3::y()).y;
                (moved, up)
            }
            None => (0.0, 1.0),
        },
    ));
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

fn new_run(runs: &Runs, k: usize) -> Option<(usize, Run)> {
    Some((k, Run::new(&runs.courses[k])))
}

/// One update after the physics (or a restart): pure apart from the resource (the tests;
/// the game passes its frame, `step_with`).
#[cfg(test)]
pub fn step(runs: &mut Runs, sim: &mut crate::sim::Sim, restart: bool) {
    step_with(runs, sim, restart, Frame::default());
}

/// The courses of the scene the car is in: the lot's two, the coast road's when the
/// scene has it, else none.
fn build_courses(runs: &mut Runs, sim: &crate::sim::Sim) {
    runs.built = Some(sim.scene_gen);
    runs.run = None;
    runs.note = None;
    runs.live = None;
    runs.coast = None;
    runs.courses.clear();
    match &sim.road {
        None => runs.courses = courses::courses(sim.layout.lot_cones),
        Some(road) => match road_course::resolve(&road.scene, &road.terrain) {
            Ok(r) => {
                info!("timed run: {}", r.describe());
                for (n, why) in &r.dropped {
                    info!("timed run: split {n} left out: {why}");
                }
                runs.courses = vec![road_course::course(&r, &road.terrain)];
                runs.coast = Some(r);
            }
            Err(e) => debug!("no timed run on this scene: {e}"),
        },
    }
}

/// One update after the physics (or a restart), with what the frame brings.
pub fn step_with(runs: &mut Runs, sim: &mut crate::sim::Sim, restart: bool, frame: Frame) {
    if runs.built != Some(sim.scene_gen) {
        build_courses(runs, sim);
    }
    if runs.courses.is_empty() {
        runs.run = None;
        return;
    }
    let o = observe(sim);
    // On the coast road: how far along the course, and whether on the route at all.
    let mut on_route = None;
    runs.along = None;
    if let (Some(c), Some(road)) = (&runs.coast, &sim.road) {
        if let Some((s, d, _)) = road.terrain.nearest_on(0, o.pos[0], o.pos[1]) {
            runs.along = Some(c.along(s));
            on_route = Some(d.abs() <= road_course::OFF_ROUTE);
        }
    }
    let here_of = |runs: &Runs| match on_route {
        Some(on) => on.then_some(0),
        None => runs.courses.iter().position(|c| c.holds(o.pos)),
    };
    if restart {
        let k = runs.run.as_ref().map(|r| r.0).or_else(|| here_of(runs));
        if let Some(k) = k {
            if let (Some(c), Some(road)) = (&runs.coast, sim.road.clone()) {
                let (p, yaw, level) = road_course::home(&road.terrain, c);
                sim.teleport_level(p, yaw, level);
            } else {
                let (p, yaw) = runs.courses[k].home;
                sim.teleport(p, yaw);
            }
            sim.reset_cones();
            runs.run = new_run(runs, k);
            runs.note = None;
            runs.live = None;
            runs.last_tick = None;
            runs.out_since = None;
            runs.coast_best = coast_best(runs, sim);
        }
        return;
    }
    // New physics only (paused, replaying, frozen: nothing to see).
    let key = (sim.ticks, sim.resets, sim.car_gen, sim.scene_gen);
    if runs.last_tick.is_some_and(|l| l.0 == key.0) {
        return;
    }
    // A teleport, a reset or a new car ends the run (the restart key starts a new one).
    let jumped = runs
        .last_tick
        .is_some_and(|l| l.1 != key.1 || l.2 != key.2 || l.3 != key.3);
    runs.last_tick = Some(key);
    let here = here_of(runs);
    let now = runs.run.as_ref().map(|r| r.0);
    let busy = runs
        .run
        .as_ref()
        .is_some_and(|r| r.1.phase == Phase::Running);
    if let Some(next) = follow(here, now, busy, jumped, &mut runs.out_since, o.t) {
        runs.note = None;
        runs.live = None;
        runs.run = next.and_then(|k| new_run(runs, k));
        if runs.coast.is_some() {
            runs.coast_best = coast_best(runs, sim);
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
    let car = sim.kind.key();
    let mut save = false;
    let mut save_records = false;
    for e in run.update(course, o, &cones) {
        match e {
            Event::Started => {
                // A new run or lap: the place's cones up again, away from the car.
                let r = course.cone_offset..course.cone_offset + course.cones.len();
                sim.reset_cones_in(r, o.pos, KEEP_CONES);
                cone_states(sim, course, &mut cones);
                run.take_cones(&cones);
                if course.place == Place::Coast {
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
            }
            Event::Passed { step, time } => {
                let (Some(c), Some(live)) = (&runs.coast, runs.live.as_mut()) else {
                    continue;
                };
                let Some(p) = c.splits.get(step) else {
                    continue;
                };
                let sp = Split {
                    name: p.name.clone(),
                    m: p.m,
                    t: time,
                };
                let gap = runs
                    .records
                    .reference(&live.class, &c.version, &c.start.name)
                    .and_then(|r| road_records::split_gap(r, &c.start.name, &sp));
                let mut text = format!("{}  {}", p.name.to_uppercase(), courses::clock_text(time));
                if let Some(g) = gap {
                    text += &format!("  {}", road_records::gap_text(g));
                }
                runs.note = Some((text, o.t + SPLIT_NOTE_S));
                live.splits.push(sp);
            }
            Event::Finished {
                time,
                penalties: _,
                skipped,
            } if course.place == Place::Coast => {
                let (Some(c), Some(live)) = (&runs.coast, runs.live.take()) else {
                    continue;
                };
                let same = !live.changed;
                let text = match coast_verdict(skipped, live.autodrive, same, time, live.wall) {
                    Some(why) => {
                        format!("FINISH {}  NOT A RECORD: {why}", courses::clock_text(time))
                    }
                    None => {
                        let date = road_records::today();
                        save_records |= runs.records.note_course(c, &date);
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
                        save_records |= n.kept;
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
                runs.note = Some((text, o.t + FINISH_NOTE_S));
            }
            Event::Finished {
                time,
                penalties,
                skipped,
            } => {
                let total = time + penalties;
                let what = if course.laps { "LAP" } else { "FINISH" };
                let best = runs.bests.get(course.place, car).0;
                save |= runs
                    .bests
                    .note_finish(course.place, car, total, skipped, run.furthest);
                let text = if skipped > 0 {
                    // A shortcut: shown, not a time.
                    let s = if skipped == 1 { "" } else { "S" };
                    format!(
                        "{what} {}  NO TIME: {skipped} {}{s} MISSED",
                        courses::clock_text(total),
                        if course.laps { "STATION" } else { "CHALLENGE" },
                    )
                } else {
                    let tag = if best.is_none_or(|b| total < b) {
                        "  BEST"
                    } else {
                        ""
                    };
                    format!(
                        "{what} {}  (+{:.0} s){tag}",
                        courses::clock_text(total),
                        penalties
                    )
                };
                runs.note = Some((text, o.t + 6.0));
            }
            Event::Reached(st) => {
                if course.place != Place::Coast {
                    save |= runs.bests.note(course.place, car, None, st);
                }
            }
        }
    }
    runs.cones = cones;
    if save && runs.persist {
        if let Err(e) = runs.bests.save(&courses::Bests::file()) {
            warn!("{e}");
        }
    }
    if save_records {
        runs.coast_best = coast_best(runs, sim);
        if runs.persist {
            if let Err(e) = runs.records.save(&Records::file()) {
                warn!("{e}");
            }
        }
    }
}

/// The coast course's best for the car as it is now [s].
fn coast_best(runs: &Runs, sim: &crate::sim::Sim) -> Option<f64> {
    let c = runs.coast.as_ref()?;
    runs.records
        .best(&class_of(sim), &c.version)
        .map(|r| r.time)
}

fn update_runs(
    mut runs: ResMut<Runs>,
    mut sim: ResMut<SimRes>,
    mut ask: ResMut<RestartAsk>,
    flags: Res<crate::UiFlags>,
    real: Res<Time<Real>>,
) {
    let restart = std::mem::take(&mut ask.0) && !flags.paused && !flags.frozen;
    let frame = Frame {
        autodrive: flags.autodrive,
        wall_dt: if flags.paused || flags.frozen {
            0.0
        } else {
            real.delta_secs_f64()
        },
    };
    step_with(&mut runs, &mut sim.0, restart, frame);
}

/// The readout's lines: place, clock and penalties, the next station, best and furthest.
pub fn readout(runs: &Runs, car: &str) -> Option<String> {
    let (k, run) = runs.run.as_ref()?;
    let c = &runs.courses[*k];
    if c.place == Place::Coast {
        return coast_readout(runs, run);
    }
    let (best, furthest) = runs.bests.get(c.place, car);
    let mut lines = Vec::new();
    let clock = courses::clock_text(run.clock());
    let pen = run.penalties();
    let state = match run.phase {
        Phase::Idle => match c.place {
            Place::Circuit => format!("{:.2} km lap: cross the line to start", c.length / 1000.0),
            Place::Yard => "stop in the start box".to_string(),
            Place::Coast => String::new(),
        },
        Phase::Ready => "go when ready".to_string(),
        Phase::Running => format!("next: {}", run.next_label(c)),
        Phase::Done => "finished".to_string(),
    };
    let mut head = format!("{}   {clock}", c.place.label());
    if pen > 0.0 {
        head += &format!("  +{pen:.0} s");
    }
    if c.laps && run.lap > 0 {
        head += &format!("   lap {}", run.lap + 1);
    }
    lines.push(head);
    lines.push(state);
    if let Some((n, _)) = &runs.note {
        lines.push(n.clone());
    }
    let mut tail = Vec::new();
    if let Some(b) = best {
        tail.push(format!("best {}", courses::clock_text(b)));
    }
    if c.laps && furthest > 0 && best.is_none() {
        tail.push(format!(
            "furthest: {}",
            c.stations[furthest.min(c.stations.len() - 1)]
        ));
    }
    if !tail.is_empty() {
        lines.push(tail.join("   "));
    }
    Some(lines.join("\n"))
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

/// The coast road's readout: shown near the start before the run, then all the way.
fn coast_readout(runs: &Runs, run: &Run) -> Option<String> {
    let c = runs.coast.as_ref()?;
    let along = runs.along?;
    let state = match run.phase {
        // Before the line (again, after a finish: back at the start).
        Phase::Idle | Phase::Ready | Phase::Done
            if (-road_course::SHOW_BEFORE..=0.0).contains(&along) =>
        {
            format!(
                "{:.2} km, {} splits: start line at {} in {}",
                c.length() / 1000.0,
                c.splits.len(),
                c.start.name,
                distance_text(-along)
            )
        }
        Phase::Idle | Phase::Ready => return None,
        Phase::Running => {
            let next = c.splits.get(run.step).unwrap_or(&c.finish);
            format!("next: {}  {}", next.name, distance_text(next.m - along))
        }
        Phase::Done => "finished".to_string(),
    };
    let mut lines = vec![
        format!(
            "{}   {}",
            Place::Coast.label(),
            courses::clock_text(run.clock())
        ),
        state,
    ];
    if let Some((n, _)) = &runs.note {
        lines.push(n.clone());
    }
    if let Some(b) = runs.coast_best {
        lines.push(format!("best {} (this car)", courses::clock_text(b)));
    }
    Some(lines.join("\n"))
}

fn show_run(
    mut runs: ResMut<Runs>,
    sim: Res<SimRes>,
    rewind: Res<crate::telemetry::Rewind>,
    mut q_panel: Query<&mut Node, With<RunPanel>>,
    mut q_text: Query<&mut Text, With<RunText>>,
) {
    let now = sim.0.ticks as f64 * crate::sim::DT;
    if runs.note.as_ref().is_some_and(|n| now > n.1) {
        runs.note = None;
    }
    // (Not over a replay: the readout is the live run's.)
    let msg = if rewind.shown().is_none() {
        readout(&runs, sim.0.kind.key())
    } else {
        None
    };
    for mut node in &mut q_panel {
        let want = if msg.is_some() {
            Display::Flex
        } else {
            Display::None
        };
        if node.display != want {
            node.display = want;
        }
    }
    // (The HUD's font has no accented letters: "CEFALU".)
    if let Some(m) = msg.map(|m| crate::hud::ascii(&m)) {
        for mut t in &mut q_text {
            if t.0 != m {
                t.0 = m.clone();
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::courses::Phase;

    fn runs() -> Runs {
        Runs::for_tests()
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
        let (p, yaw) = c.start("circuit-hill").unwrap();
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
        assert!(readout(&r, "roadster").is_none());
    }

    /// A car change in place during a run under way (on the loop and in the yard) ends
    /// it: the new car is still in the place, on a fresh run that has to start again, so
    /// no run is finished in another car than the one it began in.
    #[test]
    fn a_car_change_in_place_ends_the_run() {
        use crate::cars::CarKind;
        for at in ["circuit-hill", "yard-slalom"] {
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
}

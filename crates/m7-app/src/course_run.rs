//! The timed run on the circuit and in the yard, on the Bevy side: watches the car after
//! each physics step (`courses::Run`), shows the readout in the HUD's top bar, keeps the
//! best times (`courses::Bests`, saved in game runs only), arms a run from its start box
//! (`start_pressed`, `arm`), and restarts a run on its key.
//!
//! Held outside the physics: it reads the car and the cones and never writes them, except
//! on the restart key (which puts the car at the run's start and stands the cones up, as
//! the back-to-start key does). The clock is sim time, so it holds still while paused or
//! replaying, and a rewind cannot leave a run with a wrong time.

use crate::courses::{self, Course, Entrant, Event, Obs, Phase, Place, Run};
use crate::hud::{RunPanel, RunText};
use crate::SimRes;
use bevy::prelude::*;

pub struct CourseRunPlugin {
    /// Load and save the best times (game runs; not tool runs).
    pub persist: bool,
}

impl Plugin for CourseRunPlugin {
    fn build(&self, app: &mut App) {
        let bests = if self.persist {
            courses::Bests::load(&courses::Bests::file())
        } else {
            courses::Bests::default()
        };
        app.insert_resource(Runs {
            courses: Vec::new(),
            run: None,
            bests,
            persist: self.persist,
            last_tick: None,
            out_since: None,
            cones: Vec::new(),
            note: None,
            last_name: None,
        })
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
    /// The last name a run was armed under (the start prompt's default; kept when a run
    /// is armed with no name).
    #[cfg_attr(not(test), allow(dead_code))] // (the start prompt's, to come)
    pub last_name: Option<String>,
}

#[cfg(test)]
impl Runs {
    /// An empty set, not saving (tests).
    pub fn for_tests() -> Runs {
        Runs {
            courses: Vec::new(),
            run: None,
            bests: courses::Bests::default(),
            persist: false,
            last_tick: None,
            out_since: None,
            cones: Vec::new(),
            note: None,
            last_name: None,
        }
    }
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

/// The start pressed: the place whose prompt to open, only with a run standing in its
/// start box (`Ready`, or `Armed` to give a new name) and the car still.
#[cfg_attr(not(test), allow(dead_code))] // (the start prompt's, to come)
pub fn start_pressed(runs: &Runs) -> Option<Place> {
    let (k, run) = runs.run.as_ref()?;
    (matches!(run.phase, Phase::Ready | Phase::Armed) && run.speed() < courses::STOPPED)
        .then(|| runs.courses[*k].place)
}

/// Arms the run under `name` (the prompt's answer; `None`: no name). False, and nothing
/// changed, without a run in `Ready` or `Armed`. A name given becomes `last_name`.
#[cfg_attr(not(test), allow(dead_code))] // (the start prompt's, to come)
pub fn arm(runs: &mut Runs, name: Option<String>) -> bool {
    let Some((_, run)) = runs.run.as_mut() else {
        return false;
    };
    if !run.arm(Entrant { name: name.clone() }) {
        return false;
    }
    if name.is_some() {
        runs.last_name = name;
    }
    true
}

/// One update after the physics (or a restart): pure apart from the resource.
pub fn step(runs: &mut Runs, sim: &mut crate::sim::Sim, restart: bool) {
    if sim.road.is_some() {
        runs.run = None;
        return;
    }
    if runs.courses.is_empty() {
        runs.courses = courses::courses(sim.layout.lot_cones);
    }
    let o = observe(sim);
    if restart {
        let k = runs
            .run
            .as_ref()
            .map(|r| r.0)
            .or_else(|| runs.courses.iter().position(|c| c.holds(o.pos)));
        if let Some(k) = k {
            let (p, yaw) = runs.courses[k].home;
            sim.teleport(p, yaw);
            sim.reset_cones();
            // Back in the box: armed again under the same entrant, if the run had one.
            let entrant = runs.run.as_ref().and_then(|r| r.1.entrant.clone());
            runs.run = match entrant {
                Some(e) => Some((k, Run::armed(&runs.courses[k], e))),
                None => new_run(runs, k),
            };
            runs.note = None;
            runs.last_tick = None;
            runs.out_since = None;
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
    let here = runs.courses.iter().position(|c| c.holds(o.pos));
    let now = runs.run.as_ref().map(|r| r.0);
    let busy = runs
        .run
        .as_ref()
        .is_some_and(|r| r.1.phase == Phase::Running);
    if let Some(next) = follow(here, now, busy, jumped, &mut runs.out_since, o.t) {
        runs.note = None;
        runs.run = next.and_then(|k| new_run(runs, k));
    }
    let Some((k, run)) = runs.run.as_mut() else {
        return;
    };
    let course = &runs.courses[*k];
    let mut cones = std::mem::take(&mut runs.cones);
    cone_states(sim, course, &mut cones);
    let car = sim.kind.key();
    let mut save = false;
    for e in run.update(course, o, &cones) {
        match e {
            Event::Started => {
                // A new run or lap: the place's cones up again, away from the car.
                let r = course.cone_offset..course.cone_offset + course.cones.len();
                sim.reset_cones_in(r, o.pos, KEEP_CONES);
                cone_states(sim, course, &mut cones);
                run.take_cones(&cones);
            }
            Event::Finished {
                time,
                penalties,
                skipped,
                counts,
            } => {
                let finish = courses::Finish {
                    driving: time,
                    counts,
                    skipped,
                    name: run.entrant.as_ref().and_then(|e| e.name.clone()),
                    date: crate::results::today(),
                };
                let total = finish.total();
                let what = if course.laps { "LAP" } else { "FINISH" };
                let best = runs.bests.get(course.place, car).total;
                save |= runs
                    .bests
                    .note_finish(course.place, car, &finish, run.furthest);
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
                save |= runs.bests.note_reached(course.place, car, st);
            }
            // The pop-ups come with the run HUD.
            Event::Penalty(_) => {}
        }
    }
    runs.cones = cones;
    if save && runs.persist {
        if let Err(e) = runs.bests.save(&courses::Bests::file()) {
            warn!("{e}");
        }
    }
}

fn update_runs(
    mut runs: ResMut<Runs>,
    mut sim: ResMut<SimRes>,
    mut ask: ResMut<RestartAsk>,
    flags: Res<crate::UiFlags>,
) {
    let restart = std::mem::take(&mut ask.0) && !flags.paused && !flags.frozen;
    step(&mut runs, &mut sim.0, restart);
}

/// The readout's lines: place, clock and penalties, the next station, best and furthest.
pub fn readout(runs: &Runs, car: &str) -> Option<String> {
    let (k, run) = runs.run.as_ref()?;
    let c = &runs.courses[*k];
    let row = runs.bests.get(c.place, car);
    let (best, furthest) = (row.total, row.furthest);
    let mut lines = Vec::new();
    let clock = courses::clock_text(run.clock());
    let pen = run.penalties();
    let state = match run.phase {
        Phase::Idle => match c.place {
            Place::Circuit => "stop in the box to start".to_string(),
            Place::Yard => "stop in the start box".to_string(),
        },
        // (The start key comes with the input's start action.)
        Phase::Ready => "press start".to_string(),
        Phase::Armed => match c.place {
            Place::Circuit => "cross the line to start".to_string(),
            Place::Yard => "go when ready".to_string(),
        },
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
    if let Some(m) = msg {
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
        // Armed: asked again (a new name).
        assert!(arm(&mut r, None));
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
        assert!(arm(&mut r, Some("Anna".into())));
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

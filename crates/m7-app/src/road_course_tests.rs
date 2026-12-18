//! The coast road's timed run on the baked scene (`road_course`, `courses::Run` one way,
//! `course_run` on the road): the course found by name in the scene, its splits in order
//! and spaced as aimed, a drive down the route timing every split and the finish, lines
//! that do not count backwards or across a jump, and the run's rules. The tests that need
//! the scene print a note and pass without it (`M7_SCENES`, as the other scene tests).

use crate::course_run::{self, coast_verdict, step, Runs};
use crate::courses::{Course, Event, Obs, Phase, Place, Run};
use crate::road_course::{self, Resolved};
use crate::scene::{RoadScene, SceneId};
use crate::sim::Sim;
use std::sync::Arc;

fn road() -> Option<Arc<RoadScene>> {
    match crate::scene::road(SceneId::TusaCefalu) {
        Ok(r) => Some(r),
        Err(e) => {
            eprintln!("tusa-cefalu scene not available, test skipped: {e}");
            None
        }
    }
}

fn resolved(r: &RoadScene) -> Resolved {
    road_course::resolve(&r.scene, &r.terrain).expect("the course in the scene")
}

/// The splits are all found, in order along the road, a split every 1.5 to 3 km (the one
/// gap under 1.5 km, Camping Lo Scoglio to Galleria Tonnara, is 1.45 km: no named place
/// lies between them that keeps both the tonnara and Milianni), the start at the
/// Lampare below the castle and the finish at the scene's Cefalù.
#[test]
fn the_course_is_found_by_name_in_the_scene() {
    let Some(r) = road() else { return };
    let c = resolved(&r);
    println!("{}", c.describe());
    for p in std::iter::once(&c.start)
        .chain(&c.splits)
        .chain([&c.finish])
    {
        println!(
            "  {:7.0} m  km {:5.2}  {}  <- {}",
            p.s,
            p.m / 1000.0,
            p.name,
            p.from
        );
    }
    assert!(c.dropped.is_empty(), "left out: {:?}", c.dropped);
    assert_eq!(c.splits.len(), road_course::SPLITS.len());
    for (p, m) in c.splits.iter().zip(road_course::SPLITS) {
        assert_eq!(p.name, m.name);
    }
    // West: against the station.
    assert_eq!(c.dir, -1.0);
    let place = |n: &str| r.scene.places.iter().find(|p| p.name == n).unwrap().s;
    assert!(
        (c.start.s - place("Castel di Tusa")).abs() < 400.0,
        "the start at Castel di Tusa: {}",
        c.start.s
    );
    assert_eq!(c.finish.s, place("Cefalù"));
    let mut ms = vec![0.0];
    ms.extend(c.splits.iter().map(|p| p.m));
    ms.push(c.length());
    for w in ms.windows(2) {
        let gap = w[1] - w[0];
        assert!(
            (1400.0..=3000.0).contains(&gap),
            "a gap of {:.2} km at km {:.2}",
            gap / 1000.0,
            w[0] / 1000.0
        );
    }
    assert!((22_000.0..23_500.0).contains(&c.length()), "{}", c.length());
    // The same scene, the same version and identity.
    let again = resolved(&r);
    assert_eq!(again.version, c.version);
    assert_eq!(again.scene, c.scene);
    // The finish moved by a rebake: another version.
    let mut moved = c.finish.clone();
    moved.s -= 300.0;
    let v = road_course::version_of(&r.scene, &c.start, &c.splits, &moved);
    assert_ne!(v, c.version);
}

/// Observations along the route's westbound lane from station `from` to `to` at `v`
/// [m/s], one every `dt` [s], from time `t0`.
fn drive(r: &RoadScene, from: f64, to: f64, v: f64, dt: f64, t0: f64) -> Vec<Obs> {
    let t = &r.terrain;
    let dir = if to < from { -1.0 } else { 1.0 };
    let n = ((to - from).abs() / (v * dt)).ceil() as usize;
    (0..=n)
        .map(|i| {
            let s = from + dir * (i as f64) * v * dt;
            let (p, yaw, _) = t.road_point(0, s.clamp(0.0, 29_000.0), dir * 1.8);
            let f = if dir < 0.0 {
                [-yaw.cos(), yaw.sin()]
            } else {
                [yaw.cos(), -yaw.sin()]
            };
            Obs {
                t: t0 + i as f64 * dt,
                pos: p,
                nose: [p[0] + 1.7 * f[0], p[1] + 1.7 * f[1]],
                fwd: f,
                speed: v,
            }
        })
        .collect()
}

fn feed(run: &mut Run, c: &Course, obs: &[Obs]) -> Vec<Event> {
    obs.iter().flat_map(|o| run.update(c, *o, &[])).collect()
}

/// Down the whole road at 25 m/s: the clock starts at the start line, every split is
/// passed once in order at its distance's time, the finish ends the run with no split
/// missed.
#[test]
fn a_drive_down_the_route_times_every_split_and_the_finish() {
    let Some(r) = road() else { return };
    let c = resolved(&r);
    let course = road_course::course(&c, &r.terrain);
    assert!(course.one_way);
    assert_eq!(course.place, Place::Coast);
    let mut run = Run::new(&course);
    let v = 25.0;
    let from = c.start.s + 200.0;
    let ev = feed(
        &mut run,
        &course,
        &drive(&r, from, c.finish.s - 200.0, v, 0.05, 0.0),
    );
    let started = ev.iter().filter(|e| **e == Event::Started).count();
    assert_eq!(started, 1);
    let passed: Vec<(usize, f64)> = ev
        .iter()
        .filter_map(|e| match e {
            Event::Passed { step, time } => Some((*step, *time)),
            _ => None,
        })
        .collect();
    assert_eq!(passed.len(), c.splits.len() + 1, "{passed:?}");
    for (k, (step, time)) in passed.iter().enumerate() {
        assert_eq!(*step, k);
        let m = c.splits.get(k).unwrap_or(&c.finish).m;
        // The lane is 1.8 m off the centre line: its length differs from the chainage
        // by under 0.5 % on these bends.
        assert!(
            (time - m / v).abs() < 0.005 * m / v + 0.1,
            "split {k}: {time:.2} s for {m:.0} m"
        );
    }
    let fin: Vec<_> = ev
        .iter()
        .filter_map(|e| match e {
            Event::Finished { time, skipped, .. } => Some((*time, *skipped)),
            _ => None,
        })
        .collect();
    assert_eq!(fin.len(), 1);
    assert_eq!(fin[0].1, 0, "no split missed");
    assert_eq!(run.phase, Phase::Done);
    assert!((fin[0].0 - passed.last().unwrap().1).abs() < 1e-9);
}

/// The other way: from Cefalù east past the start, no run starts; a split's line crossed
/// backwards counts for nothing; a jump over lines (a teleport the run was not told of)
/// counts for nothing, and the splits jumped over make the run no time.
#[test]
fn lines_count_only_forwards_and_never_across_a_jump() {
    let Some(r) = road() else { return };
    let c = resolved(&r);
    let course = road_course::course(&c, &r.terrain);
    // Eastbound over the whole course.
    let mut run = Run::new(&course);
    let ev = feed(
        &mut run,
        &course,
        &drive(&r, c.finish.s - 100.0, c.start.s + 100.0, 30.0, 0.05, 0.0),
    );
    assert!(ev.is_empty(), "{ev:?}");
    assert_eq!(run.phase, Phase::Idle);
    // Started, past the first split, then back east over it and west again.
    let mut run = Run::new(&course);
    let s1 = c.splits[0].s;
    let mut t = 0.0;
    let mut go = |run: &mut Run, a: f64, b: f64| {
        let obs = drive(&r, a, b, 20.0, 0.05, t);
        t = obs.last().unwrap().t + 0.05;
        feed(run, &course, &obs)
    };
    let ev = go(&mut run, c.start.s + 50.0, s1 - 30.0);
    assert!(ev.contains(&Event::Started));
    assert_eq!(run.step, 1);
    let ev = go(&mut run, s1 - 30.0, s1 + 30.0);
    assert!(ev.is_empty(), "backwards over a split: {ev:?}");
    let ev = go(&mut run, s1 + 30.0, s1 - 30.0);
    assert!(
        ev.is_empty(),
        "over it again forwards: already passed: {ev:?}"
    );
    assert_eq!(run.step, 1);
    // Backwards over the next split's line from its far side (the car put there).
    let s2 = c.splits[1].s;
    // (Its first observation puts the car there: a jump, nothing counted.)
    let far = drive(&r, s2 - 40.0, s2 + 40.0, 20.0, 0.05, t);
    let ev = feed(&mut run, &course, &far);
    assert!(ev.is_empty(), "backwards over the next split: {ev:?}");
    assert_eq!(run.step, 1);
    t = far.last().unwrap().t + 0.05;
    // A jump from before split 2 to past split 5 in one observation: nothing.
    let before = drive(&r, s2 + 40.0, s2 + 39.0, 20.0, 0.05, t);
    feed(&mut run, &course, &before);
    let after = drive(
        &r,
        c.splits[4].s - 50.0,
        c.splits[4].s - 60.0,
        20.0,
        0.05,
        before.last().unwrap().t + 0.05,
    );
    let ev = feed(&mut run, &course, &after);
    assert!(ev.is_empty(), "across a jump: {ev:?}");
    assert_eq!(run.step, 1);
    // On to the finish from there: splits 2 to 5 never crossed, no time.
    let rest = drive(
        &r,
        c.splits[4].s - 60.0,
        c.finish.s - 100.0,
        30.0,
        0.05,
        after.last().unwrap().t + 0.05,
    );
    let ev = feed(&mut run, &course, &rest);
    let fin = ev.iter().find_map(|e| match e {
        Event::Finished { skipped, .. } => Some(*skipped),
        _ => None,
    });
    assert_eq!(fin, Some(4), "{ev:?}");
    assert_eq!(run.phase, Phase::Done);
    // Driven back east to the start and over its line again: a new run.
    let t = rest.last().unwrap().t + 0.05;
    let back = drive(&r, c.start.s - 30.0, c.start.s + 30.0, 30.0, 0.05, t);
    feed(&mut run, &course, &back);
    let again = drive(
        &r,
        c.start.s + 30.0,
        c.start.s - 30.0,
        30.0,
        0.05,
        back.last().unwrap().t + 0.05,
    );
    let ev = feed(&mut run, &course, &again);
    assert!(ev.contains(&Event::Started), "{ev:?}");
    assert_eq!((run.phase, run.step), (Phase::Running, 0));
}

/// The game's side on the road: `--at lampare` and the restart key put the car before the
/// start line in the westbound lane; the run waits there; a teleport ends a run under
/// way, and the panel says so; off the scene's course (the lot) there is no coast run.
#[test]
fn the_restart_key_and_a_teleport_on_the_road() {
    let Some(_) = road() else { return };
    let mut sim = Sim::new();
    sim.set_scene(SceneId::TusaCefalu).unwrap();
    assert!(sim.start_names().iter().any(|n| n == "Lampare"));
    sim.place("lampare").expect("--at lampare");
    let mut r = Runs::for_tests();
    sim.tick(&Default::default());
    step(&mut r, &mut sim, false);
    let c = r.coast.clone().expect("the coast course");
    let (k, run) = r.run.as_ref().expect("a run waiting");
    assert_eq!(r.courses[*k].place, Place::Coast);
    assert_eq!(run.phase, Phase::Idle);
    let at = |sim: &Sim| {
        let p = sim.car.chassis_pose().translation;
        let road = sim.road.as_ref().unwrap();
        let (s, d, _) = road.terrain.nearest_on(0, p.x, p.z).unwrap();
        (c.along(s), d)
    };
    let (m, d) = at(&sim);
    assert!((m + road_course::HOME_BACK).abs() < 1.0, "{m}");
    assert!(
        d < 0.0,
        "the westbound lane, left of the station's way: {d}"
    );
    let shown = course_run::readout_text(&r).expect("the panel near the start");
    assert!(shown.contains("start line at Lampare"), "{shown}");
    // Pretend it is under way, then the restart key: a fresh run at the start.
    r.run.as_mut().unwrap().1.phase = Phase::Running;
    sim.teleport([0.0, 0.0], 0.0);
    sim.tick(&Default::default());
    step(&mut r, &mut sim, true);
    assert_eq!(r.run.as_ref().unwrap().1.phase, Phase::Idle);
    assert!((at(&sim).0 + road_course::HOME_BACK).abs() < 1.0);
    // Under way, then a teleport along the road: the run starts again from nothing.
    sim.tick(&Default::default());
    step(&mut r, &mut sim, false);
    r.run.as_mut().unwrap().1.phase = Phase::Running;
    sim.place("milianni").unwrap();
    sim.tick(&Default::default());
    step(&mut r, &mut sim, false);
    assert_eq!(r.run.as_ref().unwrap().1.phase, Phase::Idle);
    // Mid-course, the run ended: the panel says so (`course_run::ENDED_NOTE_S`).
    let shown = course_run::readout_text(&r).unwrap_or_default();
    assert!(shown.contains("RUN ENDED: car moved"), "{shown}");
    // Back to the lot: the lot's courses, no coast run.
    sim.set_scene(SceneId::Lot).unwrap();
    sim.tick(&Default::default());
    step(&mut r, &mut sim, false);
    assert!(r.coast.is_none());
    assert!(r.courses.iter().all(|c| c.place != Place::Coast));
}

#[test]
fn the_fair_run_rules() {
    assert_eq!(coast_verdict(0, false, true, 1300.0, 1302.0), None);
    // More than 3 s of real time lost in all, though under 2 %.
    assert!(coast_verdict(0, false, true, 1300.0, 1305.0)
        .unwrap()
        .contains("SLOWED"));
    assert_eq!(
        coast_verdict(0, false, true, 1300.0, 0.0),
        None,
        "no real time counted"
    );
    assert!(coast_verdict(2, false, true, 1300.0, 1300.0)
        .unwrap()
        .contains("2 SPLITS MISSED"));
    assert!(coast_verdict(0, true, true, 1300.0, 1300.0)
        .unwrap()
        .contains("AUTODRIVE"));
    assert!(coast_verdict(0, false, false, 1300.0, 1300.0)
        .unwrap()
        .contains("SETUP"));
    // The clock at 90 % of real time (frames slower than the catch-up limit).
    assert!(coast_verdict(0, false, true, 1170.0, 1300.0)
        .unwrap()
        .contains("SLOWED"));
}

/// The finish at 110 km/h: observed every physics tick (3 cm apart) and every 0.2 s (a
/// slow frame; the timer is fed once a frame, after the frame's physics): the finish is
/// met once either way, at the same time within the step.
#[test]
fn the_finish_line_at_speed_per_tick_and_per_slow_frame() {
    let Some(r) = road() else { return };
    let c = resolved(&r);
    let course = road_course::course(&c, &r.terrain);
    let v = 110.0 / 3.6;
    let mut times = Vec::new();
    for dt in [crate::sim::DT, 0.2] {
        let mut run = Run::new(&course);
        // Running, every split passed: put at the last split's far side.
        run.phase = Phase::Running;
        run.step = c.splits.len();
        let ev = feed(
            &mut run,
            &course,
            &drive(&r, c.finish.s + 60.0, c.finish.s - 60.0, v, dt, 0.0),
        );
        let fin: Vec<f64> = ev
            .iter()
            .filter_map(|e| match e {
                Event::Finished { time, .. } => Some(*time),
                _ => None,
            })
            .collect();
        assert_eq!(fin.len(), 1, "dt {dt}: {ev:?}");
        assert_eq!(run.phase, Phase::Done);
        times.push(fin[0]);
    }
    // 60 m at 30.6 m/s, the line crossed inside the step either way.
    assert!((times[0] - 60.0 / v).abs() < 0.05, "{times:?}");
    assert!((times[0] - times[1]).abs() < 0.01, "{times:?}");
}

/// The game's timer along the road (`course_run::step`), the car put along a path of
/// (station, lateral offset) points `dt` apart in sim time.
struct Road<'a> {
    sim: Sim,
    runs: Runs,
    r: &'a RoadScene,
    t: f64,
}

impl<'a> Road<'a> {
    fn new(r: &'a RoadScene) -> Road<'a> {
        let mut sim = Sim::new();
        sim.set_scene(SceneId::TusaCefalu).unwrap();
        sim.place("lampare").unwrap();
        let mut runs = Runs::for_tests();
        sim.tick(&Default::default());
        step(&mut runs, &mut sim, false);
        let t = sim.ticks as f64 * crate::sim::DT;
        Road { sim, runs, r, t }
    }

    /// The car at station `s`, `d` off the centre line, heading `dir` along the station.
    fn put(&mut self, s: f64, d: f64, dir: f64) {
        let (p, yaw, y) = self.r.terrain.road_point(0, s, d);
        let yaw = if dir < 0.0 {
            yaw + std::f64::consts::PI
        } else {
            yaw
        };
        let rot = m7_physics::nalgebra::UnitQuaternion::from_axis_angle(
            &m7_physics::nalgebra::Vector3::y_axis(),
            yaw,
        );
        self.sim
            .car
            .set_pose(m7_physics::nalgebra::Vector3::new(p[0], y, p[1]), rot);
        self.t += 0.05;
        self.sim.ticks = (self.t / crate::sim::DT).round() as u64;
        step(&mut self.runs, &mut self.sim, false);
    }

    /// From station `a` to `b` at `v` [m/s], `d` off the centre line (-1.8: the westbound
    /// lane).
    fn go(&mut self, a: f64, b: f64, v: f64, d: f64) {
        let dir = if b < a { -1.0 } else { 1.0 };
        let n = ((b - a).abs() / (v * 0.05)).ceil() as usize;
        for i in 0..=n {
            self.put(a + (b - a) * i as f64 / n as f64, d, dir);
        }
    }

    fn phase(&self) -> Option<Phase> {
        self.runs.run.as_ref().map(|r| r.1.phase)
    }

    fn shown(&self) -> String {
        course_run::readout_text(&self.runs).unwrap_or_default()
    }
}

/// The owner's drive (the drive recorder of the run that "did not find the finish line"):
/// every split timed, then 1.1 km before the finish the car left the route on a side road
/// that runs straight on where the route bends, up to 146 m from the route, stopped,
/// turned and came back 30 s later. The run used to end without a word after 10 s off the
/// route, and the finish line was then crossed with no run going. Now the run goes on,
/// the panel says the car is off the route, and the finish is timed.
#[test]
fn a_wrong_turn_near_the_finish_keeps_the_run() {
    let Some(r) = road() else { return };
    let c = resolved(&r);
    let dir = c.dir;
    let st = |m: f64| c.start.s + dir * m;
    let mut g = Road::new(&r);
    g.go(st(-15.0), st(21_550.0), 40.0, -1.8);
    assert_eq!(g.phase(), Some(Phase::Running));
    assert_eq!(g.runs.run.as_ref().unwrap().1.step, c.splits.len());
    assert!(g.shown().contains("FINISH 1.1 km"), "{}", g.shown());
    // Out to 146 m from the route over 8 s, 25 s there, back in 8 s.
    let s0 = st(21_550.0);
    for k in 0..=160 {
        g.put(s0, -1.8 - 144.0 * k as f64 / 160.0, dir);
    }
    assert!(g.shown().contains("OFF THE ROUTE"), "{}", g.shown());
    for _ in 0..500 {
        g.put(s0, -146.0, -dir);
    }
    assert_eq!(g.phase(), Some(Phase::Running), "35 s off the route");
    for k in 0..=160 {
        g.put(s0, -146.0 + 144.2 * k as f64 / 160.0, -dir);
    }
    assert!(!g.shown().contains("OFF THE ROUTE"), "{}", g.shown());
    g.go(s0, c.finish.s + dir * 50.0, 30.0, -1.8);
    assert_eq!(g.phase(), Some(Phase::Done), "{}", g.shown());
    assert!(g.shown().contains("FINISH"), "{}", g.shown());
}

/// Across the start line, back over it and across again: the clock keeps the first
/// crossing. A stop and a turn short of the finish, 150 m back east over the last split's
/// line and west again: nothing counts twice, the finish is timed.
#[test]
fn rolling_back_over_lines_and_turning_round_before_the_finish() {
    let Some(r) = road() else { return };
    let c = resolved(&r);
    let st = |m: f64| c.start.s + c.dir * m;
    let mut g = Road::new(&r);
    g.go(st(-15.0), st(10.0), 10.0, -1.8);
    let t0 = g.runs.run.as_ref().unwrap().1.t0;
    assert_eq!(g.phase(), Some(Phase::Running));
    g.go(st(10.0), st(-10.0), 3.0, -1.8);
    g.go(st(-10.0), st(30.0), 10.0, -1.8);
    assert_eq!(g.runs.run.as_ref().unwrap().1.t0, t0, "the first crossing");
    let last = c.splits.last().unwrap().m;
    g.go(st(30.0), st(last + 100.0), 45.0, -1.8);
    assert_eq!(g.runs.run.as_ref().unwrap().1.step, c.splits.len());
    // Turned round: 150 m east (over the last split's line backwards), then west again.
    g.go(st(last + 100.0), st(last - 50.0), 12.0, 1.8);
    g.go(st(last - 50.0), st(c.length() + 40.0), 30.0, -1.8);
    assert_eq!(g.phase(), Some(Phase::Done), "{}", g.shown());
    let n = g
        .runs
        .run
        .as_ref()
        .unwrap()
        .1
        .result
        .expect("a finish time");
    assert!(n.0 > 0.0);
}

/// The reset key in the middle of the run: the car put down in its lane, stopped; the
/// clock goes on and the finish is timed. A teleport, the back-to-start key or a new car
/// ends a run under way, and the panel says so and how to start again.
#[test]
fn a_reset_keeps_the_clock_and_a_teleport_ends_the_run_with_a_word() {
    let Some(r) = road() else { return };
    let c = resolved(&r);
    let st = |m: f64| c.start.s + c.dir * m;
    let mut g = Road::new(&r);
    g.go(st(-15.0), st(5_000.0), 40.0, -1.8);
    let t0 = g.runs.run.as_ref().unwrap().1.t0;
    g.put(st(5_000.0), -7.0, -c.dir); // spun round, off the lane
    g.sim.reset_in_place();
    // (The reset's own pose, one tick on.)
    g.t += 0.05;
    g.sim.ticks = (g.t / crate::sim::DT).round() as u64;
    step(&mut g.runs, &mut g.sim, false);
    assert_eq!(g.phase(), Some(Phase::Running), "{}", g.shown());
    assert_eq!(g.runs.run.as_ref().unwrap().1.t0, t0);
    let a = g.runs.along.unwrap();
    assert!((a - 5_000.0).abs() < course_run::RESET_ALONG, "{a}");
    g.put(st(5_000.0), -1.8, c.dir);
    assert_eq!(g.phase(), Some(Phase::Running), "{}", g.shown());
    g.go(st(5_000.0), st(c.length() + 30.0), 45.0, -1.8);
    assert_eq!(g.phase(), Some(Phase::Done), "{}", g.shown());
    // A new run, then the car moved along the road: ended, and said.
    let mut g = Road::new(&r);
    g.go(st(-15.0), st(2_000.0), 40.0, -1.8);
    assert_eq!(g.phase(), Some(Phase::Running));
    g.sim.place("milianni").unwrap();
    g.t += 0.05;
    g.sim.ticks = (g.t / crate::sim::DT).round() as u64;
    step(&mut g.runs, &mut g.sim, false);
    assert_eq!(g.phase(), Some(Phase::Idle));
    let shown = g.shown();
    assert!(shown.contains("RUN ENDED: car moved"), "{shown}");
    assert!(
        shown.contains("D-pad up: restart at the start line"),
        "{shown}"
    );
    // The back-to-start key under way.
    let mut g = Road::new(&r);
    g.go(st(-15.0), st(800.0), 30.0, -1.8);
    g.sim.reset_to_start();
    g.t += 0.05;
    g.sim.ticks = (g.t / crate::sim::DT).round() as u64;
    step(&mut g.runs, &mut g.sim, false);
    assert!(
        g.shown().contains("RUN ENDED: car put back at the start"),
        "{}",
        g.shown()
    );
    // A new car under way, as the player changes it (O, the drawer, the touch menu): in
    // place. The car stays where it stood, the run ends with a word, the hints come in.
    let mut g = Road::new(&r);
    g.go(st(-15.0), st(800.0), 30.0, -1.8);
    assert!(!g.sim.hint_cones.is_empty(), "the hints are out under way");
    let before = g.sim.car.chassis_pose().translation;
    g.sim.change_car_in_place(crate::cars::CarKind::CityCar);
    g.t += 0.05;
    g.sim.ticks = (g.t / crate::sim::DT).round() as u64;
    step(&mut g.runs, &mut g.sim, false);
    let t = g.sim.car.chassis_pose().translation;
    assert!(
        (t.x - before.x).hypot(t.z - before.z) < 0.05,
        "in place: moved {:.2} m",
        (t.x - before.x).hypot(t.z - before.z)
    );
    assert_ne!(g.phase(), Some(Phase::Running));
    let shown = g.shown();
    assert!(shown.contains("RUN ENDED: car changed"), "{shown}");
    assert!(
        shown.contains("D-pad up: restart at the start line"),
        "{shown}"
    );
    assert!(g.sim.hint_cones.is_empty(), "the hints taken in");
    // The same through the tools' path (`set_car`, which also goes back to the start).
    let mut g = Road::new(&r);
    g.go(st(-15.0), st(800.0), 30.0, -1.8);
    g.sim.set_car(crate::cars::CarKind::CityCar);
    g.t += 0.05;
    g.sim.ticks = (g.t / crate::sim::DT).round() as u64;
    step(&mut g.runs, &mut g.sim, false);
    assert!(
        g.shown().contains("RUN ENDED: car changed"),
        "{}",
        g.shown()
    );
    assert!(g.sim.hint_cones.is_empty(), "the hints taken in");
    // Nothing ends a run that is not going: no word.
    let mut g = Road::new(&r);
    g.sim.place("milianni").unwrap();
    g.t += 0.05;
    g.sim.ticks = (g.t / crate::sim::DT).round() as u64;
    step(&mut g.runs, &mut g.sim, false);
    assert!(g.shown().is_empty(), "{}", g.shown());
}

/// The resets the coast run goes on across: only resets in place, no new car or scene.
#[test]
fn which_moves_are_resets_in_place() {
    assert!(course_run::coast_reset(1, 1, false));
    assert!(!course_run::coast_reset(0, 0, false));
    assert!(!course_run::coast_reset(2, 1, false), "a teleport besides");
    assert!(!course_run::coast_reset(1, 1, true), "a new car");
}

/// A drive recorder file (`telemetry.csv`, `M7_TRACE`) through the game's timer: what the
/// run did and when, each line counted, how far off the route the car went (a tool for a
/// run that "did not find" a line; prints, asserts nothing).
#[test]
#[ignore]
fn replay_a_drive_recording() {
    let Some(_) = road() else { return };
    let Ok(path) = std::env::var("M7_TRACE") else {
        eprintln!("M7_TRACE not set: nothing to replay");
        return;
    };
    let text = std::fs::read_to_string(path).unwrap();
    let mut lines = text.lines();
    let head: Vec<&str> = lines.next().unwrap().split(',').collect();
    let ix = |k: &str| head.iter().position(|h| *h == k).unwrap();
    let (it, ixx, iy, iz) = (ix("t"), ix("x"), ix("y"), ix("z"));
    let mut yaw = 0.0;
    let mut sim = Sim::new();
    sim.set_scene(SceneId::TusaCefalu).unwrap();
    let mut r = Runs::for_tests();
    let mut last: Option<[f64; 2]> = None;
    let mut shown_last = String::new();
    for l in lines {
        let f: Vec<&str> = l.split(',').collect();
        let Some(g) = (|| -> Option<[f64; 4]> {
            let g = |i: usize| f.get(i)?.parse::<f64>().ok();
            Some([g(it)?, g(ixx)?, g(iy)?, g(iz)?])
        })() else {
            continue;
        };
        let [t, x, y, z] = g;
        // (The recorder's velocity is in the car's axes: the heading from the path.)
        if let Some(p) = last.filter(|p| (p[0] - x).hypot(p[1] - z) > 0.05) {
            yaw = (-(z - p[1])).atan2(x - p[0]);
        }
        if last.is_some_and(|p| (p[0] - x).hypot(p[1] - z) > 5.0) {
            // (The recorder does not say which key moved the car: taken as a reset.)
            sim.resets += 1;
            sim.resets_in_place += 1;
            println!("t {t:8.2}  the car moved {:.0} m at once", {
                let p = last.unwrap();
                (p[0] - x).hypot(p[1] - z)
            });
        }
        last = Some([x, z]);
        let rot = m7_physics::nalgebra::UnitQuaternion::from_axis_angle(
            &m7_physics::nalgebra::Vector3::y_axis(),
            yaw,
        );
        sim.car
            .set_pose(m7_physics::nalgebra::Vector3::new(x, y, z), rot);
        sim.ticks = (t / crate::sim::DT).round() as u64;
        step(&mut r, &mut sim, false);
        // The panel's lines but the running clock, printed when they change other than
        // in their figures.
        let shown = course_run::readout_text(&r)
            .map(|s| s.lines().skip(1).collect::<Vec<_>>().join(" | "))
            .unwrap_or_default();
        let key: String = shown.chars().filter(|c| !c.is_ascii_digit()).collect();
        if key != shown_last {
            println!(
                "t {t:8.2}  km {:6.2}  {shown}",
                r.along.unwrap_or(0.0) / 1000.0
            );
            shown_last = key;
        }
    }
}

/// The route hints: the side roads meeting the route between the start and the finish
/// are found from the scene's roads, each with a row of cones across it, none of them on
/// the route's own formation; the street the owner took by mistake 1.1 km before the
/// finish (Via Giovanni Meli, straight on where the route bends) is among them.
#[test]
fn route_hints_close_the_side_roads() {
    let Some(r) = road() else { return };
    let c = resolved(&r);
    let t = &r.terrain;
    let cones: usize = c.mouths.iter().map(|m| m.cones.len()).sum();
    println!(
        "{} side roads meet the route, {} cones, {} ends beside the route",
        c.mouths.len(),
        cones,
        c.beside
    );
    for m in &c.mouths {
        println!(
            "  km {:6.2}  {:2} cones  {} ({})",
            m.m / 1000.0,
            m.cones.len(),
            m.name,
            m.road
        );
    }
    assert!(c.mouths.len() > 20, "{}", c.mouths.len());
    for m in &c.mouths {
        assert!((0.0..=c.length()).contains(&m.m));
        for p in &m.cones {
            let (s, d, _) = t.nearest_on(0, p[0], p[1]).unwrap();
            let smp = &t.samples(0)[s.round() as usize];
            let k = (d > 0.0) as usize;
            assert!(
                d.abs() > smp.hw[k] + smp.verge + smp.kerb[k],
                "{} at km {:.2}: a cone on the route",
                m.name,
                m.m / 1000.0
            );
        }
        // Across: neighbours at most the gap apart, or the gap's middle closed by a cone
        // of another row (one left out there as a twin of it).
        let all: Vec<[f64; 2]> = c.mouths.iter().flat_map(|m| m.cones.clone()).collect();
        for w in m.cones.windows(2) {
            let gap = (w[0][0] - w[1][0]).hypot(w[0][1] - w[1][1]);
            let mid = [0.5 * (w[0][0] + w[1][0]), 0.5 * (w[0][1] + w[1][1])];
            let closed = all
                .iter()
                .any(|o| (o[0] - mid[0]).hypot(o[1] - mid[1]) < road_course::CONE_GAP);
            assert!(
                gap <= road_course::CONE_GAP + 1e-6 || closed,
                "{} at km {:.2}: a gap of {gap:.1} m",
                m.name,
                m.m / 1000.0
            );
        }
    }
    assert!(
        c.mouths
            .iter()
            .any(|m| m.name == "Via Giovanni Meli" && (21_400.0..21_700.0).contains(&m.m)),
        "the wrong turn near the finish"
    );
}

/// The hint cones are out only while a run's clock is going: put out at the start line,
/// taken in at the finish, and taken in when a run ends on the way.
#[test]
fn hint_cones_only_while_the_clock_goes() {
    let Some(r) = road() else { return };
    let c = resolved(&r);
    let n: usize = c.mouths.iter().map(|m| m.cones.len()).sum();
    let st = |m: f64| c.start.s + c.dir * m;
    let mut g = Road::new(&r);
    assert!(g.sim.hint_cones.is_empty());
    g.go(st(-15.0), st(50.0), 20.0, -1.8);
    assert_eq!(g.sim.hint_cones.len(), n);
    g.go(st(50.0), st(c.length() + 30.0), 45.0, -1.8);
    assert_eq!(g.phase(), Some(Phase::Done));
    assert!(g.sim.hint_cones.is_empty(), "taken in at the finish");
    let mut g = Road::new(&r);
    g.go(st(-15.0), st(50.0), 20.0, -1.8);
    assert_eq!(g.sim.hint_cones.len(), n);
    g.sim.place("milianni").unwrap();
    g.put(st(4_700.0), -1.8, c.dir);
    assert!(g.sim.hint_cones.is_empty(), "taken in when the run ends");
}

/// A hint cone is a real cone on the road too: the car, rolling at 40 km/h into one
/// standing 12 m ahead at the road's own height (some 28 m above the sea here), knocks
/// it away, and it is not held by the lot's walls kilometres off.
#[test]
fn a_hint_cone_on_the_road_is_hit() {
    if road().is_none() {
        return;
    }
    let mut sim = Sim::new();
    sim.set_scene(SceneId::TusaCefalu).unwrap();
    sim.place("lampare").unwrap();
    for _ in 0..300 {
        sim.tick(&Default::default());
    }
    sim.car.set_motion(
        m7_physics::nalgebra::Vector3::new(40.0 / 3.6, 0.0, 0.0),
        m7_physics::nalgebra::Vector3::zeros(),
    );
    // 12 m straight ahead of the car, in its lane.
    let pose = sim.car.chassis_pose();
    let f = pose.rotation * m7_physics::nalgebra::Vector3::x();
    let p = [
        pose.translation.x + 12.0 * f.x,
        pose.translation.z + 12.0 * f.z,
    ];
    sim.put_out_hint_cones(&[p]);
    let y0 = sim.hint_cones[0].x.y;
    assert!(y0 > 5.0, "a cone well above the lot's ground: {y0}");
    let mut closest = f64::MAX;
    for _ in 0..4000 {
        sim.tick(&Default::default());
        let q = sim.car.chassis_pose().translation;
        let k = &sim.hint_cones[0].x;
        closest = closest.min((q.x - k.x).hypot(q.z - k.z));
    }
    let cone = &sim.hint_cones[0];
    eprintln!("closest {closest:.2} m, the cone knocked to {:?}", cone.x);
    assert!(cone.hit, "the car met the cone");
    let moved = (cone.x.x - p[0]).hypot(cone.x.z - p[1]);
    assert!(
        (0.5..200.0).contains(&moved),
        "knocked {moved:.1} m, not to the lot's edge"
    );
}

/// Going round a split on the coast road costs no penalty seconds (the coast road has
/// none: a split missed makes the run no record, `coast_verdict`): the clock goes on
/// without a 10 s jump when the next split's line is crossed first, and after the
/// finish the readout's clock is the FINISH line's time.
#[test]
fn going_round_a_split_adds_no_seconds_to_the_coast_clock() {
    let Some(r) = road() else { return };
    let c = resolved(&r);
    let dir = c.dir;
    let st = |m: f64| c.start.s + dir * m;
    let (m1, m2) = (c.splits[0].m, c.splits[1].m);
    let mut g = Road::new(&r);
    g.go(st(-15.0), st(m1 - 100.0), 40.0, -1.8);
    // Out to 40 m beside the road, past the first split's line, and back.
    for k in 0..=40 {
        g.put(st(m1 - 100.0), -1.8 - 38.2 * k as f64 / 40.0, dir);
    }
    g.go(st(m1 - 100.0), st(m1 + 100.0), 40.0, -40.0);
    for k in 0..=40 {
        g.put(st(m1 + 100.0), -40.0 + 38.2 * k as f64 / 40.0, dir);
    }
    g.go(st(m1 + 100.0), st(m2 + 50.0), 40.0, -1.8);
    {
        let run = &g.runs.run.as_ref().unwrap().1;
        assert_eq!((run.phase, run.step), (Phase::Running, 2), "{}", g.shown());
        assert_eq!(run.total(), run.clock(), "no penalty seconds");
    }
    g.go(st(m2 + 50.0), st(c.finish.m + 30.0), 40.0, -1.8);
    assert_eq!(g.phase(), Some(Phase::Done), "{}", g.shown());
    let shown = g.shown();
    let clock = crate::courses::clock_text(g.runs.run.as_ref().unwrap().1.clock());
    assert!(shown.lines().next().unwrap().contains(&clock), "{shown}");
    assert!(shown.contains(&format!("FINISH {clock}")), "{shown}");
    assert!(shown.contains("1 SPLIT MISSED"), "{shown}");
}

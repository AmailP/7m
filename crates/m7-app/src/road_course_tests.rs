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
/// way; off the scene's course (the lot) there is no coast run.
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
    let shown = course_run::readout(&r, sim.kind.key()).expect("the panel near the start");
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
    // Mid-course and idle: no panel.
    assert!(course_run::readout(&r, sim.kind.key()).is_none());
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

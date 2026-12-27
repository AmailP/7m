//! The coast road's timed run on scene bricks beside the scene file they were cut from: the
//! same drive gives the same times, the reset key the same spots, the marks and cones the
//! same places, whatever ground is in memory. The tests print a note and pass without the
//! scene file (`M7_SCENES`) or the bricks (`M7_WORLD`).

use crate::course_run::{self, step, Runs};
use crate::courses::{Phase, Place, ROAD_RESET_S};
use crate::road_course::{self, Resolved};
use crate::scene::SceneId;
use crate::sim::{Sim, DT};
use m7_physics::nalgebra::{UnitQuaternion, Vector3};
use m7_scene::roads::{Roads, Which};
use std::sync::Arc;

/// The timer on one ground, the car put along a path.
struct Ground {
    sim: Sim,
    runs: Runs,
    t: f64,
}

/// The two grounds, or a note that one is not to be had.
fn both() -> Option<[Ground; 2]> {
    Some([file()?, bricks()?])
}

/// The scene file, the car in the coast run's start box.
fn file() -> Option<Ground> {
    let mut file = Sim::new();
    file.set_scene(SceneId::TusaCefalu)
        .map_err(|e| eprintln!("no scene file, skipped: {e}"))
        .ok()?;
    Some(Ground::of(file))
}

/// The bricks, the car in the coast run's start box.
fn bricks() -> Option<Ground> {
    if std::env::var_os("M7_WORLD").is_none() {
        eprintln!("no bricks (M7_WORLD), skipped");
        return None;
    }
    let root = crate::world_store::folder().expect("the bricks' folder");
    Some(Ground::of(in_world(&root, None)))
}

/// A simulation in the world of bricks `root`, opened anew for it (a world reads round one
/// car: tests side by side do not share one).
pub(crate) fn in_world(root: &std::path::Path, area: Option<&str>) -> Sim {
    let w = Arc::new(crate::world_store::World::open(root, area).expect("the bricks"));
    let mut sim = Sim::new();
    sim.layout = w.layout();
    sim.terrain = w.terrain.clone();
    sim.scene = SceneId::World;
    sim.world = Some(w);
    sim.cars[0].car.set_terrain(sim.terrain.clone());
    sim.reset_cones();
    sim
}

/// `in_world` in the region of `M7_WORLD`'s bricks that holds the coast run (the world the
/// tests share may be open in another test's region or bricks). None: no such region.
pub(crate) fn on_the_coast() -> Option<Sim> {
    let root = crate::world_store::folder()?;
    let first = crate::world_store::World::open(&root, None).ok()?;
    let coast = crate::road_course::region(&first)?;
    Some(in_world(&root, Some(&coast)))
}

impl Ground {
    /// The car in the start box, by `--at`'s words.
    fn of(mut sim: Sim) -> Ground {
        sim.place(0, "lampare").expect("the run's start by name");
        let mut g = Ground {
            sim,
            runs: Runs::for_tests(),
            t: 0.0,
        };
        g.settle();
        g
    }

    /// Until the car is where it was asked to be, its ground read.
    fn settle(&mut self) {
        let t0 = std::time::Instant::now();
        while self.sim.world_place.is_some() {
            assert!(t0.elapsed().as_secs() < 30, "its ground was not read");
            self.sim.advance(0.0, &Default::default());
            step(&mut self.runs, &mut self.sim, false);
            std::thread::sleep(std::time::Duration::from_millis(1));
        }
        // (And stopped there: it is put down from 12 cm up.)
        for _ in 0..500 {
            self.sim.tick(&Default::default());
            step(&mut self.runs, &mut self.sim, false);
        }
        self.t = self.sim.ticks as f64 * DT;
    }

    fn course(&self) -> Arc<Resolved> {
        road_course::here(&self.sim).expect("the run on this ground")
    }

    /// The car at `p` facing `f` (x, z), `dt` later.
    fn put(&mut self, p: [f64; 2], f: [f64; 2], dt: f64) {
        let y = self.sim.roads().and_then(|r| r.height(p[0], p[1]));
        let turn = UnitQuaternion::from_axis_angle(&Vector3::y_axis(), (-f[1]).atan2(f[0]));
        let car = &mut self.sim.cars[0].car;
        car.set_pose(Vector3::new(p[0], y.unwrap_or(0.0), p[1]), turn);
        self.t += dt;
        self.sim.ticks = (self.t / DT).round() as u64;
        step(&mut self.runs, &mut self.sim, false);
    }

    /// Along `pts`, one step every `by` [m].
    fn go(&mut self, pts: &[([f64; 2], [f64; 2])], dt: f64) {
        for &(p, f) in pts {
            self.put(p, f, dt);
        }
    }

    /// The ground round `p` read (a scene file's is all there).
    fn read(&mut self, p: [f64; 2]) {
        if let Some(w) = self.sim.world.clone() {
            assert!(w.read_round(p, &mut self.sim.layout), "no ground at {p:?}");
        }
    }

    fn at(&self) -> [f64; 2] {
        let c = self.sim.cars[0].car.chassis_pose().translation;
        [c.x, c.z]
    }

    fn phase(&self) -> Option<Phase> {
        self.runs.run.as_ref().map(|r| r.1.phase)
    }
}

/// Points every `by` [m] along a line, `right` of it, with the way it runs there.
fn along(pts: &[[f64; 2]], by: f64, right: f64) -> Vec<([f64; 2], [f64; 2])> {
    let (mut out, mut carry) = (Vec::new(), 0.0);
    for w in pts.windows(2) {
        let l = (w[1][0] - w[0][0]).hypot(w[1][1] - w[0][1]);
        if l < 1e-6 {
            continue;
        }
        let f = [(w[1][0] - w[0][0]) / l, (w[1][1] - w[0][1]) / l];
        while carry < l {
            let p = [w[0][0] + f[0] * carry, w[0][1] + f[1] * carry];
            out.push(([p[0] - f[1] * right, p[1] + f[0] * right], f));
            carry += by;
        }
        carry -= l;
    }
    out
}

/// The whole run: out of the box, up the climb, the route, the course's own way in and 20 m
/// past the finish line.
fn whole(r: &Resolved) -> Vec<[f64; 2]> {
    let way = &r.ins[0].path.pts;
    let (a, b) = (way[way.len() - 2], way[way.len() - 1]);
    let l = (b[0] - a[0]).hypot(b[1] - a[1]);
    let past = [b[0] + (b[0] - a[0]) / l * 20.0, b[1] + (b[1] - a[1]) / l * 20.0];
    let lines = [&r.climb.pts, &r.route.pts, way];
    lines.into_iter().flatten().copied().chain([past]).collect()
}

/// One drive, fed to the scene file's run and to the bricks': it arms, runs and finishes on
/// both, with the same splits and finish within a millisecond, though the bricks' ground was
/// read round the start alone; and the time is kept under the same key for both (a record's
/// course and version, a ghost's whole key), so times and ghosts carry over.
#[test]
fn one_drive_gives_the_same_times_on_the_scene_file_and_on_bricks() {
    let Some(grounds) = both() else { return };
    let ran = grounds.map(|mut g| {
        let r = g.course();
        course_run::arm_here(&mut g.runs, &mut g.sim);
        assert_eq!(g.phase(), Some(Phase::Armed));
        g.go(&along(&whole(&r), 2.0, 0.0), 0.05);
        assert_eq!(g.phase(), Some(Phase::Done), "finished");
        let key = g.runs.ghost_key(&g.sim).expect("a ghost's key");
        let rec = g.runs.records.runs.last().expect("a record").clone();
        println!("{}: {:.3} s, {} splits", rec.scene, rec.time, rec.splits.len());
        assert_eq!(rec.splits.len(), r.splits.len());
        (rec, key)
    });
    let [(a, ka), (b, kb)] = ran;
    assert!((a.time - b.time).abs() <= 1e-3, "{} against {}", a.time, b.time);
    for (p, q) in a.splits.iter().zip(&b.splits) {
        assert_eq!(p.name, q.name);
        assert!((p.t - q.t).abs() <= 1e-3, "{}: {} against {}", p.name, p.t, q.t);
        assert!((p.m - q.m).abs() <= 0.01, "{}: {} m against {} m", p.name, p.m, q.m);
    }
    assert_eq!((a.course, a.start, a.version), (b.course, b.start, b.version));
    assert!(ka == kb, "a ghost of one ground is the other's");
}

/// The reset key's spot (`Resolved::on_course`: the street, the way, the lane) is the scene
/// file's within a centimetre all along the run, every 50 m of it and every metre where the
/// route crosses from one brick to the next. (On bricks cut from that file: the pack's can
/// be of a later bake, whose streets are not the same to the centimetre.)
#[test]
fn the_reset_key_puts_the_car_on_the_same_spot_on_bricks() {
    let Some([file, mut g]) = file_and_cut() else { return };
    let road = file.sim.road.clone().unwrap();
    let (rf, rw) = (file.course(), g.course());
    let w = g.sim.world.clone().unwrap();
    let mut points = along(&whole(&rf), 50.0, 1.0);
    let brick = |p: [f64; 2]| w.terrain.cells_near(p[0], p[1], 0.0).first().map(|c| c.id());
    let route = along(&rf.route.pts, 1.0, 1.0);
    let edges = (1..route.len()).filter(|&i| brick(route[i].0) != brick(route[i - 1].0));
    let edges: Vec<usize> = edges.step_by(8).take(5).collect();
    assert!(!edges.is_empty(), "the route crosses from brick to brick");
    for &i in &edges {
        points.extend(&route[i.saturating_sub(15)..(i + 15).min(route.len())]);
    }
    let (mut wrong, mut met, mut worst) = (Vec::new(), 0, 0.0f64);
    for &(p, f) in &points {
        g.read(p);
        let a = rf.on_course(&road, p);
        let b = rw.on_course(w.as_ref(), p);
        match (a, b) {
            (None, None) => {}
            (Some(a), Some(b)) => {
                met += 1;
                let ((q, yaw, y), (s, turn, z)) = (a.lane, b.lane);
                let off = (q[0] - s[0]).hypot(q[1] - s[1]).max((y - z).abs());
                worst = worst.max(off);
                if off > 0.01 || (yaw - turn).sin().abs() > 0.01 || (yaw - turn).cos() < 0.0 {
                    wrong.push(format!("{p:?}: {:?} against {:?}", a.lane, b.lane));
                }
                // (And the spot itself, whatever ground: close by, facing the run's way. Past the
                // finish line the street ends a few metres before the last point.)
                let (near, way) = ((q[0] - p[0]).hypot(q[1] - p[1]), [yaw.cos(), -yaw.sin()]);
                if near > 10.0 || way[0] * f[0] + way[1] * f[1] < 0.5 {
                    wrong.push(format!("{p:?} going {f:?}: put at {q:?}, facing {way:?}"));
                }
            }
            _ => wrong.push(format!("{p:?}: {a:?} against {b:?}")),
        }
    }
    println!("{met} of {} points on the course, {worst:.4} m apart at most", points.len());
    assert!(wrong.is_empty(), "{} wrong:\n{}", wrong.len(), wrong.join("\n"));
    assert!(met * 10 > points.len() * 9, "the run's lines lie on its streets");
    if let Some(dir) = w.root.parent() {
        let _ = std::fs::remove_dir_all(dir);
    }
}

/// Every line of the run lies across its street on the bricks, where the road is divided too: each is drawn.
#[test]
fn every_line_of_the_run_is_drawn_on_bricks() {
    let Some(mut g) = bricks() else { return };
    let c = g.course();
    let w = g.sim.world.clone().unwrap();
    let mut wrong = Vec::new();
    for (l, name) in c.split_lines.iter().zip(c.splits.iter().map(|p| &p.name)) {
        let at = [0, 1].map(|k| 0.5 * (l[0][k] + l[1][k]));
        g.read(at);
        if let Err(e) = c.fits(&road_course::street_of(w.as_ref()), Some(at)) {
            wrong.push(format!("{name}: {e}"));
        }
    }
    assert!(wrong.is_empty(), "{} of {} lines:\n{}", wrong.len(), c.split_lines.len(), wrong.join("\n"));
}

/// The reset key knows the course's street all along the run on the bricks, but for short pieces: it puts the car back
/// to the last spot it knew, never far. On a divided road that is the carriageway that goes the run's way: a car
/// there is put on it, facing along the run, and one on the other carriageway is not on the course.
#[test]
fn the_reset_key_knows_the_course_all_along_on_bricks() {
    let Some(mut g) = bricks() else { return };
    let c = g.course();
    let w = g.sim.world.clone().unwrap();
    let (mut unknown, mut last) = (Vec::<[(f64, [f64; 2]); 2]>::new(), [f64::MAX; 2]);
    let (mut divided, mut wrong) = (0, Vec::new());
    let pts = along(&whole(&c), 2.0, 1.0);
    for (k, &(line, f)) in pts.iter().enumerate() {
        let mut p = line;
        if (p[0] - last[0]).hypot(p[1] - last[1]) > 50.0 {
            g.read(p);
            last = p;
        }
        // (the way a carriageway goes)
        let goes = |s: &m7_scene::roads::Stretch| s.at.n[1] * f[0] - s.at.n[0] * f[1];
        let pair = w.street_at(p[0], p[1], 30.0, Which::Route).and_then(|on| Some((road_course::other_carriageway(w.as_ref(), &on, p)?, on)));
        let on = if let Some((a, b)) = pair {
            divided += 1;
            let (with, against) = if goes(&a) > 0.0 { (a, b) } else { (b, a) };
            p = with.at.p;
            // (from its own middle, and from that of the other where the two still lie together)
            let on = c.on_course(w.as_ref(), p);
            for (o, from) in [(&on, p), (&c.on_course(w.as_ref(), against.at.p), against.at.p)] {
                let Some(o) = o else { continue };
                let (q, yaw, _) = o.lane;
                let near = (q[0] - p[0]).hypot(q[1] - p[1]);
                // (or on the road that goes on where this one ends)
                let road = o.road == with.whole().id || near < 2.0;
                if !road || near > 10.0 || yaw.cos() * f[0] - yaw.sin() * f[1] < 0.5 {
                    wrong.push(format!("{from:.1?} going {f:.2?}: put at {q:.1?} facing {yaw:.2}, road {}, not {} at {p:.1?}", o.road, with.whole().id));
                }
            }
            on
        } else {
            c.on_course(w.as_ref(), p)
        };
        if on.is_none() {
            let at = (2.0 * k as f64, p);
            match unknown.last_mut() {
                Some(r) if at.0 - r[1].0 < 3.0 => r[1] = at,
                _ => unknown.push([at, at]),
            }
        }
    }
    // (the way back to the spot before the piece)
    let back = |r: &[(f64, [f64; 2]); 2]| r[1].0 - r[0].0 + 2.0;
    let text: Vec<String> = unknown.iter().map(|r| format!("{:.0} m from {:.0} m on, at {:.1?}", back(r), r[0].0, r[0].1)).collect();
    println!("{} of {} points unknown:\n{}", unknown.iter().map(|r| back(r) / 2.0).sum::<f64>(), pts.len(), text.join("\n"));
    println!("{divided} points where the road is divided");
    assert!(wrong.is_empty(), "{divided} points on the divided road, {} wrong:\n{}", wrong.len(), wrong[..wrong.len().min(40)].join("\n"));
    // (bricks of format v11 have the two carriageways as one road)
    let two = crate::world_folders::are_at(&crate::world_store::folder().expect("the bricks' folder"));
    assert!(divided > 0 || !two, "no divided road on the course");
    // (20 m, a choice: about five cars' lengths)
    assert!(unknown.iter().all(|r| back(r) < 20.0), "{}", text.join("\n"));
}

/// The run's life on bricks: Go puts the car in the box from far off, the run waits for the
/// start; armed and driven away, the restart key arms it again in the box though the box's
/// ground had gone; the reset key under way, far off the road with the road's ground gone,
/// brings the car back to where it left the course at 10 s, and the run goes on.
#[test]
fn go_restart_and_reset_reach_ground_that_is_not_in_memory() {
    let Some(mut g) = bricks() else { return };
    let r = g.course();
    let list = crate::challenge_list::list();
    let entry = list.iter().find(|e| e.id == Place::Coast.key()).unwrap();
    let far = along(&r.route.pts, 1.0, 1.8)[9_000];
    g.read(far.0);
    g.sim.teleport(0, far.0, 0.0);
    g.settle();
    assert_eq!(course_run::go_refused(&g.runs, &g.sim, entry), None);
    course_run::go(&mut g.runs, &mut g.sim, entry).unwrap();
    g.settle();
    assert_eq!(g.sim.scene, SceneId::World, "Go stays in the world");
    let off = |g: &Ground, p: [f64; 2]| (g.at()[0] - p[0]).hypot(g.at()[1] - p[1]);
    assert!(off(&g, r.box_at.0) < 0.2, "in the box");
    assert_eq!(g.phase(), Some(Phase::Ready));

    course_run::arm_here(&mut g.runs, &mut g.sim);
    g.go(&along(&r.climb.pts, 1.0, 0.0), 0.05);
    assert_eq!(g.phase(), Some(Phase::Running));
    g.read(far.0);
    step(&mut g.runs, &mut g.sim, true);
    assert!(g.sim.world_place.is_some(), "the box's ground had gone");
    g.settle();
    assert!(off(&g, r.box_at.0) < 0.2, "back in the box");
    assert_eq!(g.phase(), Some(Phase::Armed), "armed again");

    g.go(&along(&r.climb.pts, 1.0, 0.0), 0.05);
    let left = along(&r.route.pts, 1.0, 1.8)[2_000];
    let t0 = g.runs.run.as_ref().unwrap().1.t0;
    g.go(&along(&r.route.pts, 2.0, 1.8)[..1_000], 0.05);
    g.read(left.0);
    g.put(left.0, left.1, 0.05);
    let lane = r.on_course(g.sim.roads().unwrap(), left.0).expect("on the course").lane;
    // (Inland, to where the road's ground is let go.)
    let away = [left.0[0], left.0[1] + 6_000.0];
    g.go(&along(&[left.0, away], 5.0, 0.0), 0.05);
    g.sim.advance(0.0, &Default::default());
    g.sim.reset_in_place(0);
    g.t += 0.05;
    g.sim.ticks = (g.t / DT).round() as u64;
    step(&mut g.runs, &mut g.sim, false);
    assert!(g.sim.world_place.is_some(), "the road's ground had gone");
    // (R again while the car waits: nothing.)
    g.sim.reset_in_place(0);
    step(&mut g.runs, &mut g.sim, false);
    g.settle();
    let run = &g.runs.run.as_ref().unwrap().1;
    assert_eq!((run.phase, run.t0), (Phase::Running, t0), "the run goes on");
    assert_eq!(run.penalties(), ROAD_RESET_S);
    assert!(off(&g, lane.0) < 0.2, "{:?} for {:?}", g.at(), lane.0);

    // Back to the start while the car waits after R: it is moved, and the run ends.
    g.go(&along(&[left.0, away], 5.0, 0.0), 0.05);
    g.sim.advance(0.0, &Default::default());
    g.sim.reset_in_place(0);
    g.t += 0.05;
    g.sim.ticks = (g.t / DT).round() as u64;
    step(&mut g.runs, &mut g.sim, false);
    assert!(g.sim.world_place.is_some(), "the road's ground had gone");
    g.sim.reset_to_start(0);
    g.settle();
    assert!(off(&g, r.box_at.0) < 0.2, "at the start");
    assert_ne!(g.phase(), Some(Phase::Running), "the run is over");
}

/// A road's roughness other than as baked (`--road-roughness`, given to every tile as it is
/// read) is part of a record's class on bricks as on a scene file, in the same words.
#[test]
fn a_roughness_set_in_the_world_is_in_the_record_s_class() {
    let Some(g) = bricks() else { return };
    assert_eq!(course_run::class_of(&g.sim).road, "", "as baked");
    let (w, p) = (g.sim.world.clone().unwrap(), g.at());
    for t in w.terrain.tiles_near(p[0], p[1], 50.0) {
        t.terrain.set_roughness(0.5);
    }
    assert_eq!(course_run::class_of(&g.sim).road, "roughness 0.50");
}

/// From another region of the world of bricks (the lot's deck, the Busa) the coast run is
/// offered as from its own: Go and the globe's ring; Go opens its region and puts the car in
/// the box. Skipped with bricks of one region.
#[test]
fn go_reaches_the_run_from_another_region() {
    let Some(mut g) = bricks() else { return };
    let w = g.sim.world.clone().unwrap();
    let home = road_course::region(&w).expect("the run's region");
    let list = crate::challenge_list::list();
    let entry = list.iter().find(|e| e.id == Place::Coast.key()).unwrap();
    let others: Vec<String> = w.areas.iter().map(|a| a.name.clone()).collect();
    println!("regions {others:?}, the run in {home}");
    for area in others.iter().filter(|a| **a != home) {
        g.sim.set_world_area(area).unwrap();
        g.settle();
        assert!(road_course::here(&g.sim).is_none(), "{area} has no coast run");
        assert!(course_run::world_builds(entry, g.sim.world.as_ref().unwrap()), "a ring from {area}");
        assert_eq!(course_run::go_refused(&g.runs, &g.sim, entry), None, "{area}");
        course_run::go(&mut g.runs, &mut g.sim, entry).unwrap();
        g.settle();
        assert_eq!(g.sim.world.as_ref().unwrap().area, home);
        let (r, at) = (g.course(), g.at());
        assert!((at[0] - r.box_at.0[0]).hypot(at[1] - r.box_at.0[1]) < 0.2);
        assert_eq!(g.phase(), Some(Phase::Ready), "in the box from {area}");
    }
}

/// A run that starts at a place opens the region the place is in at once: the one found from the
/// bricks' lists alone is the one the place is reached in with the world open. Skipped with
/// bricks of one region.
#[test]
fn a_places_region_is_known_before_any_is_open() {
    let Some(g) = bricks() else { return };
    let w = g.sim.world.clone().unwrap();
    let mut list = crate::scene::listed(&w.root).unwrap();
    let none: Vec<_> = list.extract_if(.., |p| w.area_of(p.brick).is_none()).map(|p| (p.name, p.at, p.brick.token())).collect();
    println!("listed, with no brick: {none:?}");
    let mut seen = std::collections::BTreeSet::new();
    for p in &list {
        let there = crate::sim::area_named(&w.root, &p.name).unwrap_or_else(|| panic!("{} is in no region", p.name));
        assert!(list.iter().any(|q| q.name == p.name && w.area_of(q.brick).is_some_and(|a| a.name == there)), "{} in {there}", p.name);
        seen.insert(there);
    }
    println!("{} places in {seen:?}", list.len());
    assert_eq!(crate::sim::area_named(&w.root, &road_course::start_name().unwrap()), road_course::region(&w));
    for at in ["101300,-13050", "nowhere at all"] {
        assert_eq!(crate::sim::area_named(&w.root, at), None, "{at}");
    }
}

/// The marks and the route hints' cones on bricks: each comes when its own ground is in
/// memory, none before, and stands where the scene file's stands, within a centimetre. Bricks of two
/// folders are not cut from the scene file and have roads and heights of their own: there each stands
/// as high over its own ground as the scene file's over its, a mark over its street (on a divided road the
/// carriageway beside its line).
#[test]
fn the_marks_and_cones_come_with_their_ground_where_the_scene_file_has_them() {
    use crate::course_view::{course_marks, marks, CourseMark};
    use bevy::prelude::*;
    let Some(grounds) = both() else { return };
    let own = crate::world_folders::are_at(&crate::world_store::folder().expect("the bricks' folder"));
    let under = |sim: &Sim, p: [f64; 2]| if own { sim.roads().and_then(|r| r.height(p[0], p[1])).expect("ground") } else { 0.0 };
    let [file, bricks] = grounds.map(|mut g| {
        let r = g.course();
        let lines = marks(&r);
        let total = r.hints.len();
        let near = |g: &Ground| (0..total).filter(|&i| g.sim.hint_is_out(i)).count();
        g.sim.put_out_hint_cones(&r.hints);
        let first = near(&g);
        let mut feet = vec![None; total];
        for (i, c) in r.hints.iter().enumerate() {
            if !g.sim.hint_is_out(i) {
                g.read(*c);
                g.sim.teleport(0, *c, 0.0);
                g.sim.advance(0.0, &Default::default());
            }
            assert!(g.sim.hint_is_out(i), "cone {i} on its ground");
            feet[i] = Some(g.sim.hint_cones[i].x.y - under(&g.sim, *c));
        }
        let in_world = g.sim.world.is_some();
        assert_eq!(first == total, !in_world, "{first} of {total} cones at the start");
        assert_eq!(near(&g) == total, !in_world, "a cone goes with its ground");

        let mut app = World::new();
        app.init_resource::<Assets<Mesh>>();
        app.init_resource::<Assets<StandardMaterial>>();
        app.insert_resource(crate::SimRes(g.sim));
        app.insert_resource(g.runs);
        let draw = app.register_system(course_marks);
        let mut seen = 0;
        let mut at = Vec::new();
        for m in &lines {
            let p = m.mid();
            let mut sim = app.resource_mut::<crate::SimRes>();
            if let Some(w) = sim.0.world.clone() {
                assert!(w.read_round(p, &mut sim.0.layout));
            }
            app.run_system(draw).unwrap();
            let mut q = app.query::<&CourseMark>();
            let here = |m: &&CourseMark| (m.foot[0] - p[0]).hypot(m.foot[2] - p[1]) < 1.0;
            let foot = q.iter(&app).find(here).unwrap_or_else(|| panic!("the mark at {p:?}")).foot;
            seen = q.iter(&app).count();
            let sim = &app.resource::<crate::SimRes>().0;
            at.push(if own {
                let which = road_course::which(m.way);
                let on = sim.roads().and_then(|r| r.street_at(p[0], p[1], 30.0, which)).expect("the mark's street");
                [0.0, foot[1] - under(sim, on.at.p), 0.0]
            } else {
                foot
            });
        }
        assert_eq!(seen, lines.len(), "every mark once");
        (feet, at)
    });
    let mut wrong = Vec::new();
    for (i, (a, b)) in file.0.iter().zip(&bricks.0).enumerate() {
        if (a.unwrap() - b.unwrap()).abs() > 0.01 {
            wrong.push(format!("cone {i}: {a:?} against {b:?}"));
        }
    }
    for (a, b) in file.1.iter().zip(&bricks.1) {
        if (0..3).any(|k| (a[k] - b[k]).abs() > 0.01) {
            wrong.push(format!("mark: {a:?} against {b:?}"));
        }
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}

/// Bricks cut from the scene file itself (`bake_road`): those the run goes over and those
/// next to its line, into a folder of the tests' own.
fn cut(file: &Ground) -> std::path::PathBuf {
    let t0 = std::time::Instant::now();
    let dir = std::env::temp_dir().join(format!("m7-coast-cut-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    let root = dir.join(m7_scene::bricks::FOLDER);
    let road = file.sim.road.clone().unwrap();
    let f = m7_scene::world::s2frame(&road.scene).expect("a scene in its cell's frame");
    let level = crate::world_bricks::BRICK_LEVEL;
    let mut cells: Vec<m7_scene::s2cell::Cell> = Vec::new();
    // (The street the car is put on may be read in the brick beside the line's: 60 m.)
    for (p, _) in along(&whole(&file.course()), 20.0, 0.0) {
        for d in [[0.0, 0.0], [60.0, 0.0], [-60.0, 0.0], [0.0, 60.0], [0.0, -60.0]] {
            let c = f.cell(p[0] + d[0], p[1] + d[1], level);
            if !cells.contains(&c) {
                cells.push(c);
            }
        }
    }
    crate::world_bricks::bake_road(&road, &road.scene, &f, &root, Some(&cells)).unwrap();
    println!("{} bricks cut in {:.0} s", cells.len(), t0.elapsed().as_secs_f64());
    root
}

/// The scene file and the bricks cut from it (`cut`).
fn file_and_cut() -> Option<[Ground; 2]> {
    let file = file()?;
    let bricks = Ground::of(in_world(&cut(&file), None));
    Some([file, bricks])
}

/// The coast run and the lot's challenges in one world, each in its own region: a coast run
/// under way holds Go; once it is left, Go to the yard opens the lot's region and puts the
/// car in the yard's box, whose ground was never read, its courses the lot's alone and in the
/// lot's own metres; and Go comes back to the coast run. Skipped with bricks without the lot.
#[test]
fn go_leads_from_the_coast_run_to_the_lot_and_back() {
    let Some(mut g) = bricks() else { return };
    let (w, r) = (g.sim.world.clone().unwrap(), g.course());
    let Some(lot) = crate::lot_brick::region(&w) else {
        eprintln!("no lot in these bricks, skipped");
        return;
    };
    let list = crate::challenge_list::list();
    let of = |p: Place| list.iter().find(|e| e.id == p.key()).unwrap();
    let places = |g: &Ground| g.runs.courses.iter().map(|c| c.place).collect::<Vec<_>>();
    course_run::arm_here(&mut g.runs, &mut g.sim);
    g.go(&along(&r.climb.pts, 1.0, 0.0), 0.05);
    assert_eq!(g.phase(), Some(Phase::Running));
    assert!(course_run::go(&mut g.runs, &mut g.sim, of(Place::Yard)).is_err());
    assert_eq!(g.phase(), Some(Phase::Running), "a run under way holds the scene");
    g.sim.reset_to_start(0);
    g.settle();
    for (p, built) in [
        (Place::Yard, vec![Place::Circuit, Place::Yard]),
        (Place::Coast, vec![Place::Coast]),
        (Place::Circuit, vec![Place::Circuit, Place::Yard]),
    ] {
        assert_eq!(course_run::go_refused(&g.runs, &g.sim, of(p)), None, "{p:?}");
        course_run::go(&mut g.runs, &mut g.sim, of(p)).unwrap();
        g.settle();
        assert_eq!(places(&g), built, "Go to {p:?}");
        let (k, run) = g.runs.run.as_ref().unwrap();
        assert_eq!((g.runs.courses[*k].place, run.phase), (p, Phase::Ready), "in its box");
        assert_eq!(g.runs.placed().is_some(), p != Place::Coast, "the lot's own metres");
        assert_eq!(g.sim.world.as_ref().unwrap().area == lot, p != Place::Coast);
    }
}

//! The coast road's timed run on the baked scene (`road_course`, `courses::Run` one way,
//! `course_run` on the road): the course found by name in the scene, its splits in order
//! and spaced as aimed, its start box on the forecourt before the start line, the climb
//! from there to the route, the gates clear of the houses, a run started
//! from the box as the loop's (and none without a start), a drive down the route timing
//! every split and the finish, lines that do not count backwards or across a jump, and
//! the run's rules. The tests that need
//! the scene print a note and pass without it (`M7_SCENES`, as the other scene tests).

use crate::challenge_fix::{self, Fitted};
use crate::course_run::{self, coast_verdict, step, Runs};
use crate::courses::{Course, Entrant, Event, Obs, Phase, Place, Run};
use crate::road_course;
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

/// The course as the game has it: from its file, put on the scene's roads.
fn resolved(r: &RoadScene) -> Fitted {
    Fitted::of_file(r)
}

/// The course as found by name in the scene (the tool that writes the file).
fn found(r: &RoadScene) -> (Fitted, challenge_fix::Found) {
    challenge_fix::resolve(&r.scene, &r.terrain).expect("the course in the scene")
}

/// The splits are all found, in order along the road, a split every 1.5 to 3 km (the one
/// gap under 1.5 km, Camping Lo Scoglio to Galleria Tonnara, is 1.45 km: no named place
/// lies between them that keeps both the tonnara and Milianni), the start at the
/// restaurant on the Lampare below the castle, its climb joining the route at Castel di
/// Tusa, and the finish in Cefalù's Via Vittorio Emanuele, at the owner's pin, reached by
/// two ways in from the route.
#[test]
fn the_course_is_found_by_name_in_the_scene() {
    let Some(r) = road() else { return };
    let (c, f) = found(&r);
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
    assert!(f.dropped.is_empty(), "left out: {:?}", f.dropped);
    assert_eq!(c.splits.len(), challenge_fix::SPLITS.len());
    for (p, m) in c.splits.iter().zip(challenge_fix::SPLITS) {
        assert_eq!(p.name, m.name);
    }
    // West: against the station.
    assert_eq!(c.dir, -1.0);
    let place = |n: &str| r.scene.places.iter().find(|p| p.name == n).unwrap().s;
    println!(
        "the climb: {:.0} m from the line to the route at station {:.0}, the box {:.1} m before the line",
        c.lead.len, c.lead.join, c.lead.at_line
    );
    assert!(
        (c.lead.join - place("Castel di Tusa")).abs() < 400.0,
        "the climb joins at Castel di Tusa: {}",
        c.lead.join
    );
    // (The streets' centre lines from the loop by the restaurant to the SS113: about 550
    // m on the bake of 21 December 2026.)
    assert!((400.0..700.0).contains(&c.lead.len), "{}", c.lead.len);
    let tf = &challenge_fix::CEFALU_FINISH;
    assert!(r.scene.roads[c.finish_road].osm.contains(&tf.line_way));
    let (q, _, _) = r.terrain.road_point(c.finish_road, c.finish.s, 0.0);
    assert!(
        (q[0] - tf.line_at[0]).hypot(q[1] - tf.line_at[1]) < 2.0,
        "the line at the pin: {q:?}"
    );
    for w in &c.ins {
        println!(
            "way in by {}: leaves the route at station {:.0} (km {:.2}), {:.0} m to the line",
            w.name,
            w.leave,
            c.along(w.leave) / 1000.0,
            w.len
        );
        for (road, a, b) in &w.legs {
            let rd = &r.scene.roads[*road];
            println!(
                "    road {road} {} ({}): {a:.0} -> {b:.0}",
                rd.name,
                if rd.oneway { "one-way" } else { "two-way" }
            );
            // (One-way streets the way they run, but for the last few metres of the
            // last way in, straight to the line against its street's way.)
            assert!(!rd.oneway || b >= a, "{} against its way", rd.name);
        }
        // From the route into Cefalù and on to the line: 0.5 to 3 km.
        assert!((500.0..3000.0).contains(&w.len), "{}", w.len);
    }
    // The main road leaves the route last, past the fork to Via Giovanni Meli.
    assert!(c.along(c.ins[0].leave) > c.along(c.ins[1].leave));
    assert!(
        (c.finish.m - (c.along(c.ins[0].leave) + c.ins[0].len)).abs() < 1e-6,
        "the course's length is along its own way in"
    );
    // (Every way in ends at the line's middle.)
    for w in &c.ins {
        let e = *w.path.last().unwrap();
        assert!((e[0] - q[0]).hypot(e[1] - q[1]) < 1e-6);
    }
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
    // (22.6 km along the route to the main road's way in, the climb's 0.55 km and the
    // way in's 0.9 km.)
    assert!((22_500.0..24_500.0).contains(&c.length()), "{}", c.length());
    // The same scene, the same version and identity.
    let again = found(&r).0;
    assert_eq!(again.version, c.version);
    assert_eq!(again.scene, c.scene);
    // The finish moved by a rebake: another version.
    let mut moved = c.finish.clone();
    moved.s -= 300.0;
    let v = challenge_fix::version_of(
        &r.scene, &c.start, &c.lead, &c.splits, &moved, &c.ins, &c.towns,
    );
    assert_ne!(v, c.version);
    // Another way in: another version.
    let v = challenge_fix::version_of(
        &r.scene,
        &c.start,
        &c.lead,
        &c.splits,
        &c.finish,
        &c.ins[..1],
        &c.towns,
    );
    assert_ne!(v, c.version);
}

/// No split past the fork: every split comes before the first way in to the finish
/// leaves the route, so a run by either way crosses them all.
#[test]
fn the_splits_come_before_the_fork() {
    let Some(r) = road() else { return };
    let c = resolved(&r);
    println!("the fork at km {:.2}", c.fork() / 1000.0);
    for p in &c.splits {
        assert!(p.m < c.fork(), "{} at km {:.2}", p.name, p.m / 1000.0);
    }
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

/// Observations along a path of points (x, z) at `v` [m/s], one every `dt` [s], from
/// time `t0`.
fn along_path(pts: &[[f64; 2]], v: f64, dt: f64, t0: f64) -> Vec<Obs> {
    let mut out = Vec::new();
    let mut t = t0;
    let mut carry = 0.0;
    for w in pts.windows(2) {
        let (a, b) = (w[0], w[1]);
        let l = (b[0] - a[0]).hypot(b[1] - a[1]);
        if l < 1e-6 {
            continue;
        }
        let f = [(b[0] - a[0]) / l, (b[1] - a[1]) / l];
        let mut u = carry;
        while u < l {
            let p = [a[0] + f[0] * u, a[1] + f[1] * u];
            out.push(Obs {
                t,
                pos: p,
                nose: [p[0] + 1.7 * f[0], p[1] + 1.7 * f[1]],
                fwd: f,
                speed: v,
            });
            t += dt;
            u += v * dt;
        }
        carry = u - l;
    }
    out
}

/// The climb: from the start box's middle over the line and up the streets to the
/// route's centre line, at `v` [m/s] from time `t0`.
fn climb(c: &Fitted, v: f64, dt: f64, t0: f64) -> Vec<Obs> {
    along_path(&c.lead.path, v, dt, t0)
}

/// The lead's path between `a` and `b` along the course [m] (negative before the line),
/// either way.
fn lead_part(c: &Fitted, a: f64, b: f64) -> Vec<[f64; 2]> {
    let at = |m: f64| {
        let mut u = m + c.lead.at_line;
        for w in c.lead.path.windows(2) {
            let l = (w[1][0] - w[0][0]).hypot(w[1][1] - w[0][1]);
            if u <= l || l == 0.0 {
                let f = if l > 0.0 {
                    (u / l).clamp(0.0, 1.0)
                } else {
                    0.0
                };
                return [
                    w[0][0] + (w[1][0] - w[0][0]) * f,
                    w[0][1] + (w[1][1] - w[0][1]) * f,
                ];
            }
            u -= l;
        }
        *c.lead.path.last().unwrap()
    };
    let n = ((b - a).abs().ceil() as usize).max(1);
    (0..=n)
        .map(|i| at(a + (b - a) * i as f64 / n as f64))
        .collect()
}

/// Way in `k`'s path from the route to the finish line and 20 m on past it, the way the
/// way's last stretch runs.
fn in_part(c: &Fitted, k: usize) -> Vec<[f64; 2]> {
    let mut pts = c.ins[k].path.clone();
    let b = *pts.last().unwrap();
    // (The last point a metre or more before the line's middle: the way's heading there.)
    let a = *pts
        .iter()
        .rev()
        .find(|a| (b[0] - a[0]).hypot(b[1] - a[1]) >= 1.0)
        .unwrap();
    let l = (b[0] - a[0]).hypot(b[1] - a[1]);
    pts.push([
        b[0] + (b[0] - a[0]) / l * 20.0,
        b[1] + (b[1] - a[1]) / l * 20.0,
    ]);
    pts
}

/// Observations along the route's westbound lane from station `from` to where way in `k`
/// leaves it, then along the way over the finish line, at `v` [m/s] from time `t0`.
fn drive_in(
    r: &RoadScene,
    c: &Fitted,
    k: usize,
    from: f64,
    v: f64,
    dt: f64,
    t0: f64,
) -> Vec<Obs> {
    let mut obs = drive(r, from, c.ins[k].leave, v, dt, t0);
    let t1 = obs.last().unwrap().t + dt;
    obs.extend(along_path(&in_part(c, k), v, dt, t1));
    obs
}

fn feed(run: &mut Run, c: &Course, obs: &[Obs]) -> Vec<Event> {
    obs.iter().flat_map(|o| run.update(c, *o, &[])).collect()
}

/// Down the whole road at 25 m/s, armed: the clock starts at the start line, every split
/// is passed once in order at its distance's time, the finish ends the run with no split
/// missed.
#[test]
fn a_drive_down_the_route_times_every_split_and_the_finish() {
    let Some(r) = road() else { return };
    let c = resolved(&r);
    let course = road_course::course(&c);
    assert!(course.one_way);
    assert_eq!(course.place, Place::Coast);
    let mut run = Run::armed(&course, Entrant::default());
    let v = 25.0;
    let up = climb(&c, v, 0.05, 0.0);
    let t1 = up.last().unwrap().t + 0.05;
    let mut obs = up;
    obs.extend(drive_in(&r, &c, 0, c.lead.join, v, 0.05, t1));
    let ev = feed(&mut run, &course, &obs);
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
        // by under 0.5 % on these bends (the climb and the way in follow the streets'
        // centre lines, a corner cut at each street's end: a few metres).
        assert!(
            (time - m / v).abs() < 0.005 * m / v + 0.5,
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
    let course = road_course::course(&c);
    // Eastbound over the whole course.
    let mut run = Run::new(&course);
    let ev = feed(
        &mut run,
        &course,
        &drive(
            &r,
            c.ins[0].leave - 100.0,
            c.lead.join + 100.0,
            30.0,
            0.05,
            0.0,
        ),
    );
    assert!(ev.is_empty(), "{ev:?}");
    assert_eq!(run.phase, Phase::Idle);
    // Down the climb, from the route to the forecourt, over the start line backwards.
    let mut down = c.lead.path.clone();
    down.reverse();
    let ev = feed(&mut run, &course, &along_path(&down, 10.0, 0.05, 1000.0));
    assert!(ev.is_empty(), "{ev:?}");
    assert_eq!(run.phase, Phase::Idle);
    // Started, past the first split, then back east over it and west again.
    let mut run = Run::armed(&course, Entrant::default());
    let s1 = c.splits[0].s;
    let up = climb(&c, 20.0, 0.05, 0.0);
    let mut t = up.last().unwrap().t + 0.05;
    let mut ev = feed(&mut run, &course, &up);
    let mut go = |run: &mut Run, a: f64, b: f64| {
        let obs = drive(&r, a, b, 20.0, 0.05, t);
        t = obs.last().unwrap().t + 0.05;
        feed(run, &course, &obs)
    };
    ev.extend(go(&mut run, c.lead.join, s1 - 30.0));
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
    let rest = drive_in(
        &r,
        &c,
        0,
        c.splits[4].s - 60.0,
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
    // Driven back over the start line and on over it again: no new run without a start.
    let t = rest.last().unwrap().t + 0.05;
    let back = along_path(&lead_part(&c, 30.0, -10.0), 10.0, 0.05, t);
    feed(&mut run, &course, &back);
    let again = along_path(
        &lead_part(&c, -10.0, 30.0),
        10.0,
        0.05,
        back.last().unwrap().t + 0.05,
    );
    let ev = feed(&mut run, &course, &again);
    assert!(ev.is_empty(), "{ev:?}");
    assert_eq!(run.phase, Phase::Done);
}

/// The start box: 6 m by 6 m on the forecourt in front of the restaurant, every point of
/// it on plain asphalt that is no street's (`terrain::Surface::Asphalt`, no owner road) and
/// in no building, turned to face the start line, wholly before it (its far side 12 m
/// before it, as the loop's); the car's home (the restart key, `--at lampare`) its middle,
/// facing the line; its START board off every road; and the scene's own start there too.
#[test]
fn the_start_box_is_on_the_forecourt_before_the_line() {
    let Some(r) = road() else { return };
    let c = resolved(&r);
    let t = &r.terrain;
    let course = road_course::course(&c);
    let b = course.start_box;
    assert!((b[1] - b[0] - road_course::BOX_SIDE).abs() < 1e-9);
    assert!((b[3] - b[2] - road_course::BOX_SIDE).abs() < 1e-9);
    let (home, yaw, _) = road_course::home(t, &c);
    assert!(course.in_start_box(home), "the home in the box");
    assert_eq!(course.home, (home, yaw));
    assert!((course.box_yaw - yaw).abs() < 1e-9, "turned as the home");
    // The line's middle on the street ahead of the home, within a degree.
    let [la, lb] = c.start_line;
    let mid = road_course::sample_on(t, c.lead.roads[0], c.start.s).p;
    let to = (-(mid[1] - home[1])).atan2(mid[0] - home[0]);
    let turn = (to - yaw).rem_euclid(std::f64::consts::TAU);
    assert!(
        turn.min(std::f64::consts::TAU - turn) < 1f64.to_radians(),
        "{turn}"
    );
    // Every point of the box (a hair inside): on plain asphalt, no street's, in no
    // building, before the line.
    let m = [0.5 * (b[0] + b[1]), 0.5 * (b[2] + b[3])];
    let (sn, cs) = course.box_yaw.sin_cos();
    let h = 0.5 * road_course::BOX_SIDE - 1e-6;
    // (The distance from the line.)
    let ahead = |p: [f64; 2]| {
        let (dx, dz) = (lb[0] - la[0], lb[1] - la[1]);
        ((dx * (p[1] - la[1]) - dz * (p[0] - la[0])) / dx.hypot(dz)).abs()
    };
    let mut near = f64::MAX;
    for i in 0..=12 {
        for j in 0..=12 {
            let (u, v) = (
                -h + 2.0 * h * i as f64 / 12.0,
                -h + 2.0 * h * j as f64 / 12.0,
            );
            let p = [m[0] + u * cs + v * sn, m[1] - u * sn + v * cs];
            assert!(course.in_start_box(p), "{u} {v}");
            assert_eq!(
                t.surface(p[0], p[1]).0,
                m7_scene::terrain::Surface::Asphalt,
                "plain asphalt at {p:?}"
            );
            assert_eq!(t.owner_road(p[0], p[1]), None, "no street's: {p:?}");
            assert!(
                !r.scene
                    .buildings
                    .iter()
                    .any(|bd| road_course::near_line(&bd.pts, true, p, 0.0)),
                "in a building: {p:?}"
            );
            near = near.min(ahead(p));
        }
    }
    assert!(
        (near - (c.lead.at_line - 0.5 * road_course::BOX_SIDE)).abs() < 0.5
            && (11.0..13.5).contains(&near),
        "the far side {near:.2} m from the line"
    );
    // A point 3.2 m from the middle along the box is out.
    assert!(!course.in_start_box([m[0] + 3.2 * cs, m[1] - 3.2 * sn]));
    // The list's entry (`challenge_list`) has the course's box, within `LIST_BOX_OFF`,
    // turned as it, and the course's length within 2 %.
    let (e, lm) = crate::challenge_list::on_scene(&r.scene)
        .into_iter()
        .find(|(e, _)| e.id == road_course::PLACE.key)
        .expect("the list's coast entry");
    let off = (lm.box_at[0] - m[0]).hypot(lm.box_at[1] - m[1]);
    assert!(off < crate::course_view::LIST_BOX_OFF, "the list's box {off:.2} m off the file's");
    let dy = (lm.box_yaw - c.box_at.1 + std::f64::consts::PI).rem_euclid(std::f64::consts::TAU) - std::f64::consts::PI;
    assert!(dy.abs() < 1e-3, "the list's box turned {dy:.4} rad off the file's");
    let len = e.length_m.expect("the coast run's length");
    assert!((len / c.length() - 1.0).abs() < 0.02, "the list's {len} m against the course's {:.0} m", c.length());
    // The drawn box is the course's, and its START board stands off every road, clear of
    // the houses.
    let drawn = crate::course_view::start_box(&r).expect("the list's coast entry");
    assert!((drawn.mid[0] - m[0]).hypot(drawn.mid[2] - m[1]) < 1e-6);
    assert!((drawn.yaw - c.box_at.1).abs() < 1e-6, "the box turned as the file's");
    let (q, _) = drawn.board.expect("a clear spot for the START board");
    assert_eq!(t.owner_road(q[0], q[2]), None, "the board off every road");
    // Its flag: the pole on the ground under it, off every road, clear of the houses and
    // walls as the board's foot is, its cloth's sweep clear of them too.
    let (fq, fly) = drawn.flag;
    assert!((fq[1] - (t.height_at_bare(fq[0], fq[2]) - 0.1)).abs() < 1e-9);
    assert_eq!(t.owner_road(fq[0], fq[2]), None, "the flag off every road");
    use crate::course_view::{near_built, CLOTH_CLEAR};
    use crate::road_course::BOARD_CLEAR;
    assert!(
        !near_built(&r.scene, [fq[0], fq[2]], BOARD_CLEAR),
        "the pole at {fq:?}"
    );
    for p in crate::world::flag_sweep([fq[0], fq[2]], fly) {
        assert!(!near_built(&r.scene, p, CLOTH_CLEAR), "the cloth at {p:?}");
    }
    println!(
        "START board {:.1} m from the box's middle",
        (q[0] - m[0]).hypot(q[2] - m[1])
    );
    // The scene's own start (no `--at`): in the box, facing the line.
    let mut sim = Sim::new();
    sim.set_scene(SceneId::TusaCefalu).unwrap();
    let p = sim.cars[0].car.chassis_pose().translation;
    assert!(
        (p.x - home[0]).hypot(p.z - home[1]) < 0.1,
        "the scene's start at the box: {:.1}, {:.1}",
        p.x,
        p.z
    );
    assert_eq!(sim.layout.spawn, (home, yaw));
}

/// The climb from the start line to the route: every street of `RESTAURANT_START.ways`
/// found, in order, the path through them with no step between two points of it longer
/// than a street's end to the next street's (a junction's width, 8 m at most) and no
/// slope steeper than 25 % on the scene's surface, ending on the route's centre line.
/// (The lower Via Turrisi, one-way, and Via Turrisi's upper piece are driven the way
/// they run.)
#[test]
fn the_climb_joins_the_route() {
    use m7_physics::Terrain;
    let Some(r) = road() else { return };
    // (The climb as found in the scene, street by street.)
    let c = found(&r).0;
    let t = &r.terrain;
    assert_eq!(
        c.lead.roads.len(),
        challenge_fix::RESTAURANT_START.ways.len()
    );
    for (k, (&ri, id)) in c
        .lead
        .roads
        .iter()
        .zip(challenge_fix::RESTAURANT_START.ways)
        .enumerate()
    {
        assert!(r.scene.roads[ri].osm.contains(id), "street {k}");
    }
    assert_eq!(c.lead.dir, 1.0, "the loop the way it runs");
    // Every one-way street driven the way it runs: its stations growing (a one-way
    // ribbon's stations grow with the traffic, `m7-scene`'s
    // `one_way_ribbons_run_with_the_traffic`).
    assert_eq!(c.lead.legs.len(), c.lead.roads.len());
    for &(ri, entry, exit) in &c.lead.legs {
        let road = &r.scene.roads[ri];
        println!(
            "  {} ({}): {entry:.0} to {exit:.0}{}",
            road.name,
            ri,
            if road.oneway { ", one-way" } else { "" }
        );
        if road.oneway {
            assert!(
                exit > entry,
                "{} ({ri}) driven against its one-way: {entry:.0} to {exit:.0}",
                road.name
            );
        }
    }
    let mut steep: f64 = 0.0;
    for w in c.lead.path[1..].windows(2) {
        let l = (w[1][0] - w[0][0]).hypot(w[1][1] - w[0][1]);
        assert!(l < 8.0, "a gap of {l:.1} m at {:?}", w[0]);
        // (Over each metre or so of it: the drivable surface's heights.)
        let n = (l / 0.5).ceil().max(1.0) as usize;
        for i in 0..n {
            let at = |f: f64| {
                [
                    w[0][0] + (w[1][0] - w[0][0]) * f,
                    w[0][1] + (w[1][1] - w[0][1]) * f,
                ]
            };
            let (p, q) = (at(i as f64 / n as f64), at((i + 1) as f64 / n as f64));
            let dl = (q[0] - p[0]).hypot(q[1] - p[1]);
            if dl > 0.05 {
                let g = (t.height(q[0], q[1]) - t.height(p[0], p[1])) / dl;
                steep = steep.max(g.abs());
                assert!(g.abs() < 0.25, "a slope of {:.0} % at {p:?}", 100.0 * g);
            }
        }
    }
    let end = *c.lead.path.last().unwrap();
    let (s, d, _) = t.nearest_on(0, end[0], end[1]).unwrap();
    assert!(d.abs() < 0.1 && (s - c.lead.join).abs() < 1.5, "{s} {d}");
    println!(
        "the climb: {:.0} m, steepest {:.0} %",
        c.lead.len,
        100.0 * steep
    );
}

/// No car gets from the start box round the start line's ends: over the ground near the
/// line (within `NEAR` of its middle, and the way from the box to it), a car's middle
/// kept `HALF` from every house and wall reaches no point of the line's street just past
/// the line without crossing it. (Farther off, the loop's first leg leads up against its
/// traffic, over the paved ground behind the house between the legs, to its second leg
/// past the line: a run started that way never crosses the line, so it is never timed,
/// and it is no longer armed 200 m from the box.)
#[test]
fn the_line_spans_the_way_out_of_the_box() {
    // (Estimate: half the narrowest car's width, the city car's 1.5 m, less a little.)
    const HALF: f64 = 0.7;
    // (A choice: the ground round the line, short of the paved way behind the house.)
    const NEAR: f64 = 10.0;
    const CELL: f64 = 0.25;
    let Some(r) = road() else { return };
    let c = resolved(&r);
    let t = &r.terrain;
    let [la, lb] = c.start_line;
    let mid = [0.5 * (la[0] + lb[0]), 0.5 * (la[1] + lb[1])];
    let (m, _) = c.box_at;
    let dist_seg = |q: [f64; 2], a: [f64; 2], b: [f64; 2]| {
        let (dx, dz) = (b[0] - a[0], b[1] - a[1]);
        let f = (((q[0] - a[0]) * dx + (q[1] - a[1]) * dz) / (dx * dx + dz * dz)).clamp(0.0, 1.0);
        (a[0] + f * dx - q[0]).hypot(a[1] + f * dz - q[1])
    };
    let inside =
        |q: [f64; 2]| (q[0] - mid[0]).hypot(q[1] - mid[1]) < NEAR || dist_seg(q, m, mid) < 4.0;
    let walls: Vec<&Vec<[f64; 2]>> = r
        .scene
        .walls
        .iter()
        .filter(|w| w.kind != m7_scene::format::wall::KERB)
        .map(|w| &w.pts)
        .collect();
    let x0 = m[0].min(mid[0]) - NEAR - 1.0;
    let z0 = m[1].min(mid[1]) - NEAR - 1.0;
    let nx = ((m[0].max(mid[0]) + NEAR + 1.0 - x0) / CELL) as i64;
    let nz = ((m[1].max(mid[1]) + NEAR + 1.0 - z0) / CELL) as i64;
    let at = |i: i64, j: i64| [x0 + CELL * i as f64, z0 + CELL * j as f64];
    let free = |q: [f64; 2]| {
        inside(q)
            && dist_seg(q, la, lb) > 0.5 * CELL
            && !r
                .scene
                .buildings
                .iter()
                .any(|b| road_course::near_line(&b.pts, true, q, HALF))
            && !walls
                .iter()
                .any(|w| road_course::near_line(w, false, q, HALF))
    };
    let start = (((m[0] - x0) / CELL) as i64, ((m[1] - z0) / CELL) as i64);
    assert!(free(at(start.0, start.1)), "the box's middle is clear");
    let mut seen = std::collections::HashSet::from([start]);
    let mut todo = vec![start];
    let road = c.lead.roads[0];
    let mut past = Vec::new();
    while let Some((i, j)) = todo.pop() {
        let q = at(i, j);
        if t.owner_road(q[0], q[1]) == Some(road) {
            if let Some((s, _, _)) = t.nearest_on(road, q[0], q[1]) {
                if s > c.start.s + 1.0 && s < c.start.s + 8.0 {
                    past.push(q);
                }
            }
        }
        for (di, dj) in [(1, 0), (-1, 0), (0, 1), (0, -1)] {
            let k = (i + di, j + dj);
            if k.0 >= 0
                && k.1 >= 0
                && k.0 < nx
                && k.1 < nz
                && !seen.contains(&k)
                && free(at(k.0, k.1))
            {
                seen.insert(k);
                todo.push(k);
            }
        }
    }
    println!(
        "from the box: {} cells reached near the line, {} of them on the street just past it",
        seen.len(),
        past.len()
    );
    assert!(seen.len() > 1000, "the flood went nowhere");
    assert!(
        past.is_empty(),
        "round the line's ends onto the street past it, at {:?}",
        &past[..past.len().min(5)]
    );
}

/// The gates stand clear of the houses: at the start and at the finish, the line from
/// post to post keeps a post's half side from every building's footprint, and each post
/// stands off the asphalt (against a house on the verge at the nearest) and within
/// `POST_OUT` and `POST_SEARCH` of the asphalt and its verge at the farthest.
#[test]
fn the_gates_stand_clear_of_buildings() {
    let Some(r) = road() else { return };
    let c = resolved(&r);
    let t = &r.terrain;
    let half = road_course::POST_HALF;
    for (what, road, s) in [
        ("start", c.lead.roads[0], c.start.s),
        ("finish", c.finish_road, c.finish.s),
    ] {
        let [a, b] = challenge_fix::gate_ends(&r.scene, t, road, s);
        for i in 0..=200 {
            let f = i as f64 / 200.0;
            let q = [a[0] + (b[0] - a[0]) * f, a[1] + (b[1] - a[1]) * f];
            if let Some(k) = r
                .scene
                .buildings
                .iter()
                .position(|bd| road_course::near_line(&bd.pts, true, q, half))
            {
                let bd = &r.scene.buildings[k];
                panic!(
                    "the {what} gate at {q:?} in building {k} (roof kind {}, {:.1} m high, {:?})",
                    bd.roof, bd.height, bd.pts
                );
            }
        }
        let smp = road_course::sample_on(t, road, s);
        for (k, d) in challenge_fix::post_offsets(&r.scene, t, road, s)
            .into_iter()
            .enumerate()
        {
            let base = smp.hw[k] + smp.verge + challenge_fix::POST_OUT;
            let edge = smp.hw[k] + half + challenge_fix::POST_GAP;
            assert!(
                (edge - 1e-9..=base + challenge_fix::POST_SEARCH).contains(&d.abs()),
                "the {what} gate's post {k} at {d:.2} m"
            );
            println!(
                "{what} gate's post {k}: {:.2} m from the centre line, {:.2} m past the asphalt",
                d.abs(),
                d.abs() - smp.hw[k]
            );
        }
        println!(
            "{what} gate: posts {:.1} m apart",
            (b[0] - a[0]).hypot(b[1] - a[1])
        );
    }
}

/// The run from the start box, as on the loop: standing still in the box it is ready,
/// the start opens "Who's driving?" for the coast road, its answer arms the run after
/// the cones' second, and the clock starts at the line. Without a start, driving over
/// the line times nothing, and the panel shows nothing far from the box.
#[test]
fn a_run_starts_from_the_box_and_none_without_a_start() {
    let Some(r) = road() else { return };
    let c = resolved(&r);
    let back = -c.lead.at_line;
    // No start: over the line and on, nothing timed.
    let mut g = Road::idle(&r);
    assert!(g.shown().contains("D-pad down to start"), "{}", g.shown());
    assert!(g.shown().contains("start line at Lampare"), "{}", g.shown());
    g.climb(&c, back, 300.0, 20.0);
    assert_ne!(g.phase(), Some(Phase::Running));
    assert!(g.shown().is_empty(), "300 m on: {}", g.shown());
    // Far from the box (the old panel showed from 1.5 km): nothing.
    g.go(c.station(-500.0), c.station(-400.0), 20.0, -1.8);
    assert!(
        g.shown().is_empty(),
        "on the route east of the climb: {}",
        g.shown()
    );
    // In the box, stopped: ready; the start asks for the coast road.
    let mut g = Road::idle(&r);
    g.stand(&c);
    assert_eq!(g.phase(), Some(Phase::Ready));
    assert_eq!(course_run::start_pressed(&g.runs), Some(Place::Coast));
    assert!(course_run::answer(&mut g.runs, Some("Mia".to_string())));
    assert_eq!(g.runs.driver, "Mia", "the records' name");
    for _ in 0..30 {
        g.stand(&c);
    }
    assert_eq!(g.phase(), Some(Phase::Armed));
    assert!(g.shown().contains("Mia: go when ready"), "{}", g.shown());
    // Off over the line at 10 m/s: the clock from the line.
    let t_line = g.t + c.lead.at_line / 10.0;
    g.climb(&c, back, 20.0, 10.0);
    let run = &g.runs.run.as_ref().unwrap().1;
    assert_eq!(run.phase, Phase::Running);
    assert!((run.t0 - t_line).abs() < 0.2, "{} vs {t_line}", run.t0);
}

/// An armed run driven away from the box instead of over the line lapses once the car is
/// `ARMED_REACH` from the box: no gold-light-off "armed" readout across the scene, and
/// coming back over the line later times nothing. Within the reach it stays armed.
#[test]
fn an_armed_run_driven_away_lapses() {
    let Some(r) = road() else { return };
    let c = resolved(&r);
    let mut g = Road::armed(&r);
    assert_eq!(g.phase(), Some(Phase::Armed));
    // Away from the line, straight back from the box (the harness puts the car where it
    // is told, through walls and over the sea): armed while near, then idle.
    let (m, yaw) = c.box_at;
    let away = |d: f64| [m[0] - d * yaw.cos(), m[1] + d * yaw.sin()];
    g.go_path(&[away(0.0), away(150.0)], 15.0);
    assert_eq!(g.phase(), Some(Phase::Armed), "150 m back");
    g.go_path(&[away(150.0), away(600.0)], 15.0);
    assert_eq!(g.phase(), Some(Phase::Idle), "600 m back");
    assert!(g.shown().is_empty(), "600 m back: {}", g.shown());
    // Turned round, back to the box and over the line: nothing timed.
    g.go_path(&[away(600.0), away(0.0)], 20.0);
    g.climb(&c, -c.lead.at_line, 100.0, 20.0);
    assert_ne!(g.phase(), Some(Phase::Running));
}

/// The game's side on the road: `--at lampare` and the restart key put the car in the
/// start box, its middle, before the start line; the run waits there; a teleport ends a run under
/// way, and the panel says so; off the scene's course (the lot) there is no coast run.
#[test]
fn the_restart_key_and_a_teleport_on_the_road() {
    let Some(_) = road() else { return };
    let mut sim = Sim::new();
    sim.set_scene(SceneId::TusaCefalu).unwrap();
    assert!(sim.start_names().iter().any(|n| n == "Lampare"));
    sim.place(0, "lampare").expect("--at lampare");
    let mut r = Runs::for_tests();
    sim.tick(&Default::default());
    step(&mut r, &mut sim, false);
    let c = r.coast.clone().expect("the coast course");
    let (k, run) = r.run.as_ref().expect("a run waiting");
    assert_eq!(r.courses[*k].place, Place::Coast);
    assert_eq!(run.phase, Phase::Idle, "the first look");
    sim.tick(&Default::default());
    step(&mut r, &mut sim, false);
    let run = &r.run.as_ref().unwrap().1;
    assert_eq!(run.phase, Phase::Ready, "stopped in the start box");
    let at = |sim: &Sim| {
        let p = sim.cars[0].car.chassis_pose().translation;
        c.locate([p.x, p.z]).unwrap()
    };
    let at_xz = |sim: &Sim| {
        let p = sim.cars[0].car.chassis_pose().translation;
        [p.x, p.z]
    };
    let (m, d) = at(&sim);
    assert!((m + c.at_line).abs() < 1.0, "{m}");
    assert!(d < 0.5, "on the climb's path, at its start: {d}");
    let shown = course_run::readout_text(&r).expect("the panel in the box");
    assert!(shown.contains("start line at Lampare"), "{shown}");
    assert!(shown.contains("D-pad down to start"), "{shown}");
    // Pretend it is under way, then the restart key: a fresh run at the start.
    r.run.as_mut().unwrap().1.phase = Phase::Running;
    sim.teleport(0, [0.0, 0.0], 0.0);
    sim.tick(&Default::default());
    step(&mut r, &mut sim, true);
    assert_eq!(r.run.as_ref().unwrap().1.phase, Phase::Idle);
    assert!((at(&sim).0 + c.at_line).abs() < 1.0);
    // A run that was started, under way, then the restart key: back in the box, armed
    // again under the same entrant (as on the loop).
    course_run::arm_here(&mut r, &mut sim);
    r.run.as_mut().unwrap().1.phase = Phase::Running;
    sim.tick(&Default::default());
    step(&mut r, &mut sim, true);
    assert_eq!(r.run.as_ref().unwrap().1.phase, Phase::Armed);
    assert!(r.courses[0].in_start_box(at_xz(&sim)));
    // Under way, then a teleport along the road: the run starts again from nothing.
    sim.tick(&Default::default());
    step(&mut r, &mut sim, false);
    r.run.as_mut().unwrap().1.phase = Phase::Running;
    sim.place(0, "milianni").unwrap();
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
/// met once, at the same time within the step, crossed either way along its street (the
/// main road comes in from its south end, Via Giovanni Meli's way from its north end).
#[test]
fn the_finish_line_counts_either_way_per_tick_and_per_slow_frame() {
    let Some(r) = road() else { return };
    let c = resolved(&r);
    let course = road_course::course(&c);
    let t = &r.terrain;
    let v = 110.0 / 3.6;
    let s = c.finish.s;
    let len = t.samples(c.finish_road).last().unwrap().s;
    // Along the street's centre line from `a` to `b` (stations).
    let street = |a: f64, b: f64| -> Vec<[f64; 2]> {
        let n = ((b - a).abs() / 0.5).ceil() as usize;
        (0..=n)
            .map(|i| {
                t.road_point(c.finish_road, a + (b - a) * i as f64 / n as f64, 0.0)
                    .0
            })
            .collect()
    };
    // (Before the line: 40 m from the south, 15 m from the north, as far as the street
    // goes.)
    let north = (len - s).min(15.0);
    for (way, pts, before) in [
        ("north", street(s - 40.0, len), 40.0),
        ("south", street(len, s - 40.0), len - s),
    ] {
        let mut times = Vec::new();
        for dt in [crate::sim::DT, 0.2] {
            let mut run = Run::new(&course);
            // Running, every split passed: put at the last split's far side.
            run.phase = Phase::Running;
            run.step = c.splits.len();
            let ev = feed(&mut run, &course, &along_path(&pts, v, dt, 0.0));
            let fin: Vec<f64> = ev
                .iter()
                .filter_map(|e| match e {
                    Event::Finished { time, .. } => Some(*time),
                    _ => None,
                })
                .collect();
            assert_eq!(fin.len(), 1, "{way}, dt {dt}: {ev:?}");
            assert_eq!(run.phase, Phase::Done);
            times.push(fin[0]);
        }
        // The line crossed inside the step.
        assert!((times[0] - before / v).abs() < 0.05, "{way}: {times:?}");
        assert!((times[0] - times[1]).abs() < 0.01, "{way}: {times:?}");
    }
    assert!(
        north > 10.0,
        "the line {north:.1} m from the street's north end"
    );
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
    /// At the start box (`--at lampare`), no start pressed.
    fn idle(r: &'a RoadScene) -> Road<'a> {
        let mut sim = Sim::new();
        sim.set_scene(SceneId::TusaCefalu).unwrap();
        sim.place(0, "lampare").unwrap();
        let mut runs = Runs::for_tests();
        sim.tick(&Default::default());
        step(&mut runs, &mut sim, false);
        let t = sim.ticks as f64 * crate::sim::DT;
        Road { sim, runs, r, t }
    }

    /// At the start box, the run armed (as a start answered, `course_run::arm_here`).
    fn armed(r: &'a RoadScene) -> Road<'a> {
        let mut g = Road::idle(r);
        course_run::arm_here(&mut g.runs, &mut g.sim);
        g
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
        self.sim.cars[0]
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

    /// The car at (x, z) on the scene's surface, heading along `f` (x, z).
    fn put_xy(&mut self, p: [f64; 2], f: [f64; 2]) {
        use m7_physics::Terrain;
        let y = self.r.terrain.height(p[0], p[1]);
        let rot = m7_physics::nalgebra::UnitQuaternion::from_axis_angle(
            &m7_physics::nalgebra::Vector3::y_axis(),
            (-f[1]).atan2(f[0]),
        );
        self.sim.cars[0]
            .car
            .set_pose(m7_physics::nalgebra::Vector3::new(p[0], y, p[1]), rot);
        self.t += 0.05;
        self.sim.ticks = (self.t / crate::sim::DT).round() as u64;
        step(&mut self.runs, &mut self.sim, false);
    }

    /// Stopped in the start box, at its middle, facing the line.
    fn stand(&mut self, c: &Fitted) {
        let (m, yaw) = c.box_at;
        self.put_xy(m, [yaw.cos(), -yaw.sin()]);
    }

    /// Along a path of points (x, z) at `v` [m/s].
    fn go_path(&mut self, pts: &[[f64; 2]], v: f64) {
        for o in along_path(pts, v, 0.05, 0.0) {
            self.put_xy(o.pos, o.fwd);
        }
    }

    /// Along the climb from `a` to `b` along the course [m] (negative in the box), at `v`.
    fn climb(&mut self, c: &Fitted, a: f64, b: f64, v: f64) {
        self.go_path(&lead_part(c, a, b), v);
    }

    /// From the box up the climb and along the route's westbound lane to `m` along the
    /// course, at `v`.
    fn run_to(&mut self, c: &Fitted, m: f64, v: f64) {
        self.climb(c, -c.lead.at_line, c.lead.len, v);
        self.go(c.lead.join, c.station(m), v, -1.8);
    }

    /// From the route's station `a` on to where way in `k` leaves it, then along the way
    /// over the finish line, at `v`.
    fn finish_by(&mut self, c: &Fitted, k: usize, a: f64, v: f64) {
        self.go(a, c.ins[k].leave, v, -1.8);
        self.go_path(&in_part(c, k), v);
    }

    /// The reset key (R) where the car stands, as the game does it, one tick on.
    fn reset(&mut self) {
        self.sim.reset_in_place(0);
        self.t += 0.05;
        self.sim.ticks = (self.t / crate::sim::DT).round() as u64;
        step(&mut self.runs, &mut self.sim, false);
    }

    fn phase(&self) -> Option<Phase> {
        self.runs.run.as_ref().map(|r| r.1.phase)
    }

    fn shown(&self) -> String {
        course_run::readout_text(&self.runs).unwrap_or_default()
    }
}

/// The owner's drive (the drive recorder of the run that "did not find the finish line"):
/// every split timed, then the car left the route on a side road, up to 146 m from the
/// route, stopped, turned and came back 30 s later. The run used to end without a word
/// after 10 s off the route, and the finish line was then crossed with no run going. Now
/// the run goes on, the panel says the car is off the route, and the finish is timed.
/// (The owner turned off at Via Giovanni Meli, now a way in to the finish and in Cefalù,
/// where any street will do: here the same drive 200 m before the fork, outside the
/// towns, where it is off the route as before.)
#[test]
fn a_wrong_turn_near_the_finish_keeps_the_run() {
    let Some(r) = road() else { return };
    let c = resolved(&r);
    let dir = c.dir;
    let st = |m: f64| c.station(m);
    let off_at = c.fork() - 200.0;
    let mut g = Road::armed(&r);
    g.run_to(&c, off_at, 40.0);
    assert_eq!(g.phase(), Some(Phase::Running));
    assert_eq!(g.runs.run.as_ref().unwrap().1.step, c.splits.len());
    assert!(g.shown().contains("Cefalù"), "{}", g.shown());
    // Out to 146 m from the route over 8 s, 25 s there, back in 8 s.
    let s0 = st(off_at);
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
    g.finish_by(&c, 0, s0, 30.0);
    assert_eq!(g.phase(), Some(Phase::Done), "{}", g.shown());
    assert!(g.shown().contains("FINISH"), "{}", g.shown());
}

/// A run in the game's timer finishes by either way in: down the main road, or off the
/// route at the fork down Via Giovanni Meli and through the old town. All the way the
/// car is on the route (the readout never says it is off it), the distance to the finish
/// counts down along the way taken, and the finish is timed with no split missed.
#[test]
fn a_run_finishes_by_either_way_in() {
    let Some(r) = road() else { return };
    let c = resolved(&r);
    let last = c.splits.last().unwrap().m;
    for k in 0..c.ins.len() {
        let w = &c.ins[k];
        let mut g = Road::armed(&r);
        g.run_to(&c, last + 100.0, 40.0);
        assert_eq!(g.runs.run.as_ref().unwrap().1.step, c.splits.len());
        g.go(c.station(last + 100.0), w.leave, 30.0, -1.8);
        let pts = in_part(&c, k);
        let mut left = Vec::new();
        let mut u = 0.0;
        for o in along_path(&pts, 12.0, 0.05, 0.0) {
            u += 12.0 * 0.05;
            g.put_xy(o.pos, o.fwd);
            if g.phase() != Some(Phase::Running) {
                break;
            }
            let shown = g.shown();
            assert!(!shown.contains("OFF THE ROUTE"), "by {}: {shown}", w.name);
            if let Some(a) = g.runs.along {
                left.push((u, c.finish.m - a));
            }
        }
        assert_eq!(g.phase(), Some(Phase::Done), "by {}: {}", w.name, g.shown());
        let run = &g.runs.run.as_ref().unwrap().1;
        assert!(run.result.is_some(), "by {}: a finish time", w.name);
        assert_eq!(
            run.skipped(&g.runs.courses[0]),
            0,
            "by {}: no split missed",
            w.name
        );
        // (Once off the route, the readout's distance is what is left of the way taken,
        // within a few metres.)
        let worst = left
            .iter()
            .filter(|(u, _)| (100.0..w.len - 50.0).contains(u))
            .map(|(u, l)| (l - (w.len - u)).abs())
            .fold(0.0, f64::max);
        assert!(
            worst < 30.0,
            "by {}: {worst:.0} m off the way's own distance",
            w.name
        );
        assert!(g.shown().contains("FINISH"), "by {}: {}", w.name, g.shown());
        println!("by {}: {:.0} m from the route to the line", w.name, w.len);
    }
}

/// The traction aid on for a part of a run is in its record, though it was off at the start
/// line and is off again at the finish; a run driven without it says so.
#[test]
fn a_run_records_the_aid_switched_on_along_the_way() {
    let Some(r) = road() else { return };
    let c = resolved(&r);
    let (on, off) = (c.splits[0].m + 100.0, c.splits[0].m + 300.0);
    let last = c.splits.last().unwrap().m + 100.0;
    for switched in [false, true] {
        let mut g = Road::armed(&r);
        g.sim.aids.traction = false;
        g.run_to(&c, on, 40.0);
        assert_eq!(g.phase(), Some(Phase::Running));
        g.sim.aids.traction = switched;
        g.go(c.station(on), c.station(off), 40.0, -1.8);
        g.sim.aids.traction = false;
        g.go(c.station(off), c.station(last), 40.0, -1.8);
        g.finish_by(&c, 0, c.station(last), 30.0);
        assert_eq!(g.phase(), Some(Phase::Done), "{}", g.shown());
        let runs = &g.runs.records.runs;
        assert_eq!(runs.len(), 1, "one record: {}", g.shown());
        assert_eq!(runs[0].class.aids, switched);
    }
}

/// A cut through a town (`challenge_fix::TOWNS`): from the route into a side street of the
/// town (both its ends in the town), to its far end, on to the point of the town's
/// streets within 300 m that lies farthest from the course, then straight back to the
/// route 200 m on. All the way the car is not called off
/// the route though it goes farther than `OFF_ROUTE`, the run goes on, and the finish is
/// timed with no split missed and no seconds added. (Outside the towns a turn off the
/// route is said as before: `a_wrong_turn_near_the_finish_keeps_the_run`.)
#[test]
fn a_cut_through_a_town_finishes_the_run() {
    let Some(r) = road() else { return };
    let c = resolved(&r);
    let t = &r.terrain;
    let turn = c.along(c.ins[0].leave);
    let driven: Vec<usize> = c
        .lead
        .roads
        .iter()
        .chain(c.ins.iter().flat_map(|w| &w.roads))
        .copied()
        .collect();
    for (town, span, _) in c.towns.clone() {
        // The side street: an end within 15 m of the route, on the route's stretch in
        // the town past the climb, every point of it in the town; the one reaching
        // farthest from the course.
        let mut best: Option<(usize, bool, f64, f64)> = None;
        for (k, road) in r.scene.roads.iter().enumerate().skip(1) {
            let ss = &road.samples;
            if driven.contains(&k) || ss.len() < 2 {
                continue;
            }
            if !ss.iter().all(|q| c.town_at(q.p) == Some(town.as_str())) {
                continue;
            }
            for from_end in [false, true] {
                let e = if from_end {
                    ss[ss.len() - 1].p
                } else {
                    ss[0].p
                };
                let Some((s, d, _)) = t.nearest_on(0, e[0], e[1]) else {
                    continue;
                };
                let m = c.along(s);
                if d.abs() > 15.0
                    || m < c.lead.len + 10.0
                    || m < span[0]
                    || m > span[1].min(turn) - 30.0
                {
                    continue;
                }
                let far = ss
                    .iter()
                    .filter_map(|q| c.locate(q.p))
                    .map(|(_, d)| d)
                    .fold(0.0, f64::max);
                if best.is_none_or(|b| far > b.3) {
                    best = Some((k, from_end, m, far));
                }
            }
        }
        let (k, from_end, m, _) = best.expect("a side street in the town");
        let mut cut: Vec<[f64; 2]> = r.scene.roads[k].samples.iter().map(|q| q.p).collect();
        if from_end {
            cut.reverse();
        }
        // (The town's farthest street point near the mouth, inside its reach.)
        let mouth = cut[0];
        let (far_p, far) = r
            .scene
            .roads
            .iter()
            .skip(1)
            .flat_map(|rd| rd.samples.iter().step_by(4))
            .filter(|q| (q.p[0] - mouth[0]).hypot(q.p[1] - mouth[1]) < 300.0)
            .filter(|q| c.town_at(q.p) == Some(town.as_str()))
            .filter_map(|q| c.locate(q.p).map(|(_, d)| (q.p, d)))
            .filter(|(_, d)| *d < challenge_fix::TOWN_REACH - 20.0)
            .max_by(|a, b| a.1.total_cmp(&b.1))
            .unwrap();
        println!(
            "{town}: the cut by {} (road {k}) at km {:.2}, out to {far:.0} m from the course",
            r.scene.roads[k].name,
            m / 1000.0
        );
        assert!(far > road_course::OFF_ROUTE, "{town}: a cut off the route");
        cut.push(far_p);
        let back = (m + 200.0).min(turn - 10.0);
        cut.push(t.road_point(0, c.station(back), -1.8).0);
        let mut g = Road::armed(&r);
        g.run_to(&c, m, 30.0);
        assert_eq!(g.phase(), Some(Phase::Running));
        for o in along_path(&cut, 10.0, 0.05, 0.0) {
            g.put_xy(o.pos, o.fwd);
            let shown = g.shown();
            assert!(!shown.contains("OFF THE ROUTE"), "{town}: {shown}");
            assert_eq!(g.phase(), Some(Phase::Running), "{town}: {shown}");
        }
        g.finish_by(&c, 0, c.station(back), 30.0);
        assert_eq!(g.phase(), Some(Phase::Done), "{town}: {}", g.shown());
        let run = &g.runs.run.as_ref().unwrap().1;
        assert!(run.result.is_some(), "{town}: a finish time");
        assert_eq!(
            run.skipped(&g.runs.courses[0]),
            0,
            "{town}: no split missed"
        );
        assert_eq!(run.total(), run.clock(), "{town}: no seconds added");
    }
}

/// The towns' stretches: Castel di Tusa from the start to where its houses along the
/// route end, Cefalù from the fork to the finish; no split in either (Camping Lo Scoglio,
/// the first, is past Castel di Tusa's).
#[test]
fn no_split_in_a_town() {
    let Some(r) = road() else { return };
    let c = found(&r).0;
    for (n, m, reach) in &c.towns {
        println!(
            "{n}: km {:.2} to {:.2}, {reach:.0} m either side",
            m[0] / 1000.0,
            m[1] / 1000.0
        );
        for p in &c.splits {
            assert!(!(m[0]..=m[1]).contains(&p.m), "{} in {n}", p.name);
        }
    }
    assert_eq!(c.towns[0].0, "Castel di Tusa");
    assert!(
        c.towns[0].1[1] < c.splits[0].m,
        "Camping Lo Scoglio past Castel di Tusa"
    );
    assert!((c.towns[1].1[0] - c.fork()).abs() < 1e-9);
}

/// Across the start line, back over it and across again: the clock keeps the first
/// crossing. A stop and a turn short of the finish, 150 m back east over the last split's
/// line and west again: nothing counts twice, the finish is timed.
#[test]
fn rolling_back_over_lines_and_turning_round_before_the_finish() {
    let Some(r) = road() else { return };
    let c = resolved(&r);
    let st = |m: f64| c.station(m);
    let mut g = Road::armed(&r);
    g.climb(&c, -c.lead.at_line, 10.0, 10.0);
    let t0 = g.runs.run.as_ref().unwrap().1.t0;
    assert_eq!(g.phase(), Some(Phase::Running));
    g.climb(&c, 10.0, -10.0, 3.0);
    g.climb(&c, -10.0, c.lead.len, 10.0);
    assert_eq!(g.runs.run.as_ref().unwrap().1.t0, t0, "the first crossing");
    let last = c.splits.last().unwrap().m;
    g.go(c.lead.join, st(last + 100.0), 45.0, -1.8);
    assert_eq!(g.runs.run.as_ref().unwrap().1.step, c.splits.len());
    // Turned round: 150 m east (over the last split's line backwards), then west again.
    g.go(st(last + 100.0), st(last - 50.0), 12.0, 1.8);
    g.finish_by(&c, 0, st(last - 50.0), 30.0);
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
    let st = |m: f64| c.station(m);
    let mut g = Road::armed(&r);
    g.run_to(&c, 5_000.0, 40.0);
    let t0 = g.runs.run.as_ref().unwrap().1.t0;
    g.put(st(5_000.0), -7.0, -c.dir); // spun round, off the lane
    g.sim.reset_in_place(0);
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
    g.finish_by(&c, 0, st(5_000.0), 45.0);
    assert_eq!(g.phase(), Some(Phase::Done), "{}", g.shown());
    // A new run, then the car moved along the road: ended, and said.
    let mut g = Road::armed(&r);
    g.run_to(&c, 2_000.0, 40.0);
    assert_eq!(g.phase(), Some(Phase::Running));
    g.sim.place(0, "milianni").unwrap();
    g.t += 0.05;
    g.sim.ticks = (g.t / crate::sim::DT).round() as u64;
    step(&mut g.runs, &mut g.sim, false);
    assert_eq!(g.phase(), Some(Phase::Idle));
    let shown = g.shown();
    assert!(shown.contains("RUN ENDED: car moved"), "{shown}");
    assert!(shown.contains("D-pad up: back to the start box"), "{shown}");
    // The back-to-start key under way.
    let mut g = Road::armed(&r);
    g.run_to(&c, 800.0, 30.0);
    g.sim.reset_to_start(0);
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
    let mut g = Road::armed(&r);
    g.run_to(&c, 800.0, 30.0);
    assert!(!g.sim.hint_cones.is_empty(), "the hints are out under way");
    let before = g.sim.cars[0].car.chassis_pose().translation;
    g.sim.change_car_in_place(0, crate::cars::CarKind::Piera);
    g.t += 0.05;
    g.sim.ticks = (g.t / crate::sim::DT).round() as u64;
    step(&mut g.runs, &mut g.sim, false);
    let t = g.sim.cars[0].car.chassis_pose().translation;
    assert!(
        (t.x - before.x).hypot(t.z - before.z) < 0.05,
        "in place: moved {:.2} m",
        (t.x - before.x).hypot(t.z - before.z)
    );
    assert_ne!(g.phase(), Some(Phase::Running));
    let shown = g.shown();
    assert!(shown.contains("RUN ENDED: car changed"), "{shown}");
    assert!(shown.contains("D-pad up: back to the start box"), "{shown}");
    assert!(g.sim.hint_cones.is_empty(), "the hints taken in");
    // The same through the tools' path (`set_car`, which also goes back to the start).
    let mut g = Road::armed(&r);
    g.run_to(&c, 800.0, 30.0);
    g.sim.set_car(0, crate::cars::CarKind::Piera);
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
    let mut g = Road::armed(&r);
    g.sim.place(0, "milianni").unwrap();
    g.t += 0.05;
    g.sim.ticks = (g.t / crate::sim::DT).round() as u64;
    step(&mut g.runs, &mut g.sim, false);
    assert!(g.shown().is_empty(), "{}", g.shown());
}

/// The point `m` along a path [m].
fn point_on(path: &[[f64; 2]], m: f64) -> [f64; 2] {
    let mut u = 0.0;
    for w in path.windows(2) {
        let l = (w[1][0] - w[0][0]).hypot(w[1][1] - w[0][1]);
        if u + l >= m && l > 0.0 {
            let f = (m - u) / l;
            return [
                w[0][0] + f * (w[1][0] - w[0][0]),
                w[0][1] + f * (w[1][1] - w[0][1]),
            ];
        }
        u += l;
    }
    *path.last().unwrap()
}

/// A reset in place where a way in leaves the route keeps the run: at the fork, a few
/// metres down Via Giovanni Meli (where the distance read along that way is some 290 m
/// short of the route's: the reset is compared without that jump, `steady_along`), and
/// past the main road's turn into Cefalù. (With no spot on the course's streets kept, as
/// on the tick the clock starts: the reset where the car stands, at the reset's 10 s.)
#[test]
fn a_reset_where_a_way_in_leaves_the_route_keeps_the_run() {
    let Some(r) = road() else { return };
    let c = resolved(&r);
    let t = &r.terrain;
    // (The jump the readout's figure has there, and none in the steady one.)
    let w = &c.ins[1];
    // (From the route's point where the way leaves it.)
    let (a, b) = (t.road_point(0, w.leave, 0.0).0, point_on(&w.path, 12.0));
    let ja = c.locate(a).unwrap().0 - c.locate(b).unwrap().0;
    let js = c.steady_along(a).unwrap() - c.steady_along(b).unwrap();
    println!("from the fork 12 points down the way: {ja:.0} m read, {js:.0} m steady");
    assert!(ja.abs() > course_run::RESET_ALONG, "{ja}");
    assert!(js.abs() < course_run::RESET_ALONG, "{js}");
    // Reset in place (as R: the counters, the car put down) from the route 5 m before the
    // fork to 12 points down Via Giovanni Meli, and from the main road's way in, 10 points in,
    // to the route 20 m past the turn.
    let turn = c.ins[0].leave;
    let past = t.road_point(0, turn + c.dir * 20.0, -1.8).0;
    for (name, from_m, before, after) in [
        (
            "the fork",
            c.along(w.leave) - 5.0,
            t.road_point(0, c.station(c.along(w.leave) - 5.0), -1.8).0,
            point_on(&w.path, 12.0),
        ),
        (
            "the main road's turn",
            c.along(turn),
            point_on(&c.ins[0].path, 10.0),
            past,
        ),
    ] {
        let mut g = Road::armed(&r);
        g.run_to(&c, from_m - 100.0, 30.0);
        g.go(c.station(from_m - 100.0), c.station(from_m), 20.0, -1.8);
        g.go_path(&[t.road_point(0, c.station(from_m), -1.8).0, before], 5.0);
        let t0 = g.runs.run.as_ref().unwrap().1.t0;
        g.runs.forget_last_on();
        g.sim.cars[0].resets += 1;
        g.sim.cars[0].resets_in_place += 1;
        g.put_xy(after, [-1.0, 0.0]);
        assert_eq!(g.phase(), Some(Phase::Running), "{name}: {}", g.shown());
        let run = &g.runs.run.as_ref().unwrap().1;
        assert_eq!(run.t0, t0, "{name}");
        assert_eq!(run.road_resets, 1, "{name}");
        // Where it was put down, not moved back onto the route.
        let p = g.sim.cars[0].car.chassis_pose().translation;
        assert!(
            (p.x - after[0]).hypot(p.z - after[1]) < 0.5,
            "{name}: in place"
        );
    }
}

/// The owner's rule for the reset key on a coast run under way (off the road at km 23,
/// R pressed: "a penalty, not a reset of the race"). Far off the road, where the nearest
/// road is another one, the reset puts the car back on the route's right-hand lane where
/// it left the route, heading along the run, stopped; the clock goes on and 10 s are
/// added, with a pop-up. A second reset, on the route, adds 10 s more; the finish is timed
/// with both, and the record keeps them. A teleport still ends the run.
#[test]
fn a_reset_off_the_road_puts_the_car_back_on_the_route_at_10_s() {
    use crate::course_run::HudEvent;
    use crate::courses::{Penalty, ROAD_RESET_S};
    let Some(r) = road() else { return };
    let c = resolved(&r);
    let t = &r.terrain;
    // A spot off the road, out of the towns and more than `OFF_ROUTE` from the course,
    // whose nearest road is not the route: the reset in place alone would put the car on
    // that other road, away from the run.
    let (m, far) = (4_000..20_000)
        .step_by(250)
        .flat_map(|m| [1.0, -1.0].map(|side| (m as f64, side)))
        .find_map(|(m, side)| {
            let smp = road_course::sample_on(t, 0, c.station(m));
            (80..=200).step_by(10).find_map(|k| {
                let k = k as f64 * side;
                let q = [smp.p[0] + smp.n[0] * k, smp.p[1] + smp.n[1] * k];
                let other = t.nearest_section(q[0], q[1]).is_some_and(|n| n.0 != 0);
                let off = c
                    .locate(q)
                    .is_some_and(|(_, d)| d > road_course::OFF_ROUTE);
                (other && off && t.owner_road(q[0], q[1]).is_none() && c.town_at(q).is_none())
                    .then_some((m, q))
            })
        })
        .expect("a spot off the road near another road");
    let mut g = Road::armed(&r);
    g.run_to(&c, m, 30.0);
    let t0 = g.runs.run.as_ref().unwrap().1.t0;
    // Off the road, straight out to that spot, and R.
    let left = t.road_point(0, c.station(m), -1.8).0;
    g.go_path(&[left, far], 15.0);
    assert!(g.shown().contains("OFF THE ROUTE"), "{}", g.shown());
    g.runs.hud.clear();
    g.reset();
    let run = &g.runs.run.as_ref().unwrap().1;
    assert_eq!(run.phase, Phase::Running, "{}", g.shown());
    assert_eq!(run.t0, t0, "the clock goes on");
    assert_eq!(run.road_resets, 1);
    assert_eq!(run.penalties(), ROAD_RESET_S);
    assert_eq!(ROAD_RESET_S, 10.0, "the owner's 10 s");
    assert!((run.total() - run.clock() - 10.0).abs() < 1e-9);
    assert!(
        g.runs.hud.contains(&HudEvent::Penalty(Penalty::RoadReset)),
        "its pop-up: {:?}",
        g.runs.hud
    );
    assert!(g.shown().contains("resets 1"), "{}", g.shown());
    assert!(!g.shown().contains("OFF THE ROUTE"), "{}", g.shown());
    // On the route, in its right-hand lane, near where it left it, heading along the run.
    let pose = g.sim.cars[0].car.chassis_pose();
    let p = [pose.translation.x, pose.translation.z];
    let on = c.on_course(&r, p).expect("on the course");
    assert_eq!(on.road, t.piece(0).id, "on the route");
    let (s, d, _) = t.nearest_on(0, p[0], p[1]).unwrap();
    let a = c.along(s);
    println!(
        "off at km {:.2}, {:.0} m out; put back at km {:.2}, {d:.1} m off the centre line",
        m / 1000.0,
        c.locate(far).unwrap().1,
        a / 1000.0
    );
    assert!(
        (a - m).abs() < 15.0,
        "near where it left: {a:.0} for {m:.0}"
    );
    assert!(
        d * c.dir > 0.0 || d.abs() < 0.5,
        "the right-hand lane: {d:.2}"
    );
    let fwd = pose.rotation * m7_physics::nalgebra::Vector3::x();
    let (_, ryaw, _) = t.road_point(0, s, 0.0);
    let way = [ryaw.cos() * c.dir, -ryaw.sin() * c.dir];
    assert!(
        fwd.x * way[0] + fwd.z * way[1] > 0.9,
        "heading along the run"
    );
    // Driven on 300 m, a second reset on the route: 20 s in all.
    g.go(c.station(m), c.station(m + 300.0), 30.0, -1.8);
    g.reset();
    let run = &g.runs.run.as_ref().unwrap().1;
    assert_eq!(run.phase, Phase::Running, "{}", g.shown());
    assert_eq!(run.road_resets, 2);
    assert_eq!(run.penalties(), 2.0 * ROAD_RESET_S);
    assert!(g.shown().contains("resets 2"), "{}", g.shown());
    // The finish, timed with them; the record keeps them in its time.
    g.finish_by(&c, 0, c.station(m + 300.0), 45.0);
    assert_eq!(g.phase(), Some(Phase::Done), "{}", g.shown());
    let (time, pen) = g.runs.run.as_ref().unwrap().1.result.unwrap();
    assert_eq!(pen, 20.0);
    let rec = g.runs.records.runs.last().expect("a record");
    assert_eq!(rec.resets, 2);
    assert!(
        (rec.time - (time + 20.0)).abs() < 1e-9,
        "{} {time}",
        rec.time
    );
    assert!(g.shown().contains("resets 2 +20 s"), "{}", g.shown());
    // A teleport under way still ends the run.
    let mut g = Road::armed(&r);
    g.run_to(&c, m, 30.0);
    g.reset();
    g.sim.place(0, "milianni").unwrap();
    g.t += 0.05;
    g.sim.ticks = (g.t / crate::sim::DT).round() as u64;
    step(&mut g.runs, &mut g.sim, false);
    assert_eq!(g.phase(), Some(Phase::Idle));
    assert!(g.shown().contains("RUN ENDED: car moved"), "{}", g.shown());
}

/// The coast run holds the scene: a change asked for does nothing while it is armed, under
/// way and while the readout shows the finish's line; after that, or once the run is ended
/// by going back to the start, it is made.
#[test]
fn the_coast_run_holds_the_scene() {
    use crate::course_run::{held_text, scene_held, Held};
    let Some(r) = road() else { return };
    let c = resolved(&r);
    let held = |g: &mut Road, want: Phase| {
        let why = match want {
            Phase::Done => Held::Result,
            _ => Held::Run,
        };
        let gen = g.sim.scene_gen;
        let out = crate::input::choose_scene(&mut g.sim, &g.runs, SceneId::Lot);
        assert_eq!(out, Err(held_text(&g.runs, why)), "{want:?}");
        assert_eq!((g.sim.scene, g.sim.scene_gen), (SceneId::TusaCefalu, gen));
        assert_eq!(g.phase(), Some(want), "{}", g.shown());
    };
    // `s` seconds on, the car where it stands.
    let wait = |g: &mut Road, s: f64| {
        g.t += s;
        g.sim.ticks = (g.t / crate::sim::DT).round() as u64;
        step(&mut g.runs, &mut g.sim, false);
    };
    let mut g = Road::idle(&r);
    assert_eq!(scene_held(&g.runs), None, "no start pressed");
    course_run::arm_here(&mut g.runs, &mut g.sim);
    held(&mut g, Phase::Armed);
    g.run_to(&c, 3_000.0, 30.0);
    held(&mut g, Phase::Running);
    g.finish_by(&c, 0, c.station(3_000.0), 45.0);
    assert!(g.shown().contains("FINISH"), "{}", g.shown());
    held(&mut g, Phase::Done);
    wait(&mut g, 15.0);
    assert_eq!(scene_held(&g.runs), None, "{}", g.shown());
    crate::input::choose_scene(&mut g.sim, &g.runs, SceneId::Lot).unwrap();
    assert!(g.sim.in_lot());
    // Under way, then back to the start: ended.
    let mut g = Road::armed(&r);
    g.run_to(&c, 3_000.0, 30.0);
    held(&mut g, Phase::Running);
    crate::input::back_to_start(&mut g.sim);
    wait(&mut g, 0.05);
    assert_eq!(scene_held(&g.runs), None, "{}", g.shown());
    crate::input::choose_scene(&mut g.sim, &g.runs, SceneId::Lot).unwrap();
    assert!(g.sim.in_lot());
}

/// The resets the coast run goes on across: only resets in place, no new car or scene,
/// each press counted.
#[test]
fn which_moves_are_resets_in_place() {
    assert_eq!(course_run::coast_reset(1, 1, false), 1);
    assert_eq!(course_run::coast_reset(3, 3, false), 3, "three presses");
    assert_eq!(course_run::coast_reset(0, 0, false), 0);
    assert_eq!(
        course_run::coast_reset(2, 1, false),
        0,
        "a teleport besides"
    );
    assert_eq!(course_run::coast_reset(1, 1, true), 0, "a new car");
}

/// The reset key pressed three times while paused (no physics step between): 10 s and a
/// pop-up for each press, 30 s in all, the run going on.
#[test]
fn each_reset_pressed_while_paused_costs_10_s() {
    use crate::course_run::HudEvent;
    use crate::courses::{Penalty, ROAD_RESET_S};
    let Some(r) = road() else { return };
    let c = resolved(&r);
    let mut g = Road::armed(&r);
    g.run_to(&c, 3_000.0, 30.0);
    g.runs.hud.clear();
    for _ in 0..3 {
        g.sim.reset_in_place(0);
    }
    g.t += 0.05;
    g.sim.ticks = (g.t / crate::sim::DT).round() as u64;
    step(&mut g.runs, &mut g.sim, false);
    let run = &g.runs.run.as_ref().unwrap().1;
    assert_eq!(run.phase, Phase::Running, "{}", g.shown());
    assert_eq!(run.road_resets, 3);
    assert_eq!(run.penalties(), 3.0 * ROAD_RESET_S);
    let pops = g
        .runs
        .hud
        .iter()
        .filter(|e| **e == HudEvent::Penalty(Penalty::RoadReset))
        .count();
    assert_eq!(pops, 3, "{:?}", g.runs.hud);
    assert!(g.shown().contains("resets 3"), "{}", g.shown());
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
            sim.cars[0].resets += 1;
            sim.cars[0].resets_in_place += 1;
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
        sim.cars[0]
            .car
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

/// The route hints: the side roads meeting the route between the start and where the
/// course's way in leaves it are found from the scene's roads, each with a row of cones
/// across it, none of them on the route's own formation; none across a street of either
/// way in (Via Giovanni Meli, straight on where the route bends, is the other way in: it
/// stays open), and no cone on those streets' formation.
#[test]
fn route_hints_close_the_side_roads() {
    let Some(r) = road() else { return };
    let (c, f) = found(&r);
    let t = &r.terrain;
    let cones: usize = f.mouths.iter().map(|m| m.cones.len()).sum();
    println!(
        "{} side roads meet the route, {} cones, {} ends beside the route",
        f.mouths.len(),
        cones,
        f.beside
    );
    for m in &f.mouths {
        println!(
            "  km {:6.2}  {:2} cones  {} ({})",
            m.m / 1000.0,
            m.cones.len(),
            m.name,
            m.road
        );
    }
    assert!(f.mouths.len() > 12, "{}", f.mouths.len());
    for m in &f.mouths {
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
        let all: Vec<[f64; 2]> = f.mouths.iter().flat_map(|m| m.cones.clone()).collect();
        for w in m.cones.windows(2) {
            let gap = (w[0][0] - w[1][0]).hypot(w[0][1] - w[1][1]);
            let mid = [0.5 * (w[0][0] + w[1][0]), 0.5 * (w[0][1] + w[1][1])];
            let closed = all
                .iter()
                .any(|o| (o[0] - mid[0]).hypot(o[1] - mid[1]) < challenge_fix::CONE_GAP);
            assert!(
                gap <= challenge_fix::CONE_GAP + 1e-6 || closed,
                "{} at km {:.2}: a gap of {gap:.1} m",
                m.name,
                m.m / 1000.0
            );
        }
    }
    for w in &c.ins {
        for m in &f.mouths {
            assert!(
                !w.roads.contains(&m.road),
                "{} closed: on the way in by {}",
                m.name,
                w.name
            );
        }
        for (road, a, b) in &w.legs {
            let (lo, hi) = (a.min(*b), a.max(*b));
            for p in f.mouths.iter().flat_map(|m| &m.cones) {
                let Some((s, d, _)) = t.nearest_on(*road, p[0], p[1]) else {
                    continue;
                };
                if s < lo || s > hi {
                    continue;
                }
                let smp = road_course::sample_on(t, *road, s);
                let k = (d > 0.0) as usize;
                assert!(
                    d.abs() > smp.hw[k],
                    "a cone at {p:?} on {} (the way in by {})",
                    r.scene.roads[*road].name,
                    w.name
                );
            }
        }
    }
    assert!(
        !f.mouths.iter().any(|m| m.name == "Via Giovanni Meli"),
        "Via Giovanni Meli open"
    );
}

/// The hint cones are out from the run's acceptance until its finish: out once the run is
/// armed, before the line, taken in at the finish, and taken in when a run ends on the way.
#[test]
fn hint_cones_only_while_the_clock_goes() {
    let Some(r) = road() else { return };
    let c = resolved(&r);
    let n = c.hints.len();
    let st = |m: f64| c.station(m);
    let mut g = Road::armed(&r);
    assert!(g.sim.hint_cones.is_empty());
    g.climb(&c, -c.lead.at_line, 50.0, 20.0);
    assert_eq!(g.sim.hint_cones.len(), n);
    g.climb(&c, 50.0, c.lead.len, 45.0);
    g.finish_by(&c, 0, c.lead.join, 45.0);
    assert_eq!(g.phase(), Some(Phase::Done));
    assert!(g.sim.hint_cones.is_empty(), "taken in at the finish");
    let mut g = Road::armed(&r);
    g.climb(&c, -c.lead.at_line, 50.0, 20.0);
    assert_eq!(g.sim.hint_cones.len(), n);
    g.sim.place(0, "milianni").unwrap();
    g.put(st(4_700.0), -1.8, c.dir);
    assert!(g.sim.hint_cones.is_empty(), "taken in when the run ends");
}

/// A hint cone is a real cone on the road too: the car, rolling at 40 km/h out of the
/// start box into one standing 12 m ahead at the ground's own height (the forecourt, some
/// 3 m above the sea), knocks it away, and it is not held by the lot's walls kilometres
/// off.
#[test]
fn a_hint_cone_on_the_road_is_hit() {
    if road().is_none() {
        return;
    }
    let mut sim = Sim::new();
    sim.set_scene(SceneId::TusaCefalu).unwrap();
    sim.place(0, "lampare").unwrap();
    for _ in 0..300 {
        sim.tick(&Default::default());
    }
    sim.cars[0].car.set_motion(
        m7_physics::nalgebra::Vector3::new(40.0 / 3.6, 0.0, 0.0),
        m7_physics::nalgebra::Vector3::zeros(),
    );
    // 12 m straight ahead of the car, in its lane.
    let pose = sim.cars[0].car.chassis_pose();
    let f = pose.rotation * m7_physics::nalgebra::Vector3::x();
    let p = [
        pose.translation.x + 12.0 * f.x,
        pose.translation.z + 12.0 * f.z,
    ];
    sim.put_out_hint_cones(&[p]);
    let y0 = sim.hint_cones[0].x.y;
    let ground = sim
        .road
        .as_ref()
        .unwrap()
        .terrain
        .height_at_bare(p[0], p[1]);
    assert!(
        ground > 2.0 && (y0 - ground).abs() < 0.5,
        "a cone on the scene's ground ({ground:.2}), above the lot's: {y0}"
    );
    let mut closest = f64::MAX;
    for _ in 0..4000 {
        sim.tick(&Default::default());
        let q = sim.cars[0].car.chassis_pose().translation;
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

/// Going round a split on the coast road costs no penalty seconds (only a reset has
/// them; a split missed makes the run no record, `coast_verdict`): the clock goes on
/// without a 10 s jump when the next split's line is crossed first, and after the
/// finish the readout's clock is the FINISH line's time.
#[test]
fn going_round_a_split_adds_no_seconds_to_the_coast_clock() {
    let Some(r) = road() else { return };
    let c = resolved(&r);
    let dir = c.dir;
    let st = |m: f64| c.station(m);
    let (m1, m2) = (c.splits[0].m, c.splits[1].m);
    let mut g = Road::armed(&r);
    g.run_to(&c, m1 - 100.0, 40.0);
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
    g.finish_by(&c, 0, st(m2 + 50.0), 40.0);
    assert_eq!(g.phase(), Some(Phase::Done), "{}", g.shown());
    let shown = g.shown();
    let clock = crate::courses::clock_text(g.runs.run.as_ref().unwrap().1.clock());
    assert!(shown.lines().next().unwrap().contains(&clock), "{shown}");
    assert!(shown.contains(&format!("FINISH {clock}")), "{shown}");
    assert!(shown.contains("1 SPLIT MISSED"), "{shown}");
}

/// The coast run's file (`assets/challenges/coast.json`, written by
/// `challenge_fix::write_coast_file`) gives the course found by name in the scene: every
/// line, the start box and its turn, the car's home within a centimetre, every station
/// within a centimetre and every distance along the course within a metre and a half (the run
/// is measured along the file's own line, written within 5 cm of the centre line: its corners
/// cut, it is 1.0 m shorter over the 24.1 km); and it names the version found in code as
/// the same course, so times saved under it stay current.
#[test]
fn the_file_is_the_course_found_in_code() {
    use crate::test_yard::Check;
    let Some(r) = road() else { return };
    let (code, _) = found(&r);
    let file = resolved(&r);
    let (a, b) = (
        road_course::course(&file),
        road_course::course(&code),
    );
    const CM: f64 = 0.01;
    let near = |p: [f64; 2], q: [f64; 2], what: &str| {
        let d = (p[0] - q[0]).hypot(p[1] - q[1]);
        assert!(d <= CM, "{what}: {d:.4} m apart");
    };
    let ends = |c: &Check| match c {
        Check::Gate { a, b } => [*a, *b],
        other => panic!("a gate, not {other:?}"),
    };
    near(file.start_line[0], code.start_line[0], "start line");
    near(file.start_line[1], code.start_line[1], "start line");
    assert_eq!(a.stations, b.stations);
    assert_eq!(a.steps.len(), b.steps.len());
    for (f, s) in a.steps.iter().zip(&b.steps) {
        let what = &b.stations[s.station];
        let (lf, ls) = (ends(&f.check), ends(&s.check));
        near(lf[0], ls[0], what);
        near(lf[1], ls[1], what);
        assert_eq!(f.alt.is_some(), s.alt.is_some(), "{what}");
    }
    near(a.home.0, b.home.0, "home");
    assert!((a.home.1 - b.home.1).abs() < 1e-4, "home's yaw");
    assert!((a.box_yaw - b.box_yaw).abs() < 1e-4, "box's turn");
    for i in 0..4 {
        assert!((a.start_box[i] - b.start_box[i]).abs() <= CM, "start box");
    }
    for (f, k) in std::iter::once((&file.lead.legs, &code.lead.legs)).chain(
        file.ins
            .iter()
            .zip(&code.ins)
            .map(|(f, k)| (&f.legs, &k.legs)),
    ) {
        assert_eq!(f.len(), k.len());
        for (a, b) in f.iter().zip(k) {
            assert_eq!(a.0, b.0, "a street");
            assert!(
                (a.1 - b.1).abs() <= CM && (a.2 - b.2).abs() <= CM,
                "{a:?} against {b:?}"
            );
        }
    }
    assert_eq!(file.lead.dir, code.lead.dir);
    let mut worst = 0.0f64;
    for (p, q) in std::iter::once((&file.start, &code.start))
        .chain(file.splits.iter().zip(&code.splits))
        .chain([(&file.finish, &code.finish)])
    {
        assert_eq!(p.name, q.name);
        // (A line in code is drawn across the road's sample nearest its station, 1 m
        // apart: the file's station is where that line crosses the road.)
        assert!(
            (p.s - q.s).abs() <= 0.5 + CM,
            "{}: station {} against {}",
            p.name,
            p.s,
            q.s
        );
        worst = worst.max((p.m - q.m).abs());
    }
    println!("along the course: {worst:.3} m apart at most");
    assert!(worst <= 1.5, "{worst}");
    assert_eq!(file.finish_road, code.finish_road);
    assert_eq!(file.lead.roads, code.lead.roads);
    assert!((file.lead.join - code.lead.join).abs() <= CM);
    assert!((file.ins[0].leave - code.ins[0].leave).abs() <= 0.5);
    for k in 0..2 {
        near(file.posts[k][0], code.posts[k][0], "post");
        near(file.posts[k][1], code.posts[k][1], "post");
    }
    assert_eq!(file.hints.len(), code.hints.len());
    assert_eq!(
        file.version, code.version,
        "the file names the code's version"
    );
}

/// The file fits the scene it is read in (the check for a rebake, which needs no new file
/// while this holds): the course is placed (every way found, every line on its street);
/// every line reaches past its street's formation on both sides; the posts stand off the
/// asphalt, the board off every road, the cones off the route's formation.
#[test]
fn the_file_fits_this_scene() {
    let Some(r) = road() else { return };
    let (c, t) = (resolved(&r), &r.terrain);
    let spans = |road: usize, l: [[f64; 2]; 2], what: &str| {
        for p in l {
            let (s, d, _) = t.nearest_on(road, p[0], p[1]).expect("near its street");
            let smp = road_course::sample_on(t, road, s);
            let k = usize::from(d > 0.0);
            assert!(
                d.abs() > smp.hw[k] + smp.kerb[k] + smp.verge,
                "{what}: an end {:.2} m from the centre line, within the formation",
                d.abs()
            );
        }
    };
    spans(c.lead.roads[0], c.start_line, "start line");
    for (p, l) in c.splits.iter().zip(&c.split_lines) {
        spans(0, *l, &p.name);
    }
    spans(c.finish_road, c.finish_line, "finish line");
    for (k, road, s) in [
        (0, c.lead.roads[0], c.start.s),
        (1, c.finish_road, c.finish.s),
    ] {
        let smp = road_course::sample_on(t, road, s);
        for p in c.posts[k] {
            let d = (p[0] - smp.p[0]) * smp.n[0] + (p[1] - smp.p[1]) * smp.n[1];
            assert!(
                d.abs() > smp.hw[usize::from(d > 0.0)],
                "a post on the asphalt: {d:.2} m"
            );
        }
    }
    let b = c.board.expect("the START board");
    assert!(t.owner_road(b[0], b[1]).is_none(), "the board on a road");
    for h in &c.hints {
        let (s, d, _) = t.nearest_on(0, h[0], h[1]).expect("near the route");
        let smp = road_course::sample_on(t, 0, s);
        let k = usize::from(d > 0.0);
        assert!(
            d.abs() > smp.hw[k] + smp.kerb[k] + smp.verge,
            "a hint cone on the route"
        );
    }
}

/// A file that does not fit the scene is refused at its field: splits out of order, a
/// street's entry off its street, the finish moved off its street, a start box of another
/// size. (The file's own copy fits, `the_file_fits_this_scene`.)
#[test]
fn a_file_that_does_not_fit_is_refused_at_its_field() {
    let Some(r) = road() else { return };
    let (_, text) = crate::challenge_file::load(road_course::PLACE.key).unwrap();
    let base: serde_json::Value = serde_json::from_str(&text).unwrap();
    let edits: Vec<(&str, Box<dyn Fn(&mut serde_json::Value)>)> = vec![
        (
            "checkpoints[1].line",
            Box::new(|v| v["checkpoints"].as_array_mut().unwrap().swap(0, 1)),
        ),
        (
            "legs[0].streets[0].enter",
            Box::new(|v| {
                let e = &mut v["legs"][0]["streets"][0]["enter"];
                e[0] = (e[0].as_f64().unwrap() + 0.001).into();
            }),
        ),
        (
            "finish.line",
            Box::new(|v| {
                for p in v["finish"]["line"].as_array_mut().unwrap() {
                    p[0] = (p[0].as_f64().unwrap() + 0.01).into();
                }
            }),
        ),
        (
            "start.box.size_m",
            Box::new(|v| v["start"]["box"]["size_m"] = serde_json::json!([5.0, 6.0])),
        ),
    ];
    for (field, edit) in &edits {
        let mut v = base.clone();
        edit(&mut v);
        let e = road_course::on_scene(
            &r,
            "edited.json",
            &crate::challenge_file::pretty(&v),
        )
        .expect_err(field)
        .to_string();
        println!("{e}");
        assert!(
            e.starts_with("edited.json:") && e.contains(&format!(" {field}:")),
            "{e}"
        );
    }
}

/// On a divided road a line is held to the carriageway under its middle: one across that lies on it though
/// its other end is nearer to the second carriageway; one beside the road, or along it, does not.
#[test]
fn a_line_across_a_divided_road_is_held_to_one_carriageway() {
    let t = m7_scene::geo::Tangent::new(38.0, 14.2);
    let (area, _, _) = crate::world_bricks::tests::made_up_area(t, [0.0, 0.0], 600.0, false, ([0.0, 0.0], [1.0, 0.0], 200.0));
    let mut s = m7_scene::Scene::clone(&area.scene);
    s.roads[0].samples.iter_mut().for_each(|q| (q.hw, q.kerb) = ([2.2; 2], [0.0; 2]));
    // (the second carriageway 7.6 m to the left)
    let mut other = s.roads[0].clone();
    other.samples.iter_mut().for_each(|q| q.p[1] -= 7.6);
    s.roads.push(other);
    let terrain = Arc::new(m7_scene::SceneTerrain::new(&s));
    let road = RoadScene { scene: s.into(), terrain, path: Default::default(), file: Default::default() };
    let roads = Arc::new(road);
    let on = |a: [f64; 2], b: [f64; 2]| road_course::lies_on(&road_course::street_of(&roads), None, &[a, b]).1;
    assert!(on([10.0, -14.5], [10.0, 14.5]));
    assert!(on([10.0, 14.5], [10.0, -14.5]));
    assert!(on([10.0, -22.1], [10.0, 6.9]));
    assert!(!on([10.0, 5.0], [10.0, 25.0]));
    assert!(!on([0.0, 2.0], [20.0, 2.0]));
}

/// A made-up road 200 m along x, 4.6 m wide and one way, and a second like it `apart` to its left: one way
/// against it or not, of another name if one is given.
fn two_roads(kind: m7_scene::format::RoadKind, against: bool, apart: f64, name: Option<&str>) -> Arc<RoadScene> {
    let t = m7_scene::geo::Tangent::new(38.0, 14.2);
    let (area, _, _) = crate::world_bricks::tests::made_up_area(t, [0.0, 0.0], 600.0, false, ([0.0, 0.0], [1.0, 0.0], 200.0));
    let mut s = m7_scene::Scene::clone(&area.scene);
    (s.roads[0].kind, s.roads[0].oneway) = (kind, true);
    s.roads[0].samples.iter_mut().for_each(|q| (q.hw, q.kerb) = ([2.3; 2], [0.0; 2]));
    s.roads[0].osm = vec![1];
    let mut other = s.roads[0].clone();
    other.osm = vec![2];
    other.name = name.map_or(other.name, String::from);
    other.samples.iter_mut().for_each(|q| q.p[1] -= apart);
    if against {
        let l = other.samples.iter().map(|q| q.s).fold(0.0, f64::max);
        other.samples.reverse();
        other.samples.iter_mut().for_each(|q| (q.s, q.n) = (l - q.s, [-q.n[0], -q.n[1]]));
    }
    s.roads.push(other);
    let terrain = Arc::new(m7_scene::SceneTerrain::new(&s));
    Arc::new(RoadScene { scene: s.into(), terrain, path: Default::default(), file: Default::default() })
}

/// A checkpoint of a divided road is painted across both its carriageways, about its line's middle; beside
/// another street it stays on its own.
#[test]
fn a_checkpoint_lies_across_both_carriageways() {
    use crate::course_view::{mark_mesh, Kind, Mark};
    use m7_scene::format::RoadKind;
    let painted = |kind: RoadKind| {
        let roads = two_roads(kind, true, 7.6, None);
        let m = Mark { line: [[10.0, 4.0], [10.0, -11.0]], way: Some(1), m: 0.0, kind: Kind::Split, posts: None };
        let (mesh, foot, _) = mark_mesh(&roads, &m).expect("a street under it");
        let pos = mesh.attribute(bevy::mesh::Mesh::ATTRIBUTE_POSITION).unwrap().as_float3().unwrap();
        // (how far across the road the paint lies, in metres of z)
        let mut z: Vec<i64> = pos.iter().map(|p| ((p[2] as f64 + foot[2]) * 10.0).round() as i64).collect();
        z.sort();
        (z[0], *z.last().unwrap(), z.windows(2).map(|w| w[1] - w[0]).max().unwrap(), foot[2])
    };
    let (from, to, gap, foot) = painted(RoadKind::Main);
    assert_eq!((from, to, gap), (-99, 23, 30), "from edge to edge, but for the strip between");
    assert!((foot + 3.5).abs() < 0.01, "{foot}");
    assert!(painted(RoadKind::Street).1 - painted(RoadKind::Street).0 == 46, "one street's width");
}

/// In a junction, on a side street's ground, the car is on the carriageway beside it and not on the one that ended
/// behind it, though that one's line carried on passes nearer: the fork of a divided road.
#[test]
fn a_carriageway_that_ended_behind_the_car_is_not_the_road_it_is_on() {
    use m7_scene::format::RoadKind;
    let mut s = m7_scene::Scene::clone(&two_roads(RoadKind::Main, true, 1.0, None).scene);
    s.roads[1].samples.retain(|q| q.p[0] < -17.0);
    // (a side street across both)
    let mut side = s.roads[0].clone();
    (side.kind, side.osm) = (RoadKind::Side, vec![3]);
    side.samples.iter_mut().for_each(|q| (q.p, q.n) = ([-q.p[1], q.p[0]], [-q.n[1], q.n[0]]));
    s.roads.insert(0, side);
    let terrain = Arc::new(m7_scene::SceneTerrain::new(&s));
    assert_eq!(terrain.owner_road(0.0, -0.9), Some(0), "the side street's ground");
    let roads = Arc::new(RoadScene { scene: s.into(), terrain, path: Default::default(), file: Default::default() });
    let on = |x: f64| road_course::street_beside(&roads, [x, -0.9], None).expect("a road").road().osm[0];
    assert_eq!(on(0.0), 1);
}

/// The course's line is on a street as long as it lies on its asphalt, 2.3 m to either side here, and not where the
/// street has ended, 46 m before it.
#[test]
fn a_street_bears_the_line_that_lies_on_its_asphalt() {
    use m7_scene::roads::{Roads, Which};
    let roads = two_roads(m7_scene::format::RoadKind::Street, true, 30.0, None);
    let on = roads.street_at(10.0, 0.0, 5.0, Which::Way(1)).expect("the street");
    let bears = |z: f64| road_course::bears(&on, [10.0, z]);
    assert!(bears(0.0) && bears(2.2) && bears(-2.2) && !bears(2.4) && !bears(-2.4));
    let end = roads.scene.roads[0].samples.iter().map(|q| q.p[0]).fold(f64::MIN, f64::max);
    let last = roads.street_at(end, 0.0, 5.0, Which::Way(1)).expect("the street's end");
    assert!(road_course::bears(&last, [end, 0.0]) && !road_course::bears(&last, [end + 46.0, 0.0]));
}

/// The course's line between the two carriageways of a divided main road is on it. It is not where the two are a
/// town's one-way streets with houses between them, run the same way, bear two names, or lie both on one side.
#[test]
fn a_line_between_two_carriageways_is_on_the_divided_road_alone() {
    use m7_scene::format::RoadKind;
    use m7_scene::roads::{Roads, Which};
    let holds = |kind: RoadKind, against: bool, apart: f64, name: Option<&str>, q: f64| {
        let roads = two_roads(kind, against, apart, name);
        let on = roads.street_at(10.0, 0.0, 30.0, Which::Any).expect("the road");
        road_course::other_carriageway(&roads, &on, [10.0, q]).is_some()
    };
    assert!(holds(RoadKind::Main, true, 7.6, None, -3.8));
    assert!(holds(RoadKind::Main, true, 7.6, None, -3.0));
    assert!(!holds(RoadKind::Street, true, 20.0, None, -10.0), "two streets of a town, houses between them");
    assert!(!holds(RoadKind::Main, false, 7.6, None, -3.8), "both one way alike");
    assert!(!holds(RoadKind::Main, true, 7.6, Some("another road"), -3.8), "two roads");
    assert!(!holds(RoadKind::Main, true, 7.6, None, 3.8), "beside the road");
}

/// The way numbers of the course's streets do not touch its version: a run saved before they changed (a file
/// of that day's form, its driver and times made up) is still the course's record. A slower run does not
/// replace it, each of its splits is compared, and it is not listed as another version's.
#[test]
fn the_course_keeps_the_version_its_times_are_saved_under() {
    use crate::road_records::{split_gap, Record, Records, Split};
    let Some(r) = road() else { return };
    let r = resolved(&r);
    assert_eq!(r.version, "a2c12348");
    let saved = Records::from_json(SAVED);
    let [run] = &saved.runs[..] else { panic!("{} runs", saved.runs.len()) };
    assert_eq!(saved.best(&run.class, &r.version), Some(run));
    assert!(saved.older(Some(&r.version)).is_empty());
    assert_eq!(saved.course(&r.version).map(|c| c.splits.len()), Some(r.splits.len()));
    assert_eq!(run.splits.len(), r.splits.len());
    for (was, p) in run.splits.iter().zip(&r.splits) {
        let now = Split { name: p.name.to_string(), m: p.m, t: was.t + 1.0 };
        assert_eq!(split_gap(run, &run.start, &now), Some(1.0), "{}", p.name);
    }
    let mut after = saved.clone();
    let slower = Record { version: r.version.clone(), time: run.time + 1.0, ..run.clone() };
    let noted = after.note_run(slower);
    assert!(!noted.kept && noted.class_best == Some(run.time));
    assert_eq!(after, saved);
}

/// A `road_records.json` as the game wrote it on 24 December 2026.
const SAVED: &str = r#"{
  "about": "7m: timed runs on the real roads.",
  "courses": [{
    "finish": "Cefalù", "first_seen": "2026-12-24", "length_m": 24129.4, "scene": "tusa-cefalu db4a0614",
    "splits": [
      {"m": 2134.6, "name": "Camping Lo Scoglio"}, {"m": 3589.5, "name": "Galleria Tonnara"},
      {"m": 5296.5, "name": "Milianni"}, {"m": 7829.5, "name": "Ponte Pollina"},
      {"m": 10596.5, "name": "Spiaggia Rais Gerbi"}, {"m": 13200.5, "name": "Passaggio a livello Santa Maria"},
      {"m": 15292.5, "name": "Bivio Castelbuono"}, {"m": 17520.5, "name": "Passaggio a livello Sant'Ambrogio"},
      {"m": 19618.5, "name": "Fiume Carbone"}, {"m": 21692.5, "name": "Contrada San Cosimo"}
    ],
    "start": "Lampare", "version": "a2c12348"
  }],
  "format": 1,
  "runs": [{
    "car": "saloon", "car_name": "saloon", "course": "tusa-cefalu", "date": "2026-12-24", "driver": "Ann",
    "fitted": "", "game": "0.3.0", "input_aid": false, "resets": 1, "road": "", "scene": "tusa-cefalu db4a0614",
    "splits": [
      {"m": 2134.6, "name": "Camping Lo Scoglio", "time_s": 120.0}, {"m": 3589.5, "name": "Galleria Tonnara", "time_s": 200.0},
      {"m": 5296.5, "name": "Milianni", "time_s": 290.0}, {"m": 7829.5, "name": "Ponte Pollina", "time_s": 400.0},
      {"m": 10596.5, "name": "Spiaggia Rais Gerbi", "time_s": 520.0}, {"m": 13200.5, "name": "Passaggio a livello Santa Maria", "time_s": 640.0},
      {"m": 15292.5, "name": "Bivio Castelbuono", "time_s": 740.0}, {"m": 17520.5, "name": "Passaggio a livello Sant'Ambrogio", "time_s": 850.0},
      {"m": 19618.5, "name": "Fiume Carbone", "time_s": 950.0}, {"m": 21692.5, "name": "Contrada San Cosimo", "time_s": 1050.0}
    ],
    "start": "Lampare", "time": "20:00.0", "time_s": 1200.0, "version": "a2c12348"
  }]
}"#;

/// The course is put on a scene's roads once and handed to every part (`for_scene`): the
/// run, the marks, the spawn and `--at` hold the same one.
#[test]
fn the_course_is_placed_once_per_scene() {
    let Some(r) = road() else { return };
    let a = road_course::for_scene(&r).expect("the coast run");
    let b = road_course::for_scene(&r).expect("the coast run");
    assert!(Arc::ptr_eq(&a, &b));
    assert_eq!(*a, road_course::from_file(&r).unwrap());
}

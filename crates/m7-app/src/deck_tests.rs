//! The lot's timed runs on its deck at sea (the world scene's platform, `lot_brick`), beside
//! the same on the lot scene: one scripted driver, in the lot's own metres, drives both
//! (on the deck through its placement), and the runs see the
//! same. The Test Yard's way round and a lap of the Scrub Loop, R's safe spots, and the
//! ghost recorded on the deck.

use crate::cars::CarKind;
use crate::circuit::Circuit;
use crate::controls::settings::Settings;
use crate::controls::shaping::RawInput;
use crate::course_run::{self, step, Frame, Runs};
use crate::courses::{Phase, Place};
use crate::lot_brick::{elsewhere, here, open, placement};
use crate::lot_brick::{Placement, DECK_CENTRE};
use crate::sim::{Sim, DT};
use crate::test_yard::TestYard;
use m7_physics::nalgebra::Point3;
use std::sync::Arc;

/// Where the driver is: the lot scene (none) or the deck (its placement).
pub(crate) type On = Option<Placement>;

/// The world of the made-up set with the lot placed at `at`, opened anew for each simulation (a
/// world keeps what it has put in one layout: two simulations do not share one).
fn world(at: Placement) -> Arc<crate::world_store::World> {
    let root = [here(), elsewhere()].into_iter().find(|r| placement(r) == at);
    Arc::new(open(root.unwrap_or_else(|| panic!("no set with the lot at {at:?}"))))
}

/// A simulation on the lot (`None`) or in the world with the lot's deck (its placement),
/// the car `kind` standing at the lot's point `p` facing `yaw`, settled.
pub(crate) fn sim_at(on: On, kind: CarKind, p: [f64; 2], yaw: f64) -> Sim {
    let mut sim = Sim::new();
    if let Some(at) = on {
        let w = world(at);
        sim.layout = w.layout();
        sim.terrain = w.terrain.clone();
        sim.scene = crate::scene::SceneId::World;
        sim.world = Some(w);
        sim.cars[0].car.set_terrain(sim.terrain.clone());
        sim.reset_cones();
    }
    sim.set_car(0, kind);
    sim.teleport(0, scene(on, p), yaw);
    let t0 = std::time::Instant::now();
    while sim.world_place.is_some() && t0.elapsed().as_secs_f64() < 5.0 {
        sim.advance(1.0 / 60.0, &RawInput::default());
    }
    assert!(sim.world_place.is_none(), "not put down in 5 s");
    for _ in 0..300 {
        sim.tick(&RawInput::default());
    }
    sim
}

fn scene(on: On, p: [f64; 2]) -> [f64; 2] {
    on.map_or(p, |a| a.to_frame(p))
}

/// The car's centre of mass in the lot's own metres.
fn own(sim: &Sim, on: On) -> [f64; 2] {
    let c = sim.cars[0].car.cg_position();
    match on {
        Some(a) => [c.x - a.offset[0], c.z - a.offset[1]],
        None => [c.x, c.z],
    }
}

/// A driver holding `v` m/s towards the lot's point `aim` (as `course_tests`' driver, the
/// target taken at the car's own height, so the deck's 90 m do not tilt it).
fn drive(sim: &Sim, on: On, aim: [f64; 2], v: f64, st: &mut (f64, f64)) -> RawInput {
    let pose = sim.cars[0].car.chassis_pose();
    let t = scene(on, aim);
    let l = pose.inverse_transform_point(&Point3::new(t[0], pose.translation.y, t[1]));
    let speed = sim.cars[0].car.telemetry().speed.max(0.0);
    let p = sim.cars[0].car.params();
    let r = [
        p.tyre_front.radius,
        p.tyre_front.radius,
        p.tyre_rear.radius,
        p.tyre_rear.radius,
    ];
    let w = sim.cars[0].car.telemetry().wheels;
    let rim = (0..4)
        .map(|k| w[k].spin_speed * r[k])
        .fold(f64::MIN, f64::max);
    st.0 = (st.0 + (v - speed) * 0.8 * DT).clamp(0.0, 1.0);
    st.1 = (st.1 + (1.25 * speed + 0.1 - rim) * DT).clamp(0.0, 1.0);
    let th = (st.0 + 0.4 * (v - speed)).clamp(0.0, 1.0).min(st.1);
    let full = Settings::fixture().keys.brake.full_press;
    let brake = if speed > v + 1.0 {
        (0.3 * (speed - v)).clamp(0.0, full)
    } else {
        0.0
    };
    RawInput {
        steer: (3.0 * l.z.atan2(l.x.max(0.1))).clamp(-1.0, 1.0),
        throttle: if brake > 0.0 { 0.0 } else { th },
        brake,
        direct_pedals: true,
        ..Default::default()
    }
}

fn halt() -> RawInput {
    RawInput {
        brake: Settings::fixture().keys.brake.full_press,
        direct_pedals: true,
        ..Default::default()
    }
}

/// What a run came to, for comparing: its phase, step, the counts of its checks, the
/// furthest station, the laps, which splits were passed, and the penalties' pop-ups in
/// order; its result and last lap's time apart (compared within a band).
#[derive(Debug, PartialEq)]
struct Seen {
    phase: Phase,
    step: usize,
    counts: [u32; 4],
    furthest: usize,
    lap: u32,
    splits: Vec<bool>,
    last_splits: Vec<bool>,
    penalties: Vec<crate::courses::Penalty>,
    cards: Vec<&'static str>,
}

fn seen(
    r: &Runs,
    penalties: Vec<crate::courses::Penalty>,
    cards: Vec<&'static str>,
) -> (Seen, Option<f64>) {
    let (_, run) = r.run.as_ref().expect("a run");
    let s = Seen {
        phase: run.phase,
        step: run.step,
        counts: [run.cones_hit, run.missed, run.over, run.resets],
        furthest: run.furthest,
        lap: run.lap,
        splits: run.splits.iter().map(Option::is_some).collect(),
        last_splits: run.last_splits.iter().map(Option::is_some).collect(),
        penalties,
        cards,
    };
    let time = run.result.map(|r| r.0).or(run.last_lap.map(|l| l.0));
    (s, time)
}

/// The HUD's events of this step, taken: penalties and the kinds of cards.
fn take_hud(r: &mut Runs, pen: &mut Vec<crate::courses::Penalty>, cards: &mut Vec<&'static str>) {
    for e in r.hud.drain(..) {
        match e {
            course_run::HudEvent::Penalty(p) => pen.push(p),
            course_run::HudEvent::Finish(_) | course_run::HudEvent::Try(_) => cards.push("finish"),
            course_run::HudEvent::Lap(_) => cards.push("lap"),
            course_run::HudEvent::Summary(_) => cards.push("summary"),
            course_run::HudEvent::Clear => {}
        }
    }
}

/// The Test Yard's way round (its guide, forward), driven at 5 m/s from its start box with
/// a stop at each of its stops: what the run comes to.
fn yard(on: On) -> (Seen, Option<f64>) {
    let y = TestYard::shared();
    let g = y.guide();
    let course = crate::courses::courses(0)
        .into_iter()
        .find(|c| c.place == Place::Yard)
        .unwrap();
    let (home, yaw) = course.home;
    let mut sim = sim_at(on, CarKind::Scheggia, home, yaw);
    let mut r = Runs::for_tests();
    course_run::arm_here(&mut r, &mut sim);
    assert_eq!(
        r.run.as_ref().map(|x| r.courses[x.0].place),
        Some(Place::Yard),
        "{on:?}: in the yard"
    );
    let (mut pen, mut cards) = (Vec::new(), Vec::new());
    let mut st = (0.0, 1.0);
    let (mut k, mut stop) = (0, 0);
    let mut held = 0usize;
    for tick in 0.. {
        assert!(
            (tick as f64) * DT < 400.0,
            "{on:?}: stuck at {:?}",
            own(&sim, on)
        );
        let p = own(&sim, on);
        while k + 1 < g.fwd.len() && (g.fwd[k][0] - p[0]).hypot(g.fwd[k][1] - p[1]) < 6.0 {
            k += 1;
        }
        let at_stop = g.stops.get(stop).is_some_and(|(s, d)| {
            let ahead = (s[0] - p[0]) * d[0] + (s[1] - p[1]) * d[1];
            ahead < 0.3 && (s[0] - p[0]).hypot(s[1] - p[1]) < 3.0
        });
        let raw = if at_stop || held > 0 {
            held += 1;
            if held > (3.0 / DT) as usize {
                held = 0;
                stop += 1;
            }
            halt()
        } else if k + 1 == g.fwd.len() && (g.fwd[k][0] - p[0]).hypot(g.fwd[k][1] - p[1]) < 3.0 {
            break;
        } else {
            drive(&sim, on, g.fwd[k], 5.0, &mut st)
        };
        sim.tick(&raw);
        assert!(sim.cars[0].fault.is_none(), "{:?}", sim.cars[0].fault);
        step(&mut r, &mut sim, false);
        take_hud(&mut r, &mut pen, &mut cards);
    }
    for _ in 0..(2.0 / DT) as usize {
        sim.tick(&halt());
        step(&mut r, &mut sim, false);
        take_hud(&mut r, &mut pen, &mut cards);
    }
    seen(&r, pen, cards)
}

/// The runs see the same on the deck as on the lot. The clock is compared within a
/// microsecond: the deck's physics runs 50 km from the frame's origin, where a metre's last
/// bits are coarser than at the lot's, so the crossing times differ in their last bits
/// (measured on 24 December 2026: 7e-11 s over a 174 s lap; printed).
fn same(what: &str, lot: &(Seen, Option<f64>), deck: &(Seen, Option<f64>)) {
    println!(
        "{what}: lot {:?} {:?}\n{what}: deck {:?} {:?}",
        lot.0, lot.1, deck.0, deck.1
    );
    assert_eq!(lot.0, deck.0, "{what}: the checks met and missed");
    match (lot.1, deck.1) {
        (Some(a), Some(b)) => {
            println!(
                "{what}: clock {a:.3} s on the lot, {b:.3} s on the deck ({:+.3})",
                b - a
            );
            assert!((a - b).abs() < 1e-6, "{what}: {a} against {b}");
        }
        (a, b) => assert_eq!(a.is_some(), b.is_some(), "{what}: a time on one only"),
    }
}

/// The yard's driver does not reverse into the parking gap, so its run goes on to the
/// last checks without a finish: how far it gets is part of what is compared (measured on
/// 24 December 2026: step 14 of the yard's, running, no time).
fn yard_on(at: Placement) {
    let lot = yard(None);
    assert_eq!(lot.0.phase, Phase::Running, "the lot's run going on");
    assert!(
        lot.0.step >= 14,
        "the lot's run reached step {}",
        lot.0.step
    );
    assert_eq!(lot.1, None);
    same("yard", &lot, &yard(Some(at)));
}

#[test]
fn deck_the_yard_runs_as_on_the_lot() {
    yard_on(placement(here()));
}

/// The same with the lot at another point, on four bricks of another cell.
#[test]
fn deck_elsewhere_the_yard_runs_as_on_the_lot() {
    yard_on(placement(elsewhere()));
}

/// A lap with what was made of it on the way: what the run comes to, and its ghost.
struct Lap {
    seen: (Seen, Option<f64>),
    ghosts: crate::ghost::Ghosts,
    runs: Runs,
    sim: Sim,
}

impl Lap {
    fn ghost(&self) -> &crate::ghost::Ghost {
        self.ghosts.best().expect("a ghost")
    }

    /// Through the run's own timing it is its car's ghost, with the lap's result and splits,
    /// and the next lap is being recorded.
    fn is_kept(&self, on: On) {
        let (r, ghost) = (&self.runs, self.ghost());
        let best = r.bests.get(Place::Circuit, "camoscio").total.expect("a best lap");
        assert_eq!(ghost.total(), best, "{on:?}");
        let entry = &ghost.entry;
        assert_eq!(entry["challenge"], "circuit", "{on:?}");
        assert_eq!(entry["version"], r.ghost_key(&self.sim).unwrap().course, "{on:?}");
        assert_eq!(entry["class"]["car"], "camoscio", "{on:?}");
        // (The aid was on for a moment of the lap only: it is a lap with the aid.)
        assert_eq!(entry["class"]["aid"], true, "{on:?}");
        let splits = entry["splits_s"].as_array().unwrap();
        let steps = r.courses.iter().find(|c| c.place == Place::Circuit).unwrap().steps.len();
        assert_eq!(splits.len(), steps - 1, "{on:?}: the finish is the total");
        assert!(splits.iter().all(|s| s.as_f64().is_some_and(|s| s < best)), "{on:?}: {splits:?} {best}");
        let o = [0.0; 2];
        assert!(ghost.view(best - 0.05, o).is_some() && ghost.view(best + 0.05, o).is_none(), "{on:?}");
        assert!(self.ghosts.recording(), "{on:?}: the next lap");
    }
}

/// A lap of the Scrub Loop in the 4x4 from its start line and on 6 m past the line, at 9 m/s
/// towards the line 8 m ahead, the run's ghost looked at 60 times a second, as in the game.
fn lap(on: On) -> Lap {
    let c = Circuit::shared();
    let way = &c.geo.ways[0];
    let (p, yaw) = crate::challenges::lot_start("circuit").unwrap();
    let mut sim = sim_at(on, CarKind::Camoscio, p, yaw);
    sim.cars[0].toggle_transfer();
    let mut r = Runs::for_tests();
    course_run::arm_here(&mut r, &mut sim);
    let mut g = crate::ghost::Ghosts::default();
    let (mut pen, mut cards) = (Vec::new(), Vec::new());
    let mut s = way.along(own(&sim, on)) - way.len;
    let mut st = (0.0, 1.0);
    for tick in 0.. {
        let near = way.along(own(&sim, on));
        s += (near - s + 0.5 * way.len).rem_euclid(way.len) - 0.5 * way.len;
        if s > way.len + 6.0 {
            break;
        }
        assert!((tick as f64) * DT < 300.0, "{on:?}: stuck at {s:.0} m");
        sim.aids.traction = (40.0..42.0).contains(&s);
        let raw = drive(
            &sim,
            on,
            way.at((s + 8.0).rem_euclid(way.len)).p,
            9.0,
            &mut st,
        );
        sim.tick(&raw);
        step(&mut r, &mut sim, false);
        take_hud(&mut r, &mut pen, &mut cards);
        if tick % 16 == 0 {
            crate::ghost::step(&mut g, &mut r, &sim);
        }
    }
    Lap {
        seen: seen(&r, pen, cards),
        ghosts: g,
        runs: r,
        sim,
    }
}

/// A lap of the loop on the lot, on its deck, and with the lot at another point: the run sees
/// the same on all three, each lap is its car's ghost, and the deck's ghost is kept in the
/// lot's own metres: it lies where the lot's lap's ghost lies, and drawn on the deck
/// (`Ghost::view_placed`) it is there, placed. One lap on the lot serves both decks; the
/// second deck's lap alone sees a placement fixed to the lot's usual place. Three laps one after
/// the other are about a minute's work: fewer would miss one of these. With `M7_KEEP_GHOST` set
/// the lot's ghost is saved in the tests' scratch folder and the path printed, for pictures.
#[test]
fn a_loop_lap_is_a_ghost_on_the_lot_and_on_its_deck() {
    let lot = lap(None);
    lot.is_kept(None);
    for at in [placement(here()), placement(elsewhere())] {
        let deck = lap(Some(at));
        deck.is_kept(Some(at));
        as_on_the_lot(&lot, &deck, at);
    }
    // (Last: a ghost on disk would be the next lap's to beat.)
    if std::env::var_os("M7_KEEP_GHOST").is_some() {
        lot.ghosts.save();
    }
}

fn as_on_the_lot(lot: &Lap, deck: &Lap, at: Placement) {
    same(&format!("loop lap, {at:?}"), &lot.seen, &deck.seen);
    let key = |l: &Lap| l.runs.ghost_key(&l.sim).unwrap();
    assert_eq!(key(deck), key(lot), "{at:?}: the deck's ghost is the lot's record");
    let (g_lot, g_deck) = (lot.ghost(), deck.ghost());
    let o = [0.0; 2];
    let end = g_deck.total().min(g_lot.total());
    let mut far: f64 = 0.0;
    for k in 1..20 {
        let t = end * k as f64 / 20.0;
        let (a, b) = (
            g_lot.view(t, o).unwrap().world,
            g_deck.view(t, o).unwrap().world,
        );
        far = far.max((0..3).map(|i| (a[i] - b[i]).powi(2)).sum::<f64>().sqrt());
        // (drawn about a render origin near the car, as the game keeps it: `origin`)
        let m = at.to_frame(DECK_CENTRE);
        let ro = m.map(|v| (v / crate::origin::SNAP).round() * crate::origin::SNAP);
        let placed = g_deck.view_placed(t, ro, Some(at)).unwrap();
        let want = [b[0] + at.offset[0], b[1] + at.lift, b[2] + at.offset[1]];
        for i in 0..3 {
            assert!(
                (placed.world[i] - want[i]).abs() < 1e-6,
                "{at:?} {t}: {:?} {want:?}",
                placed.world
            );
        }
        let render = placed.chassis.p;
        assert!(
            (render.x as f64 + ro[0] - want[0]).abs() < 1e-3
                && (render.y as f64 - want[1]).abs() < 1e-3
                && (render.z as f64 + ro[1] - want[2]).abs() < 1e-3,
            "{at:?} {t}: drawn at {render:?} about {ro:?}, {want:?}"
        );
    }
    println!("{at:?}, the ghosts of the lot's lap and the deck's: {far:.4} m apart at most");
    assert!(far < 0.05, "{at:?}: {far} m");
}

/// R on a place of the deck puts the car where it puts it on the lot, placed: off the
/// loop's way at points round the lap, and beside the yard's way.
#[test]
fn deck_r_lands_on_the_lots_spots() {
    r_on(placement(here()));
}

/// The same with the lot at another point.
#[test]
fn deck_elsewhere_r_lands_on_the_lots_spots() {
    r_on(placement(elsewhere()));
}

fn r_on(at: Placement) {
    let c = Circuit::shared();
    let way = &c.geo.ways[0];
    let y = TestYard::shared().guide();
    let mut points: Vec<([f64; 2], f64)> = (0..6)
        .map(|k| {
            let a = way.at(way.len * (k as f64 + 0.3) / 6.0);
            let p = a.p;
            // (5 m to the side of the way, facing along it)
            let d = way.at(way.len * (k as f64 + 0.3) / 6.0 + 1.0).p;
            let t = [d[0] - p[0], d[1] - p[1]];
            let l = t[0].hypot(t[1]);
            (
                [p[0] - 5.0 * t[1] / l, p[1] + 5.0 * t[0] / l],
                (-t[1]).atan2(t[0]),
            )
        })
        .collect();
    points.extend((1..4).map(|k| (y.fwd[y.fwd.len() * k / 4], 0.0)));
    for (q, yaw) in points {
        let mut ends = Vec::new();
        for on in [None, Some(at)] {
            let mut sim = sim_at(on, CarKind::Scheggia, q, yaw);
            let mut r = Runs::for_tests();
            step(&mut r, &mut sim, false);
            assert!(
                sim.lot_point(
                    sim.cars[0].car.cg_position().x,
                    sim.cars[0].car.cg_position().z
                )
                .is_some_and(course_run::in_a_place),
                "{q:?} on a place ({on:?})"
            );
            course_run::step_with(
                &mut r,
                &mut sim,
                false,
                Frame {
                    reset: true,
                    ..Frame::default()
                },
            );
            let t0 = std::time::Instant::now();
            while sim.world_place.is_some() && t0.elapsed().as_secs_f64() < 5.0 {
                sim.advance(1.0 / 60.0, &RawInput::default());
            }
            let p = sim.cars[0].car.chassis_pose().translation;
            let off = on.map_or([0.0; 3], |a| [a.offset[0], a.lift, a.offset[1]]);
            ends.push([p.x - off[0], p.y - off[1], p.z - off[2]]);
        }
        let d = (0..3)
            .map(|i| (ends[0][i] - ends[1][i]).powi(2))
            .sum::<f64>()
            .sqrt();
        println!(
            "R from {q:?}: to {:?} on the lot, {d:.6} m off on the deck",
            ends[0]
        );
        assert!(
            d < 1e-3,
            "R from {q:?}: {:?} against {:?}",
            ends[0],
            ends[1]
        );
    }
}

/// On the deck the courses are the lot's, their cones where the lot's props start, the
/// list's lot entries placed and the ground the lot's; the road setup's hint is not
/// raised there (the lot has none), and is off the deck; off it the ground is not the lot's,
/// and the drawer's Go to the yard puts the car in its box on the deck, the run ready.
#[test]
fn deck_courses_cones_and_ground() {
    courses_on(placement(here()));
}

/// The same with the lot at another point.
#[test]
fn deck_elsewhere_courses_cones_and_ground() {
    courses_on(placement(elsewhere()));
}

fn courses_on(at: Placement) {
    let on_the_lot = |sim: &crate::sim::Sim| {
        let c = sim.cars[0].car.chassis_pose().translation;
        sim.lot_point(c.x, c.z).is_some()
    };
    let mut sim = sim_at(
        Some(at),
        CarKind::Scheggia,
        crate::layout::Layout::parking_lot().spawn.0,
        0.0,
    );
    let mut r = Runs::for_tests();
    step(&mut r, &mut sim, false);
    let lp = sim.layout.lot_props.expect("the lot's props");
    assert_eq!(r.courses.len(), crate::courses::courses(0).len());
    let lot = crate::courses::courses(crate::layout::Layout::parking_lot().lot_cones);
    for (a, b) in r.courses.iter().zip(&lot) {
        assert_eq!(a.cone_offset - lp.first, b.cone_offset, "{:?}", a.place);
        for (k, spot) in a.cones.iter().enumerate() {
            let c = sim.layout.cones[a.cone_offset + k];
            let want = at.to_frame(*spot);
            assert!((c[0] - want[0]).abs() < 1e-9 && (c[1] - want[1]).abs() < 1e-9);
        }
    }
    assert!(on_the_lot(&sim));
    assert!(
        crate::setups::road_setup_hint(&sim).is_none(),
        "no road hint on the deck"
    );
    let sea = at.to_frame([crate::lot_brick::deck()[1] + 30.0, 40.0]);
    sim.teleport(0, sea, 0.0);
    let t0 = std::time::Instant::now();
    while sim.world_place.is_some() && t0.elapsed().as_secs_f64() < 5.0 {
        sim.advance(1.0 / 60.0, &RawInput::default());
    }
    assert!(
        crate::setups::road_setup_hint(&sim).is_some(),
        "the hint off the deck"
    );
    assert!(!on_the_lot(&sim), "off the deck: not the lot");
    // The drawer's Go to the yard, from the sea: to its box on the deck, the run ready.
    let list = crate::challenge_list::games();
    let e = list.iter().find(|e| e.id == "yard").unwrap();
    course_run::go(&mut r, &mut sim, e).unwrap();
    assert_eq!(
        sim.scene,
        crate::scene::SceneId::World,
        "no switch to the lot scene"
    );
    for _ in 0..(1.0 / DT) as usize {
        sim.tick(&halt());
        step(&mut r, &mut sim, false);
    }
    let course = r.courses.iter().find(|c| c.place == Place::Yard).unwrap();
    let p = own(&sim, Some(at));
    assert!(course.in_start_box(p), "in the yard's box: {p:?}");
    let run = r.run.as_ref().expect("a run");
    assert_eq!(r.courses[run.0].place, Place::Yard);
    assert_eq!(run.1.phase, Phase::Ready, "waiting for the start key");
}

/// Go in a world for the coast run's entry where no region holds the coast road (these
/// bricks are the deck's alone): refused in plain words, no other scene is opened and the car
/// stays where it was; the yard on the deck is offered, from the same spot. (With the coast
/// road in the bricks Go reaches the box: `road_bricks_tests`.)
#[test]
fn deck_go_to_the_coast_is_refused_in_a_world_without_it() {
    let at = placement(here());
    let mut sim = sim_at(
        Some(at),
        CarKind::Scheggia,
        crate::layout::Layout::parking_lot().spawn.0,
        0.0,
    );
    let mut r = Runs::for_tests();
    step(&mut r, &mut sim, false);
    let list = crate::challenge_list::games();
    let entry = |id: &str| list.iter().find(|e| e.id == id).unwrap();
    let (coast, yard) = (entry("coast"), entry("yard"));
    let want = course_run::no_run_text(coast);
    assert_eq!(want, format!("{}: no run on this ground yet", coast.name));
    let (scene, gen, before) = (sim.scene, sim.scene_gen, own(&sim, Some(at)));
    assert_eq!(course_run::go_refused(&r, &sim, coast), Some(want.clone()));
    assert_eq!(course_run::go(&mut r, &mut sim, coast), Err(want));
    assert_eq!(
        (sim.scene, sim.scene_gen),
        (scene, gen),
        "no other scene opened from the world"
    );
    assert_eq!(own(&sim, Some(at)), before, "the car not moved");
    assert_eq!(course_run::go_refused(&r, &sim, yard), None);
}

/// Over the platform's edge at 60 m/s, on each side: the car falls to the sea and stays there, the game
/// goes on, and it can be put back up.
#[test]
fn deck_a_car_over_the_edge_falls_to_the_sea_and_comes_back() {
    let on = Some(placement(here()));
    let [c, [w, d]] = [DECK_CENTRE, crate::lot_brick::DECK_SIZE];
    for (aim, yaw) in [([1.0, 0.0], 0.0f64), ([-1.0, 0.0], std::f64::consts::PI), ([0.0, -1.0], std::f64::consts::FRAC_PI_2), ([0.0, 1.0], -std::f64::consts::FRAC_PI_2)] {
        let home = [c[0] + aim[0] * (0.5 * w - 12.0), c[1] + aim[1] * (0.5 * d - 12.0)];
        let mut sim = sim_at(on, CarKind::Scheggia, home, yaw);
        let top = sim.cars[0].car.cg_position().y;
        sim.cars[0].car.set_motion(m7_physics::nalgebra::Vector3::new(60.0, 0.0, 0.0), m7_physics::nalgebra::Vector3::zeros());
        for _ in 0..60 * 15 {
            sim.advance(1.0 / 60.0, &RawInput::default());
        }
        let q = sim.cars[0].car.cg_position();
        println!("{aim:?}: from {top:.1} m to {:.1} m, {:.0} m off; held {}, fault {:?}, note {:?}", q.y, (own(&sim, on)[0] - home[0]).hypot(own(&sim, on)[1] - home[1]), sim.world_hold, sim.cars[0].car.fault(), sim.world_note);
        assert!(q.y.is_finite() && q.y > -10.0 && q.y < 5.0 && !sim.world_hold, "{aim:?}: {q:?}");
        // (nor is a car put there: it is told why)
        let why = sim.world.as_ref().unwrap().no_ground([q.x, q.z]);
        assert!(why.as_ref().is_some_and(|w| w.contains("out at sea")), "{why:?}");
        sim.teleport(0, scene(on, home), yaw);
        for _ in 0..60 {
            sim.advance(1.0 / 60.0, &RawInput::default());
        }
        let p = own(&sim, on);
        assert!((p[0] - home[0]).hypot(p[1] - home[1]) < 1.0 && (sim.cars[0].car.cg_position().y - top).abs() < 0.2, "{aim:?}: back at {p:?}");
    }
}

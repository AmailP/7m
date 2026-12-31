//! The Scrub Loop driven by the physics: every car round the lap at a careful pace, the
//! timed run watching; the bowl's berm, the Trial. The drivers here are shared with
//! `course_tests` (R on the lap, the cuts, the windrows).

use crate::cars::CarKind;
use crate::circuit::{Circuit, FORD_D};
use crate::controls::settings::Settings;
use crate::controls::shaping::RawInput;
use crate::course_run::{step, Runs};
use crate::courses::Phase;
use crate::sim::{Sim, DT};
use m7_physics::nalgebra::Point3;
use std::sync::LazyLock;

pub(crate) fn sim_for(kind: CarKind, lever: bool) -> Sim {
    let mut sim = Sim::new();
    sim.set_car(0, kind);
    if lever {
        sim.cars[0].toggle_transfer();
    }
    sim
}

pub(crate) fn settle(sim: &mut Sim) {
    for _ in 0..300 {
        sim.tick(&RawInput::default());
    }
}

/// Steering towards a world point (as the training tests' driver).
pub(crate) fn steer_to(sim: &Sim, target: [f64; 2]) -> f64 {
    let l = sim.cars[0]
        .car
        .chassis_pose()
        .inverse_transform_point(&Point3::new(target[0], 0.0, target[1]));
    (3.0 * l.z.atan2(l.x.max(0.1))).clamp(-1.0, 1.0)
}

/// A driver holding `target` m/s towards `aim`, feathering against wheelspin: the more
/// throttle the nearer the fastest rim is to 10 % plus 0.5 m/s ahead of the car, none
/// past it (at the training tests' driver's 25 % the minibus's inner rear wheel spun her
/// tail wide round the carousel), braking when too fast. State: (integral, feather).
pub(crate) fn drive(sim: &Sim, aim: [f64; 2], target: f64, st: &mut (f64, f64)) -> RawInput {
    let v = sim.cars[0].car.telemetry().speed.max(0.0);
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
    st.0 = (st.0 + (target - v) * 0.8 * DT).clamp(0.0, 1.0);
    st.1 = (0.15 + 0.5 * (1.10 * v + 0.5 - rim)).clamp(0.0, 1.0);
    let th = (st.0 + 0.4 * (target - v)).clamp(0.0, 1.0).min(st.1);
    let brake = if v > target + 1.0 {
        (0.3 * (v - target)).clamp(0.0, Settings::fixture().keys.brake.full_press)
    } else {
        0.0
    };
    RawInput {
        steer: steer_to(sim, aim),
        throttle: if brake > 0.0 { 0.0 } else { th },
        brake,
        direct_pedals: true,
        ..Default::default()
    }
}

pub(crate) fn pos(sim: &Sim) -> [f64; 2] {
    let c = sim.cars[0].car.cg_position();
    [c.x, c.z]
}

/// How hard the lap driver goes [m/s, m/s²]: most it asks anywhere, across a bend at most
/// √(`lat` R), slowing for what comes at `decel`; through the ford, over the whoops,
/// along the ruts, round the bowl's sand.
#[derive(Clone, Copy, Debug)]
pub struct Pace {
    pub top: f64,
    pub lat: f64,
    pub decel: f64,
    pub ford: f64,
    pub whoops: f64,
    pub ruts: f64,
    pub sand: f64,
}

/// The careful driver (a choice: 43 km/h at most, a third of a g across).
pub const CAREFUL: Pace = Pace {
    top: 12.0,
    lat: 3.0,
    decel: 1.5,
    ford: 5.0,
    whoops: 6.0,
    ruts: 5.0,
    sand: 7.0,
};

/// The lap's centre line every metre from the start line, twice round less a bit (the
/// driver starts before the line and ends past it), with the speed asked at each point.
pub(crate) fn lap_plan(c: &Circuit, pace: &Pace) -> Vec<([f64; 2], f64)> {
    lap_speeds(c, pace).1
}

/// The speed asked at every metre of the lap (from the line), and the plan.
pub(crate) fn lap_speeds(c: &Circuit, pace: &Pace) -> (Vec<f64>, Vec<([f64; 2], f64)>) {
    let lap = &c.geo.ways[0];
    let n = lap.len.round() as usize;
    let len = Some(lap.len);
    let mut v: Vec<f64> = (0..n)
        .map(|i| {
            let s = i as f64 * lap.len / n as f64;
            let p = lap.at(s);
            let mut v = pace.top.min((pace.lat / p.k.abs().max(1e-6)).sqrt());
            if c.geo.ford.amount(s, len) > 0.0 {
                v = v.min(pace.ford);
            }
            if c.geo.whoops.amount(s, len) > 0.0 {
                v = v.min(pace.whoops);
            }
            if c.geo.ruts.amount(s, len) > 0.0 {
                v = v.min(pace.ruts);
            }
            if c.geo.sand.amount(s, len) > 0.0 {
                v = v.min(pace.sand);
            }
            v
        })
        .collect();
    // Slowing in time for what comes (twice round, so the line's own bend counts).
    for _ in 0..2 {
        for i in (0..n).rev() {
            let next = v[(i + 1) % n];
            v[i] = v[i].min((next * next + 2.0 * pace.decel).sqrt());
        }
    }
    // From 15 m before the line to 20 m past it the next time round.
    let plan = (-15..n as i64 + 20)
        .map(|i| {
            let k = i.rem_euclid(n as i64) as usize;
            (lap.at(i as f64 * lap.len / n as f64).p, v[k])
        })
        .collect();
    (v, plan)
}

/// One lap's outcome.
#[derive(Debug, Default, Clone)]
pub struct Lap {
    /// Lap time and penalties [s], stations missed whole; None: not finished.
    pub done: Option<(f64, f64, u32)>,
    /// Where it stopped, if it did.
    pub stuck: Option<[f64; 2]>,
    pub why: String,
    /// Most force on the floor [N] and for how long it touched [s]; furthest off the way
    /// [m]; time with the car's middle on a windrow or the land [s]; longest with all four
    /// wheels off the ground [s]; slowest over the ground once under way [m/s].
    pub floor: f64,
    pub floor_s: f64,
    pub off_line: f64,
    pub off_s: f64,
    pub all_air: f64,
    pub slowest: f64,
    /// Where along the lap [m]: furthest off the line, hardest on the floor, slowest.
    pub at: [usize; 3],
    /// When it passed each of the plan's marked points [s].
    pub marks: Vec<Option<f64>>,
    /// When it came to the plan's point it was to stop at (`drive_on`) [s].
    pub reached: Option<f64>,
}

/// A car from the lap's start point over the line and once round on `plan`, the timed run
/// watching. Stuck: no progress
/// along the way for 20 s.
pub fn drive_lap(sim: Sim, plan: &[([f64; 2], f64)]) -> Lap {
    drive_plan(sim, plan, &[])
}

/// As `drive_lap`, with the times [s] the car passed the plan's points `marks` at.
pub fn drive_plan(mut sim: Sim, plan: &[([f64; 2], f64)], marks: &[usize]) -> Lap {
    let (p0, yaw0) = crate::challenges::lot_start("circuit").unwrap();
    sim.teleport(0, p0, yaw0);
    settle(&mut sim);
    drive_on(&mut sim, &mut Runs::for_tests(), plan, 0, None, marks)
}

/// The driver of `drive_plan` on `plan` from its point `from` (the car near it, the
/// timed run `r` as it is; from the plan's start, standing in the start box, the run there
/// is armed first, as a start answered: `course_run::arm_here`), until the lap ends, the
/// car is stuck, or it comes to the plan's point `until` (`Lap::reached`).
pub fn drive_on(
    sim: &mut Sim,
    r: &mut Runs,
    plan: &[([f64; 2], f64)],
    from: usize,
    until: Option<usize>,
    marks: &[usize],
) -> Lap {
    let c = Circuit::shared();
    let f = c.area.field.as_ref().unwrap();
    if from == 0 {
        crate::course_run::arm_here(r, sim);
    }
    let limiter = sim.cars[0].car.params().engine.limiter_rpm;
    let mut st = (0.0, 1.0);
    let (mut i, mut best, mut since) = (from, from, 0.0);
    let mut last_shift = 0u64;
    let dog = sim.cars[0].kind == CarKind::Piera;
    let mut lap = Lap {
        slowest: f64::MAX,
        marks: vec![None; marks.len()],
        ..Lap::default()
    };
    let mut aloft = 0.0;
    let mut pen = 0.0;
    let d = |p: [f64; 2], q: [f64; 2]| (p[0] - q[0]).hypot(p[1] - q[1]);
    let trace = std::env::var("M7_LAP_TRACE").ok().and_then(|v| {
        let (a, b) = v.split_once(',')?;
        Some((a.parse::<usize>().ok()?, b.parse::<usize>().ok()?))
    });
    for tick in 0..(900.0 / DT) as usize {
        let q = pos(sim);
        let hi = (i + 25).min(plan.len() - 1);
        i = (i..=hi)
            .min_by(|&a, &b| d(plan[a].0, q).total_cmp(&d(plan[b].0, q)))
            .unwrap();
        if until.is_some_and(|u| i >= u) {
            lap.reached = Some(tick as f64 * DT);
            break;
        }
        if i > best {
            best = i;
            since = 0.0;
        } else {
            since += DT;
        }
        let tl = sim.cars[0].car.telemetry().clone();
        let along = c.geo.ways[0].along(q) as usize;
        for (k, &m) in marks.iter().enumerate() {
            if i >= m && lap.marks[k].is_none() {
                lap.marks[k] = Some(tick as f64 * DT);
            }
        }
        if d(plan[i].0, q) > lap.off_line {
            (lap.off_line, lap.at[0]) = (d(plan[i].0, q), along);
        }
        if tl.underbody_force > lap.floor {
            (lap.floor, lap.at[1]) = (tl.underbody_force, along);
        }
        if tl.underbody_force > 1.0 {
            lap.floor_s += DT;
        }
        let surf = f.surface(q[0], q[1]);
        if surf.line.is_none() {
            lap.off_s += DT;
        }
        aloft = if tl.wheels.iter().all(|w| w.fz < 1.0) {
            aloft + DT
        } else {
            0.0
        };
        lap.all_air = lap.all_air.max(aloft);
        if tick as f64 * DT > 6.0 && tl.speed < lap.slowest {
            (lap.slowest, lap.at[2]) = (tl.speed, along);
        }
        if since > 20.0 {
            lap.stuck = Some(q);
            lap.why = format!(
                "at {along} m (furthest off the line {:.1} m at {} m) asked {:.1} m/s on {:?}: {:.2} m/s, gear {}, {:.0} rpm, floor {:.0} N, wheel \
                 loads {:.0?} N, slips {:.2?}",
                lap.off_line,
                lap.at[0],
                plan[i].1,
                surf.look,
                tl.speed,
                tl.gear,
                tl.rpm,
                tl.underbody_force,
                tl.wheels.map(|w| w.fz),
                tl.wheels.map(|w| w.kappa),
            );
            break;
        }
        if let Some((_, run)) = &r.run {
            if let Some((total, skipped)) = run.last_lap {
                lap.done = Some((total - pen, pen, skipped));
                break;
            }
            if run.phase == Phase::Running {
                pen = run.penalties();
            }
        }
        // Aim further ahead the faster it goes (0.7 s, at least 6 m).
        let ahead = (0.7 * tl.speed).max(6.0) as usize;
        if i + ahead >= plan.len() {
            break;
        }
        let aim = plan[i + ahead].0;
        // Changing gear: by the revs (up at 85 % of the limiter, down below 45 %); the
        // city car's box without synchromesh by the speed, and not where the driver goes
        // slowly (first gear tops out at about 7 m/s; a change on the ford's way out left
        // it coasting in neutral up the slope until it stood).
        let want = if dog {
            let slow = plan[i].1 <= 5.5;
            if sim.ticks <= last_shift + 1000 {
                None
            } else if tl.gear <= 0 || (!slow && tl.speed > 6.5 && tl.gear == 1) {
                Some(true)
            } else if slow && tl.gear > 1 && tl.speed < 6.0 {
                Some(false)
            } else {
                None
            }
        } else if sim.ticks <= last_shift + 600 {
            None
        } else if tl.gear <= 0 || tl.rpm > 0.85 * limiter && tl.gear < 5 {
            Some(true)
        } else if tl.gear > 1 && tl.rpm < 0.45 * limiter {
            Some(false)
        } else {
            None
        };
        if let Some(up) = want {
            sim.cars[0].queue_shift(up);
            last_shift = sim.ticks;
        }
        let raw = drive(sim, aim, plan[i].1, &mut st);
        // (Debugging: `M7_LAP_TRACE=FROM,TO` prints the car every quarter second between
        // those distances along the lap; run one car's test with it.)
        if let Some((a, b)) = trace {
            if (a..b).contains(&along) && tick % 500 == 0 {
                println!(
                    "    {along:5} m  {:5.2} of {:4.1} m/s  off {:4.1} m  gear {} thr {:.2} brk \
                     {:.2} steer {:+.2}  slip {:5.2?}  floor {:5.0} N  {:?}",
                    tl.speed,
                    plan[i].1,
                    d(plan[i].0, q),
                    tl.gear,
                    raw.throttle,
                    raw.brake,
                    raw.steer,
                    tl.wheels.map(|w| w.kappa),
                    tl.underbody_force,
                    surf.look,
                );
            }
        }
        sim.tick(&raw);
        assert!(sim.cars[0].fault.is_none(), "{:?}", sim.cars[0].fault);
        step(r, sim, false);
    }
    lap
}

/// The cup hatchback on road tyres (its other set; slicks are its default).
pub(crate) fn on_road_tyres(sim: &mut Sim) {
    let mut p = sim.cars[0].car.params().clone();
    sim.cars[0].kind.file().fit_tyres(&mut p, 1);
    sim.cars[0].apply_params(p).unwrap();
}

/// Every car, with its transfer lever out and in if it has one, and the cup hatchback on road tyres
/// too: (name, car, lever in, road tyres).
pub(crate) static LAPS: LazyLock<Vec<(&str, CarKind, bool, bool)>> = LazyLock::new(|| {
    let rows = CarKind::ALL.into_iter().flat_map(|k| {
        let two = |a, b| vec![(a, false, false), b];
        let rows = if k.params().drive.transfer.is_some() {
            two(", lever out", (", lever in", true, false))
        } else if k == CarKind::Peperina {
            two(", slicks", (", road tyres", false, true))
        } else {
            vec![("", false, false)]
        };
        rows.into_iter().map(move |(more, lever, road)| {
            (&*format!("{}{more}", k.label()).leak(), k, lever, road)
        })
    });
    rows.collect()
});

/// The rows of `LAPS` on the tyres the cars come with.
pub(crate) fn as_they_come() -> Vec<(&'static str, CarKind, bool)> {
    let rows = LAPS.iter().filter(|r| !r.3);
    rows.map(|&(name, kind, lever, _)| (name, kind, lever)).collect()
}

/// The row of `LAPS` of this name.
pub(crate) fn row(name: &str) -> usize {
    let at = LAPS.iter().position(|r| r.0 == name);
    at.unwrap_or_else(|| panic!("no '{name}' (the rows: {:?})", LAPS.iter().map(|r| r.0).collect::<Vec<_>>()))
}

/// Every car round the Scrub Loop's own line once at the careful pace: a lap with a time
/// (no station missed), never off the way. Lap times printed (a scripted driver: not a
/// car's best).
#[test]
fn a_fair_lap_for_every_car() {
    let c = Circuit::shared();
    let plan = lap_plan(c, &CAREFUL);
    let rows: Vec<_> = std::thread::scope(|sc| {
        let hs: Vec<_> = LAPS
            .iter()
            .map(|&(name, kind, lever, road)| {
                let plan = &plan;
                sc.spawn(move || {
                    let mut sim = sim_for(kind, lever);
                    if road {
                        on_road_tyres(&mut sim);
                    }
                    (name, drive_lap(sim, plan))
                })
            })
            .collect();
        hs.into_iter().map(|h| h.join().unwrap()).collect()
    });
    println!(
        "Scrub Loop, {:.0} m, one lap per car at the careful pace ({} m/s at most, {} m/s² \
         across; ford {} cm):",
        c.length,
        CAREFUL.top,
        CAREFUL.lat,
        100.0 * FORD_D
    );
    for (name, lap) in &rows {
        match lap.done {
            Some((t, pen, skipped)) => println!(
                "  {name:26} {:>8}  pen {pen:2.0} s, {skipped} missed; floor {:>5.0} N for \
                 {:.2} s; off the line {:.1} m at most, off the way {:.1} s; all wheels in \
                 the air {:.2} s; slowest {:.1} m/s; at {:?} m",
                crate::courses::clock_text(t),
                lap.floor,
                lap.floor_s,
                lap.off_line,
                lap.off_s,
                lap.all_air,
                lap.slowest,
                lap.at,
            ),
            None => println!(
                "  {name:26} NOT FINISHED: stuck at {:?}, {}",
                lap.stuck, lap.why
            ),
        }
    }
    for (name, lap) in &rows {
        let (_, _, skipped) = lap
            .done
            .unwrap_or_else(|| panic!("{name}: {:?} {}", lap.stuck, lap.why));
        assert_eq!(skipped, 0, "{name}");
        assert!(lap.off_s < 0.5, "{name} off the way for {:.1} s", lap.off_s);
        // No penalty, the floor never on the ground, never all four wheels off it. (But la Zeppa's front apron, 19 cm up at
        // the end of a long nose, brushes it once: 2.0 kN and 0.45 s measured, the bounds half as much again.)
        let pen = lap.done.unwrap().1;
        let brushes = *name == "la Zeppa" && lap.floor < 3000.0 && lap.floor_s < 0.7;
        assert!(
            pen == 0.0 && (lap.floor == 0.0 || brushes) && lap.all_air == 0.0,
            "{name}: {lap:?}"
        );
    }
}

/// One car's lap alone, for `M7_LAP_TRACE` (`M7_LAP_CAR=NAME`, a row of `LAPS`).
#[test]
#[ignore = "debugging"]
fn one_car_traced() {
    let n = row(&std::env::var("M7_LAP_CAR").unwrap_or("la Piera".into()));
    let (name, ..) = LAPS[n];
    let lap = drive_lap(car(n), &lap_plan(Circuit::shared(), &CAREFUL));
    println!("{name}: {lap:?}");
}

/// The car of a row of `LAPS`.
pub(crate) fn car(n: usize) -> Sim {
    let (_, kind, lever, road) = LAPS[n];
    let mut sim = sim_for(kind, lever);
    if road {
        on_road_tyres(&mut sim);
    }
    sim
}

/// Every row of `LAPS` driven on its own thread by `f`.
pub(crate) fn every_car<T: Send>(f: impl Fn(usize) -> T + Sync) -> Vec<T> {
    std::thread::scope(|sc| {
        let hs: Vec<_> = (0..LAPS.len())
            .map(|n| {
                sc.spawn({
                    let f = &f;
                    move || f(n)
                })
            })
            .collect();
        hs.into_iter().map(|h| h.join().unwrap()).collect()
    })
}

/// Too fast into the bowl: every car asked 10, 12 and 14 m/s round its sand (the careful
/// driver's 7). Up to 12 it holds the bend; at 14 all but la Piera slide wide onto the berm. No car is
/// left on it: each finishes its lap, with what it did printed.
#[test]
fn the_bowls_berm_gives_a_car_back() {
    let c = Circuit::shared();
    for hot in [10.0, 12.0, 14.0] {
        let (_, mut plan) = lap_speeds(c, &CAREFUL);
        // (From 30 m before the sand to its end; the plan starts 15 m before the line.)
        let (a, b) = (
            c.geo.sand.c - c.geo.sand.half - 30.0,
            c.geo.sand.c + c.geo.sand.half,
        );
        for (i, p) in plan.iter_mut().enumerate() {
            let s = i as f64 - 15.0;
            if (a..b).contains(&s) {
                p.1 = hot;
            }
        }
        let rows = every_car(|n| drive_lap(car(n), &plan));
        println!("Into the bowl's sand at {hot} m/s:");
        for (n, r) in rows.iter().enumerate() {
            println!(
                "  {:26} {}; furthest off the line {:.1} m at {} m; off the way {:.1} s; floor \
                 {:.0} N for {:.2} s (hardest at {} m); slowest {:.1} m/s at {} m",
                LAPS[n].0,
                r.done
                    .map_or("NOT FINISHED".into(), |d| crate::courses::clock_text(d.0)),
                r.off_line,
                r.at[0],
                r.off_s,
                r.floor,
                r.floor_s,
                r.at[1],
                r.slowest,
                r.at[2],
            );
        }
        for (n, r) in rows.iter().enumerate() {
            assert!(
                r.done.is_some(),
                "{} at {hot} m/s: {:?} {}",
                LAPS[n].0,
                r.stuck,
                r.why
            );
        }
        // (At 14 m/s they do run wide there, 4 m off the way's line and more, out to the berm: the
        // test is of the berm, not of a bend taken cleanly. La Piera gets no faster by the bend: the
        // sand drags her down, and she stays on the way.)
        for (n, r) in rows.iter().enumerate() {
            if hot < 13.0 {
                assert!(r.off_line < 4.0 && r.off_s == 0.0, "{} at {hot} m/s: {r:?}", LAPS[n].0);
            } else {
                let wide = if LAPS[n].0 == "la Piera" { r.off_line > 3.5 && r.off_s == 0.0 } else { r.off_line > 4.0 && r.off_s > 0.0 };
                let in_bowl = (a..b + 20.0).contains(&(r.at[0] as f64));
                assert!(wide && in_bowl, "{} at {hot} m/s: {r:?}", LAPS[n].0);
            }
        }
    }
}

/// How fast the Trial's driver goes [m/s]: into the bog, up the climb, down the far side
/// (choices: momentum through the mud, a steady pull up, slowly down).
const TRIAL_PACE: [f64; 3] = [6.0, 6.0, 4.0];

/// The lap with the Trial in place of the carousel: the plan, and its points where the
/// Trial leaves the lap and where it is back on it.
pub(crate) fn trial_plan(c: &Circuit) -> (Vec<([f64; 2], f64)>, [usize; 2]) {
    let (lap, trial) = (&c.geo.ways[0], &c.geo.ways[1]);
    let (_, round) = lap_speeds(c, &CAREFUL);
    let [s0, s1] = crate::circuit::TRIAL_ENDS.map(|q| lap.along(q));
    let (i0, i1) = (s0.round() as usize + 15, s1.round() as usize + 15);
    let mut plan: Vec<_> = round[..i0].to_vec();
    let top = c.geo.steep.c + c.geo.steep.half;
    for k in 0..trial.len as usize {
        let s = k as f64;
        let ask = if s < c.geo.bog.c + c.geo.bog.half {
            TRIAL_PACE[0]
        } else if s < top + 4.0 {
            TRIAL_PACE[1]
        } else {
            TRIAL_PACE[2]
        };
        plan.push((trial.at(s).p, ask));
    }
    let mark = [i0, plan.len()];
    plan.extend_from_slice(&round[i1..]);
    // Slowing for the bog from the lap's speed, and no faster than the lap asks after.
    for i in (0..mark[0]).rev() {
        let next = plan[i + 1].1;
        plan[i].1 = plan[i].1.min((next * next + 2.0 * CAREFUL.decel).sqrt());
    }
    (plan, mark)
}

/// The Trial driven by every car, beside the carousel it cuts off: who gets through, and
/// the time from where it leaves the lap to where it is back. Printed; held: the 4x4 with
/// its lever in gets through, and the Trial is quicker for no car (it is the hard way,
/// not the short one).
#[test]
fn the_trial_beside_the_carousel() {
    let c = Circuit::shared();
    let lap = &c.geo.ways[0];
    let (plan, mark) = trial_plan(c);
    let round = lap_plan(c, &CAREFUL);
    let [s0, s1] = crate::circuit::TRIAL_ENDS.map(|q| lap.along(q).round() as usize + 15);
    let rows = every_car(|n| {
        (
            drive_plan(car(n), &plan, &mark),
            drive_plan(car(n), &round, &[s0, s1]),
        )
    });
    println!(
        "The Trial ({:.0} m) beside the carousel ({} m), from the fork to the join:",
        c.geo.ways[1].len,
        s1 - s0
    );
    let split = |l: &Lap| Some(l.marks[1]? - l.marks[0]?);
    for (n, (t, r)) in rows.iter().enumerate() {
        let way = split(r).expect("the carousel");
        match (split(t), t.done) {
            (Some(x), Some((_, pen, missed))) => println!(
                "  {:26} Trial {x:5.1} s, carousel {way:5.1} s ({:+.1} s); pen {pen:.0} s, \
                 {missed} missed; floor {:.0} N for {:.2} s; slowest {:.1} m/s",
                LAPS[n].0,
                x - way,
                t.floor,
                t.floor_s,
                t.slowest
            ),
            _ => println!(
                "  {:26} does not get through (carousel {way:5.1} s): {:?} {}",
                LAPS[n].0, t.stuck, t.why
            ),
        }
    }
    let (t, _) = &rows[row("il Camoscio, lever in")];
    assert!(t.done.is_some_and(|d| d.2 == 0 && d.1 == 0.0), "{t:?}");
    for (n, (t, r)) in rows.iter().enumerate() {
        if let Some(x) = split(t) {
            assert!(x > split(r).unwrap(), "{}: the Trial pays", LAPS[n].0);
        }
    }
}

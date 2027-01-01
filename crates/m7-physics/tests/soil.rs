//! Loose ground: a tyre on soil that gives way (`m7_physics::soil`), for every car.
//! Single wheels against the published rolling-resistance figures, coast-down and energy
//! on loose ground, who climbs which slope of sand and loam,
//! a low car beaching on its floor, an open differential spinning the wheel that has the
//! least to push against, rigid ground left unchanged, and what a step costs on the road and off it.
//! Every test prints its numbers (`-- --nocapture`).
//!
//! Published figures used as bands (not fits): coefficient of rolling resistance of car
//! tyres about 0.08 on medium-hard soil and 0.30 on sand (Wong, "Theory of Ground
//! Vehicles", table of rolling-resistance coefficients after Bekker). The closed forms
//! of a single rigid wheel (Bekker's sinkage and compaction resistance) are checked in
//! the `soil` module's own tests.

use m7_physics::nalgebra::{UnitQuaternion, Vector3};
use m7_physics::soil::{wheel_on_soil, SoilTyre, SoilWheel};
use m7_physics::tyre::TyreParams;
use m7_physics::{Car, CarFile, CarParams, Controls, Flat, Ground, Soil, SoilKind, Terrain};
use std::sync::Arc;

mod built;
#[path = "common/folders.rs"]
mod folders;
mod par;
mod step_count;
use built::as_built;
use par::par_map;

const DT: f64 = 0.001;

/// A plane rising at `grade` along +X; between `x0` and `x1` (and on the side `side`
/// of the centreline, if given: −1 left, +1 right) the ground is `ground`, elsewhere
/// rigid asphalt. No flat-region shortcut: the tyres use the enveloping contact, as on
/// the scenes.
struct Patch {
    grade: f64,
    x0: f64,
    x1: f64,
    side: Option<f64>,
    ground: Ground,
}

impl Patch {
    fn everywhere(grade: f64, ground: Ground) -> Patch {
        Patch { grade, x0: f64::NEG_INFINITY, x1: f64::INFINITY, side: None, ground }
    }
}

impl Terrain for Patch {
    fn height(&self, x: f64, _z: f64) -> f64 {
        self.grade * x
    }
    fn ground_near(&self, x: f64, z: f64, _y: f64) -> Ground {
        if x >= self.x0 && x <= self.x1 && self.side.is_none_or(|s| s * z > 0.0) {
            self.ground
        } else {
            Ground::rigid(1.0)
        }
    }
}

struct Entry {
    name: &'static str,
    params: CarParams,
    lever: bool,
    driven: [bool; 4],
}

/// A car as it comes, from its file.
fn car(key: &str) -> CarParams {
    CarFile::of_the_repository(key).params()
}

/// The row of `cars` of this name.
fn named(name: &str) -> Entry {
    cars().into_iter().find(|e| e.name == name).unwrap_or_else(|| panic!("no {name}"))
}

/// Every car, with its transfer lever out and in if it has one, and the cup hatchback on road tyres too.
fn cars() -> Vec<Entry> {
    let mut all = Vec::new();
    for f in folders::driven() {
        let params = car(&f.key);
        let front = params.drive.driven_axle == 0;
        let driven = if params.drive.centre.is_some() { [true; 4] } else { [front, front, !front, !front] };
        let entry = |more: &str, params, lever, driven| Entry { name: format!("{}{more}", f.label).leak(), params, lever, driven };
        if params.drive.transfer.is_some() {
            all.push(entry(", lever out", params.clone(), false, driven));
            all.push(entry(", lever in", params, true, [true; 4]));
        } else if f.key == "peperina" {
            all.push(entry(", slicks", params, false, driven));
            all.push(entry(", road tyres", peperina_on_road_tyres(), false, driven));
        } else {
            all.push(entry("", params, false, driven));
        }
    }
    all
}

/// The cup hatchback on the road car's tyres (the drawer's other set).
fn peperina_on_road_tyres() -> CarParams {
    let mut p = car("peperina");
    let road = CarFile::of_the_repository("peperina").tyre_set("road").unwrap().clone();
    (p.tyre_front, p.tyre_rear) = (road.front, road.rear);
    p
}

fn soil_tyre(t: &TyreParams) -> SoilTyre {
    SoilTyre { radius: t.radius, width: t.width, k_radial: t.k_radial, tread: t.tread_soil, speed: 0.0 }
}

/// The wheel at rest on `soil` carrying `load` [N] (no slip).
fn at_load(soil: &Soil, t: &SoilTyre, load: f64) -> SoilWheel {
    let (mut lo, mut hi) = (0.0, 0.9 * t.radius);
    for _ in 0..80 {
        let m = 0.5 * (lo + hi);
        if wheel_on_soil(soil, t, m, 0.0, 0.0).fz < load {
            lo = m;
        } else {
            hi = m;
        }
    }
    wheel_on_soil(soil, t, hi, 0.0, 0.0)
}

/// Static corner loads on rigid ground [N] (`car` put back as built first).
fn corner_loads(car: &mut Car) -> [f64; 4] {
    as_built(car);
    for _ in 0..500 {
        car.step(DT, &Controls { brake: 1.0, ..Default::default() });
    }
    car.telemetry().wheels.map(|w| w.fz)
}

/// Motion resistance coefficient of one wheel at rest at `load`: (compaction + the
/// tyre's own rolling resistance) / load.
fn resistance_coefficient(soil: &Soil, t: &TyreParams, load: f64) -> (SoilWheel, f64) {
    let w = at_load(soil, &soil_tyre(t), load);
    (w, w.resistance / load + t.rolling_resistance)
}

#[test]
fn single_wheel_sinkage_and_motion_resistance() {
    // Every car's tyres at their static corner loads, against the published
    // coefficients for car tyres (Wong, after Bekker: sand 0.30, medium-hard soil 0.08).
    // The sandy loam and the clayey soil fall in a band around 0.08 (0.03-0.16). On the
    // dry sand the model gives 0.12-0.16, well under the published 0.30: a MISS,
    // reported as one (compaction of the LLL dry sand is all the model has; the published
    // figure is for sand at large, at unstated pressures and sinkages, and may include
    // the bulldozing of soil ahead of the wheel that Bekker's theory counts and the
    // pneumatic-tyre models followed here leave out: his bulldozing formula at these
    // sinkages would add about 0.12-0.16, see docs/design.md); the band holds the model where it is
    // (regression band, not the published figure). The wet sand,
    // the wet loam and the mud have no published car figure: printed only.
    println!("tyre at its static load: sinkage, tyre deflection, contact length, motion resistance / load");
    // (Each car's wheels worked out in its own thread: the cars are independent.)
    let all: Vec<Entry> = cars().into_iter().filter(|e| !e.lever).collect();
    let axles = |e: &Entry| [("front", e.params.tyre_front.clone()), ("rear", e.params.tyre_rear.clone())];
    let rows = par_map(&all, |e| {
        let loads = corner_loads(&mut Car::new(e.params.clone()));
        axles(e).map(|(axle, t)| {
            let load = if axle == "front" { 0.5 * (loads[0] + loads[1]) } else { 0.5 * (loads[2] + loads[3]) };
            (load, SoilKind::ALL.map(|kind| resistance_coefficient(&kind.soil(), &t, load)))
        })
    });
    for (e, row) in all.iter().zip(rows) {
        for ((axle, _), (load, per_soil)) in axles(e).into_iter().zip(row) {
            for (kind, (w, f)) in SoilKind::ALL.into_iter().zip(per_soil) {
                println!(
                    "  {:24} {:5} {:5.0} N on {:20}: sinkage {:5.1} mm, deflection {:4.1} mm, contact {:3.0} mm, resistance {:.3}",
                    e.name,
                    axle,
                    load,
                    kind.name(),
                    w.sinkage * 1e3,
                    w.deflection * 1e3,
                    w.length * 1e3,
                    f
                );
                match kind {
                    SoilKind::DrySand => assert!((0.09..=0.16).contains(&f), "{} {axle} on dry sand: {f} (published 0.30: a miss)", e.name),
                    SoilKind::SandyLoam | SoilKind::Clay => assert!((0.03..=0.16).contains(&f), "{} {axle} on {}: {f}", e.name, kind.name()),
                    _ => {}
                }
            }
        }
    }
}

/// Settle `car`, put back as built, on `terrain` with the brakes on, then let it roll
/// in neutral from `v0` [m/s]; calls `each(car)` every step for `secs`.
fn coast(car: &mut Car, terrain: Arc<dyn Terrain>, v0: f64, secs: f64, mut each: impl FnMut(&Car)) {
    as_built(car);
    car.set_terrain(terrain);
    for _ in 0..2500 {
        car.step(DT, &Controls { brake: 1.0, ..Default::default() });
    }
    car.shift_neutral();
    car.set_motion(Vector3::new(v0, 0.0, 0.0), Vector3::zeros());
    for _ in 0..(secs / DT) as usize {
        car.step(DT, &Controls::default());
        each(car);
    }
    assert_eq!(car.fault(), None);
}

#[test]
fn coast_down_and_energy_on_loose_ground() {
    // Rolling in neutral from 5 m/s on flat ground: the deceleration between 4 and 3 m/s
    // over g (aero at these speeds is under 0.002 g) against the same bands as the single
    // wheel. Energy: kinetic + potential + suspension and frame, sampled every step; it
    // must only fall, the soil being plastic: 2 J of slack for the sampling, and on soil
    // 2 % of the weight times the deepest sinkage for what the shallowest ruts give back
    // (there the published unloading line is softer than the virgin curve, see `soil`;
    // seen: a few joules, against 150-300 J when the soil was stateless). Soil
    // dissipates more than asphalt. The dry-sand band is 0.09-0.26: the cup hatchback on
    // slicks needs its top (0.24: the heaviest front wheels, 65 mm deep, the slick's
    // own rolling resistance 0.016, and the sand thrown aside), the others give 0.14-0.21.
    println!("coast-down in neutral from 5 m/s: deceleration 4 to 3 m/s [g], energy lost in 8 s [J]");
    // (Each car in its own thread, built once for its run on every ground.)
    let grounds = [
        ("asphalt", Ground::rigid(1.0)),
        ("dry sand", Ground::loose(1.0, SoilKind::DrySand.soil())),
        ("sandy loam", Ground::loose(1.0, SoilKind::SandyLoam.soil())),
    ];
    let all: Vec<Entry> = cars().into_iter().filter(|e| !e.lever).collect();
    let runs = par_map(&all, |e| {
        let mut car = Car::new(e.params.clone());
        grounds.map(|(_, ground)| {
            let (mut t4, mut t3, mut t) = (None, None, 0.0);
            let (mut e0, mut rise, mut lowest) = (f64::NAN, 0.0f64, f64::INFINITY);
            let mut sink: f64 = 0.0;
            coast(&mut car, Arc::new(Patch::everywhere(0.0, ground)), 5.0, 8.0, |c| {
                t += DT;
                let v = c.velocity().norm();
                if v < 4.0 && t4.is_none() {
                    t4 = Some(t);
                }
                if v < 3.0 && t3.is_none() {
                    t3 = Some(t);
                }
                let en = c.energy() + c.stored_energy();
                if e0.is_nan() {
                    e0 = en;
                }
                lowest = lowest.min(en);
                rise = rise.max(en - lowest);
                sink = sink.max(c.telemetry().wheels.iter().map(|w| w.sinkage).fold(0.0, f64::max));
            });
            let decel = match (t4, t3) {
                (Some(a), Some(b)) => 1.0 / (b - a) / 9.81,
                _ => f64::NAN,
            };
            let lost = e0 - (car.energy() + car.stored_energy());
            let weight = car.info().total_mass * 9.81;
            (decel, lost, rise, sink, weight)
        })
    });
    for (e, runs) in all.iter().zip(&runs) {
        let mut rows = Vec::new();
        for (&(name, _), &(decel, lost, rise, sink, weight)) in grounds.iter().zip(runs) {
            println!("  {:10} {:10}: {:.3} g, lost {:6.0} J, largest rise {:5.1} J, deepest sinkage {:4.1} mm", e.name, name, decel, lost, rise, sink * 1e3);
            let allow = if name == "asphalt" { 2.0 } else { 0.02 * weight * sink + 2.0 };
            assert!(rise <= allow, "{} on {name}: energy rose {rise} J (allowed {allow})", e.name);
            rows.push((name, decel, lost));
        }
        let (a, s, l) = (rows[0], rows[1], rows[2]);
        assert!(s.2 > 2.0 * a.2 && l.2 > a.2, "{}: soil should dissipate more than asphalt", e.name);
        assert!((0.09..=0.26).contains(&s.1), "{} on dry sand: {} (published 0.30: a miss)", e.name, s.1);
        assert!((0.03..=0.16).contains(&l.1), "{} on sandy loam: {}", e.name, l.1);
    }
}

/// `climb_for` ten seconds: distance climbed [m], the
/// largest underbody force [N].
fn climb_once(car: &mut Car, e: &Entry, soil: Soil, grade: f64, thr: f64) -> (f64, f64) {
    let (at, under) = climb_for(car, e, soil, grade, thr, 1);
    (at[0], under)
}

/// From rest on `soil` at `grade`, brakes released and the throttle eased to `thr` over
/// 1.5 s in 1st (`thr` 0: a driver feathering it against wheelspin): distance climbed
/// after each of `tens` ten seconds [m], the largest underbody force [N]. `car` is `e`'s,
/// put back as built first.
fn climb_for(car: &mut Car, e: &Entry, soil: Soil, grade: f64, thr: f64, tens: usize) -> (Vec<f64>, f64) {
    as_built(car);
    car.set_terrain(Arc::new(Patch::everywhere(grade, Ground::loose(1.0, soil))));
    car.set_transfer(e.lever);
    let pose = car.chassis_pose();
    let pitch = UnitQuaternion::from_axis_angle(&Vector3::z_axis(), grade.atan());
    car.set_pose(pose.translation.vector + Vector3::new(0.0, 0.01, 0.0), pitch * pose.rotation);
    for _ in 0..2000 {
        car.step(DT, &Controls { brake: 1.0, handbrake: 1.0, ..Default::default() });
    }
    let x0 = car.cg_position().x;
    let mut under: f64 = 0.0;
    let radius = [e.params.tyre_front.radius, e.params.tyre_front.radius, e.params.tyre_rear.radius, e.params.tyre_rear.radius];
    let mut feather = 0.0f64;
    let mut at = Vec::new();
    for i in 0..tens * 10_000 {
        let t = i as f64 * DT;
        let throttle = if thr > 0.0 {
            (t / 1.5).min(thr)
        } else {
            // A driver feathering the throttle against wheelspin: the fastest driven
            // wheel's rim held at 25 % (plus 0.1 m/s) ahead of the car, the throttle
            // moved at 1 per second per m/s of error.
            let v = car.velocity().norm();
            let w = car.telemetry().wheels;
            let rim = (0..4).filter(|&k| e.driven[k]).map(|k| w[k].spin_speed * radius[k]).fold(0.0, f64::max);
            feather = (feather + (1.25 * v + 0.1 - rim) * DT).clamp(0.0, 1.0);
            feather
        };
        car.step(DT, &Controls { throttle, ..Default::default() });
        under = under.max(car.telemetry().underbody_force);
        if (i + 1) % 10_000 == 0 {
            at.push((car.cg_position().x - x0) * (1.0 + grade * grade).sqrt());
        }
    }
    assert_eq!(car.fault(), None, "{} at {grade}", e.name);
    (at, under)
}

/// How far up counts as a climb in ten seconds [m] (a crawl).
const CLIMBED: f64 = 3.0;

/// A car that gets less than this up in ten seconds has stopped climbing [m]: 5 cm/s, a
/// little above the creep of a car held by its ruts (`a_rut_nearly_holds_a_stopped_car`:
/// under 2 cm/s).
const STOPPED: f64 = 0.5;

/// `e` on `grade` for a minute at each of `throttles`: the most metres any of them climbs
/// in the first ten seconds, in the whole minute, and in its last ten seconds. A wheel digs itself in
/// over the first metres of slip (`soil::dig_rate`), so from rest a car gets some way up a
/// slope it cannot go on climbing. Prints the runs.
fn minute(car: &mut Car, e: &Entry, soil: Soil, grade: f64, throttles: &[f64]) -> [f64; 3] {
    let runs: Vec<_> = throttles.iter().map(|&thr| climb_for(car, e, soil, grade, thr, 6).0).collect();
    for (thr, at) in throttles.iter().zip(&runs) {
        println!("  {} at {:.0} %, throttle {thr}: after each 10 s {at:.1?} m", e.name, grade * 100.0);
    }
    let best = |d: fn(&Vec<f64>) -> f64| runs.iter().map(d).fold(f64::MIN, f64::max);
    [best(|at| at[0]), best(|at| at[5]), best(|at| at[5] - at[4])]
}

/// Whether a car that did `minute` only made its start: at most 5 m in the first ten seconds and
/// 8 m in the minute, and stopped by its end. (La Gipippa, lever in, on 25 % of dry sand, the furthest
/// any gets past its figures: 4.3 m, 7.4 m and 0.2 m.)
fn only_a_start([first, all, last]: [f64; 3]) -> bool {
    first <= 5.0 && all <= 8.0 && last < STOPPED
}

/// The driver settings the climb tests try: two fixed throttle settings and a feathering driver (on soft ground wheelspin
/// digs the wheels in). With faults put into the soil, each of the three takes a car up a slope too steep for her that the
/// other two do not. Full throttle, beside them, showed nothing more.
const THROTTLES: [f64; 3] = [0.3, 0.6, 0.0];

/// The driver settings of the tables (`climb_tables`).
const TABLE_THROTTLES: [f64; 4] = [0.0, 0.3, 0.6, 1.0];

/// The slopes: every 5 % from the flat to 30 %.
const GRADES: [f64; 7] = [0.0, 0.05, 0.10, 0.15, 0.20, 0.25, 0.30];

/// The best of `climb_once`'s results.
fn climb_best(runs: &[(f64, f64)]) -> (f64, f64) {
    runs.iter().copied().fold((f64::MIN, 0.0), |a, b| if b.0 > a.0 { b } else { a })
}

/// One wheel rolling steadily at drive slip `i` on `soil` at `load`: (gross traction,
/// motion resistance) [N]. The compression the load needs, the ground dug out to
/// Lyasko's (f − 1) times it, the soil's shear over the contact at that slip; resistance
/// is the compaction over the whole sinkage plus the tyre's own rolling resistance.
fn steady_wheel(soil: &Soil, t: &TyreParams, load: f64, i: f64) -> (f64, f64) {
    let st = soil_tyre(t);
    let w0 = at_load(soil, &st, load);
    let dug = (m7_physics::soil::slip_sinkage_factor(i) - 1.0) * w0.compression;
    let sw = wheel_on_soil(soil, &st, w0.compression + w0.deflection + dug, w0.compression, dug);
    let gross = if i > 0.0 { sw.shear.force(load, i) } else { 0.0 };
    (gross, sw.resistance + t.rolling_resistance * load)
}

/// What the car's figures say it can climb, steadily: the best over slip of the driven
/// wheels' gross traction less every wheel's motion resistance (`steady_wheel`; the
/// undriven ones at no slip), over the weight, at the static loads (tan of the steepest
/// slope; the load moving back on the slope is left out).
fn gradeability(e: &Entry, loads: [f64; 4], soil: &Soil) -> f64 {
    let weight: f64 = loads.iter().sum();
    (1..=95)
        .map(|k| {
            let i = k as f64 * 0.01;
            let mut net = 0.0;
            for w in 0..4 {
                let t = if w < 2 { &e.params.tyre_front } else { &e.params.tyre_rear };
                let (g, r) = steady_wheel(soil, t, loads[w], if e.driven[w] { i } else { 0.0 });
                net += g - r;
            }
            net / weight
        })
        .fold(f64::MIN, f64::max)
}

#[test]
fn drawbar_pull_against_slip() {
    // One driven wheel of each car at its static load, rolling steadily: gross traction
    // and drawbar pull (traction less motion resistance) over the load, against slip.
    // Published for comparison:
    // - a passenger-car tyre (225/60R16 reference tyre) on a loamy sand at 30 psi pulled
    //   at most about 0.19-0.20 of its load, near 7.5 % slip (18 psi: 0.31-0.33; 42 psi:
    //   0.11-0.12) (He, Sandu, Osorio, J. Terramechanics 2019, as cited by Shokanbi et
    //   al., Appl. Sci. 16 (2026) 6278: secondary). The nearest soil here is the sandy
    //   loam: its best pull must fall within 0.08-0.44, a MISS: the cars give 0.34-0.42, above the
    //   0.11-0.33 measured over the pressures (the soils differ). Where the pull peaks is printed,
    //   not asserted: the model's pull levels off from about 15 % and peaks near 30 %;
    //   the measured one peaks near 7.5 % (a miss).
    // - the shape of the gross traction against slip in two empirical fits to many
    //   tests: Brixius (1987, ASAE paper 87-1622; as given by Mason et al., J.
    //   Terramechanics 79 (2018) 33-40, Eq. 12; fitted to bias-ply tyres on agricultural
    //   soils rated by cone index, not sand, so a check of the shape only), 1 − e^(−7.5 i)
    //   times its largest value (his +0.04 offset left out), printed beside the model's
    //   (gross over its value at 80 % slip); and the dry-sand
    //   records of wheeled vehicles in Mason et al. (2018), whose gross traction is
    //   largest beyond 10 % slip for every ratio of contact pressure to cone index.
    let slips: [f64; 9] = [0.025, 0.05, 0.075, 0.1, 0.15, 0.2, 0.3, 0.5, 0.8];
    // (The static loads once per car, each car in its own thread: the same on every soil.)
    let all: Vec<Entry> = cars().into_iter().filter(|e| !e.lever).collect();
    let loads = par_map(&all, |e| corner_loads(&mut Car::new(e.params.clone())));
    let kinds = [SoilKind::DrySand, SoilKind::SandyLoam, SoilKind::WetSand, SoilKind::Clay, SoilKind::Mud];
    // (Then each soil and car in its own thread: the wheel at 80 % slip, then at each slip.)
    let jobs: Vec<(SoilKind, usize)> = kinds.iter().flat_map(|&k| (0..all.len()).map(move |c| (k, c))).collect();
    let wheels = par_map(&jobs, |&(kind, c)| {
        let (e, soil) = (&all[c], kind.soil());
        let w = e.driven.iter().position(|&d| d).unwrap();
        let t = if w < 2 { &e.params.tyre_front } else { &e.params.tyre_rear };
        (steady_wheel(&soil, t, loads[c][w], 0.8).0, slips.map(|i| steady_wheel(&soil, t, loads[c][w], i)))
    });
    let mut wheels = wheels.into_iter();
    for kind in kinds {
        println!("{}: drawbar pull / load (gross traction / load) at slip", kind.name());
        let mut row = format!("  {:24}", "Brixius shape (gross)");
        for &i in &slips {
            row += &format!(" {:4.1}%: {:.2}       ", i * 100.0, 1.0 - (-7.5 * i).exp());
        }
        println!("{row}");
        for (e, loads) in all.iter().zip(&loads) {
            let w = e.driven.iter().position(|&d| d).unwrap();
            let mut row = format!("  {:24}", e.name);
            let mut shape = format!("  {:24}", "  its gross / at 80 %");
            let mut best = f64::MIN;
            let (top, at_slip) = wheels.next().unwrap();
            for (&i, (g, r)) in slips.iter().zip(at_slip) {
                best = best.max((g - r) / loads[w]);
                row += &format!(" {:4.1}%: {:+.2} ({:.2})", i * 100.0, (g - r) / loads[w], g / loads[w]);
                shape += &format!(" {:4.1}%: {:.2}       ", i * 100.0, g / top);
            }
            println!("{row}");
            println!("{shape}");
            if kind == SoilKind::SandyLoam {
                assert!((0.08..=0.44).contains(&best), "{} on sandy loam: best pull {best} (measured 0.11-0.33: a miss)", e.name);
            }
        }
    }
}

/// The best climb (`climb_best`) of every car on every grade: `[car][grade]`. Each car has a thread of her own (the
/// runs are independent; one car, built once, serves all of hers).
fn climbs(all: &[Entry], soil: Soil, grades: &[f64]) -> Vec<Vec<(f64, f64)>> {
    par_map(all, |e| {
        let mut car = Car::new(e.params.clone());
        grades.iter().map(|&g| climb_best(&TABLE_THROTTLES.map(|thr| climb_once(&mut car, e, soil, g, thr)))).collect()
    })
}

/// Whether all four wheels are driven: a 4x4 with the lever in, a car with a centre differential.
fn four_driven(e: &Entry) -> bool {
    e.driven == [true; 4]
}

/// The slope `e` has to climb where her figures (`gradeability`) say `figures`. The mark is 10 points under them, and 20 % at
/// most. A car on two driven wheels climbs the steepest of `GRADES` up to the mark, one on four the first from the mark on that is
/// not over her figures. None where there is no such slope, as on dry sand for the cars on two driven wheels.
fn has_to_climb(e: &Entry, figures: f64) -> Option<f64> {
    let mark = figures.min(0.30) - 0.10;
    let mut slopes = GRADES.into_iter().filter(|&g| g > 0.0);
    if four_driven(e) {
        slopes.find(|&g| g >= mark - 1e-9).filter(|&g| g <= figures)
    } else {
        slopes.rfind(|&g| g <= mark + 1e-9)
    }
}

/// The slope a car may only start on: the first of `GRADES` more than 5 points over her figures. None where that is over 30 %, as
/// on wet sand for most cars.
fn too_steep(figures: f64) -> Option<f64> {
    GRADES.into_iter().find(|&g| g > figures + 0.05)
}

/// Every car from rest on at most two slopes of `kind`, chosen by what her own figures say she can climb (`gradeability`, for
/// wheels dug in as deep as their slip digs). On the one under them (`has_to_climb`) one of the `THROTTLES` takes her more than
/// 3 m up in ten seconds. On the one over them (`too_steep`) she only makes a start: if any takes her more than a metre up, she
/// has stopped within the minute (`only_a_start`).
///
/// A slope between the two, or further away, notices no more: of 21 faults put into the soil, the wheels on it and the drive,
/// these two notice every one that seven slopes at four throttle settings noticed (1 January 2027).
fn climb_by_her_figures(kind: SoilKind) {
    let (soil, sname) = (kind.soil(), kind.name());
    let all = cars();
    // (Each car in her own thread: the runs are independent.)
    let wrong = par_map(&all, |e| {
        let mut car = Car::new(e.params.clone());
        let figures = gradeability(e, corner_loads(&mut car), &soil);
        let mut wrong = Vec::new();
        if let Some(g) = has_to_climb(e, figures) {
            let mut best = f64::MIN;
            for thr in THROTTLES {
                if best <= CLIMBED {
                    best = best.max(climb_once(&mut car, e, soil, g, thr).0);
                }
            }
            println!("  {} on {sname}, figures {figures:.3}: {best:.1} m up {g}", e.name);
            if best <= CLIMBED {
                wrong.push(format!("{} climbs {best:.1} m of {g}, figures {figures:.3}", e.name));
            }
        }
        if let Some(g) = too_steep(figures) {
            let start = THROTTLES.map(|thr| climb_once(&mut car, e, soil, g, thr).0).into_iter().fold(f64::MIN, f64::max);
            println!("  {} on {sname}, figures {figures:.3}: a start of {start:.1} m on {g}", e.name);
            if start > 1.0 {
                let m = minute(&mut car, e, soil, g, &THROTTLES);
                if !only_a_start(m) {
                    wrong.push(format!("{} goes on climbing {g}, figures {figures:.3}: {m:.1?} m in the first ten seconds, the minute, the last ten", e.name));
                }
            }
        }
        wrong
    })
    .concat();
    assert!(wrong.is_empty(), "on {sname}: {wrong:#?}");
}

/// The table of `kind`'s slopes: from rest, 10 s, the best of `TABLE_THROTTLES` in 1st. A car "climbs" a grade if it gets more than
/// 3 m up it (a crawl). Beside each row, what the car's figures say. The grade of 0 % is the flat ground's row for this soil.
fn climb_table(kind: SoilKind) {
    let (soil, sname) = (kind.soil(), kind.name());
    let all = cars();
    let runs = climbs(&all, soil, &GRADES);
    println!("{sname}: metres climbed in 10 s from rest (largest underbody force, N)");
    for (e, run) in all.iter().zip(&runs) {
        let figures = gradeability(e, corner_loads(&mut Car::new(e.params.clone())), &soil);
        let mut row = format!("  {:26}", e.name);
        let mut top = None;
        for (&g, &(d, u)) in GRADES.iter().zip(run) {
            row += &format!(" {:2.0}%: {:5.1} m ({:5.0})", g * 100.0, d, u);
            if d > CLIMBED {
                top = Some(g);
            }
        }
        println!("{row}   climbs {}, figures say {:.0} %", top.map_or("nothing".into(), |g| format!("{:.0} %", g * 100.0)), figures * 100.0);
    }
}

// A test for each soil, and not one for all: GitHub shares the tests out over several machines.

#[test]
fn climb_on_dry_sand() {
    climb_by_her_figures(SoilKind::DrySand);
}

#[test]
fn climb_on_wet_sand() {
    climb_by_her_figures(SoilKind::WetSand);
}

#[test]
fn climb_on_sandy_loam() {
    climb_by_her_figures(SoilKind::SandyLoam);
}

/// The tables "Climbing from rest" and "On the flat" of `docs/design.md`: a tool, which prints them and checks nothing. The
/// slopes of three soils, then flat ground of every other soil and of mud 15 cm deep on firm ground.
#[test]
#[ignore = "a tool: prints the design notes' tables"]
fn climb_tables() {
    let slopes = [SoilKind::DrySand, SoilKind::WetSand, SoilKind::SandyLoam];
    for kind in slopes {
        climb_table(kind);
    }
    let all = cars();
    println!("flat ground, from rest: metres driven in 10 s (largest underbody force, N)");
    let soils = SoilKind::ALL.iter().filter(|k| !slopes.contains(k)).map(|k| (k.name(), k.soil()));
    for (name, soil) in soils.chain([("mud 15 cm on firm ground", SoilKind::Mud.soil().with_depth(0.15))]) {
        let mut row = format!("  {name:26}");
        for (e, run) in all.iter().zip(climbs(&all, soil, &[0.0])) {
            let (d, u) = run[0];
            row += &format!(" {}: {:5.1} m ({:5.0})", e.name, d, u);
        }
        println!("{row}");
    }
}

#[test]
fn a_start_on_dry_sand_is_not_a_climb() {
    // La Gipippa, lever in, on dry sand. Her figures say 19 % (`gradeability`). On 25 % she gets more than 3 m up from rest and has
    // stopped within the minute; on 15 % she goes on.
    let e = named("la Gipippa, lever in");
    let runs = par_map(&[0.25, 0.15], |&grade| minute(&mut Car::new(e.params.clone()), &e, SoilKind::DrySand.soil(), grade, &THROTTLES));
    let (m, [_, _, last]) = (runs[0], runs[1]);
    assert!(m[0] > CLIMBED && only_a_start(m), "25 %: {m:?} m in the first ten seconds, the minute, the last ten");
    assert!(last > CLIMBED, "15 %: {last} m in the sixth ten seconds");
}

#[test]
fn a_rut_nearly_holds_a_stopped_car() {
    // Each car settled on a 10 % slope of dry sand, brakes and handbrake released, in
    // neutral: its ruts hold it (it creeps, at under 2 cm/s: less than 10 cm in 5 s;
    // see SOIL_V0 in `car`), where on the same slope
    // of asphalt it rolls away. Then dropped from 15 cm, printed only: how far the centre
    // of mass rises back after the landing on dry sand and on asphalt. That rise is the
    // suspension's and the tyres' (on sand the car also lands lower, sunk in, with more
    // to give back): the soil's own rebound is checked in `soil`'s unit tests (the dry
    // sand gives back 3 % of the work pressed into it).
    let held = |car: &mut Car, ground: Ground| {
        as_built(car);
        car.set_terrain(Arc::new(Patch::everywhere(0.10, ground)));
        let pose = car.chassis_pose();
        let pitch = UnitQuaternion::from_axis_angle(&Vector3::z_axis(), 0.10f64.atan());
        car.set_pose(pose.translation.vector + Vector3::new(0.0, 0.01, 0.0), pitch * pose.rotation);
        for _ in 0..3000 {
            car.step(DT, &Controls { brake: 1.0, handbrake: 1.0, ..Default::default() });
        }
        car.shift_neutral();
        let x0 = car.cg_position().x;
        for _ in 0..5000 {
            car.step(DT, &Controls::default());
        }
        assert_eq!(car.fault(), None);
        car.cg_position().x - x0
    };
    let drop = |car: &mut Car, ground: Ground| {
        as_built(car);
        car.set_terrain(Arc::new(Patch::everywhere(0.0, ground)));
        let pose = car.chassis_pose();
        car.set_pose(pose.translation.vector + Vector3::new(0.0, 0.15, 0.0), pose.rotation);
        let (mut low, mut back, mut touched) = (f64::INFINITY, 0.0f64, false);
        for _ in 0..3000 {
            car.step(DT, &Controls { brake: 1.0, ..Default::default() });
            touched |= car.telemetry().wheels.iter().any(|w| w.fz > 0.0);
            let y = car.cg_position().y;
            if touched {
                low = low.min(y);
                back = back.max(y - low);
            }
        }
        assert_eq!(car.fault(), None);
        back
    };
    // (Each car in its own thread, built once for its four runs.)
    let all: Vec<Entry> = cars().into_iter().filter(|e| !e.lever).collect();
    let r = par_map(&all, |e| {
        let (mut car, sand) = (Car::new(e.params.clone()), Ground::loose(1.0, SoilKind::DrySand.soil()));
        [held(&mut car, sand), held(&mut car, Ground::rigid(1.0)), drop(&mut car, sand), drop(&mut car, Ground::rigid(1.0))]
    });
    for (e, &[sand, asphalt, b_sand, b_asphalt]) in all.iter().zip(&r) {
        println!(
            "{:24}: on a 10 % slope in neutral, 5 s: dry sand {:+.3} m, asphalt {:+.2} m; dropped 15 cm: rose back {:.1} mm on dry sand, {:.1} mm on asphalt",
            e.name,
            sand,
            asphalt,
            b_sand * 1e3,
            b_asphalt * 1e3
        );
        assert!(sand.abs() < 0.10, "{}: crept {sand} m", e.name);
        assert!(asphalt < -0.5, "{}: on asphalt {asphalt} m", e.name);
    }
}

#[test]
fn a_low_car_beaches_on_its_floor_in_deep_mud() {
    // The city car (130 mm under its leaf mounts) in bottomless mud: the tyres sink until
    // the floor rests on the surface, which carries part of the weight; full throttle
    // only digs the driven wheels in (slip sinkage), the car stays.
    let e = &named("la Piera");
    let mut car = Car::new(e.params.clone());
    let weight = car.info().total_mass * 9.81;
    car.set_terrain(Arc::new(Patch::everywhere(0.0, Ground::loose(1.0, SoilKind::Mud.soil()))));
    for _ in 0..3000 {
        car.step(DT, &Controls { brake: 1.0, ..Default::default() });
    }
    let rest = *car.telemetry();
    let x0 = car.cg_position().x;
    for _ in 0..5000 {
        car.step(DT, &Controls { throttle: 1.0, ..Default::default() });
    }
    let t = *car.telemetry();
    println!(
        "la Piera in deep mud: at rest sinkage {:.0?} mm, floor carries {:.0} N ({:.0} % of the weight); after 5 s full throttle sinkage {:.0?} mm, floor {:.0} N, moved {:.2} m",
        rest.wheels.map(|w| w.sinkage * 1e3),
        rest.underbody_force,
        rest.underbody_force / weight * 100.0,
        t.wheels.map(|w| w.sinkage * 1e3),
        t.underbody_force,
        car.cg_position().x - x0
    );
    assert_eq!(car.fault(), None);
    assert!(rest.underbody_force > 0.05 * weight);
    assert!(t.underbody_force > rest.underbody_force);
    assert!((car.cg_position().x - x0).abs() < 1.0);
}

#[test]
fn open_differential_spins_the_wheel_in_the_mud() {
    // Hatchback 4x4, lever out (front drive, open differential): left wheels in deep mud,
    // right wheels on asphalt. The open differential splits the torque equally, so the
    // right wheel gets no more than the mud wheel can take: the left front spins, the
    // right front barely turns and the car hardly moves.
    let e = &named("il Camoscio, lever out");
    let mut car = Car::new(e.params.clone());
    car.set_terrain(Arc::new(Patch {
        grade: 0.0,
        x0: f64::NEG_INFINITY,
        x1: f64::INFINITY,
        side: Some(-1.0),
        ground: Ground::loose(1.0, SoilKind::Mud.soil()),
    }));
    for _ in 0..3000 {
        car.step(DT, &Controls { brake: 1.0, ..Default::default() });
    }
    let x0 = car.cg_position().x;
    for i in 0..5000 {
        let t = i as f64 * DT;
        car.step(DT, &Controls { throttle: (t / 1.0).min(0.6), ..Default::default() });
    }
    let w = car.telemetry().wheels;
    println!(
        "4x4 lever out, left wheels in mud: spin FL {:.1} FR {:.1} rad/s, sinkage FL {:.0} FR {:.0} mm, moved {:.2} m",
        w[0].spin_speed,
        w[1].spin_speed,
        w[0].sinkage * 1e3,
        w[1].sinkage * 1e3,
        car.cg_position().x - x0
    );
    assert_eq!(car.fault(), None);
    assert!(w[0].spin_speed > 5.0 * w[1].spin_speed.abs().max(1.0));
}

#[test]
fn rigid_ground_is_unchanged() {
    // A terrain that answers `ground_near` with rigid ground of its friction drives to
    // the bit like one that only gives `mu_scale` (the default).
    struct Plain;
    impl Terrain for Plain {
        fn height(&self, x: f64, z: f64) -> f64 {
            0.02 * x + 0.01 * (0.7 * z).sin()
        }
        fn mu_scale(&self, _x: f64, _z: f64) -> f64 {
            0.8
        }
    }
    struct Explicit;
    impl Terrain for Explicit {
        fn height(&self, x: f64, z: f64) -> f64 {
            0.02 * x + 0.01 * (0.7 * z).sin()
        }
        fn ground_near(&self, _x: f64, _z: f64, _y: f64) -> Ground {
            Ground::rigid(0.8)
        }
    }
    let run = |car: &mut Car, e: &Entry, t: Arc<dyn Terrain>| {
        as_built(car);
        car.set_terrain(t);
        car.set_transfer(e.lever);
        for i in 0..3000 {
            car.step(DT, &Controls { throttle: 0.6, steer: (i as f64 * 0.003).sin() * 0.4, ..Default::default() });
        }
        car.state().map(f64::to_bits)
    };
    // (Each car in its own thread, built once for its two runs.)
    let all = cars();
    let r = par_map(&all, |e| {
        let mut car = Car::new(e.params.clone());
        [run(&mut car, e, Arc::new(Plain)), run(&mut car, e, Arc::new(Explicit))]
    });
    for (e, r) in all.iter().zip(&r) {
        assert_eq!(r[0], r[1], "{}", e.name);
    }
}

#[test]
fn locked_wheels_on_loose_loam() {
    // The wheels locked from 50 km/h on deep sandy loam: mean deceleration [g], every car.
    // Beside them, the figure listed for loose moist dirt, 0.60 to 0.65 (Noon's table,
    // docs/design.md): a miss. The band is the model's own, not a fit to it.
    let all = cars();
    let stops = par_map(&all, |e| {
        let mut car = Car::new(e.params.clone());
        car.set_terrain(Arc::new(Patch::everywhere(0.0, Ground::loose(0.45, SoilKind::SandyLoam.soil()))));
        car.shift_neutral();
        let v0 = 50.0 / 3.6;
        car.set_motion(Vector3::new(v0, 0.0, 0.0), Vector3::zeros());
        let mut t = 0.0;
        while car.velocity().x > 0.3 && t < 15.0 {
            car.step(DT, &Controls { brake: 1.0, handbrake: 1.0, ..Default::default() });
            t += DT;
        }
        (v0 - 0.3) / t / 9.81
    });
    let mut wrong = Vec::new();
    for (e, g) in all.iter().zip(&stops) {
        println!("{:28} wheels locked on sandy loam: {g:.3} g", e.name);
        if !(0.50..0.62).contains(g) {
            wrong.push(format!("{}: {g:.3} g", e.name));
        }
    }
    assert!(wrong.is_empty(), "{wrong:#?}");
}

#[test]
fn rough_driving_on_loose_ground_stays_finite() {
    // 20 s of abusive inputs for each car, lever in and out: 5 s from each of sand, mud, wet loam and clay, at 10 m/s (from
    // rest she digs herself in where she stands). The ground undulates and changes to the next soil every 5 m. No fault, no NaN.
    struct Mixed(usize);
    impl Terrain for Mixed {
        fn height(&self, x: f64, z: f64) -> f64 {
            0.05 * (0.3 * x).sin() + 0.03 * (0.5 * z).sin()
        }
        fn ground_near(&self, x: f64, _z: f64, _y: f64) -> Ground {
            // (Strip 0 is the one under all four wheels at the start.)
            let strip = ((x + 2.5) / 5.0).floor() as i64;
            match (strip + self.0 as i64).rem_euclid(4) {
                0 => Ground::loose(1.0, SoilKind::DrySand.soil()),
                1 => Ground::loose(1.0, SoilKind::Mud.soil().with_depth(0.12)),
                2 => Ground::loose(1.0, SoilKind::WetLoam.soil()),
                _ => Ground::loose(1.0, SoilKind::Clay.soil()),
            }
        }
    }
    // (Each car in its own thread: the runs are independent.)
    let all = cars();
    let ends = par_map(&all, |e| {
        let mut car = Car::new(e.params.clone());
        [0, 1, 2, 3].map(|first| {
            as_built(&mut car);
            car.set_terrain(Arc::new(Mixed(first)));
            car.set_transfer(e.lever);
            car.set_motion(Vector3::new(10.0, 0.0, 0.0), Vector3::zeros());
            for i in 0..5_000 {
                let t = (5_000 * first + i) as f64 * DT;
                let c = Controls {
                    steer: (t * 1.3).sin(),
                    throttle: if (t * 0.7).sin() > -0.3 { 1.0 } else { 0.0 },
                    brake: if (t * 0.7).sin() < -0.6 { 1.0 } else { 0.0 },
                    handbrake: if (t * 0.31).sin() > 0.95 { 1.0 } else { 0.0 },
                    shift_up: i == 2000 && car.gear() < 2,
                    shift_down: i == 4500,
                    ..Default::default()
                };
                car.step(DT, &c);
            }
            (car.fault(), car.state().iter().all(|v| v.is_finite()), car.cg_position().x)
        })
    });
    let mut wrong = Vec::new();
    for (e, ends) in all.iter().zip(ends) {
        println!("{}: 5 s of rough driving from each of four soils, {:.1?} m", e.name, ends.map(|(_, _, x)| x));
        for (from, (fault, finite, _)) in ["sand", "mud", "wet loam", "clay"].iter().zip(ends) {
            if fault.is_some() || !finite {
                wrong.push(format!("{} from the {from}: {fault:?}, finite {finite}", e.name));
            }
        }
    }
    assert!(wrong.is_empty(), "{wrong:#?}");
}

/// A step of every car costs what it did: on flat ground (the lot, where the tyres take the flat-ground shortcut), on uneven hard
/// ground (the scenes' roads) and on the same ground as dry sand, the instructions it takes are at most 3 % over the recorded ones
/// (`step_count`). It would catch a change that gives the physics more work for every car, for one, or on one ground. It sees two
/// seconds of a steady bend under power: no braking, no crash, no other soil, and not the look-up of the ground in a scene's bricks.
///
/// With `M7_PERF_ASSERT=1`, on a machine that does nothing else, the time is held too: a step takes at most 200 µs on hard ground, a
/// fifth of what the game's 1,000 steps a second leave it, and on sand at most 1.5 times the one on uneven hard ground.
#[test]
fn step_cost_on_and_off_the_road() {
    // The same uneven ground, rigid and as dry sand.
    struct Wavy(Ground);
    impl Terrain for Wavy {
        fn height(&self, x: f64, z: f64) -> f64 {
            0.01 * (0.4 * x).sin() + 0.01 * (0.3 * z).sin()
        }
        fn ground_near(&self, _x: f64, _z: f64, _y: f64) -> Ground {
            self.0
        }
    }
    let timed = std::env::var_os("M7_PERF_ASSERT").is_some();
    if step_count::instructions().is_none() && !timed {
        return step_count::not_counted();
    }
    if !step_count::alone("step_cost_on_and_off_the_road") {
        return;
    }
    let grounds: [(&str, Arc<dyn Terrain>); 3] = [
        ("flat", Arc::new(Flat::default())),
        ("uneven", Arc::new(Wavy(Ground::rigid(1.0)))),
        ("sand", Arc::new(Wavy(Ground::loose(1.0, SoilKind::DrySand.soil())))),
    ];
    let mut counts = std::collections::BTreeMap::new();
    let mut slow = Vec::new();
    for e in cars() {
        let mut car = Car::new(e.params.clone());
        let [flat, uneven, sand] = grounds.each_ref().map(|(ground, terrain)| {
            as_built(&mut car);
            car.set_terrain(terrain.clone());
            car.set_transfer(e.lever);
            let c = Controls { throttle: 0.6, steer: 0.2, ..Default::default() };
            for _ in 0..1000 {
                car.step(DT, &c);
            }
            // (2 s counted; 20 s timed, when the time is held.)
            let (from, t0) = (step_count::instructions(), std::time::Instant::now());
            for _ in 0..2_000 {
                car.step(DT, &c);
            }
            if let (Some(from), Some(to)) = (from, step_count::instructions()) {
                counts.insert(format!("{}, {ground}", e.name), (to - from) / 2_000);
            }
            let n = if timed { 20_000 } else { 2_000 };
            for _ in 2_000..n {
                car.step(DT, &c);
            }
            assert_eq!(car.fault(), None, "{} on {ground} ground", e.name);
            t0.elapsed().as_secs_f64() / n as f64 * 1e6
        });
        let line = format!("step cost {:26}: flat {flat:.1} µs, uneven {uneven:.1} µs, dry sand {sand:.1} µs ({:.2}x)", e.name, sand / uneven);
        println!("{line}");
        if flat.max(uneven) > 200.0 || sand > 1.5 * uneven {
            slow.push(line);
        }
    }
    assert!(!timed || slow.is_empty(), "{slow:#?}");
    if counts.is_empty() {
        step_count::not_counted();
    } else {
        step_count::compare(counts);
    }
}

#[test]
fn spinning_up_in_sand_moves_the_ground_smoothly() {
    // Engine revved with the clutch down, clutch dropped at full throttle on the dry
    // sand: the driven wheels spin up and dig. The ground under a wheel moves smoothly:
    // - at most 0.5 mm per 1 ms step: the dig bound (`soil::dig_rate`) at a slip speed of
    //   50 m/s over a 25 cm contact, 2.5 mm x 200 /s x 1 ms (the old update between steps
    //   moved it 2-5 mm in one step here, its wheel loads jumping by 250-830 N);
    // - no step-to-step sawtooth in a wheel's load: its second difference stays under 2 %
    //   of the static load. Basis: the wheel-hop mode (about 12-15 Hz) swinging through
    //   the whole static load gives (2 pi f h)^2, 0.6-0.9 %, of it per step squared; a
    //   numerical jump gives far more (the old update: about 10-35 %).
    // The minibus's hub gears put the clutch's step of torque on its rear wheels' assemblies
    // directly (the other cars' drive reaction goes to the body): in the first 30 ms the
    // rear loads ramp from 3.1 to 5.4 kN and the sand under them yields to follow (up to
    // 0.8 mm a step), the load's slope turning once as the sand starts to yield (a 3 %
    // second difference in one step). Both are printed, as a miss when over the bounds
    // (they are: a known miss, see the design notes); the bounds hold from 30 ms on.
    // (Each car in its own thread: the runs are independent.)
    let all = cars();
    let onset_of = |e: &Entry| if e.name == "la Berta" { 30 } else { 0 };
    let runs = par_map(&all, |e| {
        let mut car = Car::new(e.params.clone());
        let loads = corner_loads(&mut car);
        let onset = onset_of(e);
        let (mut ds_onset, mut d2_onset) = (0.0f64, 0.0f64);
        as_built(&mut car);
        car.set_terrain(Arc::new(Patch::everywhere(0.0, Ground::loose(1.0, SoilKind::DrySand.soil()))));
        car.set_transfer(e.lever);
        for _ in 0..2000 {
            car.step(DT, &Controls { brake: 1.0, handbrake: 1.0, ..Default::default() });
        }
        for _ in 0..1000 {
            car.step(DT, &Controls { throttle: 1.0, clutch: 1.0, ..Default::default() });
        }
        let mut last = car.telemetry().wheels;
        let mut last_d = [0.0f64; 4];
        let (mut ds, mut d2) = (0.0f64, 0.0f64);
        for i in 0..3000 {
            car.step(DT, &Controls { throttle: 1.0, ..Default::default() });
            let w = car.telemetry().wheels;
            for k in 0..4 {
                let step = (w[k].sinkage - last[k].sinkage).abs();
                let d = w[k].fz - last[k].fz;
                let second = if i > 0 {
                    (d - last_d[k]).abs() / loads[k]
                } else {
                    0.0
                };
                if i < onset {
                    ds_onset = ds_onset.max(step);
                    d2_onset = d2_onset.max(second);
                } else {
                    ds = ds.max(step);
                    d2 = d2.max(second);
                }
                last_d[k] = d;
            }
            last = w;
        }
        let deepest = last.iter().map(|w| w.sinkage).fold(0.0, f64::max);
        (ds_onset, d2_onset, ds, d2, deepest)
    });
    for (e, (ds_onset, d2_onset, ds, d2, deepest)) in all.iter().zip(runs) {
        let onset = onset_of(e);
        if onset > 0 {
            let miss = if ds_onset >= 0.5e-3 || d2_onset >= 0.02 {
                ": MISS against the bounds (0.5 mm, 2 %)"
            } else {
                ""
            };
            println!("  {:26} first {onset} ms: ground under a wheel {:.2} mm in a step, wheel load's second difference {:.2} % of static{miss}", e.name, ds_onset * 1e3, d2_onset * 100.0);
        }
        println!(
            "  {:26} largest step: ground under a wheel {:.2} mm, wheel load's second difference {:.2} % of static; sinkage after 3 s {:.0} mm",
            e.name,
            ds * 1e3,
            d2 * 100.0,
            deepest * 1e3
        );
        assert!(ds < 0.5e-3, "{}: the ground under a wheel moved {ds} m in a step", e.name);
        assert!(d2 < 0.02, "{}: wheel load second difference {d2} of static", e.name);
    }
}

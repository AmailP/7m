//! Guard-rail hits with every car: on flat ground (also with the rail standing lower than
//! the car's ground, as on a road falling towards its rail) and against a made-up road's own
//! wall. A side hit is taken by the body's
//! side, never by its floor resting on the beam, and the car stays on the road side of the
//! rail. A car coming down onto a rail, a concrete barrier or a low wall rests on it.

use crate::cars::CarKind;
use crate::controls::shaping::RawInput;
use crate::layout::{Layout, Obstacle, ObstacleGrid, ObstacleKind, Shape, BARRIER_Y, RAIL_BEAM};
use crate::scene::RoadScene;
use crate::sim::{Sim, DT};
use m7_physics::nalgebra::{UnitQuaternion, Vector3};
use m7_physics::{Car, Composite};
use std::sync::Arc;

const KINDS: [CarKind; CarKind::ALL.len()] = CarKind::ALL;

pub(crate) fn none() -> RawInput {
    RawInput {
        direct_pedals: true,
        direct_steer: true,
        ..Default::default()
    }
}

/// The car of `kind` in neutral, on the sim's terrain.
fn car_of(sim: &mut Sim, kind: CarKind) {
    sim.set_car(0, kind);
    let mut p = sim.cars[0].car.params().clone();
    p.start_gear = 0;
    sim.cars[0].car = Car::new(p);
    sim.cars[0].car.set_terrain(sim.terrain.clone());
}

/// What a hit did.
#[derive(Debug, Default)]
struct Hit {
    impact_kmh: f64,
    /// Lateral kinetic energy towards the rail at the first contact [kJ].
    lateral_kj: f64,
    /// Largest force on the body's floor (the body resting on the beam) [kN].
    floor_kn: f64,
    /// Largest distance of the CG past the rail line, and where it ends [m].
    cg_past: f64,
    end_past: f64,
    /// Speed away from the road side at the end [km/h] (positive: going on through).
    end_out_kmh: f64,
    final_kmh: f64,
    rail_m: f64,
    /// Largest contact force pushing the car away from the road side, across the rail
    /// line [kN] (a contact that flipped to the rail's far side).
    out_kn: f64,
    faults: u32,
}

/// Run until 0.6 s after the contact or `secs`; `past(x, z)` is the signed distance past
/// the rail line and `out` the unit ground direction away from the road.
fn run(sim: &mut Sim, secs: f64, past: impl Fn([f64; 2]) -> f64, out: [f64; 2]) -> Hit {
    let mut h = Hit {
        cg_past: f64::NEG_INFINITY,
        ..Default::default()
    };
    sim.cars[0].stats = Default::default();
    let mass = sim.cars[0].car.info().total_mass;
    let (mut first, mut last) = (None, 0);
    for i in 0..(secs / DT) as usize {
        sim.tick(&none());
        let v = sim.cars[0].car.velocity();
        if sim.cars[0].stats.active > 0 {
            if first.is_none() {
                first = Some(i);
                h.impact_kmh = v.norm() * 3.6;
                let vl = v.x * out[0] + v.z * out[1];
                h.lateral_kj = 0.5 * mass * vl * vl / 1e3;
            }
            if sim.cars[0].stats.force > 500.0 {
                last = i;
            }
        }
        for c in sim.cars[0].contacts_debug() {
            if c.piece == 0 && c.face == 5 {
                h.floor_kn = h.floor_kn.max(c.force.norm() / 1e3);
            }
            h.out_kn = h
                .out_kn
                .max((c.force.x * out[0] + c.force.z * out[1]) / 1e3);
        }
        let cg = sim.cars[0].car.cg_position();
        h.cg_past = h.cg_past.max(past([cg.x, cg.z]));
        if sim.cars[0].faults > 0 || (first.is_some() && i > last + 600) {
            break;
        }
    }
    let (cg, v) = (sim.cars[0].car.cg_position(), sim.cars[0].car.velocity());
    h.end_past = past([cg.x, cg.z]);
    h.end_out_kmh = (v.x * out[0] + v.z * out[1]) * 3.6;
    h.final_kmh = v.x.hypot(v.z) * 3.6;
    h.rail_m = crate::contact::max_rail_deflection(&sim.changes);
    h.faults = sim.cars[0].faults;
    assert!(first.is_some(), "never touched the rail");
    h
}

fn show(name: &str, h: &Hit) {
    eprintln!(
        "{name}: hit {:.0} km/h, lateral {:.0} kJ | floor on the beam {:.0} kN | outward {:.1} kN | CG past the rail line at most {:+.2} m, at the end {:+.2} m going out at {:+.1} km/h | final {:.0} km/h | rail {:.2} m",
        h.impact_kmh, h.lateral_kj, h.floor_kn, h.out_kn, h.cg_past, h.end_past, h.end_out_kmh, h.final_kmh, h.rail_m
    );
}

/// A straight rail of 1 m pieces along X at z = 0 on flat ground, its base `base` m above
/// the car's ground; the car from z < 0 at `kmh`, heading `angle` degrees into it.
fn flat(kind: CarKind, kmh: f64, angle: f64, base: f64) -> Hit {
    let mut sim = flat_sim(kind, kmh, angle, base, |_| false);
    run(&mut sim, 3.0, |p| p[1], [0.0, 1.0])
}

/// `flat`'s rail and car, before the hit. The pieces `turned` names are built the other
/// way round (from their far end back), as a rail line drawn against the others is.
pub(crate) fn flat_sim(kind: CarKind, kmh: f64, angle: f64, base: f64, turned: fn(usize) -> bool) -> Sim {
    let obstacles: Vec<Obstacle> = (0..300)
        .map(|k| {
            let (a, b) = ([-150.0 + k as f64, 0.0], [-149.0 + k as f64, 0.0]);
            let (a, b) = if turned(k) { (b, a) } else { (a, b) };
            Obstacle {
                shape: Shape::Segment {
                    a,
                    b,
                    r: 0.12,
                    y: [RAIL_BEAM[0] + base, RAIL_BEAM[1] + base],
                },
                kind: ObstacleKind::Rail,
            }
        })
        .collect();
    let mut sim = Sim::new();
    sim.layout = Layout {
        grid: Some(ObstacleGrid::build(&obstacles)),
        obstacles,
        ..Default::default()
    };
    sim.terrain = Arc::new(Composite::new(0.0, &[]));
    sim.cones.clear();
    car_of(&mut sim, kind);
    let a = angle.to_radians();
    let (x0, x1, z0, z1, _) = kind.shape().pieces[0];
    let reach = [(x0, z0), (x0, z1), (x1, z0), (x1, z1)]
        .iter()
        .map(|&(x, z)| x * a.sin() + z * a.cos())
        .fold(f64::NEG_INFINITY, f64::max);
    sim.teleport(0, [0.0, -(0.12 + reach + 0.3)], -a);
    sim.cars[0]
        .car
        .set_motion(Vector3::new(kmh / 3.6, 0.0, 0.0), Vector3::zeros());
    sim
}

/// Contained along the rail:
/// - no physics fault, and the body's floor never bears on the beam (the hits are side
///   hits);
/// - no contact pushes the car across the rail line (a contact on the far side): at most
///   2 kN outward, a tenth of the rail's first plateau (20 kN), for friction at an angle;
/// - the CG never further past the undeflected rail line than the rail was pushed back
///   (the body's side, half a width outside the CG, stays against the bent beam);
/// - at the end on the road side, leaving along the rail: moving away from the road at
///   most 5 % of its speed (within 3 degrees of the rail; glancing hits leave along it).
fn check(name: &str, h: &Hit) {
    show(name, h);
    assert_eq!(h.faults, 0, "{name}: physics fault");
    assert!(h.floor_kn == 0.0, "{name}: the body rode on the beam");
    assert!(
        h.out_kn < 2.0,
        "{name}: pushed across the rail ({:.1} kN)",
        h.out_kn
    );
    assert!(
        h.cg_past < h.rail_m,
        "{name}: CG {:.2} m past the rail line, rail pushed back {:.2} m",
        h.cg_past,
        h.rail_m
    );
    assert!(
        h.end_past < 0.0 && h.end_out_kmh < 0.05 * h.final_kmh,
        "{name}: went through the rail"
    );
}

/// Every car sliding along a rail of 1 m pieces (a contact passed from piece to piece and
/// kept on its side) at 100 and 130 km/h, 15 and 20 degrees, and at 25 degrees into a rail
/// standing 0.15 m lower than the car's ground (the low side of a road with 3-5 %
/// crossfall seen from the middle of the lane).
///
/// On the code before the fix of the top contact (9e24c20) 12 rows failed, all
/// hatchbacks, all with the floor bearing on the beam: the lower rail for all three (the
/// cup hatchback's CG also went past the rail), and on the level rail the hatchback 4x4 at
/// 100/20, 130/15, 130/20, the city car at 100/20, 130/15 and the cup hatchback at 130/20.
/// The roadster's rows (body centre well below the beam's top) and the rest are plain
/// containment checks.
#[test]
fn rail_side_hits_every_car_and_a_lower_rail() {
    let hits = [
        (100.0, 15.0, 0.0),
        (100.0, 20.0, 0.0),
        (130.0, 15.0, 0.0),
        (130.0, 20.0, 0.0),
        (100.0, 25.0, -0.15),
        (130.0, 25.0, -0.15),
    ];
    // (Every hit in its own thread: the runs are independent.)
    let jobs: Vec<_> = KINDS
        .iter()
        .flat_map(|&kind| hits.map(|(kmh, angle, base)| (kind, kmh, angle, base)))
        .collect();
    let mut runs = crate::par::par_map(&jobs, |&(kind, kmh, angle, base)| {
        flat(kind, kmh, angle, base)
    })
    .into_iter();
    for kind in KINDS {
        for (kmh, angle, base) in hits {
            let h = runs.next().unwrap();
            check(
                &format!("{kind:?} {kmh} km/h {angle} deg, rail base {base:+.2} m"),
                &h,
            );
        }
    }
}

/// Every car dropped flat from 0.3 m above the top of a guard rail, a concrete barrier and
/// a low garden wall (0.5 m), across it (the line under the car's middle, at right angles
/// to it): the floor rests on the top, and the car is not thrown sideways (no deep side
/// contact): its ground speed stays below what the 0.3 m fall gives (2.4 m/s).
#[test]
fn cars_dropped_across_a_rail_a_barrier_and_a_low_wall_rest_on_them() {
    for (what, kind, r, y) in [
        ("rail", ObstacleKind::Rail, 0.12, RAIL_BEAM),
        ("barrier", ObstacleKind::Barrier, 0.35, BARRIER_Y),
        ("low wall", ObstacleKind::Wall, 0.15, [-0.5, 0.5]),
    ] {
        let obstacles: Vec<Obstacle> = (0..20)
            .map(|k| Obstacle {
                shape: Shape::Segment {
                    a: [-10.0 + k as f64, 0.0],
                    b: [-9.0 + k as f64, 0.0],
                    r,
                    y,
                },
                kind,
            })
            .collect();
        // (Each car in its own thread: the runs are independent.)
        let runs = crate::par::par_map(&KINDS, |&car| {
            let mut sim = Sim::new();
            sim.layout = Layout {
                grid: Some(ObstacleGrid::build(&obstacles)),
                obstacles: obstacles.clone(),
                ..Default::default()
            };
            sim.terrain = Arc::new(Composite::new(0.0, &[]));
            sim.cones.clear();
            car_of(&mut sim, car);
            let floor = car.shape().piece_y[0].0;
            let rot =
                UnitQuaternion::from_axis_angle(&Vector3::y_axis(), std::f64::consts::FRAC_PI_2);
            sim.cars[0]
                .car
                .set_pose(Vector3::new(0.0, y[1] + 0.3 - floor, 0.0), rot);
            sim.cars[0]
                .car
                .set_motion(Vector3::zeros(), Vector3::zeros());
            sim.cars[0].stats = Default::default();
            let (mut floor_kn, mut ground) = (0.0f64, 0.0f64);
            for _ in 0..2000 {
                sim.tick(&none());
                for c in sim.cars[0].contacts_debug() {
                    if c.piece == 0 && c.face == 5 {
                        floor_kn = floor_kn.max(c.force.y / 1e3);
                    }
                }
                let v = sim.cars[0].car.velocity();
                ground = ground.max(v.x.hypot(v.z));
                if sim.cars[0].faults > 0 {
                    break;
                }
            }
            (sim.cars[0].faults, floor_kn, ground)
        });
        for (car, (faults, floor_kn, ground)) in KINDS.into_iter().zip(runs) {
            let name = format!("{car:?} dropped across a {what}");
            eprintln!(
                "{name}: floor on the top {floor_kn:.1} kN, ground speed at most {ground:.2} m/s"
            );
            assert_eq!(faults, 0, "{name}: physics fault");
            assert!(floor_kn > 0.0, "{name}: the floor never rested on the top");
            assert!(ground < 2.4, "{name}: thrown sideways at {ground:.2} m/s");
        }
    }
}

/// Every car driven head-on and at 45 degrees into a wall that holds 3 m of ground over a
/// street, coasting in neutral from 8 m out at 6, 10, 15 and 22 m/s. The wall's top and the
/// earth behind it are felt as ground: a body point pressed past the wall's face is pushed back
/// out across it, and the car stops against the wall instead of being thrown up it. Regression
/// band: the centre of mass rises under 1.2 m (0.04-0.27 m at a wall 3.7 m high; pushed straight
/// up by the wall's height, cars rose 2-48 m) and the car ends upright.
#[test]
fn a_car_driven_into_a_wall_stops_against_it() {
    let mut sim = Sim::on(&RoadScene::made(crate::made::town()));
    let m = crate::made::middle(crate::made::cell());
    // (the town's wall runs north to south 294 m east of its middle; into it from the street)
    let n = [1.0f64, 0.0];
    let at = [m[0] + 294.0 - 8.0, m[1] - 310.0];
    let c = std::f64::consts::FRAC_1_SQRT_2;
    let oblique = [c * (n[0] - n[1]), c * (n[0] + n[1])];
    for kind in KINDS {
        for (h, how) in [(n, "head-on"), (oblique, "at 45 deg")] {
            for v in [6.0, 10.0, 15.0, 22.0] {
                car_of(&mut sim, kind);
                let ground = sim.terrain.height_near(at[0], at[1], 1e9);
                sim.teleport_level(0, at, (-h[1]).atan2(h[0]), ground);
                for _ in 0..1500 {
                    sim.tick(&none());
                }
                sim.cars[0].contact_state = Default::default();
                sim.changes.clear();
                sim.cars[0]
                    .car
                    .set_motion(Vector3::new(v, 0.0, 0.0), Vector3::zeros());
                let y0 = sim.cars[0].car.cg_position().y;
                let mut rise = 0.0f64;
                let name = format!("{kind:?} {how} into the wall at {v} m/s");
                for _ in 0..(4.0 / DT) as usize {
                    sim.tick(&none());
                    assert!(
                        sim.cars[0].fault.is_none() && sim.cars[0].car.fault().is_none(),
                        "{name}: physics fault"
                    );
                    rise = rise.max(sim.cars[0].car.cg_position().y - y0);
                }
                let up = (sim.cars[0].car.chassis_pose().rotation * Vector3::y()).y;
                println!(
                    "{name}: centre of mass rose at most {rise:.2} m; ends with body up.y {up:.2}"
                );
                assert!(rise < 1.2, "{name}: thrown up {rise:.2} m");
                assert!(up > 0.9, "{name}: ended tipped (up.y {up:.2})");
            }
        }
    }
}

/// What a run into the wall did: how high the centre of mass rose above its start and how far
/// it fell under it [m], how upright the body ends, and whether the physics failed.
struct IntoWall {
    rise: f64,
    dip: f64,
    up: f64,
    fault: bool,
}

/// `kind` coasting in neutral from 8 m out into the town's 3.7 m wall at `v` m/s, head-on or at
/// 45 degrees (`oblique`), for 4 s.
fn into_the_wall(sim: &mut Sim, kind: CarKind, v: f64, oblique: bool) -> IntoWall {
    let m = crate::made::middle(crate::made::cell());
    let at = [m[0] + 294.0 - 8.0, m[1] - 310.0];
    car_of(sim, kind);
    let ground = sim.terrain.height_near(at[0], at[1], 1e9);
    let yaw = if oblique { -std::f64::consts::FRAC_PI_4 } else { 0.0 };
    sim.teleport_level(0, at, yaw, ground);
    for _ in 0..1500 {
        sim.tick(&none());
    }
    sim.cars[0].contact_state = Default::default();
    sim.changes.clear();
    sim.cars[0].car.set_motion(Vector3::new(v, 0.0, 0.0), Vector3::zeros());
    let y0 = sim.cars[0].car.cg_position().y;
    let mut run = IntoWall { rise: 0.0, dip: 0.0, up: 1.0, fault: false };
    for _ in 0..(4.0 / DT) as usize {
        sim.tick(&none());
        let y = sim.cars[0].car.cg_position().y - y0;
        run.rise = run.rise.max(y);
        run.dip = run.dip.max(-y);
        run.fault |= sim.cars[0].fault.is_some() || sim.cars[0].car.fault().is_some();
    }
    run.up = (sim.cars[0].car.chassis_pose().rotation * Vector3::y()).y;
    run
}

/// Every car head-on and at 45 degrees into the same wall at 24, 26 and 30 m/s, fast enough
/// that the front wheels' hubs get behind its face. The wall's top is not ground under such a
/// wheel: it is pushed back out through the face (`Model::contact`), so the car is not thrown up
/// the wall and its physics holds. (Pushed straight up by the wall's top, la Scheggia rose
/// 1.07 m at 24 m/s and ended on her roof, other cars rose up to 2.2 m at 30 m/s, and la Piera's
/// physics failed from 26 m/s.) Band: the one of `a_car_driven_into_a_wall_stops_against_it`,
/// and no centre of mass falls by the smallest wheel's radius (25 cm: the front axle keeps no
/// road to stand on once both its wheels are behind the face).
#[test]
fn a_wheel_behind_a_walls_face_does_not_throw_the_car_up() {
    let mut sim = Sim::on(&RoadScene::made(crate::made::town()));
    let mut bad = Vec::new();
    for kind in KINDS {
        for oblique in [false, true] {
            for v in [24.0, 26.0, 30.0] {
                let r = into_the_wall(&mut sim, kind, v, oblique);
                let how = if oblique { "at 45 deg" } else { "head-on" };
                let line = format!(
                    "{kind:?} {how} at {v} m/s: rose {:.2} m, fell {:.2} m, ends with body up.y {:.2}, fault {}",
                    r.rise, r.dip, r.up, r.fault
                );
                println!("{line}");
                if r.fault || r.rise >= 1.2 || r.up <= 0.9 || r.dip >= 0.25 {
                    bad.push(line);
                }
            }
        }
    }
    assert!(bad.is_empty(), "{bad:#?}");
}

/// A car put down off the road beside a bridge deck (`Sim::teleport_level` with no road
/// level, as `--at` does off the road), its nose under the deck: its wheels and body points
/// ask for the ground at their own height, so it is set on the ground under the deck, not
/// lifted onto the deck over it. Three places along a deck 15 m over a valley, a metre beside
/// its edge, every car, the first on the valley's side. A car is put down level, so on a slope its
/// uphill side stands it higher: it is lifted by what the ground under its wheels and its body asks
/// for (0.52-0.67 m at the first place, under a deck 5.2 m up), to 5 cm, and by nothing more (asking at the top level, a corner under the deck found the
/// deck and the car was lifted by its height).
#[test]
fn reset_beside_a_bridge_deck_stays_on_the_ground() {
    let mut sim = Sim::on(&RoadScene::made(crate::made::country()));
    let t = crate::made::country().1.clone();
    // (the lowest ground: under a deck, the valley)
    let under = |x: f64, z: f64| t.level_height(x, z, -1e9);
    let deck_over = |x: f64, z: f64| {
        t.level_at(x, z)
            .map(|l| l - under(x, z))
            .filter(|&h| h > 4.0)
    };
    // (heading `yaw`: forward is (cos, -sin) in (x, z))
    let ahead = |p: [f64; 2], yaw: f64, d: f64| [p[0] + d * yaw.cos(), p[1] - d * yaw.sin()];
    // (centre, yaw facing the deck, the deck's height over the ground under the nose)
    let mut spots: Vec<([f64; 2], f64, f64)> = Vec::new();
    'roads: for ri in 0..t.road_count() {
        let end = t.samples(ri).last().map_or(0.0, |q| q.s);
        let mut s = 0.0;
        while s <= end {
            let (c, ry, _) = t.road_point(ri, s, 0.0);
            if deck_over(c[0], c[1]).is_some() {
                for side in [1.0f64, -1.0] {
                    let at = |e: f64| t.road_point(ri, s, side * e).0;
                    let mut e = 0.0;
                    while e < 20.0 && t.level_at(at(e)[0], at(e)[1]).is_some() {
                        e += 0.25;
                    }
                    let p = at(e + 1.0);
                    if e >= 20.0 || t.level_at(p[0], p[1]).is_some() {
                        continue;
                    }
                    for yaw in [
                        ry + std::f64::consts::FRAC_PI_2,
                        ry - std::f64::consts::FRAC_PI_2,
                    ] {
                        let nose = ahead(p, yaw, 1.8);
                        if let Some(h) = deck_over(nose[0], nose[1]) {
                            spots.push((p, yaw, h));
                            if spots.len() == 3 {
                                break 'roads;
                            }
                            s += 40.0;
                        }
                    }
                }
            }
            s += 2.0;
        }
    }
    assert_eq!(spots.len(), 3, "decks found on the route");
    for kind in KINDS {
        for &(p, yaw, h) in &spots {
            car_of(&mut sim, kind);
            let cg0 = sim.cars[0].car.cg_position().y;
            sim.teleport_level(0, p, yaw, f64::INFINITY);
            let ground = under(p[0], p[1]);
            let car = &sim.cars[0].car;
            // (over its rest height on the ground under its centre)
            let lift = car.cg_position().y - (cg0 + ground);
            // (how much the ground under the deck asks for: what a wheel's stands over the
            // centre's, or what a point of the body would be in it)
            let pose = car.chassis_pose();
            let wheels = (0..4).map(|i| car.wheel_pose(i).translation.vector).map(|w| under(w.x, w.z) - ground);
            let body = car.frame_nodes().iter().map(|n| pose * n).map(|n| under(n.x, n.z) - (n.y - lift));
            let (wheels, body) = (wheels.fold(0.0, f64::max), body.fold(0.0, f64::max));
            let asked = wheels.max(body);
            let (nose, tail) = (ahead(p, yaw, 1.8), ahead(p, yaw, -1.8));
            println!(
                "{kind:?} at ({:.1}, {:.1}), the deck {h:.1} m over the ground under its nose: lifted {lift:.3} m, the ground asks for {wheels:.3} m by its wheels and {body:.3} m by its body (the ground under nose and tail {:+.2} / {:+.2} m from under the centre)",
                p[0],
                p[1],
                under(nose[0], nose[1]) - ground,
                under(tail[0], tail[1]) - ground
            );
            assert!(lift < asked + 0.05, "{kind:?} at {p:?}: lifted {lift:.2} m, the ground asks for {asked:.2} m");
        }
    }
}

/// `flat_sim` with a car more for each of `behind`, that many metres before the first on its
/// line, at its speed.
fn flat_cars(kmh: f64, angle: f64, behind: &[f64]) -> Sim {
    let mut sim = flat_sim(CarKind::Camoscio, kmh, angle, 0.0, |_| false);
    let a = angle.to_radians();
    let p = sim.cars[0].car.chassis_pose().translation;
    for (i, d) in behind.iter().enumerate() {
        let car = crate::sim_car::SimCar::new(
            CarKind::Camoscio,
            sim.terrain.clone(),
            crate::controls::settings::Settings::fixture(),
        );
        sim.cars.push(car);
        sim.teleport(i + 1, [p.x - d * a.cos(), p.z - d * a.sin()], -a);
        sim.cars[i + 1]
            .car
            .set_motion(Vector3::new(kmh / 3.6, 0.0, 0.0), Vector3::zeros());
    }
    sim
}

/// The rail is one for all the cars: the second and the third meet it as the ones before left
/// it, and it is bent as if each had come in a drive of its own to a rail so bent.
#[test]
fn two_and_three_cars_meet_one_rail() {
    use crate::changes::At;
    let deepest = |sim: &Sim| crate::contact::max_rail_deflection(&sim.changes);
    let mut one = flat_cars(100.0, 25.0, &[]);
    let mut many = [
        flat_cars(100.0, 25.0, &[60.0]),
        flat_cars(100.0, 25.0, &[60.0, 120.0]),
    ];
    // The first car's hit, the others still on their way: the same rail to the bit.
    for sim in many.iter_mut().chain([&mut one]) {
        for _ in 0..1500 {
            sim.tick(&none());
        }
    }
    let bends = |sim: &Sim| {
        sim.changes
            .bends()
            .map(|(r, q)| (r, q.to_bits()))
            .collect::<Vec<_>>()
    };
    assert!(deepest(&one) > 0.2);
    for sim in &many {
        assert!(sim.cars[1].contacts.is_empty() && bends(sim) == bends(&one));
    }
    let hit = one.changes.seq();
    for (n, sim) in many.iter_mut().enumerate() {
        let read = sim.changes.seq();
        let mut left = Vec::new();
        for car in 1..n + 2 {
            left.push(deepest(sim));
            let mut touched = false;
            for _ in 0..2300 {
                sim.tick(&none());
                touched |= !sim.cars[car].contacts.is_empty();
            }
            assert!(touched, "car {car} met the rail");
        }
        assert!(deepest(sim) >= left[0], "never straighter");
        eprintln!(
            "{} cars: the rail bent {left:.3?}, then {:.3} m",
            n + 2,
            deepest(sim)
        );
        // A second reader of the list is told what the later cars added.
        assert!(sim.changes.since(read).unwrap().next().is_some() && sim.changes.seq() > hit);
        // As it was after the first car.
        for (r, _) in one.changes.bends() {
            for k in 0..3 {
                assert_eq!(
                    sim.changes.bend(r, k, At::Tick(1500)),
                    one.changes.bend(r, k, At::Now)
                );
            }
        }
        assert_eq!(
            sim.changes
                .bends()
                .filter(|(r, _)| (0..3).any(|k| sim.changes.bend(*r, k, At::Tick(0)) != 0.0))
                .count(),
            0,
            "straight before the hit"
        );
    }
    // The second car goes as one alone does to a rail bent so before, and not as one alone
    // to a straight rail.
    let alone = |bent: bool| {
        let mut sim = flat_cars(100.0, 25.0, &[60.0]);
        let second = sim.cars.remove(1);
        sim.cars[0] = second;
        if bent {
            for id in one.changes.since(0).unwrap() {
                sim.changes.put(id, *one.changes.get(id, At::Now).unwrap());
            }
        }
        for _ in 0..1500 + 2300 {
            sim.tick(&none());
        }
        sim.cars[0].car.chassis_pose()
    };
    let second = many[0].cars[1].car.chassis_pose();
    assert_eq!(second, alone(true));
    assert_ne!(second, alone(false));
}

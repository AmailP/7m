//! Guard-rail hits with every car: on flat ground (also with the rail standing lower than
//! the car's ground, as on a road falling towards its rail) and on the stretch of
//! tusa-cefalu where the owner went through a rail in the cup hatchback (s 21300-21960,
//! ignored: needs the baked scene, `-- --ignored`). A side hit is taken by the body's
//! side, never by its floor resting on the beam, and the car stays on the road side of the
//! rail. A car coming down onto a rail, a concrete barrier or a low wall rests on it.

use crate::cars::CarKind;
use crate::layout::{Layout, Obstacle, ObstacleGrid, ObstacleKind, Shape, BARRIER_Y, RAIL_BEAM};
use crate::scene::SceneId;
use crate::shaping::RawInput;
use crate::sim::{Sim, DT};
use m7_physics::nalgebra::{UnitQuaternion, Vector3};
use m7_physics::{Car, Composite};
use std::sync::Arc;

const KINDS: [CarKind; CarKind::ALL.len()] = CarKind::ALL;

fn none() -> RawInput {
    RawInput {
        direct_pedals: true,
        direct_steer: true,
        ..Default::default()
    }
}

/// The car of `kind` in neutral, on the sim's terrain.
fn car_of(sim: &mut Sim, kind: CarKind) {
    sim.set_car(kind);
    let mut p = sim.car.params().clone();
    p.start_gear = 0;
    sim.car = Car::new(p);
    sim.car.set_terrain(sim.terrain.clone());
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
    sim.stats = Default::default();
    let mass = sim.car.info().total_mass;
    let (mut first, mut last) = (None, 0);
    for i in 0..(secs / DT) as usize {
        sim.tick(&none());
        let v = sim.car.velocity();
        if sim.stats.active > 0 {
            if first.is_none() {
                first = Some(i);
                h.impact_kmh = v.norm() * 3.6;
                let vl = v.x * out[0] + v.z * out[1];
                h.lateral_kj = 0.5 * mass * vl * vl / 1e3;
            }
            if sim.stats.force > 500.0 {
                last = i;
            }
        }
        for c in sim.contacts_debug() {
            if c.piece == 0 && c.face == 5 {
                h.floor_kn = h.floor_kn.max(c.force.norm() / 1e3);
            }
            h.out_kn = h
                .out_kn
                .max((c.force.x * out[0] + c.force.z * out[1]) / 1e3);
        }
        let cg = sim.car.cg_position();
        h.cg_past = h.cg_past.max(past([cg.x, cg.z]));
        if sim.faults > 0 || (first.is_some() && i > last + 600) {
            break;
        }
    }
    let (cg, v) = (sim.car.cg_position(), sim.car.velocity());
    h.end_past = past([cg.x, cg.z]);
    h.end_out_kmh = (v.x * out[0] + v.z * out[1]) * 3.6;
    h.final_kmh = v.x.hypot(v.z) * 3.6;
    h.rail_m = sim.contact_state.max_rail_deflection();
    h.faults = sim.faults;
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
    let obstacles: Vec<Obstacle> = (0..300)
        .map(|k| Obstacle {
            shape: Shape::Segment {
                a: [-150.0 + k as f64, 0.0],
                b: [-149.0 + k as f64, 0.0],
                r: 0.12,
                y: [RAIL_BEAM[0] + base, RAIL_BEAM[1] + base],
            },
            kind: ObstacleKind::Rail,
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
    sim.teleport([0.0, -(0.12 + reach + 0.3)], -a);
    sim.car
        .set_motion(Vector3::new(kmh / 3.6, 0.0, 0.0), Vector3::zeros());
    run(&mut sim, 3.0, |p| p[1], [0.0, 1.0])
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
            sim.car
                .set_pose(Vector3::new(0.0, y[1] + 0.3 - floor, 0.0), rot);
            sim.car.set_motion(Vector3::zeros(), Vector3::zeros());
            sim.stats = Default::default();
            let (mut floor_kn, mut ground) = (0.0f64, 0.0f64);
            for _ in 0..2000 {
                sim.tick(&none());
                for c in sim.contacts_debug() {
                    if c.piece == 0 && c.face == 5 {
                        floor_kn = floor_kn.max(c.force.y / 1e3);
                    }
                }
                let v = sim.car.velocity();
                ground = ground.max(v.x.hypot(v.z));
                if sim.faults > 0 {
                    break;
                }
            }
            (sim.faults, floor_kn, ground)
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

/// The cup hatchback into the rails of s 21300-21960 (all on the left of the road, west
/// of the 4.9 m lane edge, on a road with up to 6 % crossfall), heading west at 100 and
/// 130 km/h, 15-25 degrees to the rail: redirected along it each time. Needs the baked
/// scene: `cargo test --release -p m7-app rail_owner -- --ignored`.
#[test]
#[ignore]
fn rail_owner_stretch_s21300_to_21960() {
    let mut sim = Sim::new();
    sim.set_scene(SceneId::TusaCefalu)
        .expect("tusa-cefalu baked (M7_SCENES)");
    let road = sim.road.clone().unwrap();
    let t = &road.terrain;
    let near_s = |p: &[f64; 3]| t.nearest_on(0, p[0], p[2]).map(|x| (x.0, x.1));
    for s_hit in [21350.0, 21430.0, 21720.0, 21800.0, 21900.0, 21940.0] {
        // The rail vertex nearest the station on the left of the road, its direction
        // (with s) and the normal towards the road.
        let (l, k) = road
            .scene
            .rails
            .iter()
            .flat_map(|l| (0..l.pts.len()).map(move |k| (l, k)))
            .filter(|(l, k)| near_s(&l.pts[*k]).is_some_and(|(_, d)| (-7.0..-3.0).contains(&d)))
            .min_by(|x, y| {
                let sx = near_s(&x.0.pts[x.1]).unwrap().0;
                let sy = near_s(&y.0.pts[y.1]).unwrap().0;
                (sx - s_hit).abs().total_cmp(&(sy - s_hit).abs())
            })
            .expect("a rail on the stretch");
        let (k0, k1) = (k.saturating_sub(1), (k + 1).min(l.pts.len() - 1));
        let p = [l.pts[k][0], l.pts[k][2]];
        let mut u = [l.pts[k1][0] - l.pts[k0][0], l.pts[k1][2] - l.pts[k0][2]];
        let ul = u[0].hypot(u[1]);
        u = [u[0] / ul, u[1] / ul];
        if near_s(&l.pts[k1]).unwrap().0 < near_s(&l.pts[k0]).unwrap().0 {
            u = [-u[0], -u[1]];
        }
        // Left of the road: the road is to the right of the rail's direction with s.
        let n = [-u[1], u[0]];
        for (kmh, angle) in [
            (100.0, 15.0),
            (100.0, 20.0),
            (100.0, 25.0),
            (130.0, 15.0),
            (130.0, 20.0),
        ] {
            car_of(&mut sim, CarKind::CupHatchback);
            let a = f64::to_radians(angle);
            let h = [
                -u[0] * a.cos() - n[0] * a.sin(),
                -u[1] * a.cos() - n[1] * a.sin(),
            ];
            let back = 2.6 / a.sin();
            sim.teleport(
                [p[0] - h[0] * back, p[1] - h[1] * back],
                (-h[1]).atan2(h[0]),
            );
            // Settle on the road first (the teleport drops the car from 0.12 m).
            for _ in 0..1500 {
                sim.tick(&none());
            }
            sim.contact_state = Default::default();
            sim.car
                .set_motion(Vector3::new(kmh / 3.6, 0.0, 0.0), Vector3::zeros());
            let r = run(
                &mut sim,
                4.0,
                |q| -((q[0] - p[0]) * n[0] + (q[1] - p[1]) * n[1]),
                [-n[0], -n[1]],
            );
            let name = format!("cup hatchback, s {s_hit} {kmh} km/h {angle} deg");
            show(&name, &r);
            assert_eq!(r.faults, 0, "{name}: physics fault");
            assert!(r.floor_kn == 0.0, "{name}: the body rode on the beam");
            assert!(
                r.out_kn < 2.0,
                "{name}: pushed across the rail ({:.1} kN)",
                r.out_kn
            );
            // On the road side of the rail at the end (the rail curves: measured by the
            // road's own lateral offset d against that of the rail point nearest the car).
            let cg = sim.car.cg_position();
            let (_, d, _) = t.nearest_on(0, cg.x, cg.z).unwrap();
            let q = l
                .pts
                .iter()
                .min_by(|a, b| {
                    let da = (a[0] - cg.x).hypot(a[2] - cg.z);
                    let db = (b[0] - cg.x).hypot(b[2] - cg.z);
                    da.total_cmp(&db)
                })
                .unwrap();
            let d_rail = near_s(q).unwrap().1;
            assert!(
                d > d_rail,
                "{name}: ended at d {d:.2} m, past the rail (d {d_rail:.2} m)"
            );
        }
    }
}

/// Every car driven head-on and at 45 degrees into the retaining wall under the road at the
/// owner's note at Castel di Tusa (tusa-cefalu, about 10066, 1460), coasting in neutral from 8 m
/// out on the grass in front of it at 6, 10, 15 and 22 m/s. The wall's top and the earth
/// behind it are felt as ground, 3.7 m over the grass: a body point pressed past the wall's
/// face is pushed back out across it, and the car stops against the wall instead of being
/// thrown up it. Regression band: the centre of mass rises under 1.2 m (found 0.27-0.81 m;
/// pushed straight up by the wall's height, cars rose 2-48 m) and the car ends upright.
/// Needs the baked scene: `cargo test --release -p m7-app wall_at_the_cefalu_note --
/// --ignored`.
#[test]
#[ignore]
fn wall_at_the_cefalu_note() {
    let mut sim = Sim::new();
    sim.set_scene(SceneId::TusaCefalu)
        .expect("tusa-cefalu baked (M7_SCENES)");
    // The wall's face there, read off the felt ground on a 1 m grid: through
    // (10066.5, 1460), running about (0.68, 0.73); into it from the grass (-0.73, 0.68).
    let n = [-0.73f64, 0.68];
    let at = [10066.5 - 8.0 * n[0], 1460.0 - 8.0 * n[1]];
    let c = std::f64::consts::FRAC_1_SQRT_2;
    let oblique = [c * (n[0] - n[1]), c * (n[0] + n[1])];
    for kind in KINDS {
        for (h, how) in [(n, "head-on"), (oblique, "at 45 deg")] {
            for v in [6.0, 10.0, 15.0, 22.0] {
                car_of(&mut sim, kind);
                let ground = sim.terrain.height_near(at[0], at[1], 1e9);
                sim.teleport_level(at, (-h[1]).atan2(h[0]), ground);
                for _ in 0..1500 {
                    sim.tick(&none());
                }
                sim.contact_state = Default::default();
                sim.car
                    .set_motion(Vector3::new(v, 0.0, 0.0), Vector3::zeros());
                let y0 = sim.car.cg_position().y;
                let mut rise = 0.0f64;
                let name = format!("{kind:?} {how} into the wall at {v} m/s");
                for _ in 0..(4.0 / DT) as usize {
                    sim.tick(&none());
                    assert!(
                        sim.fault.is_none() && sim.car.fault().is_none(),
                        "{name}: physics fault"
                    );
                    rise = rise.max(sim.car.cg_position().y - y0);
                }
                let up = (sim.car.chassis_pose().rotation * Vector3::y()).y;
                println!(
                    "{name}: centre of mass rose at most {rise:.2} m; ends with body up.y {up:.2}"
                );
                assert!(rise < 1.2, "{name}: thrown up {rise:.2} m");
                assert!(up > 0.9, "{name}: ended tipped (up.y {up:.2})");
            }
        }
    }
}

/// A car put down off the road beside a bridge deck (`Sim::teleport_level` with no road
/// level, as `--at` does off the road), its nose under the deck: its wheels and body points
/// ask for the ground at their own height, so it is set on the ground under the deck, not
/// lifted onto the deck over it. Three places on the route where a deck stands 4 m or more
/// over the ground, a metre beside the deck's edge, every car. Regression band: lifted
/// under 0.5 m over its rest height on the ground under its centre (found 0.0-0.3 m, from
/// the slope of the ground there; asking at the top level, a corner under the deck found
/// the deck and the car was lifted by its height, 4 m or more). Needs the baked scene:
/// `cargo test --release -p m7-app reset_beside_a_bridge_deck -- --ignored`.
#[test]
#[ignore]
fn reset_beside_a_bridge_deck_stays_on_the_ground() {
    let mut sim = Sim::new();
    sim.set_scene(SceneId::TusaCefalu)
        .expect("tusa-cefalu baked (M7_SCENES)");
    let t = sim.road.as_ref().expect("road scene").terrain.clone();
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
                            s += 200.0;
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
            let cg0 = sim.car.cg_position().y;
            sim.teleport_level(p, yaw, f64::INFINITY);
            let ground = sim.terrain.height_near(p[0], p[1], f64::INFINITY);
            let lift = sim.car.cg_position().y - (cg0 + 0.12 + ground);
            let (nose, tail) = (ahead(p, yaw, 1.8), ahead(p, yaw, -1.8));
            println!(
                "{kind:?} at ({:.1}, {:.1}), the deck {h:.1} m over the ground under its nose: lifted {lift:.3} m (the ground under nose and tail {:+.2} / {:+.2} m from under the centre)",
                p[0],
                p[1],
                under(nose[0], nose[1]) - ground,
                under(tail[0], tail[1]) - ground
            );
            assert!(lift < 0.5, "{kind:?} at {p:?}: lifted {lift:.2} m");
        }
    }
}

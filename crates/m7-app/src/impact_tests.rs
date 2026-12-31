//! Severe impacts: a car into the guard rail and the wall of a made-up road, a rail on flat
//! ground, cars dropped or rolled onto a rail, wedged in a corner, hitting a rail end, and a seeded
//! fuzz of random high-energy impacts. Every run must keep the state finite with no
//! physics fault, every tick's total contact force within what the structure model
//! allows for the faces in contact (`ContactStats::force_bound`), and the car's
//! mechanical energy no higher than at the start (plus `E_TOL`). Run with
//! `cargo test --release -p m7-app impact_ -- --nocapture` to see the numbers.

use crate::contact::CarShape;
use crate::controls::shaping::RawInput;
use crate::crash_tests::{crash, show, Barrier};
use crate::layout::{Layout, Obstacle, ObstacleGrid, ObstacleKind, Shape, BARRIER_Y, RAIL_BEAM};
use crate::scene::RoadScene;
use crate::sim::{Sim, DT};
use m7_physics::nalgebra::{Point3, UnitQuaternion, Vector3};
use m7_physics::Composite;
use std::sync::Arc;

const G: f64 = 9.80665;
/// Allowed rise of the car's mechanical energy over its start value [J]: `Car::energy`
/// leaves out the springs, tyre carcasses and the suspension's own motion (a few hundred
/// joules between them), and the contact force is held over each 1 ms step.
const E_TOL: f64 = 1500.0;
/// Ceiling on the peak acceleration the contacts alone give the car (total contact force
/// / mass, 1 kHz) [g]. The structural bound proper is per tick (`force_bound`: each face
/// in contact at most its crush cap x 1.3 damping x friction); this is the envelope the
/// fuzz finds (155 g, a 218 km/h hit nose-down into the wall, the front, bottom and a
/// wheel crushing at once) with some margin. For scale: 1.1 MJ taken out over about 1 m
/// of crush is 175 g on average.
const CONTACT_G_MAX: f64 = 200.0;
/// Total contact force below which the car counts as no longer pushed by an obstacle
/// (resting against it or sliding past it) [N].
const PUSH: f64 = 1000.0;

/// What one run did.
#[derive(Clone, Copy, Debug, Default)]
struct Run {
    first_contact_kmh: f64,
    first_contact_t: f64,
    peak_force: f64,
    /// Largest total contact force / `force_bound` over the run (at most 1).
    force_ratio: f64,
    /// Peak contact force / mass, and peak CG acceleration from velocity differences
    /// (all forces: ground, tyres, contacts) [g].
    contact_g: f64,
    raw_g: f64,
    energy_gain: f64,
    max_tilt_deg: f64,
    /// Largest tilt within 1 s of the first contact [deg].
    tilt_after_hit: f64,
    faults: u32,
    nan_resets: u32,
    finite: bool,
    end_kmh: f64,
    /// Seconds since the contact force last exceeded `PUSH` at the end of the run.
    since_contact: f64,
}

fn tilt_deg(sim: &Sim) -> f64 {
    (sim.cars[0].car.chassis_pose().rotation * Vector3::y())
        .y
        .clamp(-1.0, 1.0)
        .acos()
        .to_degrees()
}

/// The last second of a run, tick by tick: for the line on a car that is still pushed.
#[derive(Default)]
struct Trail(std::collections::VecDeque<Moment>);

struct Moment {
    at: Vector3<f64>,
    v: Vector3<f64>,
    /// The total contact force [N], and the car's faces that take it: piece, face, force [N].
    force: f64,
    faces: Vec<(u8, u8, f64)>,
}

impl Trail {
    /// Ticks kept (1 s), and those that the push is judged over (0.5 s).
    const KEPT: usize = (1.0 / DT) as usize;
    const JUDGED: usize = Self::KEPT / 2;

    fn note(&mut self, sim: &Sim) {
        if self.0.len() == Self::KEPT {
            self.0.pop_front();
        }
        let car = &sim.cars[0];
        let faces = car.contacts_debug().iter();
        self.0.push_back(Moment {
            at: car.car.chassis_pose().translation.vector,
            v: car.car.velocity(),
            force: car.stats.force,
            faces: faces.map(|c| (c.piece, c.face, c.force.norm())).collect(),
        });
    }

    /// What the car is doing at the end.
    fn say(&self, sim: &Sim) -> String {
        let (Some(first), Some(last)) = (self.0.front(), self.0.back()) else {
            return "no tick".into();
        };
        let judged = || {
            self.0
                .iter()
                .skip(self.0.len().saturating_sub(Self::JUDGED))
        };
        let n = judged().count() as f64;
        let force = || judged().map(|m| m.force);
        let low = force().fold(f64::INFINITY, f64::min);
        let high = force().fold(0.0, f64::max);
        let free = force().filter(|f| *f == 0.0).count();
        let over: Vec<bool> = force().map(|f| f > PUSH).collect();
        let turns = over.windows(2).filter(|w| w[0] != w[1]).count();
        // Each face: its share of the ticks and its mean force over them.
        let mut faces = std::collections::BTreeMap::<(u8, u8), (f64, f64)>::new();
        for (p, f, force) in judged().flat_map(|m| &m.faces) {
            let sum = faces.entry((*p, *f)).or_default();
            *sum = (sum.0 + 1.0, sum.1 + force);
        }
        let piece = ["body", "fl", "fr", "rl", "rr", "upper body"];
        let face = ["front", "rear", "right", "left", "top", "bottom"];
        let faces: Vec<String> = (faces.iter())
            .map(|(&(p, f), (ticks, sum))| {
                format!(
                    "{} {} {:.0} % of the ticks, {:.2} kN",
                    piece[p as usize],
                    face[f as usize],
                    100.0 * ticks / n,
                    sum / ticks / 1e3
                )
            })
            .collect();
        let up_down = judged().map(|m| m.at.y);
        let (y0, y1) = up_down.fold((f64::INFINITY, f64::NEG_INFINITY), |(a, b), y| {
            (a.min(y), b.max(y))
        });
        let moved = last.at - first.at;
        let turn = sim.cars[0].car.chassis_pose().rotation;
        let (ahead, up, right) = (
            turn * Vector3::x(),
            turn * Vector3::y(),
            turn * Vector3::z(),
        );
        let roll = (-right.y).atan2(up.y).to_degrees();
        let pitch = ahead.y.clamp(-1.0, 1.0).asin().to_degrees();
        format!(
            "in its last {:.2} s: from {:.1} to {:.1} km/h, moved x {:+.2} z {:+.2} m | points {:.1} deg, travels {:.1} deg (from +x towards +z) | roll {roll:.1} pitch {pitch:.1} deg | push {:.2} kN; in the last {:.2} s {:.2} to {:.2}, mean {:.2} kN, none in {free} ticks, {turns} times across {:.0} kN | up and down {:.0} mm | {}",
            self.0.len() as f64 * DT,
            first.v.norm() * 3.6,
            last.v.norm() * 3.6,
            moved.x,
            moved.z,
            ahead.z.atan2(ahead.x).to_degrees(),
            last.v.z.atan2(last.v.x).to_degrees(),
            last.force / 1e3,
            n * DT,
            low / 1e3,
            high / 1e3,
            force().sum::<f64>() / n / 1e3,
            PUSH / 1e3,
            (y1 - y0) * 1e3,
            faces.join(", ")
        )
    }
}

/// Run `secs` with inputs `raw(tick)`; stop early `quiet` s after the contact ended (when
/// it has started) or when the car is at rest.
fn run(sim: &mut Sim, secs: f64, quiet: f64, raw: impl Fn(usize) -> RawInput) -> Run {
    run_seen(sim, secs, quiet, raw, |_| ())
}

/// `run`, with `seen` called after every tick.
fn run_seen(
    sim: &mut Sim,
    secs: f64,
    quiet: f64,
    raw: impl Fn(usize) -> RawInput,
    mut seen: impl FnMut(&Sim),
) -> Run {
    let mut r = Run {
        finite: true,
        ..Default::default()
    };
    let mass = sim.cars[0].car.info().total_mass;
    let e0 = sim.cars[0].car.energy();
    let mut v_prev = sim.cars[0].car.velocity();
    let mut last_contact: Option<usize> = None;
    let n = (secs / DT) as usize;
    let mut i = 0;
    while i < n {
        sim.tick(&raw(i));
        seen(sim);
        let v = sim.cars[0].car.velocity();
        r.raw_g = r.raw_g.max((v - v_prev).norm() / DT / G);
        v_prev = v;
        let st = sim.cars[0].stats;
        if st.active > 0 {
            if last_contact.is_none() {
                r.first_contact_kmh = v.norm() * 3.6;
                r.first_contact_t = i as f64 * DT;
            }
            if st.force > PUSH || last_contact.is_none() {
                last_contact = Some(i);
            }
            r.force_ratio = r.force_ratio.max(st.force / st.force_bound);
            r.peak_force = r.peak_force.max(st.force);
            r.contact_g = r.contact_g.max(st.force / mass / G);
        }
        let tilt = tilt_deg(sim);
        r.max_tilt_deg = r.max_tilt_deg.max(tilt);
        if r.first_contact_kmh > 0.0 && (i as f64 * DT) < r.first_contact_t + 1.0 {
            r.tilt_after_hit = r.tilt_after_hit.max(tilt);
        }
        r.energy_gain = r.energy_gain.max(sim.cars[0].car.energy() - e0);
        r.finite &= sim.cars[0].car_is_finite();
        i += 1;
        if sim.cars[0].faults > 0 || !r.finite {
            break;
        }
        if let Some(l) = last_contact {
            if (i - l) as f64 * DT > quiet || v.norm() < 0.3 {
                break;
            }
        }
    }
    r.faults = sim.cars[0].faults;
    r.nan_resets = sim.cars[0].nan_resets;
    r.end_kmh = sim.cars[0].car.velocity().norm() * 3.6;
    r.since_contact = last_contact.map_or(f64::INFINITY, |l| (i - 1 - l) as f64 * DT);
    r
}

impl Run {
    /// Whether an obstacle still pushes the car as the run ends, and it is not at rest.
    fn still_pushed(&self) -> bool {
        self.first_contact_kmh > 0.0 && self.end_kmh >= 2.0 && self.since_contact <= 0.0
    }
}

/// The checks every run must pass.
fn check(name: &str, r: &Run) {
    eprintln!(
        "{name}: contact at {:.1} km/h | peak force {:.0} kN ({:.3} of bound) | contact {:.1} g, CG raw {:.1} g | tilt max {:.0} deg ({:.0} within 1 s of the hit) | energy gain {:.0} J | end {:.1} km/h, {:.2} s after the last contact | faults {}",
        r.first_contact_kmh, r.peak_force / 1e3, r.force_ratio, r.contact_g, r.raw_g, r.max_tilt_deg, r.tilt_after_hit, r.energy_gain, r.end_kmh, r.since_contact, r.faults
    );
    assert!(r.finite && r.nan_resets == 0, "{name}: non-finite state");
    assert_eq!(r.faults, 0, "{name}: physics fault");
    assert!(
        r.force_ratio <= 1.0 + 1e-9,
        "{name}: contact force {:.3} x the structure bound",
        r.force_ratio
    );
    assert!(
        r.contact_g <= CONTACT_G_MAX,
        "{name}: {:.1} g from the contacts",
        r.contact_g
    );
    assert!(
        r.energy_gain <= E_TOL,
        "{name}: energy rose by {:.0} J",
        r.energy_gain
    );
}

/// A sim on flat ground at y = 0 with these obstacles; the car in neutral.
fn flat_sim(obstacles: Vec<Obstacle>) -> Sim {
    let mut sim = Sim::new();
    let mut p = crate::cars::CarKind::Scheggia.params();
    p.start_gear = 0;
    sim.cars[0].car = crate::sim_car::built(p);
    sim.layout = Layout {
        grid: Some(ObstacleGrid::build(&obstacles)),
        obstacles,
        ..Default::default()
    };
    sim.terrain = Arc::new(Composite::new(0.0, &[]));
    sim.cars[0].car.set_terrain(sim.terrain.clone());
    sim.cones.clear();
    sim.teleport(0, [0.0, 0.0], 0.0);
    sim.cars[0].stats = Default::default();
    sim
}

/// The box round all of an outline's pieces, in the chassis frame [m]: its lowest and its
/// highest corner.
fn extent(shape: &CarShape) -> [Vector3<f64>; 2] {
    let pieces = || shape.pieces.iter().zip(&shape.piece_y);
    let lo = pieces().map(|(b, y)| Vector3::new(b.0, y.0, b.2));
    let hi = pieces().map(|(b, y)| Vector3::new(b.1, y.1, b.3));
    [
        lo.reduce(|a, b| a.inf(&b)).unwrap(),
        hi.reduce(|a, b| a.sup(&b)).unwrap(),
    ]
}

/// Put the car's chassis origin at `origin` (raised so no part of its outline is below the
/// ground) with attitude `rot`, world velocity `v` and world angular velocity `w`.
fn place(
    sim: &mut Sim,
    origin: Vector3<f64>,
    rot: UnitQuaternion<f64>,
    v: Vector3<f64>,
    w: Vector3<f64>,
) {
    let [lo, hi] = extent(sim.cars[0].outline());
    let low = (0..8)
        .map(|c| {
            (rot * Vector3::new(
                if c & 1 != 0 { hi.x } else { lo.x },
                if c & 2 != 0 { hi.y } else { lo.y },
                if c & 4 != 0 { hi.z } else { lo.z },
            ))
            .y
        })
        .fold(f64::INFINITY, f64::min);
    let origin = Vector3::new(origin.x, origin.y.max(-low + 0.01), origin.z);
    sim.cars[0].car.set_pose(origin, rot);
    sim.cars[0]
        .car
        .set_motion(rot.inverse() * v, rot.inverse() * w);
}

/// True when the car touches no obstacle as it stands.
fn clear(sim: &Sim) -> bool {
    let mut out = Vec::new();
    crate::contact::static_contacts(
        &crate::contact::CarKin::of(&sim.cars[0].car),
        &sim.layout,
        &mut out,
    );
    out.is_empty()
}

fn rail(a: [f64; 2], b: [f64; 2]) -> Obstacle {
    Obstacle {
        shape: Shape::Segment {
            a,
            b,
            r: 0.12,
            y: RAIL_BEAM,
        },
        kind: ObstacleKind::Rail,
    }
}

fn concrete(a: [f64; 2], b: [f64; 2]) -> Obstacle {
    Obstacle {
        shape: Shape::Segment {
            a,
            b,
            r: 0.35,
            y: BARRIER_Y,
        },
        kind: ObstacleKind::Barrier,
    }
}

fn wall(a: [f64; 2], b: [f64; 2]) -> Obstacle {
    Obstacle {
        shape: Shape::Segment {
            a,
            b,
            r: 0.2,
            y: [-0.5, 3.0],
        },
        kind: ObstacleKind::Wall,
    }
}

fn none(_: usize) -> RawInput {
    RawInput {
        direct_pedals: true,
        direct_steer: true,
        ..Default::default()
    }
}

// ---- Into a road's own guard rail -------------------------------------------------------

/// The car in 4th gear in the right-hand lane of the made-up main road, `angle` deg to the right
/// of the road's direction, where a guard rail stands 5 m from its middle over falling ground.
fn beside_the_rail(road: &RoadScene, kmh: f64, angle: f64) -> Sim {
    let mut sim = Sim::on(road);
    let mut p = crate::cars::CarKind::Scheggia.params();
    p.start_gear = 4;
    sim.cars[0].car = crate::sim_car::built(p);
    sim.cars[0].car.set_terrain(sim.terrain.clone());
    let (q, ry, level) = road.terrain.road_point(crate::made::road_at(&road.scene, 0.0), 200.0, 1.75);
    sim.teleport_level(0, q, ry - angle.to_radians(), level);
    sim.cars[0]
        .car
        .set_motion(Vector3::new(kmh / 3.6, 0.0, 0.0), Vector3::zeros());
    sim
}

/// The roadster into a road's own guard rail at 135-160 km/h and 14-22 deg, 3 s each (the car
/// goes on wherever it goes: along the rail, across the road). A hit of this kind (135 km/h,
/// some 18 deg) once rolled the car over the rail, crushed its side past its plateaus into the
/// stiff backstop (3.3 MN) and drove the suspension past its linkage limit. Now it is redirected
/// along the rail, upright.
#[test]
fn impact_a_roads_guard_rail() {
    let road = RoadScene::made(crate::made::country());
    let mut worst = (0.0f64, String::new());
    for kmh in [135.0, 145.0, 160.0] {
        for angle in [14.0, 18.0, 22.0] {
            let mut sim = beside_the_rail(&road, kmh, angle);
            let r = run(&mut sim, 3.0, 3.0, none);
            let name = format!("a road's rail at {kmh} km/h, {angle} deg");
            check(&name, &r);
            assert!(r.first_contact_kmh > 0.9 * kmh, "{name}: the rail met at {:.1} km/h", r.first_contact_kmh);
            assert!(r.tilt_after_hit < 30.0, "{name}: rolled {:.0} deg in the second after the hit", r.tilt_after_hit);
            // (at the structures' plateaus)
            assert!(r.peak_force < 450e3, "{name}: peak {:.0} kN", r.peak_force / 1e3);
            if r.peak_force > worst.0 {
                worst = (r.peak_force, name);
            }
        }
    }
    eprintln!("worst peak contact force {:.0} kN: {}", worst.0 / 1e3, worst.1);
}

// ---- Out of a bend, past a wall's end, into a bridge's parapet ----------------------------

/// The steering and brake of a recorded hit, by the tick: brake 0.7 for the first 0.1 s, the steering to 0.18
/// left by 0.15 s, held to 0.81 s, straight again by 0.94 s; the steering `k` times that.
fn recorded(i: usize, k: f64) -> RawInput {
    let t = i as f64 * DT;
    let steer = match t {
        t if t < 0.146 => -0.048 - t / 0.146 * (0.18 - 0.048),
        t if t < 0.806 => -0.18,
        t if t < 0.936 => -0.18 * (0.936 - t) / 0.13,
        _ => 0.0,
    };
    RawInput { steer: steer * k, brake: if t < 0.096 { 0.7 } else { 0.0 }, direct_steer: true, direct_pedals: true, ..Default::default() }
}

/// The roadster in 4th gear on the middle line, 12 m before the first of the made-up road's two bends.
fn before_the_bends(road: &RoadScene, kmh: f64) -> Sim {
    let mut sim = Sim::on(road);
    let mut p = crate::cars::CarKind::Scheggia.params();
    p.start_gear = 4;
    sim.cars[0].car = crate::sim_car::built(p);
    sim.cars[0].car.set_terrain(sim.terrain.clone());
    let (r, s) = crate::made::bends_at(&road.scene, 0.0);
    let (q, yaw, level) = road.terrain.road_point(r, s, 0.0);
    sim.teleport_level(0, q, yaw, level);
    sim.cars[0].car.set_motion(Vector3::new(kmh / 3.6, 0.0, 0.0), Vector3::zeros());
    sim
}

/// Too fast through the bends, 135 to 160 km/h with the recorded steering and a fifth more and less: past a wall
/// that ends and into the parapet that begins 6 m on, 0.8 m nearer to the road, and over to the other side. The
/// car stays whole and does not roll over in the second after the hit.
#[test]
fn impact_out_of_a_bend_past_a_walls_end() {
    let road = RoadScene::made(crate::made::country());
    for (kmh, k) in std::iter::once((145.0, 1.0)).chain([135.0, 140.0, 150.0, 155.0, 160.0].into_iter().flat_map(|v| [0.8, 0.9, 1.0, 1.1, 1.2].map(|k| (v, k)))) {
        let mut sim = before_the_bends(&road, kmh);
        let r = run(&mut sim, 3.0, 3.0, |i| recorded(i, k));
        let name = format!("out of a bend at {kmh} km/h, steering x{k}");
        check(&name, &r);
        // (the wall or the parapet: the rail stands farther on)
        assert!(r.first_contact_kmh > 0.85 * kmh, "{name}: met at {:.1} km/h", r.first_contact_kmh);
        assert!(r.tilt_after_hit < 30.0, "{name}: rolled {:.0} deg in the second after the hit", r.tilt_after_hit);
        // (at the structures' plateaus)
        assert!(r.peak_force < 450e3, "{name}: peak {:.0} kN", r.peak_force / 1e3);
    }
}

/// Every car into the end of a wall, a barrier and a rail, from its outermost wheel to its middle, and
/// glancing along a wall and a rail to where they end: a corner that is crushed away lets the car on, but its
/// body gets no deeper into what stood in front of it than it is crushed. (It did not before a corner had an end either: this
/// guards that.)
#[test]
fn impact_walls_ends_for_every_car() {
    use crate::cars::CarKind;
    let mut worst = (0.0f64, String::new());
    for kind in CarKind::ALL {
        let mut its = (0.0f64, String::new());
        for (what, ob) in [("wall", wall as fn(_, _) -> _), ("barrier", concrete as fn(_, _) -> _), ("rail", rail as fn(_, _) -> _)] {
            for kmh in [50.0, 100.0, 150.0] {
                for (over, deg) in [(0.05, 0.0f64), (0.15, 0.0), (0.25, 0.0), (0.4, 0.0), (0.8, 0.0), (0.2, 12.0), (0.2, -12.0)] {
                    let mut sim = flat_sim(vec![ob([0.0, 0.0], [40.0, 0.0])]);
                    sim.set_car(0, kind);
                    // (Out of gear, as `flat_sim` has la Scheggia: first gear would have the engine far over
                    // its limiter at these speeds, and it would drive the car on into the wall.)
                    let mut p = kind.params();
                    p.start_gear = 0;
                    sim.cars[0].car = crate::sim_car::built(p);
                    sim.cars[0].car.set_terrain(sim.terrain.clone());
                    let [_, hi] = extent(sim.cars[0].outline());
                    // (`over`: how much of the car's width meets the end, 6 m on.)
                    let yaw = yaw_q(deg.to_radians());
                    let ahead = yaw * Vector3::x();
                    let r = match ob([0.0; 2], [1.0; 2]).shape { Shape::Segment { r, .. } => r, _ => 0.0 };
                    let at = Vector3::new(0.0, 0.0, over - r - hi.z) - ahead * (6.0 + hi.x);
                    place(&mut sim, at, yaw, ahead * (kmh / 3.6), Vector3::zeros());
                    let name = format!("{kind:?} at {kmh} km/h, {deg} deg, {over} m over a {what}'s end");
                    let mut inside = 0.0f64;
                    let r = run_seen(&mut sim, 2.0, 1.0, none, |sim| inside = inside.max(in_the_body(sim)));
                    check(&name, &r);
                    if inside > its.0 {
                        its = (inside, name);
                    }
                }
            }
        }
        eprintln!("deepest in its body, past its crush: {:.3} m, {}", its.0, its.1);
        if its.0 > worst.0 {
            worst = its;
        }
    }
    assert!(worst.0 < 0.1, "{:.3} m: {}", worst.0, worst.1);
}

/// La Scheggia and la Berta into walls about as high as the underside of their bodies, which pass under the body or
/// which it slides up on to: from the road, and from the high side of one that holds the ground they are on, 1.5 m
/// over what lies beyond. However far a wheel corner is crushed there, nothing stands behind it to take over, so it
/// goes on holding: a fast car may still go over the wall, but only with a small part of her energy left. (Once a
/// corner that was used up let go here too, and la Scheggia crossed at 72 of 90 km/h.) Of the wall's end only the
/// checks of every run are asked.
#[test]
fn impact_low_wall_holds_the_wheels() {
    use crate::cars::CarKind;
    use m7_physics::{Edge, Feature};
    /// What a retaining wall holds at least [m] (`held::RISE` in `m7_scene::join`).
    const HELD: f64 = 1.5;
    // (With each car the most of her energy of motion she may still have as she crosses the wall, a band: la Scheggia
    // has 0.05 at most and la Berta 0.29, at 130 km/h, and had it before a corner could be used up. Where corners let
    // go it was 0.64 and more.)
    let mut past = Vec::new();
    for (kind, left) in [(CarKind::Scheggia, 0.25), (CarKind::Berta, 0.5)] {
        let under = kind.shape().piece_y[0].0;
        for (high, top) in [0.0, HELD].into_iter().flat_map(|h| {
            // (In pieces of 2 m, as a map's walls have them: each is an obstacle of its own.)
            [0.5 * under, under - 0.01, under + 0.01, under + 0.03, under + 0.06].map(|t| (h, t))
        }) {
            for (kmh, deg, end) in [(50.0, 0.0f64, false), (90.0, 0.0, false), (90.0, 30.0, false), (130.0, 15.0, false), (90.0, 0.0, true)] {
                // (The wall along x = 0; the car comes from x < 0. Or its end, before a front wheel: she may go on
                // beside that wall, and only the run's own checks hold.)
                let wheel = kind.shape().pieces[1];
                let line = (0..60).map(|i| {
                    let (z, x) = (-60.0 + 2.0 * i as f64, 2.0 * i as f64);
                    let side = 0.5 * (wheel.2 + wheel.3);
                    let (a, b) = if end { ([x, side], [x + 2.0, side]) } else { ([0.0, z], [0.0, z + 2.0]) };
                    let shape = Shape::Segment { a, b, r: 0.2, y: [-0.3, high + top] };
                    Obstacle { shape, kind: ObstacleKind::Wall }
                });
                let mut sim = flat_sim(line.collect());
                if high > 0.0 {
                    let edge = Edge::Square { width: 0.012 };
                    let ground = Feature::Block { x: -30.0, z: 0.0, half_x: 30.0, half_z: 60.0, yaw: 0.0, height: high, edge };
                    sim.terrain = Arc::new(Composite::new(0.0, &[ground]));
                }
                sim.set_car(0, kind);
                // (Out of gear, as in the hits of every car.)
                let mut p = kind.params();
                p.start_gear = 0;
                sim.cars[0].car = crate::sim_car::built(p);
                sim.cars[0].car.set_terrain(sim.terrain.clone());
                let yaw = yaw_q(deg.to_radians());
                let ahead = yaw * Vector3::x();
                sim.teleport(0, [-8.0, -8.0 * ahead.z / ahead.x], deg.to_radians());
                run(&mut sim, 0.5, 0.5, none);
                let pose = sim.cars[0].car.chassis_pose();
                place(&mut sim, pose.translation.vector, pose.rotation, ahead * (kmh / 3.6), Vector3::zeros());
                sim.cars[0].stats = Default::default();
                let name = format!("{kind:?} at {kmh} km/h, {deg} deg, a wall{} {top:.3} m high from {}", if end { "'s end" } else { "" }, if high > 0.0 { "above" } else { "the road" });
                let mut far = f64::NEG_INFINITY;
                let mut over = None;
                let r = run_seen(&mut sim, 4.0, 1.0, none, |sim| {
                    far = far.max(sim.cars[0].car.cg_position().x);
                    if far > 0.0 && over.is_none() {
                        over = Some((sim.cars[0].car.velocity().norm() * 3.6, tilt_deg(sim)));
                    }
                });
                let crush = &sim.cars[0].contact_state.crush;
                let most = (1..5).flat_map(|p| &crush[p][..4]).fold(0.0, |m: f64, c| m.max(*c));
                let how = over.map_or("held".to_string(), |(v, t)| format!("over at {v:.0} km/h {t:.0} deg"));
                eprintln!("{name}: {how}, past it {far:.2} m, met at {:.0} km/h, a corner crushed {most:.2} m, peak {:.0} kN, tilt {:.0} deg, end {:.0} km/h", r.first_contact_kmh, r.peak_force / 1e3, r.max_tilt_deg, r.end_kmh);
                check(&name, &r);
                if !end && over.is_some_and(|(v, _)| (v / kmh).powi(2) > left) {
                    past.push(format!("{name}: {how}"));
                }
            }
        }
    }
    assert!(past.is_empty(), "{} drove on over it:\n{}", past.len(), past.join("\n"));
}

/// Every car into the free end of a wall or a guard rail that runs on along her way, before her middle and before a
/// front wheel. Their ends are round and meet her before their top edges do: that first touch is one of the front.
/// (Once it was taken for lying on top, and then the side of the wall, already deep inside her, pushed her aside: la
/// Berta went on at 88 of 90 km/h along a wall 1 m high, and along a rail.)
#[test]
fn impact_free_ends_hold_or_slow_every_car() {
    /// The most of her energy of motion a car may still have as her centre passes the end of a wall before a wheel, of
    /// a rail, and of a rail that meets a wheel alone (bands: 0.19, 0.48 and 0.69 at most were measured).
    const LEFT: [f64; 3] = [0.25, 0.55, 0.75];
    let mut wrong = Vec::new();
    for kind in crate::cars::CarKind::all() {
        let (wheel, under) = (kind.shape().pieces[1], kind.shape().piece_y[0].0);
        // (Walls that reach the body by more than its floor is crushed when it slides up on to one, and a rail.)
        for top in [Some(under + 0.15), Some(0.6), Some(0.8), Some(1.0), None] {
            for (at, z) in [("middle", 0.0), ("wheel", 0.5 * (wheel.2 + wheel.3))] {
                let line = (0..30).map(|i| {
                    let (a, b) = ([2.0 * i as f64, z], [2.0 * i as f64 + 2.0, z]);
                    top.map_or(rail(a, b), |top| Obstacle {
                        shape: Shape::Segment { a, b, r: 0.2, y: [-0.3, top] },
                        kind: ObstacleKind::Wall,
                    })
                });
                let line: Vec<Obstacle> = line.collect();
                let line_shape = line[0].shape;
                let mut sim = flat_sim(line);
                sim.set_car(0, kind);
                let mut p = kind.params();
                p.start_gear = 0;
                sim.cars[0].car = crate::sim_car::built(p);
                sim.cars[0].car.set_terrain(sim.terrain.clone());
                sim.teleport(0, [-8.0, 0.0], 0.0);
                run(&mut sim, 0.5, 0.5, none);
                let pose = sim.cars[0].car.chassis_pose();
                place(&mut sim, pose.translation.vector, pose.rotation, Vector3::new(25.0, 0.0, 0.0), Vector3::zeros());
                sim.cars[0].stats = Default::default();
                let what = top.map_or("a rail".to_string(), |t| format!("a wall {t:.2} m high"));
                let name = format!("{kind:?}, the end of {what} before her {at}");
                let mut past = None;
                let r = run_seen(&mut sim, 3.0, 1.0, none, |sim| {
                    let car = &sim.cars[0].car;
                    if past.is_none() && car.cg_position().x > 0.0 {
                        past = Some((car.velocity().norm() / 25.0).powi(2));
                    }
                });
                eprintln!("{name}: {}", past.map_or("held".to_string(), |e| format!("past it with {e:.2} of her energy")));
                check(&name, &r);
                let held = at == "middle" && top.is_some();
                // (La Scheggia's wheels stand outside her body: a rail before one meets the wheel alone, and she goes on
                // once that is crushed away.)
                let round = match line_shape {
                    Shape::Segment { r, .. } => r,
                    _ => 0.0,
                };
                let alone = z.abs() - round > kind.shape().pieces[0].3;
                let left = LEFT[if top.is_some() { 0 } else { 1 + alone as usize }];
                if past.is_some_and(|e| held || e > left) {
                    wrong.push(format!("{name}: {:.2}", past.unwrap()));
                }
            }
        }
    }
    assert!(wrong.is_empty(), "{} went on past it:\n{}", wrong.len(), wrong.join("\n"));
}

/// A car let down on to the end of a wall or of a rail lies on it: it carries her there as it does farther along.
#[test]
fn impact_a_free_end_carries_a_car_that_lies_on_it() {
    for kind in crate::cars::CarKind::all() {
        let under = kind.shape().piece_y[0].0;
        for top in [Some(0.5), None] {
            // (The end 0.4 m ahead of her middle, the wall behind it under the rest of her.)
            let line = (0..5).map(|i| {
                let (a, b) = ([0.4 - 2.0 * i as f64, 0.0], [0.4 - 2.0 * (i + 1) as f64, 0.0]);
                top.map_or(rail(a, b), |top| Obstacle {
                    shape: Shape::Segment { a, b, r: 0.2, y: [-0.3, top] },
                    kind: ObstacleKind::Wall,
                })
            });
            let mut sim = flat_sim(line.collect());
            sim.set_car(0, kind);
            let mut p = kind.params();
            p.start_gear = 0;
            sim.cars[0].car = crate::sim_car::built(p);
            sim.cars[0].car.set_terrain(sim.terrain.clone());
            let height = top.unwrap_or(RAIL_BEAM[1]);
            let still = Vector3::zeros();
            place(&mut sim, Vector3::new(0.0, height - under + 0.1, 0.0), UnitQuaternion::identity(), still, still);
            sim.cars[0].stats = Default::default();
            let name = format!("{kind:?} on the end of {}", if top.is_some() { "a wall" } else { "a rail" });
            // How far the top of the wall, at its end, comes up into her underside.
            let mut deep = 0.0f64;
            let r = run_seen(&mut sim, 1.0, 1.0, none, |sim| {
                let p = sim.cars[0].car.chassis_pose().inverse_transform_point(&Point3::new(0.4, height, 0.0));
                if p.z.abs() < 0.3 {
                    deep = deep.max(p.y - under);
                }
            });
            eprintln!("{name}: {deep:.3} m into her, peak {:.0} kN", r.peak_force / 1e3);
            check(&name, &r);
            assert!(r.peak_force > 0.0 && deep < 0.1, "{name}: {deep:.3} m into her");
        }
    }
}

/// How deep a line obstacle's middle line is in the car's body, less what the body is crushed on each side and the most
/// that a rail has given anywhere [m]. (A rail met end-on is pushed back along itself, all of it that the car comes
/// to: its give at one place does not say so. For a rail the figure is so much the kinder. How far the body is
/// crushed is not judged here, and the cabin's height is not looked at.)
fn in_the_body(sim: &Sim) -> f64 {
    let car = &sim.cars[0];
    let (pose, shape) = (car.car.chassis_pose(), car.outline());
    let (b, y, c) = (shape.pieces[0], shape.piece_y[0], &car.contact_state.crush[0]);
    let mut deep = 0.0f64;
    for o in &sim.layout.obstacles {
        let Shape::Segment { a, b: e, y: oy, .. } = o.shape else { continue };
        for k in 0..=400 {
            let t = k as f64 / 400.0;
            let p = Point3::new(a[0] + t * (e[0] - a[0]), 0.5 * (oy[0].max(0.0) + oy[1].min(1.0)), a[1] + t * (e[1] - a[1]));
            let l = pose.inverse_transform_point(&p);
            let far = [b.1 - c[0] - l.x, l.x - b.0 - c[1], b.3 - c[2] - l.z, l.z - b.2 - c[3], y.1 - c[4] - l.y, l.y - y.0 - c[5]];
            deep = deep.max(far.into_iter().fold(f64::INFINITY, f64::min));
        }
    }
    deep - crate::contact::max_rail_deflection(&sim.changes)
}

/// A car let go leaning against a barrier or a rail, or on her roof above it: her body's two boxes
/// (`contact::Cut`) take her in turn and together, and she comes to rest without shaking. (With one
/// box la Scheggia left the rail and came back 1129 times at 60 degrees; now 68 changes. Both
/// limits are bands round what was measured: at most 83 changes and 0.34 m/s or rad/s. Not at 90
/// degrees: there the tyres, on their sides on the ground, throw her up again with up to 2.6 kJ
/// more than she fell with, no body contact there, and with one box as well.)
#[test]
fn impact_a_leaning_car_comes_to_rest() {
    use crate::cars::CarKind;
    for kind in [CarKind::Scheggia, CarKind::Paciosa] {
        for (what, ob) in [
            ("barrier", concrete([-60.0, 0.0], [60.0, 0.0])),
            ("rail", rail([-60.0, 0.0], [60.0, 0.0])),
        ] {
            for deg in [60.0f64, 180.0] {
                let mut sim = flat_sim(vec![ob]);
                sim.set_car(0, kind);
                let shape = sim.cars[0].outline();
                assert!(shape.cut.is_some(), "{kind:?}");
                let roll = roll_q(deg.to_radians());
                let [lo, hi] = extent(shape);
                let out = |y: f64, z: f64| (roll * Vector3::new(0.0, y, z)).z;
                let side = [lo.y, hi.y]
                    .into_iter()
                    .flat_map(|y| [out(y, shape.pieces[0].2), out(y, shape.pieces[0].3)])
                    .fold(f64::MIN, f64::max);
                // (At 2 m/s from 0.45 m off its middle line, or dropped on it.)
                let (at, v) = match deg == 180.0 {
                    true => (Vector3::new(0.0, 2.4, 0.0), 0.0),
                    false => (Vector3::new(0.0, 0.05, -side - 0.45), 2.0),
                };
                let still = Vector3::zeros();
                place(&mut sim, at, roll, Vector3::new(0.0, 0.0, v), still);
                let e0 = sim.cars[0].car.energy();
                let (mut gain, mut changes, mut touched, mut late) = (0.0f64, 0, false, 0.0f64);
                for i in 0..5000 {
                    sim.tick(&RawInput::default());
                    let s = &sim.cars[0];
                    gain = gain.max(s.car.energy() - e0);
                    let body = |c: &&crate::contact::ContactForce| {
                        crate::contact::structure(c.piece as usize) == 0 && c.force != still
                    };
                    let now = s.contacts.iter().any(|c| body(&c));
                    changes += u32::from(now != touched);
                    touched = now;
                    if i >= 4000 {
                        let turn = s.car.angular_velocity().norm();
                        late = late.max(s.car.velocity().norm()).max(turn);
                    }
                }
                let name = format!("{kind:?} on a {what} at {deg} deg");
                eprintln!("{name}: {changes} changes, {late:.2} at the end, +{gain:.0} J");
                assert_eq!(sim.cars[0].faults, 0, "{name}");
                assert!(gain <= E_TOL, "{name}: +{gain:.0} J");
                assert!(changes < 120 && late < 0.6, "{name}: {changes}, {late:.2}");
            }
        }
    }
}

// ---- Every car ---------------------------------------------------------------------------

/// Every car of the game into what stands beside a road: a guard rail at 25 degrees, the end of a
/// wall with one front corner, a pole and a wall square on, at 50 and 90 km/h. What `check` asks
/// holds for each, no wall or pole pushes a car that moves on, and no rail speeds one up. All that
/// fail are named, each by what it fails first.
#[test]
fn impact_every_car_into_rail_wall_and_pole() {
    /// The most a car may gain along the rail after the hit [km/h] (a band: 0.2 at most was measured).
    const GAINED: f64 = 1.0;
    let (s, c) = 25f64.to_radians().sin_cos();
    let pole = Obstacle { shape: Shape::Circle { c: [8.0, 0.0], r: 0.15 }, kind: ObstacleKind::Pole };
    let hits = [
        ("rail at 25 deg", rail([8.0 - 20.0 * c, -20.0 * s], [8.0 + 80.0 * c, 80.0 * s])),
        ("a wall's end", wall([8.0, 0.65], [40.0, 0.65])),
        ("pole", pole),
        ("wall square on", wall([8.0, -6.0], [8.0, 6.0])),
    ];
    let mut wrong = Vec::new();
    for kind in crate::cars::CarKind::all() {
        for (what, ob) in hits {
            for kmh in [50.0, 90.0] {
                let mut sim = flat_sim(vec![ob]);
                sim.set_car(0, kind);
                // (Out of gear, as `flat_sim` has la Scheggia: at these speeds first gear would have the
                // engine far over its limiter, and it would drive on into the wall.)
                let mut p = kind.params();
                p.start_gear = 0;
                sim.cars[0].car = crate::sim_car::built(p);
                sim.cars[0].car.set_terrain(sim.terrain.clone());
                sim.teleport(0, [0.0, 0.0], 0.0);
                run(&mut sim, 0.5, 0.5, none);
                let pose = sim.cars[0].car.chassis_pose();
                let still = Vector3::zeros();
                place(&mut sim, pose.translation.vector, pose.rotation, Vector3::new(kmh / 3.6, 0.0, 0.0), still);
                sim.cars[0].stats = Default::default();
                let name = format!("{kind:?}, {what} at {kmh} km/h");
                // How much faster she is than she was at her slowest since the hit: thrown back, or pushed on.
                let (mut slowest, mut gained) = (f64::INFINITY, 0.0f64);
                let r = run_seen(&mut sim, 4.0, 1.0, none, |sim| {
                    let v = sim.cars[0].car.velocity().norm() * 3.6;
                    if sim.cars[0].stats.active > 0 || slowest.is_finite() {
                        slowest = slowest.min(v);
                        gained = gained.max(v - slowest);
                    }
                });
                eprintln!("{name}: {gained:.1} km/h gained since the slowest");
                let held = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                    check(&name, &r);
                    assert!(r.first_contact_kmh > 0.8 * kmh, "{name}: met at {:.1} km/h", r.first_contact_kmh);
                    // (Along a rail, with nobody at the wheel, she may be sliding on it still: that
                    // slows her. Nothing speeds her up there.)
                    if ob.kind == ObstacleKind::Rail {
                        assert!(gained < GAINED, "{name}: {gained:.1} km/h gained along the rail");
                    } else {
                        assert!(r.end_kmh < 2.0 || r.since_contact > 0.2, "{name}: pushed {:.2} s before the end, at {:.1} km/h", r.since_contact, r.end_kmh);
                    }
                }));
                if let Err(e) = held {
                    wrong.push(e.downcast_ref::<String>().cloned().unwrap_or(name));
                }
            }
        }
    }
    assert!(wrong.is_empty(), "{} wrong:\n{}", wrong.len(), wrong.join("\n"));
}

// ---- The same kind of hit on flat ground ---------------------------------------------

/// A guard rail hit at 20-30 deg and 100-160 km/h on flat ground (one once
/// went wrong at ~18 deg and 127 km/h): redirected, not rolled over the rail.
#[test]
fn impact_rail_20_to_30deg_100_to_160kmh() {
    for kmh in [100.0, 130.0, 160.0] {
        for angle in [20.0, 25.0, 30.0] {
            let r = crash(Barrier::GuardRail, kmh, angle);
            let name = format!("rail {angle} deg {kmh} km/h");
            show(&name, &r);
            assert_eq!(r.faults, 0, "{name}");
            assert!(
                r.force_ratio <= 1.0 + 1e-9,
                "{name}: force {:.3} of bound",
                r.force_ratio
            );
            assert!(
                r.energy_gain <= E_TOL,
                "{name}: energy +{:.0} J",
                r.energy_gain
            );
            // Rolls (up to 26 deg at 160 km/h, 25 deg) but does not roll over.
            assert!(
                r.max_tilt_deg < 40.0,
                "{name}: tilted {:.0} deg",
                r.max_tilt_deg
            );
            assert!(r.max_force_kn < 300.0, "{name}: {:.0} kN", r.max_force_kn);
            assert!(r.exit_angle_deg > -5.0, "{name}: went through the rail");
        }
    }
}

// ---- Dropped onto, rolled onto, wedged, rail end ---------------------------------------

/// A rail along X at z = 0 and a concrete wall parallel to it 1.4 m away (narrower than
/// the car's 1.6 m), a corner of two concrete barriers at 60 deg, a rail ending at x = 60.
fn yard() -> Vec<Obstacle> {
    vec![
        rail([-60.0, 0.0], [60.0, 0.0]),
        concrete([-60.0, 1.4 + 0.12 + 0.35], [0.0, 1.4 + 0.12 + 0.35]),
        concrete([100.0, -20.0], [130.0, -20.0]),
        concrete([100.0, -20.0], [100.0 + 30.0 * 0.5, -20.0 + 30.0 * 0.866]),
    ]
}

fn yaw_q(yaw: f64) -> UnitQuaternion<f64> {
    UnitQuaternion::from_axis_angle(&Vector3::y_axis(), yaw)
}

fn roll_q(roll: f64) -> UnitQuaternion<f64> {
    UnitQuaternion::from_axis_angle(&Vector3::x_axis(), roll)
}

#[test]
fn impact_dropped_rolled_wedged_and_rail_end() {
    // (name, origin, attitude, velocity, angular velocity)
    type Case = (
        &'static str,
        Vector3<f64>,
        UnitQuaternion<f64>,
        Vector3<f64>,
        Vector3<f64>,
    );
    let [lo, hi] = extent(crate::cars::CarKind::Scheggia.shape());
    // Across the rail its tail is on the concrete wall's side: 0.1 m clear of the wall's near
    // face, so that it comes down on the rail alone.
    let across = (1.4 + 0.12) - 0.1 + lo.x;
    let cases: Vec<Case> = vec![
        // Dropped flat from 1 m with the rail under its centre line / across it.
        (
            "dropped along the rail",
            Vector3::new(-20.0, 1.0, 0.0),
            yaw_q(0.0),
            Vector3::zeros(),
            Vector3::zeros(),
        ),
        (
            "dropped across the rail",
            Vector3::new(-20.0, 1.0, across),
            yaw_q(1.5708),
            Vector3::zeros(),
            Vector3::zeros(),
        ),
        // Upside down across the rail, its top 1.5 m up.
        (
            "dropped on its roof across the rail",
            Vector3::new(-30.0, 1.5 + hi.y, across),
            yaw_q(1.5708) * roll_q(3.1416),
            Vector3::zeros(),
            Vector3::zeros(),
        ),
        // On its side, sliding sideways into the rail (roof first, floor first).
        (
            "on its side, roof first into the rail",
            Vector3::new(-40.0, 0.55, -1.6),
            roll_q(1.5708),
            Vector3::new(0.0, 0.0, 11.0),
            Vector3::zeros(),
        ),
        (
            "on its side, floor first into the rail",
            Vector3::new(-45.0, 0.55, -1.6),
            roll_q(-1.5708),
            Vector3::new(0.0, 0.0, 11.0),
            Vector3::zeros(),
        ),
        // Rolled 120 deg and rolling, hitting the rail at 100 km/h, 25 deg.
        (
            "rolled 120 deg at 100 km/h into the rail",
            Vector3::new(-50.0, 0.9, -2.0),
            yaw_q(-0.436) * roll_q(2.1),
            Vector3::new(25.2, 0.0, 11.7),
            Vector3::new(6.0, 0.0, 0.0),
        ),
        // Airborne over the rail at 130 km/h, 30 deg, 0.6 m up.
        (
            "airborne over the rail",
            Vector3::new(-50.0, 0.6, -2.5),
            yaw_q(-0.5236),
            Vector3::new(31.3, 1.0, 18.1),
            Vector3::zeros(),
        ),
        // Along the rail at 60 km/h into the 1.4 m gap between it and the end of a
        // concrete wall (the car is 1.6 m wide): wedged between the two.
        (
            "wedged between rail and wall",
            Vector3::new(8.0, 0.0, 0.97),
            yaw_q(3.1416),
            Vector3::new(-16.7, 0.0, 0.0),
            Vector3::zeros(),
        ),
        // Nose first into the corner of two barriers at 80 km/h.
        (
            "nose into a 60 deg corner",
            Vector3::new(106.9, 0.0, -16.0),
            yaw_q(2.618),
            Vector3::new(-19.2, 0.0, -11.1),
            Vector3::zeros(),
        ),
        // Head-on into the end of the rail, half the car overlapping it.
        (
            "rail end head-on at 100 km/h",
            Vector3::new(66.0, 0.0, 0.3),
            yaw_q(3.1416),
            Vector3::new(-27.8, 0.0, 0.0),
            Vector3::zeros(),
        ),
    ];
    for (name, origin, rot, v, w) in cases {
        let mut sim = flat_sim(yard());
        place(&mut sim, origin, rot, v, w);
        assert!(clear(&sim), "{name}: starts in contact");
        let r = run(&mut sim, 3.0, 0.5, none);
        check(name, &r);
        assert!(
            r.first_contact_kmh > 0.0 || name.starts_with("airborne"),
            "{name}: never touched"
        );
    }
}

// ---- Fuzz ------------------------------------------------------------------------------

/// The fuzz course: a guard rail, a concrete barrier, a tall wall, a corner of two
/// concrete barriers at 60 deg and a short rail (its end), far enough apart.
fn fuzz_obstacles() -> Vec<Obstacle> {
    vec![
        rail([-300.0, 0.0], [-100.0, 0.0]),
        concrete([-60.0, 0.0], [60.0, 0.0]),
        wall([100.0, 0.0], [300.0, 0.0]),
        concrete([400.0, 0.0], [430.0, 0.0]),
        concrete([400.0, 0.0], [415.0, 26.0]),
        rail([500.0, 0.0], [560.0, 0.0]),
    ]
}

/// Number of fuzz cases, and their random numbers (fixed seed).
const FUZZ_N: usize = 1000;

fn fuzz_cases() -> Vec<(usize, [f64; 12])> {
    let mut seed: u64 = 0x5EED_CAFE;
    let mut rnd = move || {
        seed = seed
            .wrapping_mul(6364136223846793005)
            .wrapping_add(1442695040888963407);
        (seed >> 11) as f64 / (1u64 << 53) as f64
    };
    (0..FUZZ_N)
        .map(|k| (k, std::array::from_fn(|_| rnd())))
        .collect()
}

/// Set fuzz case `u` up on `sim` (built on `fuzz_obstacles`); returns its description.
fn fuzz_setup(sim: &mut Sim, k: usize, u: &[f64; 12]) -> String {
    use std::f64::consts::{FRAC_PI_2, PI, TAU};
    // Targets: (point aimed at, mean approach direction [rad, ground plane: (cos, sin) =
    // (x, z)], spread either side [rad]): the rail, barrier and wall from z < 0 at any
    // angle, the corner from inside toward its apex, the rail's end from beyond it.
    let targets: [([f64; 2], f64, f64); 5] = [
        ([-200.0, 0.0], FRAC_PI_2, 0.45 * PI),
        ([0.0, 0.0], FRAC_PI_2, 0.45 * PI),
        ([200.0, 0.0], FRAC_PI_2, 0.45 * PI),
        ([400.0, 0.0], PI + PI / 6.0, PI / 4.0),
        ([560.0, 0.0], PI, PI / 4.0),
    ];
    let (tgt, base, spread) = targets[(u[0] * targets.len() as f64) as usize % targets.len()];
    let kmh = 30.0 + 190.0 * u[1];
    // Heading any way, attitude anything; the end of the rail hit anywhere across the
    // car's width.
    let th = base + (2.0 * u[2] - 1.0) * spread;
    let dir = Vector3::new(th.cos(), 0.0, th.sin());
    let tgt = if tgt[0] > 500.0 {
        [tgt[0], tgt[1] + 1.6 * (u[3] - 0.5)]
    } else {
        tgt
    };
    let dist = 2.5 + 1.5 * u[3];
    let height = if u[4] < 0.5 { 0.0 } else { 2.0 * u[5] };
    let start = Vector3::new(tgt[0], 0.0, tgt[1]) - dir * dist + Vector3::new(0.0, height, 0.0);
    let yaw = u[6] * TAU;
    let roll = if u[7] < 0.4 { 0.0 } else { (u[8] - 0.5) * TAU };
    let pitch = (u[9] - 0.5) * if u[7] < 0.4 { 0.2 } else { 1.6 };
    let rot =
        yaw_q(yaw) * UnitQuaternion::from_axis_angle(&Vector3::z_axis(), pitch) * roll_q(roll);
    let v = dir * (kmh / 3.6) + Vector3::new(0.0, 4.0 * (u[10] - 0.5), 0.0);
    let w = Vector3::new(u[11] - 0.5, u[10] - 0.5, u[2] - 0.5) * 6.0;
    sim.teleport(0, [0.0, -50.0], 0.0);
    sim.cars[0].contact_state = Default::default();
    sim.changes.clear();
    sim.cars[0].faults = 0;
    // Back off along the path until clear of everything.
    let mut origin = start;
    place(sim, origin, rot, v, w);
    while !clear(sim) {
        origin -= dir * 0.25;
        place(sim, origin, rot, v, w);
    }
    format!("fuzz #{k}: target {tgt:?} {kmh:.0} km/h, yaw {:.0} roll {:.0} pitch {:.0} deg, {height:.1} m up", yaw.to_degrees(), roll.to_degrees(), pitch.to_degrees())
}

/// A thousand random high-energy impacts on `fuzz_obstacles`: speeds 30-220 km/h, any
/// heading, roll and pitch (inverted and airborne included), spinning. Fixed seed.
#[test]
fn impact_fuzz_random_high_energy() {
    const N: usize = FUZZ_N;
    let cases = fuzz_cases();
    let threads = std::thread::available_parallelism()
        .map_or(4, |n| n.get())
        .min(16);
    let t0 = std::time::Instant::now();
    let results: Vec<(usize, String, Run, String)> = std::thread::scope(|sc| {
        let chunks: Vec<_> = cases.chunks(cases.len().div_ceil(threads)).collect();
        let handles: Vec<_> = chunks
            .into_iter()
            .map(|chunk| {
                sc.spawn(move || {
                    let mut out = Vec::new();
                    let mut sim = flat_sim(fuzz_obstacles());
                    for (k, u) in chunk {
                        let name = fuzz_setup(&mut sim, *k, u);
                        let mut trail = Trail::default();
                        let r = run_seen(&mut sim, 4.0, 0.3, none, |sim| trail.note(sim));
                        let said = match r.still_pushed() {
                            true => trail.say(&sim),
                            false => String::new(),
                        };
                        out.push((*k, name, r, said));
                    }
                    out
                })
            })
            .collect();
        handles
            .into_iter()
            .flat_map(|h| h.join().unwrap())
            .collect()
    });
    let wall_s = t0.elapsed().as_secs_f64();
    let (mut worst_f, mut worst_g, mut worst_e, mut touched, mut rest_or_left) =
        ((0.0f64, 0), (0.0f64, 0), (f64::NEG_INFINITY, 0), 0, 0);
    let mut pushed = Vec::new();
    for (k, name, r, said) in &results {
        assert!(r.finite && r.nan_resets == 0, "{name}: non-finite state");
        assert_eq!(r.faults, 0, "{name}: physics fault: {r:?}");
        assert!(
            r.force_ratio <= 1.0 + 1e-9,
            "{name}: contact force {:.3} x the structure bound",
            r.force_ratio
        );
        assert!(
            r.contact_g <= CONTACT_G_MAX,
            "{name}: {:.1} g from the contacts",
            r.contact_g
        );
        assert!(
            r.energy_gain <= E_TOL,
            "{name}: energy rose by {:.0} J",
            r.energy_gain
        );
        if r.first_contact_kmh > 0.0 {
            touched += 1;
            // At the end (4 s at most): no longer pushed by the obstacle (left it, or
            // rests or slides along it), or at rest.
            if r.still_pushed() {
                let kmh = r.end_kmh;
                pushed.push(format!("{name}: still pushed at {kmh:.1} km/h\n    {said}"));
            } else {
                rest_or_left += 1;
            }
        }
        if r.peak_force > worst_f.0 {
            worst_f = (r.peak_force, *k);
        }
        if r.contact_g > worst_g.0 {
            worst_g = (r.contact_g, *k);
        }
        if r.energy_gain > worst_e.0 {
            worst_e = (r.energy_gain, *k);
        }
    }
    assert!(
        pushed.is_empty(),
        "{} cases:\n{}",
        pushed.len(),
        pushed.join("\n")
    );
    let name = |k: usize| {
        results
            .iter()
            .find(|r| r.0 == k)
            .map(|r| r.1.clone())
            .unwrap_or_default()
    };
    eprintln!("fuzz: {N} impacts ({touched} touched something, {rest_or_left} came to rest or left the contact) in {wall_s:.1} s on {threads} threads");
    eprintln!(
        "  peak contact force {:.0} kN ({})",
        worst_f.0 / 1e3,
        name(worst_f.1)
    );
    eprintln!(
        "  peak contact acceleration {:.1} g ({})",
        worst_g.0,
        name(worst_g.1)
    );
    eprintln!(
        "  largest energy rise {:.0} J ({})",
        worst_e.0,
        name(worst_e.1)
    );
    let raw = results.iter().map(|r| r.2.raw_g).fold(0.0, f64::max);
    let ratio = results.iter().map(|r| r.2.force_ratio).fold(0.0, f64::max);
    eprintln!("  peak CG acceleration (all forces, raw 1 kHz) {raw:.1} g; largest force / bound {ratio:.3}");
    assert!(touched > N / 2, "only {touched} of {N} touched an obstacle");
}

// ---- Tumbling: hitting roadside walls, and spinning cars landing -----------------------

/// What a tumbling run did: faults, the largest wheel travel |s| (wheel-centre height
/// in chassis axes, as the telemetry reports it), the largest coil-over compression or
/// extension past its bump / droop stop's first contact, and the largest frame twist.
#[derive(Clone, Copy, Debug, Default)]
struct Tumble {
    faults: u32,
    finite: bool,
    travel: f64,
    past_stop: f64,
    twist: f64,
}

/// Run `secs` with `raw` inputs (or until the car is at rest), tracking `Tumble`.
fn tumble_run(sim: &mut Sim, secs: f64, raw: RawInput) -> Tumble {
    let mut r = Tumble {
        finite: true,
        ..Default::default()
    };
    let p = sim.cars[0].car.params().clone();
    for i in 0..(secs / DT) as usize {
        sim.tick(&raw);
        let t = sim.cars[0].car.telemetry();
        for w in &t.wheels {
            r.travel = r.travel.max(w.travel.abs());
        }
        for (k, d) in t.coil_defl.iter().enumerate() {
            let co = if k < 2 {
                &p.front_coilover
            } else {
                &p.rear_coilover
            };
            r.past_stop = r.past_stop.max(d - co.bump_gap).max(-d - co.droop_gap);
        }
        r.twist = r.twist.max(t.frame_twist_deg.abs());
        r.finite &= sim.cars[0].car_is_finite();
        if sim.cars[0].faults > 0
            || !r.finite
            || (i > 200 && sim.cars[0].car.velocity().norm() < 0.3)
        {
            break;
        }
    }
    r.faults = sim.cars[0].faults;
    r
}

/// On the made-up main road with the road setup in 3rd gear: from the lane at station `s0`, aimed
/// `angle` deg off the road toward its left-hand side (looking along increasing s: a wall holds 4 m
/// of ground there, 5 m off the centre line) at `kmh`. `along`: driving the way of increasing s
/// (else against it, aimed at the same side).
fn wall_sim(road: &RoadScene, s0: f64, along: bool, angle: f64, kmh: f64) -> Sim {
    let mut sim = Sim::on(road);
    let (mut p, _) =
        crate::control::setup_from_json("road", crate::control::builtin_setup("road").unwrap())
            .unwrap();
    p.start_gear = 3;
    sim.cars[0].car = crate::sim_car::built(p);
    sim.cars[0].car.set_terrain(sim.terrain.clone());
    let ri = crate::made::road_at(&road.scene, 0.0);
    let (q, ry, level) = road.terrain.road_point(ri, s0, if along { 1.8 } else { -1.8 });
    let a = angle.to_radians();
    sim.teleport_level(0, q, if along { ry + a } else { ry + std::f64::consts::PI - a }, level);
    sim.cars[0]
        .car
        .set_motion(Vector3::new(kmh / 3.6, 0.0, 0.0), Vector3::zeros());
    sim
}

fn throttle(t: f64) -> RawInput {
    RawInput {
        throttle: t,
        direct_pedals: true,
        direct_steer: true,
        ..Default::default()
    }
}

/// Wheel-travel bound for the checks [m]. The linkages' kinematic limits are at about
/// +0.35 / -0.27 m (front) and +0.40 / -0.36 m (de Dion) with a rigid frame; travel is
/// measured in chassis axes, so it also counts the frame's elastic twist (up to ~45 deg
/// in these runs), which carries the pickups with it. Faulting runs reached 0.50-0.60 m.
const TRAVEL_MAX: f64 = 0.42;
/// How far a coil-over may go past its stop's first contact [m]: the stops are stiff and
/// progressive (0.085 m into the front bump rubber is ~120 kN on the coil-over), the
/// worst seen 0.085 m; the de Dion's coil-over would go over-centre ~0.16 m past it.
const PAST_STOP_MAX: f64 = 0.10;

fn tumble_check(name: &str, r: &Tumble) {
    eprintln!(
        "{name}: faults {} | travel max {:.3} m | past stop {:.3} m | frame twist {:.1} deg",
        r.faults, r.travel, r.past_stop, r.twist
    );
    assert!(r.finite, "{name}: non-finite state");
    assert_eq!(r.faults, 0, "{name}: physics fault");
    assert!(
        r.travel < TRAVEL_MAX,
        "{name}: wheel travel {:.3} m",
        r.travel
    );
    assert!(
        r.past_stop < PAST_STOP_MAX,
        "{name}: coil-over {:.3} m past its stop",
        r.past_stop
    );
}

/// Into a roadside wall at 35 deg, 100-140 km/h in 3rd. In a tumble of this kind the car once
/// came down on a few frame nodes with up to 300 kN, the linear frame twisted 77 deg, and the
/// front right linkage went past its kinematic limit (travel +0.51..0.58 m, coil-over only
/// 0.11 m in): a physics fault, frozen.
#[test]
fn impact_tumble_into_walls() {
    let road = RoadScene::made(crate::made::country());
    for kmh in [100.0, 120.0, 140.0] {
        let mut sim = wall_sim(&road, 1700.0, true, 35.0, kmh);
        let r = tumble_run(&mut sim, 3.0, throttle(0.3));
        assert!(sim.cars[0].car.velocity().norm() < 0.8 * kmh / 3.6, "{kmh} km/h: it met no wall");
        tumble_check(&format!("a wall at 35 deg, {kmh} km/h"), &r);
    }
}

/// A car spinning at 8 rad/s about an odd axis, falling onto flat ground at an odd
/// attitude (the state of a fault once met: tumbling at 8.2 / 5.7 / 5.2 rad/s, 6 m/s
/// down): wheels, frame nodes, roof land in turn. (These did not fault before the fix
/// either, even at 9 m/s down: on flat ground the load spreads over more nodes; up to
/// 43 deg of frame twist, 0.34 m of travel.)
fn spin_drop(sim: &mut Sim, k: usize) -> String {
    let (yaw, roll, pitch) = (
        0.7 * k as f64,
        0.9 + 1.3 * k as f64,
        0.4 * (k % 5) as f64 - 0.8,
    );
    let rot =
        yaw_q(yaw) * UnitQuaternion::from_axis_angle(&Vector3::z_axis(), pitch) * roll_q(roll);
    let ax = Vector3::new(
        (1.7 * k as f64).sin(),
        (2.3 * k as f64).cos(),
        (0.9 * k as f64 + 1.0).sin(),
    )
    .normalize();
    let w = ax * 8.0;
    let v = Vector3::new(-5.6, -6.0, 4.6 * if k % 2 == 0 { 1.0 } else { -1.0 });
    sim.teleport(0, [0.0, 0.0], 0.0);
    sim.cars[0].faults = 0;
    place(
        sim,
        Vector3::new(0.0, 0.3 + 0.1 * (k % 4) as f64, 0.0),
        rot,
        v,
        w,
    );
    format!(
        "spin drop #{k}: yaw {:.0} roll {:.0} pitch {:.0} deg, w {:.1} {:.1} {:.1} rad/s",
        yaw.to_degrees() % 360.0,
        roll.to_degrees() % 360.0,
        pitch.to_degrees(),
        w.x,
        w.y,
        w.z
    )
}

/// The longer sweep: nine stations 25 m apart along the wall, both ways, 10/20/35 deg,
/// 100/120/140 km/h (162 runs), and 100 spinning drops; about 100 s on one thread.
/// (On a real road's walls, before the frame's twist was bounded: 26 faults, travel up to
/// 0.60 m, 96 deg, 0.14 m past a stop; after: none, 0.38 m, 45 deg, 0.085 m.)
#[test]
#[ignore]
fn impact_tumble_sweep() {
    let t0 = std::time::Instant::now();
    let mut tot = Tumble {
        finite: true,
        ..Default::default()
    };
    let mut runs = 0;
    let mut add = |name: String, r: Tumble| {
        if r.faults > 0 || r.travel > TRAVEL_MAX || r.past_stop > PAST_STOP_MAX {
            eprintln!(
                "{name}: faults {} travel {:.3} past stop {:.3} twist {:.1}",
                r.faults, r.travel, r.past_stop, r.twist
            );
        }
        tot.faults += r.faults;
        tot.finite &= r.finite;
        tot.travel = tot.travel.max(r.travel);
        tot.past_stop = tot.past_stop.max(r.past_stop);
        tot.twist = tot.twist.max(r.twist);
        runs += 1;
    };
    let road = RoadScene::made(crate::made::country());
    for s0 in (0..9).map(|k| 1650.0 + 25.0 * k as f64) {
        for along in [true, false] {
            for ang in [10.0, 20.0, 35.0] {
                for kmh in [100.0, 120.0, 140.0] {
                    let mut sim = wall_sim(&road, s0, along, ang, kmh);
                    let r = tumble_run(&mut sim, 4.0, throttle(0.3));
                    add(format!("s {s0} along {along} {ang} deg {kmh} km/h"), r);
                }
            }
        }
    }
    let mut sim = flat_sim(Vec::new());
    for k in 0..100 {
        let name = spin_drop(&mut sim, k);
        let r = tumble_run(&mut sim, 2.0, none(0));
        add(name, r);
    }
    eprintln!(
        "tumble sweep: {runs} runs in {:.0} s: faults {} | travel max {:.3} m | past stop max {:.3} m | frame twist max {:.1} deg",
        t0.elapsed().as_secs_f64(), tot.faults, tot.travel, tot.past_stop, tot.twist
    );
    assert!(tot.finite);
    assert_eq!(tot.faults, 0);
}

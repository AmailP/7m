//! A car against a landmark's walls: the real car and the real contact, on ground made for it.
//! Run with `cargo test --release -p m7-app --bin 7m landmark_drive -- --nocapture` for the figures.

use crate::controls::shaping::RawInput;
use crate::layout::{Layout, Obstacle, ObstacleGrid, ObstacleKind, Shape};
use crate::placed::{
    obstacles,
    tests::{block, of_castle, of_shapes, HERE},
};
use crate::sim::{Sim, DT};
use m7_physics::nalgebra::Vector3;
use m7_physics::{Composite, Terrain};
use std::sync::Arc;

/// La Scheggia in neutral among `obstacles`, no pedal and no wheel touched, set down at `at` (x, z) with
/// its nose `yaw` to the left of +x, going `speed` m/s that way.
fn set_off(
    obstacles: Vec<Obstacle>,
    ground: Arc<dyn Terrain>,
    at: [f64; 2],
    yaw: f64,
    speed: f64,
) -> Sim {
    let mut sim = Sim::new();
    let mut p = crate::cars::CarKind::Scheggia.params();
    p.start_gear = 0;
    sim.cars[0].car = crate::sim_car::built(p);
    sim.layout = Layout {
        grid: Some(ObstacleGrid::build(&obstacles)),
        obstacles,
        ..Default::default()
    };
    sim.terrain = ground;
    sim.cars[0].car.set_terrain(sim.terrain.clone());
    sim.cones.clear();
    sim.teleport(0, at, yaw);
    let v = Vector3::new(speed, 0.0, 0.0);
    sim.cars[0].car.set_motion(v, Vector3::zeros());
    sim
}

/// Runs for `secs`; the car's middle (x, z) after each step.
fn go(sim: &mut Sim, secs: f64) -> Vec<[f64; 2]> {
    let raw = RawInput {
        direct_pedals: true,
        direct_steer: true,
        ..Default::default()
    };
    let steps = (secs / DT) as usize;
    let track = (0..steps).map(|_| {
        sim.tick(&raw);
        let p = sim.cars[0].car.chassis_pose().translation;
        [p.x, p.z]
    });
    let track = track.collect();
    assert!(sim.cars[0].car_is_finite() && sim.cars[0].faults == 0);
    track
}

/// A thin wall that is a kerb a car straddles for 8 m and then stands 3 m high: a car that comes over the
/// low stretch is stopped at the tall one's end.
#[test]
fn a_car_over_the_low_stretch_meets_the_tall_ones_end() {
    let low = block([-8.0, 0.0], [-0.05, 0.05]);
    let tall = block([0.0, 8.0], [-0.05, 0.05]);
    let wall = of_shapes(&[(&low, -1.0, 0.03), (&tall, -1.0, 3.0)]);
    let flat = Arc::new(Composite::new(0.0, &[]));
    let mut sim = set_off(obstacles(&wall, &HERE), flat, [-6.0, 0.0], 0.0, 10.0);
    let far = go(&mut sim, 2.0)
        .iter()
        .map(|p| p[0])
        .fold(f64::NAN, f64::max);
    println!("the car's middle came to {far:.2} m from the tall stretch's end");
    // (its nose is some 1.75 m before its middle, and crushes)
    assert!(far < -1.0, "{far} m");
}

/// Ground that climbs evenly along `along` from height `y` at `p`.
struct Slope {
    p: [f64; 2],
    along: [f64; 2],
    y: f64,
    climb: f64,
}

impl Terrain for Slope {
    fn height(&self, x: f64, z: f64) -> f64 {
        let d = (x - self.p[0]) * self.along[0] + (z - self.p[1]) * self.along[1];
        self.y + self.climb * d
    }
}

type P2 = [f64; 2];

fn less(a: P2, b: P2) -> P2 {
    [a[0] - b[0], a[1] - b[1]]
}

fn dot(a: P2, b: P2) -> f64 {
    a[0] * b[0] + a[1] * b[1]
}

/// One face of a wall at a joint of two of its stretches, as a car that scrapes along meets it: from where, over
/// which corner, to where, seen from above; and the heights of either stretch.
struct Joint {
    name: String,
    face: [P2; 3],
    y: [[f64; 2]; 2],
}

/// A stretch's two long sides, seen from above in the frame.
fn faces(s: &crate::landmark_models::Solid) -> [[P2; 2]; 2] {
    let k: Vec<P2> = s.outline.iter().map(|p| HERE.seen(*p)).collect();
    let side = |i: usize| [k[i % 4], k[(i + 1) % 4]];
    let long = |s: [P2; 2]| dot(less(s[1], s[0]), less(s[1], s[0]));
    let i = usize::from(long(side(1)) > long(side(0)));
    [side(i), side(i + 2)]
}

/// The joints of the wall `name` of the castle, each of its two faces, each way.
fn joints(name: &str) -> Vec<Joint> {
    let part = of_castle(name);
    let same = |a: P2, b: P2| (a[0] - b[0]).hypot(a[1] - b[1]) < 0.01;
    let mut out = Vec::new();
    for (i, a) in part.solids.iter().enumerate() {
        for (j, b) in part.solids.iter().enumerate().filter(|b| b.0 != i) {
            for (p, q) in faces(a).into_iter().flat_map(|p| faces(b).map(|q| (p, q))) {
                for (p, q) in [
                    (p, q),
                    ([p[1], p[0]], q),
                    (p, [q[1], q[0]]),
                    ([p[1], p[0]], [q[1], q[0]]),
                ] {
                    if same(p[1], q[0]) {
                        let y = [[a.foot, a.top], [b.foot, b.top]];
                        out.push(Joint {
                            name: format!("{name} {i} to {j}"),
                            face: [p[0], p[1], q[1]],
                            y,
                        });
                    }
                }
            }
        }
    }
    out
}

/// A car set beside the first stretch 4 m before the joint, `up` over its foot, at 10 m/s and 5 degrees into the wall,
/// against `hit`, for a second: the speed it loses [m/s], and how near its middle comes to the wall's face [m].
fn scrape(j: &Joint, hit: Vec<Obstacle>, up: [f64; 2]) -> (f64, f64) {
    let [from, at, to] = j.face;
    let long = |v: P2| v[0].hypot(v[1]);
    let u = less(at, from).map(|v| v / long(less(at, from)));
    // (the outside: away from the stretch, whose faces lie either side of its middle)
    let mut out = [-u[1], u[0]];
    let part_side = j.y[0][1] - j.y[0][0];
    assert!(part_side > 0.0);
    if inside(
        j,
        [
            at[0] - 0.5 * u[0] + 0.2 * out[0],
            at[1] - 0.5 * u[1] + 0.2 * out[1],
        ],
    ) {
        out = out.map(|v| -v);
    }
    let start = [0, 1].map(|k| at[k] - 4.0 * u[k] + (0.82 + 0.1 + 0.25) * out[k]);
    let into = 5f64.to_radians();
    let way = [0, 1].map(|k| into.cos() * u[k] - into.sin() * out[k]);
    let mid = |a: P2, b: P2| [0.5 * (a[0] + b[0]), 0.5 * (a[1] + b[1])];
    let run = dot(less(mid(at, to), mid(from, at)), u).max(1.0);
    let ground = Slope {
        p: mid(from, at),
        along: u,
        y: up[0],
        climb: (up[1] - up[0]) / run,
    };
    let mut sim = set_off(hit, Arc::new(ground), start, (-way[1]).atan2(way[0]), 10.0);
    let before = sim.cars[0].car.velocity().norm();
    let track = go(&mut sim, 0.8);
    let near = |p: &P2| {
        let on = |a: P2, b: P2| {
            let (d, q) = (less(b, a), less(*p, a));
            let t = dot(q, d) / dot(d, d);
            (0.0..=1.0).contains(&t).then(|| {
                (d[0] * q[1] - d[1] * q[0]) / long(d) * (u[0] * out[1] - u[1] * out[0]).signum()
            })
        };
        [on(from, at), on(at, to)]
            .into_iter()
            .flatten()
            .fold(f64::INFINITY, f64::min)
    };
    let nearest = track.iter().map(near).fold(f64::INFINITY, f64::min);
    (before - sim.cars[0].car.velocity().norm(), nearest)
}

/// Whether a place is inside the wall the joint is of.
fn inside(j: &Joint, p: P2) -> bool {
    let name = j.name.split(' ').next().unwrap();
    // (seen from above the frame's z is the model's south)
    of_castle(name)
        .solids
        .iter()
        .any(|s| s.outside([p[0], -p[1]]) == 0.0)
}

/// The same wall without what stands between two of its stretches where one is higher or deeper: each stretch's faces and
/// the wall's own ends, at the stretch's heights.
fn without_joints(name: &str) -> Vec<Obstacle> {
    let part = of_castle(name);
    let mut out = Vec::new();
    for (i, s) in part.solids.iter().enumerate() {
        let k = s.outline.len();
        for n in 0..k {
            let (a, b) = (s.outline[n], s.outline[(n + 1) % k]);
            let mid = [0.5 * (a[0] + b[0]), 0.5 * (a[1] + b[1])];
            let joint = part
                .solids
                .iter()
                .enumerate()
                .any(|(j, o)| j != i && o.outside(mid) < 0.001);
            if !joint {
                out.push(Obstacle {
                    shape: Shape::Segment {
                        a: HERE.seen(a),
                        b: HERE.seen(b),
                        r: 0.1,
                        y: [s.foot, s.top],
                    },
                    kind: ObstacleKind::Wall,
                });
            }
        }
    }
    out
}

/// At the joints of the long wall and of the ring, on either face and either way, each `every`th: a car that scrapes along
/// stays on its own side, and loses no more speed than along the same wall without the joints. On ground at its usual
/// height over the walls' feet, and so high that the lower of the two tops comes to the car's middle.
///
/// The band is a regression band. On 29 December 2026, with the cars' outlines measured from their files and the body met
/// as two boxes, 244 of the 248 lose nothing to the joint. The other four, over the lower top towards the higher stretch,
/// knock once against its end and slide on: at the worst 2.07 m/s, and 1.16 without the joints. (With the outline before,
/// written by hand, the worst lost 1.75 against 1.28, and the band had 0.3 m/s where it has 0.5.)
fn scrape_along(every: usize) {
    for name in ["long_wall", "ring_wall"] {
        let (part, bare, all) = (of_castle(name), without_joints(name), joints(name));
        assert!(
            all.len() >= 4 * (part.solids.len() - 1),
            "{name}: {} joints",
            all.len()
        );
        let hit = obstacles(&part, &HERE);
        let runs: Vec<(&Joint, &str)> = all
            .iter()
            .flat_map(|j| [(j, "deep"), (j, "at the lower top")])
            .step_by(every)
            .collect();
        let one = |(j, what): &(&Joint, &str)| {
            let low = j.y[0][1].min(j.y[1][1]) - 0.7;
            let up = if *what == "deep" {
                j.y.map(|y| y[0] + 2.25)
            } else {
                [low, low]
            };
            let ((lost, near), (barely, _)) =
                (scrape(j, hit.clone(), up), scrape(j, bare.clone(), up));
            let says = format!("{}, {what}: loses {lost:.2} m/s, {barely:.2} without the joints; its middle {near:.2} m off", j.name);
            (
                lost - barely,
                near > 0.5 && lost <= 1.5 * barely.max(0.0) + 0.5,
                says,
            )
        };
        let threads = std::thread::available_parallelism()
            .map_or(1, |n| n.get())
            .min(4);
        let done: Vec<(f64, bool, String)> = std::thread::scope(|sc| {
            let (runs, one) = (&runs, &one);
            let of: Vec<_> = (0..threads)
                .map(|t| {
                    sc.spawn(move || {
                        runs.iter()
                            .skip(t)
                            .step_by(threads)
                            .map(one)
                            .collect::<Vec<_>>()
                    })
                })
                .collect();
            of.into_iter().flat_map(|h| h.join().unwrap()).collect()
        });
        let worst = done.iter().max_by(|a, b| a.0.total_cmp(&b.0)).unwrap();
        println!("{name}, the worst of {}: {}", done.len(), worst.2);
        let caught: Vec<&str> = done.iter().filter(|d| !d.1).map(|d| d.2.as_str()).collect();
        assert!(
            caught.is_empty(),
            "{} catch:\n{}",
            caught.len(),
            caught.join("\n")
        );
    }
}

#[test]
fn a_car_scrapes_along_the_castles_walls() {
    scrape_along(9);
}

/// All of them: some minutes.
#[test]
#[ignore]
fn a_car_scrapes_along_every_joint_of_the_castles_walls() {
    scrape_along(1);
}

/// What the castle's obstacles cost a step of the physics, beside the ring: printed, on a quiet machine.
#[test]
#[ignore]
fn what_the_castles_obstacles_cost_a_step() {
    let ring = obstacles(&of_castle("ring_wall"), &HERE);
    let all: Vec<Obstacle> = ["keep", "summit_tower", "ring_wall", "long_wall", "palace"]
        .iter()
        .flat_map(|n| obstacles(&of_castle(n), &HERE))
        .collect();
    for (what, hit) in [
        ("without", Vec::new()),
        ("the ring", ring),
        ("all of it, in one place", all),
    ] {
        // (outside the ring's west side, 1.5 m from its face)
        time_a_step(what, hit, [-9.8, -1.5]);
    }
}

/// Prints what a step takes with a car that stands at `at` on level ground among `hit`.
pub(crate) fn time_a_step(what: &str, hit: Vec<Obstacle>, at: P2) {
    let mut sim = set_off(
        hit,
        Arc::new(Composite::new(0.0, &[])),
        at,
        std::f64::consts::FRAC_PI_2,
        0.0,
    );
    let listed = sim.layout.grid.as_ref().unwrap().query(at[0], at[1]).len();
    go(&mut sim, 1.0);
    let t0 = std::time::Instant::now();
    go(&mut sim, 10.0);
    println!(
        "{what}: {:.2} us a step, {listed} obstacles listed there",
        t0.elapsed().as_secs_f64() * 1e6 / 10_000.0
    );
}

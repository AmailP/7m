//! The game's own coast run on real scene bricks (`M7_WORLD`; without it the tests print a note and pass):
//! its file fits their roads, the reset key knows the course all along, and Go, the restart and the reset key
//! reach it whatever ground is in memory. The run's rules are `road_course_tests`', on a made-up place.

use crate::course_run::{self, step, Runs};
use crate::courses::{Phase, Place, ROAD_RESET_S};
use crate::road_course::{self, Resolved};
use crate::scene::SceneId;
use crate::sim::{Sim, DT};
use m7_physics::nalgebra::{UnitQuaternion, Vector3};
use m7_scene::roads::{Roads, Which};
use std::collections::BTreeMap;
use std::sync::Arc;

/// The timer on one ground, the car put along a path.
struct Ground {
    sim: Sim,
    runs: Runs,
    t: f64,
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

    /// The ground round `p` read.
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

/// The start box is all on asphalt.
#[test]
#[ignore = "known issue: sand and grass on the new bricks, whose map has no forecourt there"]
fn the_start_box_is_on_asphalt() {
    use crate::road_course::BOX_SIDE;
    use m7_scene::Surface;
    let Some(mut g) = bricks() else { return };
    let (m, yaw) = g.course().box_at;
    let w = g.sim.world.clone().unwrap();
    let h = 0.5 * BOX_SIDE - 1e-6;
    let mut wrong = std::collections::BTreeMap::new();
    for (i, j) in (0..=12).flat_map(|i| (0..=12).map(move |j| (i, j))) {
        let [u, v] = [i, j].map(|k| -h + 2.0 * h * k as f64 / 12.0);
        let p = [m[0] + u * yaw.cos() + v * yaw.sin(), m[1] - u * yaw.sin() + v * yaw.cos()];
        g.read(p);
        let on = w.terrain.tile_at(p[0], p[1]).expect("a tile").terrain.surface(p[0], p[1]).0;
        if on != Surface::Asphalt {
            *wrong.entry(format!("{on:?}")).or_insert(0) += 1;
        }
    }
    assert!(wrong.is_empty(), "of 169 points: {wrong:?}");
}

/// What stands on the ground stands well: the gates' posts are off the asphalt, the START board on no road, no
/// cone on the road the run goes on, and no gate runs through a house.
#[test]
fn the_board_the_gates_and_the_cones_fit_these_bricks() {
    use crate::road_course::{near_line, POST_HALF};
    use m7_scene::Surface;
    let Some(mut g) = bricks() else { return };
    let c = g.course();
    let w = g.sim.world.clone().unwrap();
    let mut wrong = Vec::new();
    // (the surface at a place and the road that holds it)
    let mut at = |p: [f64; 2]| {
        g.read(p);
        let t = w.terrain.tile_at(p[0], p[1]).expect("a tile");
        (t.terrain.surface(p[0], p[1]).0, t.terrain.owner_road(p[0], p[1]))
    };
    for p in c.posts.iter().flatten() {
        if matches!(at(*p).0, Surface::Asphalt | Surface::Paint) {
            wrong.push(format!("a post at {p:.1?}: on the asphalt"));
        }
    }
    for p in c.board.iter().filter(|p| at(**p).1.is_some()) {
        wrong.push(format!("the board at {p:.1?}: on a road"));
    }
    // (a cone closes a side street: it may stand on that one, not on the road the run goes on)
    let route = along(&c.route.pts, 1.0, 0.0);
    for p in &c.hints {
        let far = |q: &[f64; 2]| (q[0] - p[0]).hypot(q[1] - p[1]);
        let on = route.iter().map(|q| q.0).min_by(|a, b| far(a).total_cmp(&far(b))).unwrap();
        let its = at(*p).1;
        let t = w.terrain.tile_at(p[0], p[1]).unwrap();
        if its.is_some() && its == t.terrain.owner_road(on[0], on[1]) {
            wrong.push(format!("a cone at {p:.1?}: on the road the run goes on"));
        }
    }
    for [a, b] in c.posts {
        at(a);
        let tiles = w.terrain.tiles_near(a[0], a[1], 50.0);
        for f in (0..=200).map(|i| i as f64 / 200.0) {
            let q = [a[0] + (b[0] - a[0]) * f, a[1] + (b[1] - a[1]) * f];
            if tiles.iter().any(|t| t.scene.buildings.iter().any(|h| near_line(&h.pts, true, q, POST_HALF))) {
                wrong.push(format!("a gate in a house at {q:.1?}"));
            }
        }
    }
    assert!(wrong.is_empty(), "{} wrong:\n{}", wrong.len(), wrong.join("\n"));
}

/// No car gets from the start box round the start line's ends: over the ground near the line, a car's middle kept
/// off every house and wall reaches no point of the line's street just past the line without crossing it. (Farther
/// off there may be another way past the line: a run started that way never crosses it, so it is never timed.)
#[test]
fn the_start_line_cannot_be_driven_round() {
    use std::collections::HashSet;
    // (Estimate: half the narrowest car's width, the city car's 1.5 m, less a little.)
    const HALF: f64 = 0.7;
    // (Choices: the ground round the line's middle and beside the way there from the box, and how finely it is looked at.)
    const NEAR: f64 = 10.0;
    const CELL: f64 = 0.25;
    let Some(mut g) = bricks() else { return };
    let c = g.course();
    let w = g.sim.world.clone().unwrap();
    let [la, lb] = c.start_line;
    let mid = [0, 1].map(|k| 0.5 * (la[k] + lb[k]));
    let m = c.box_at.0;
    g.read(mid);
    let to = |q: [f64; 2], a: [f64; 2], b: [f64; 2]| {
        let (dx, dz) = (b[0] - a[0], b[1] - a[1]);
        let f = (((q[0] - a[0]) * dx + (q[1] - a[1]) * dz) / (dx * dx + dz * dz)).clamp(0.0, 1.0);
        (a[0] + f * dx - q[0]).hypot(a[1] + f * dz - q[1])
    };
    let tiles = w.terrain.tiles_near(mid[0], mid[1], 60.0);
    let stands = |q: [f64; 2]| {
        tiles.iter().any(|t| {
            t.scene.buildings.iter().any(|b| road_course::near_line(&b.pts, true, q, HALF)) || t.scene.walls.iter().any(|w| road_course::near_line(&w.pts, false, q, HALF))
        })
    };
    let at = |k: (i64, i64)| [m[0] + CELL * k.0 as f64, m[1] + CELL * k.1 as f64];
    let ground = |q: [f64; 2]| ((q[0] - mid[0]).hypot(q[1] - mid[1]) < NEAR || to(q, m, mid) < 4.0) && !stands(q);
    assert!(ground(m), "the box's middle is clear");
    // (the street the line lies across, where on it that is, and which way the run goes along it; the same
    // street comes back behind the house, and that stretch is not the one past the line)
    let line = w.street_at(mid[0], mid[1], 10.0, Which::Any).expect("the line's street");
    let ahead = [mid[0] - m[0], mid[1] - m[1]];
    let way = (line.at.n[1] * ahead[0] - line.at.n[0] * ahead[1]).signum();
    // (the places reached, and those of them on the street past the line, with the line shut or open)
    let search = |shut: bool| {
        let (mut seen, mut todo, mut past) = (HashSet::from([(0, 0)]), vec![(0, 0)], Vec::new());
        while let Some((i, j)) = todo.pop() {
            let q = at((i, j));
            let on = w.street_at(q[0], q[1], 0.0, Which::Any).filter(|s| s.whole().id == line.whole().id);
            if on.is_some_and(|s| (1.0..8.0).contains(&(way * (s.at.s - line.at.s)))) {
                past.push(q);
            }
            for k in [(i + 1, j), (i - 1, j), (i, j + 1), (i, j - 1)] {
                if !seen.contains(&k) && ground(at(k)) && !(shut && to(at(k), la, lb) <= 0.5 * CELL) {
                    seen.insert(k);
                    todo.push(k);
                }
            }
        }
        (seen.len(), past)
    };
    let ((seen, past), (all, over)) = (search(true), search(false));
    println!("from the box: {seen} places reached near the line, {} on its street past it; over the line {all} and {}", past.len(), over.len());
    // (over the line the street past it is reached: it is the line that shuts the way)
    assert!(over.len() > 100, "{} places past the line, over it", over.len());
    assert!(past.is_empty(), "round the line at {:.1?} and {} more", past[0], past.len() - 1);
}

/// The way from the start line up to the route: every one-way street the way it runs, no slope of a quarter or more
/// on the ground driven on, and its end on the route. (Fails on the set baked on 28 December 2026: 87 % at the
/// hairpin at (-68711, -36480), where the heights of two streets side by side are 1.7 m apart. A known fault.)
#[test]
fn the_way_out_of_the_box_can_be_driven() {
    use m7_physics::Terrain;
    let Some(mut g) = bricks() else { return };
    let c = g.course();
    let w = g.sim.world.clone().unwrap();
    let (mut wrong, mut steep, mut one_way) = (Vec::new(), 0.0f64, 0);
    let mut pts = along(&c.climb.pts, 0.5, 0.0);
    pts.drain(..(c.at_line / 0.5) as usize);
    let mut last = None;
    for (k, &(p, f)) in pts.iter().enumerate() {
        if k % 40 == 0 {
            g.read(p);
        }
        let y = w.terrain.height(p[0], p[1]);
        if let Some((q, before)) = last.replace((p, y)) {
            let q: [f64; 2] = q;
            // (points at a corner lie nearer to each other)
            let l = (p[0] - q[0]).hypot(p[1] - q[1]);
            let up = (y - before) / l.max(0.05);
            steep = steep.max(up.abs());
            if up.abs() >= 0.25 {
                wrong.push(format!("a slope of {:.0} % at {p:.1?}", 100.0 * up));
            }
        }
        if let Some(s) = w.street_at(p[0], p[1], 1.0, Which::Any).filter(|s| s.road().oneway) {
            // (the stations of a one-way street grow the way its traffic goes; across it, at a corner, is neither)
            let with = s.at.n[1] * f[0] - s.at.n[0] * f[1];
            one_way += 1;
            if with < -0.5 {
                wrong.push(format!("against the one-way {} at {p:.1?}", s.road().name));
            }
        }
    }
    let end = *c.climb.pts.last().unwrap();
    let off = c.route.nearest(end).map_or(f64::INFINITY, |n| n.1);
    if off > 0.1 {
        wrong.push(format!("its end lies {off:.2} m off the route"));
    }
    println!("the way out: {:.0} m, steepest {:.0} %, {one_way} of {} points on one-way streets", c.climb_len, 100.0 * steep, pts.len());
    assert!(one_way > 0, "no one-way street on the way");
    assert!(wrong.is_empty(), "{} wrong:\n{}", wrong.len(), wrong.join("\n"));
}

/// No parked vehicle stands in the start box (its footprint grown by 0.5 m, a car door's swing, a choice), nor
/// within 1.5 m (a choice: half the board's 2.5 m width and a little) of the START board or the flag.
#[test]
fn no_parked_vehicle_stands_at_the_start() {
    use crate::parking::{in_rect, rects_overlap};
    let Some(mut g) = bricks() else { return };
    let c = g.course();
    let w = g.sim.world.clone().unwrap();
    let (m, yaw) = c.box_at;
    g.read(m);
    let h = 0.5 * road_course::BOX_SIDE;
    let corner = |u: f64, v: f64| [m[0] + u * yaw.cos() + v * yaw.sin(), m[1] - u * yaw.sin() + v * yaw.cos()];
    let start = [corner(h, -h), corner(h, h), corner(-h, h), corner(-h, -h)];
    let list = crate::challenge_list::list();
    let entry = list.iter().find(|e| e.id == Place::Coast.key()).unwrap();
    let flag = course_run::marks_here(&g.sim, entry).expect("the run's marks here").flag_at;
    let (mut near, mut wrong) = (BTreeMap::new(), Vec::new());
    let bricks = crate::world_bricks::area(&w.root, &w.area).expect("its bricks");
    for b in bricks.frame.cells_in([m[0] - 100.0, m[0] + 100.0, m[1] - 100.0, m[1] + 100.0], crate::world_bricks::BRICK_LEVEL, 50.0) {
        let full = bricks.full(b).unwrap();
        for v in full.parked.iter().filter(|v| (v.c[0] - m[0]).hypot(v.c[1] - m[1]) < 100.0) {
            near.insert(v.c.map(|q| (q * 100.0).round() as i64), v.kind);
            if rects_overlap(&v.corners(0.5), &start) {
                wrong.push(format!("{:?} at {:.2?} in the start box", v.kind, v.c));
            }
            for (p, what) in [(c.board, "START board"), (Some(flag), "flag")] {
                if p.is_some_and(|p| in_rect(&v.corners(1.5), p)) {
                    wrong.push(format!("{:?} at {:.2?} at the {what}", v.kind, v.c));
                }
            }
        }
    }
    println!("{} parked vehicles within 100 m of the start box at {m:.1?}: {near:?}", near.len());
    assert!(c.board.is_some() && !near.is_empty(), "a board {:?} and vehicles to look at", c.board);
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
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
    assert!(divided > 0, "no divided road on the course");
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
/// read) is part of a record's class in the world.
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

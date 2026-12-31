//! The game's own races on real scene bricks (`M7_WORLD`; without it the tests print a note and pass):
//! their files fit the roads, the reset key knows the course all along, and Go, the restart and the reset key
//! reach it whatever ground is in memory. The run's rules are `road_course_tests`', on a made-up place.

use crate::cars::CarKind;
use crate::course_run::{self, step, Runs};
use crate::courses::{Phase, Place, ROAD_RESET_S};
use crate::races::{self, Loaded};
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

/// The bricks, the car in the long race's start box.
fn bricks() -> Option<Ground> {
    bricks_for(&long())
}

/// The race of the coast road's whole length: most of these tests drive on it.
fn long() -> Arc<Loaded> {
    races::named("coast").expect("the long race")
}

/// The bricks, the car in the race's start box.
fn bricks_for(l: &Loaded) -> Option<Ground> {
    if std::env::var_os("M7_WORLD").is_none() {
        eprintln!("no bricks (M7_WORLD), skipped");
        return None;
    }
    let root = crate::world_store::folder().expect("the bricks' folder");
    let first = crate::world_store::World::open(&root, None).expect("the bricks");
    let area = road_course::region(&first, l).unwrap_or_else(|| panic!("no region of these bricks holds {}", l.race.id));
    let g = Ground::of(in_world(&root, Some(&area)), l);
    assert_eq!(g.runs.race().map(|r| r.place), Some(l.place), "the box the car stands in decides");
    Some(g)
}

/// Every race of the game on the bricks, the car in its box.
fn each() -> Vec<Ground> {
    races::races().iter().filter_map(|l| bricks_for(l)).inspect(|g| println!("{}:", g.course().place.key())).collect()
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

/// `in_world` in the region of `M7_WORLD`'s bricks that holds the long race.
/// None: no such region.
pub(crate) fn on_the_coast() -> Option<Sim> {
    let root = crate::world_store::folder()?;
    let first = crate::world_store::World::open(&root, None).ok()?;
    let coast = road_course::region(&first, &long())?;
    Some(in_world(&root, Some(&coast)))
}

impl Ground {
    /// The car in the race's start box, by `--at`'s words.
    fn of(mut sim: Sim, l: &Loaded) -> Ground {
        sim.place(0, &l.race.id).expect("the race's start by its id");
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
        self.runs.race().cloned().expect("a race on this ground")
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

/// The whole run: out of the box, the route, the course's own way in and 20 m
/// past the finish line.
fn whole(r: &Resolved) -> Vec<[f64; 2]> {
    whole_by(r, 0)
}

/// `whole` by the way in `k`, which leaves the route where it starts.
fn whole_by(r: &Resolved, k: usize) -> Vec<[f64; 2]> {
    let way = &r.ins[k].path.pts;
    let mut left = r.ins[k].from;
    let on = |w: &&[[f64; 2]]| {
        left -= (w[1][0] - w[0][0]).hypot(w[1][1] - w[0][1]);
        left > 0.0
    };
    let fork = 1 + r.route.pts.windows(2).take_while(on).count();
    let (a, b) = (way[way.len() - 2], way[way.len() - 1]);
    let l = (b[0] - a[0]).hypot(b[1] - a[1]);
    let past = [b[0] + (b[0] - a[0]) / l * 20.0, b[1] + (b[1] - a[1]) / l * 20.0];
    let lines = [&r.climb.pts[..], &r.route.pts[..fork], &way[..]];
    lines.into_iter().flatten().copied().chain([past]).collect()
}

/// Out of the box and 10 m over the start line, a step every metre.
fn over_the_line(r: &Resolved) -> Vec<([f64; 2], [f64; 2])> {
    let mut pts = r.climb.pts.clone();
    pts.extend(r.route.part(0.0, 10.0));
    along(&pts, 1.0, 0.0)
}

/// What lies in a start box, its middle and its turn as given, that is no asphalt: how many of 169 places, by the surface
/// there. The rule for start boxes is that there is none. (The ground round it is read.)
pub(crate) fn off_asphalt(w: &crate::world_store::World, (m, yaw): ([f64; 2], f64)) -> BTreeMap<String, usize> {
    let h = 0.5 * road_course::BOX_SIDE - 1e-6;
    let mut wrong = BTreeMap::new();
    for (i, j) in (0..=12).flat_map(|i| (0..=12).map(move |j| (i, j))) {
        let [u, v] = [i, j].map(|k| -h + 2.0 * h * k as f64 / 12.0);
        let p = [m[0] + u * yaw.cos() + v * yaw.sin(), m[1] - u * yaw.sin() + v * yaw.cos()];
        let on = w.terrain.tile_at(p[0], p[1]).expect("a tile").terrain.surface(p[0], p[1]).0;
        if on != m7_scene::Surface::Asphalt {
            *wrong.entry(format!("{on:?}")).or_insert(0) += 1;
        }
    }
    wrong
}

/// The set of `M7_WORLD` with the repository's own overrides in the place of its own, which may be older or none: a folder of
/// links. None, with a word why, where the set is no folder.
#[cfg(unix)]
fn with_our_overrides(name: &str) -> Option<std::path::PathBuf> {
    let root = crate::world_store::folder().map(|r| crate::world_fetch::version_root(&r)).filter(|r| r.join("open").is_dir());
    let Some(root) = root else {
        eprintln!("*** SKIPPED: M7_WORLD is no folder of bricks: the repository's overrides cannot be put over it ***");
        return None;
    };
    let to = std::env::temp_dir().join(format!("7m-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&to);
    std::fs::create_dir_all(&to).unwrap();
    let own = m7_scene::overrides::FOLDER;
    for e in std::fs::read_dir(std::fs::canonicalize(root).unwrap()).unwrap().map(|e| e.unwrap()).filter(|e| e.file_name() != own) {
        std::os::unix::fs::symlink(e.path(), to.join(e.file_name())).unwrap();
    }
    std::os::unix::fs::symlink(concat!(env!("CARGO_MANIFEST_DIR"), "/../../assets/overrides"), to.join(own)).unwrap();
    Some(to)
}

/// The start box of the long race is all on asphalt, with the forecourt that the repository's overrides give it: the map has none.
#[cfg(unix)]
#[test]
fn the_start_box_is_on_asphalt() {
    if std::env::var_os("M7_WORLD").is_none() {
        eprintln!("no bricks (M7_WORLD), skipped");
        return;
    }
    let Some(root) = with_our_overrides("forecourt") else { return };
    let first = crate::world_store::World::open(&root, None).expect("the bricks");
    let area = road_course::region(&first, &long()).expect("no region of these bricks holds the race");
    let mut g = Ground::of(in_world(&root, Some(&area)), &long());
    let at = g.course().box_at;
    g.read(at.0);
    let wrong = off_asphalt(&g.sim.world.clone().unwrap(), at);
    let _ = std::fs::remove_dir_all(&root);
    assert!(wrong.is_empty(), "of 169 points: {wrong:?}");
}

/// The street the run's line is on at `q`: the main road, or else the nearest street of any kind, if the line lies on it
/// or within 1 m of its edge (a choice: a baker may have moved the street a little), and not past its end by more than 2 m.
fn run_street(roads: &dyn Roads, q: [f64; 2]) -> Option<m7_scene::roads::Stretch> {
    let on = |s: &m7_scene::roads::Stretch| {
        let (d, n) = ([q[0] - s.at.p[0], q[1] - s.at.p[1]], s.at.n);
        let (past, across) = (d[0] * n[1] - d[1] * n[0], d[0] * n[0] + d[1] * n[1]);
        past.abs() <= 2.0 && across.abs() <= s.at.hw[usize::from(across > 0.0)] + 1.0
    };
    road_course::street_beside(roads, q, None).filter(on).or_else(|| roads.street_at(q[0], q[1], 30.0, Which::Any).filter(on))
}

/// The asphalt of the street `on` straight across from the foot of a cone at `p` [m], on the side where there is more: up
/// to the street's edge there (not on into a side street), or to another of the `cones` (one within 2 m along the
/// road, a choice above a row's spacing; not those beside `p` in a row along the road).
fn free_across(w: &crate::world_store::World, p: [f64; 2], on: &m7_scene::roads::Stretch, cones: &[[f64; 2]]) -> f64 {
    use crate::cones::CONE_BASE;
    let (c, n) = (on.at.p, on.at.n);
    // (along the road and across it, from `a`)
    let from = |a: [f64; 2], x: [f64; 2]| {
        let d = [x[0] - a[0], x[1] - a[1]];
        (d[1] * n[0] - d[0] * n[1], d[0] * n[0] + d[1] * n[1])
    };
    let free = |side: f64| {
        let asphalt = |d: &f64| {
            let x = [p[0] + side * n[0] * d, p[1] + side * n[1] * d];
            let on = w.terrain.tile_at(x[0], x[1]).map(|t| t.terrain.surface(x[0], x[1]).0);
            matches!(on, Some(m7_scene::Surface::Asphalt | m7_scene::Surface::Paint))
        };
        let street = on.at.hw[usize::from(side > 0.0)] - side * from(c, p).1;
        let edge = (0..400).map(|i| CONE_BASE + 0.05 * i as f64).take_while(asphalt).last().unwrap_or(CONE_BASE);
        let next = cones.iter().map(|x| from(p, *x)).filter(|(along, across)| along.abs() < 2.0 && side * across > 0.5);
        next.map(|(_, across)| side * across - CONE_BASE).fold(edge.min(street), f64::min) - CONE_BASE
    };
    free(1.0).max(free(-1.0))
}

/// What stands on the ground stands well: the gates' posts are off the asphalt, the START board on no road, no
/// cone in the run's way, and no gate runs through a house.
#[test]
fn the_board_the_gates_and_the_cones_fit_these_bricks() {
    use crate::road_course::{near_line, POST_HALF};
    use m7_scene::Surface;
    let mut all = 0;
    for mut g in each() {
        let c = g.course();
        let w = g.sim.world.clone().unwrap();
        let mut wrong = Vec::new();
        // (the surface at a place and the road that holds it)
        let mut at = |p: [f64; 2]| {
            g.read(p);
            let t = w.terrain.tile_at(p[0], p[1]).expect("a tile");
            (t.terrain.surface(p[0], p[1]).0, t.terrain.owner_road(p[0], p[1]))
        };
        for p in c.posts.iter().flatten().flatten() {
            if matches!(at(*p).0, Surface::Asphalt | Surface::Paint) {
                wrong.push(format!("a post at {p:.1?}: on the asphalt"));
            }
        }
        for p in c.board.iter().filter(|p| at(**p).1.is_some()) {
            wrong.push(format!("the board at {p:.1?}: on a road"));
        }
        // (A cone may stand on the road the run goes on: past a corner the run takes, that road's other arm is closed, and
        // a row ends at the road's edge. What counts is the width left up to a cone's foot. On the climb and the coast road
        // 2 m on either side of the run's line, a choice: a lane and its shoulder. (The line rounds a corner by the map's
        // points, up to 4.7 m off the drawn one the rows were set out by; there one cone of 898 has 2.27 m, the rest 2.5.) In the towns' narrow streets of the
        // ways in, half the widest car, the minibus, 1.75 m by its manual.)
        // The line follows the map's points, not the lane a car drives: it may lie at the street's very edge, and a cone
        // that closes a side street's mouth there is near the line and in nobody's way. So a cone nearer than that passes
        // where the widest car on the line still clears its foot, and `WIDE` of the street's asphalt with no other cone in it lies
        // straight across from it: 3.5 m, a choice, twice the widest car.
        const FREE: f64 = 2.0;
        const WIDE: f64 = 2.0 * 1.75;
        const FREE_IN: f64 = 0.5 * 1.75;
        let far = |a: [f64; 2], b: [f64; 2]| (a[0] - b[0]).hypot(a[1] - b[1]);
        let line: Vec<_> = along(&c.climb.pts, 0.5, 0.0).into_iter().chain(along(&c.route.pts, 0.5, 0.0)).collect();
        let ins: Vec<_> = c.ins.iter().flat_map(|w| along(&w.path.pts, 0.5, 0.0)).collect();
        let mut judged = 0;
        let mut divided = 0;
        for &p in &c.hints {
            g.read(p);
            let q = line.iter().map(|q| q.0).min_by(|a, b| far(*a, p).total_cmp(&far(*b, p))).expect("the run's line");
            let off = far(q, p);
            if off < FREE + crate::cones::CONE_BASE {
                judged += 1;
                let Some(on) = run_street(w.as_ref(), q) else {
                    wrong.push(format!("a cone at {p:.1?}: {off:.2} m from the run's line, which is on no street there"));
                    continue;
                };
                let wide = free_across(&w, p, &on, &c.hints);
                let what = format!("a cone at {p:.1?}: {off:.2} m from the run's line, {wide:.2} m of its street free beside it");
                println!("{what}");
                if wide < WIDE || off < FREE_IN + crate::cones::CONE_BASE {
                    wrong.push(what);
                }
            }
            let off = ins.iter().map(|q| far(q.0, p)).fold(f64::INFINITY, f64::min);
            if off < FREE_IN + crate::cones::CONE_BASE {
                wrong.push(format!("a cone at {p:.1?}: {off:.2} m from the way in"));
            }
            // (a divided road has one line for both carriageways: there the car's own lane is held too. A row may narrow it,
            // so a choice: the widest car, on the lane's middle, still passes the cone's foot)
            let near: Vec<_> = line.iter().filter(|q| far(q.0, p) < 15.0).copied().collect();
            if near.is_empty() {
                continue;
            }
            let lanes: Vec<_> = near.into_iter().filter_map(|q| own_carriageway(&g, &c, q)).collect();
            divided += usize::from(!lanes.is_empty());
            let off = lanes.iter().map(|&q| far(q, p)).fold(f64::INFINITY, f64::min);
            if off < FREE_IN + crate::cones::CONE_BASE {
                wrong.push(format!("a cone at {p:.1?}: {off:.2} m from the run's lane on the divided road"));
            }
        }
        println!("{divided} of {} cones beside a divided road, {judged} near the run's line", c.hints.len());
        all += divided;
        let mut at = |p: [f64; 2]| g.read(p);
        for [a, b] in c.posts.into_iter().flatten() {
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
    assert!(all > 0 || std::env::var_os("M7_WORLD").is_none(), "no divided road found: the lane was never compared");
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

/// Every race is driven from its box to its finish: its own lines count, each once and in order, those of a race
/// on the same road do not, and the finish makes a record under its own name.
#[test]
fn every_race_is_driven_from_its_box_to_its_finish() {
    for mut g in each() {
        let c = g.course();
        course_run::arm_here(&mut g.runs, &mut g.sim);
        let line: Vec<_> = along(&whole(&c), 2.0, 0.0);
        let mut read = [f64::MAX; 2];
        for (p, f) in line {
            if (p[0] - read[0]).hypot(p[1] - read[1]) > 50.0 {
                g.read(p);
                read = p;
            }
            g.put(p, f, 0.1);
            assert_eq!(g.course().place, c.place, "the race in hand at {p:.1?}");
            if g.phase() == Some(Phase::Done) {
                break;
            }
        }
        let (k, run) = g.runs.run.as_ref().unwrap();
        let time = run.result.map_or(0.0, |r| r.0);
        println!("{} splits, {time:.1} s at 20 m/s over {:.0} m", c.splits.len(), c.length());
        assert_eq!((run.phase, run.skipped(&g.runs.courses[*k])), (Phase::Done, 0));
        assert!((time - c.length() / 20.0).abs() < 1.0, "{time:.2} s");
        let r = g.runs.records.runs.last().expect("a record");
        assert_eq!((&r.course, &r.version, r.splits.len()), (&c.runs_key, &c.version, c.splits.len()));
    }
}

/// How far from the start line the way out of the box is looked at [m] (a choice: past the climb from the beach to
/// the main road).
const WAY_OUT: f64 = 400.0;

/// The way out from the start line: every one-way street the way it runs, no slope of a quarter or more
/// on the ground driven on.
#[test]
fn the_way_out_of_the_box_can_be_driven() {
    use m7_physics::Terrain;
    let Some(mut g) = bricks() else { return };
    let c = g.course();
    let w = g.sim.world.clone().unwrap();
    let (mut wrong, mut steep, mut one_way) = (Vec::new(), 0.0f64, 0);
    let pts = along(&c.route.part(0.0, WAY_OUT), 0.5, 0.0);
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
    println!("the way out: {WAY_OUT:.0} m, steepest {:.0} %, {one_way} of {} points on one-way streets", 100.0 * steep, pts.len());
    assert!(one_way > 0, "no one-way street on the way");
    assert!(wrong.is_empty(), "{} wrong:\n{}", wrong.len(), wrong.join("\n"));
}

/// No parked vehicle stands in the start box (its footprint grown by 0.5 m, a car door's swing, a choice), nor
/// within 1.5 m (a choice: half the board's 2.5 m width and a little) of the START board or the flag. A start may
/// have none near it; over all races some were looked at, and one of them put in each box, at each board and at each
/// flag is found there.
#[test]
fn no_parked_vehicle_stands_at_the_start() {
    use crate::parking::{in_rect, rects_overlap};
    let (mut seen, mut starts) = (None, Vec::new());
    for mut g in each() {
        let c = g.course();
        let w = g.sim.world.clone().unwrap();
        let (m, yaw) = c.box_at;
        g.read(m);
        let h = 0.5 * road_course::BOX_SIDE;
        let corner = |u: f64, v: f64| [m[0] + u * yaw.cos() + v * yaw.sin(), m[1] - u * yaw.sin() + v * yaw.cos()];
        let start = [corner(h, -h), corner(h, h), corner(-h, h), corner(-h, -h)];
        let list = crate::challenge_list::list();
        let entry = list.iter().find(|e| e.id == g.course().place.key()).unwrap();
        let board = c.board;
        let flag = course_run::marks_here(&g.sim, entry).expect("the run's marks here").flag_at;
        // (what is wrong with a vehicle there)
        let judge = move |v: &crate::parking::Parked| {
            let mut wrong = Vec::new();
            if rects_overlap(&v.corners(0.5), &start) {
                wrong.push(format!("{:?} at {:.2?} in the start box", v.kind, v.c));
            }
            for (p, what) in [(c.board, "START board"), (Some(flag), "flag")] {
                if p.is_some_and(|p| in_rect(&v.corners(1.5), p)) {
                    wrong.push(format!("{:?} at {:.2?} at the {what}", v.kind, v.c));
                }
            }
            wrong
        };
        let (mut near, mut wrong) = (BTreeMap::new(), Vec::new());
        let bricks = crate::world_bricks::area(&w.root, &w.area).expect("its bricks");
        for b in bricks.frame.cells_in([m[0] - 100.0, m[0] + 100.0, m[1] - 100.0, m[1] + 100.0], crate::world_bricks::BRICK_LEVEL, 50.0) {
            let full = bricks.full(b).unwrap();
            for v in full.parked.iter().filter(|v| (v.c[0] - m[0]).hypot(v.c[1] - m[1]) < 100.0) {
                near.insert(v.c.map(|q| (q * 100.0).round() as i64), v.kind);
                wrong.extend(judge(v));
                seen.get_or_insert(*v);
            }
        }
        println!("{} parked vehicles within 100 m of the start box at {m:.1?}: {near:?}", near.len());
        assert!(wrong.is_empty(), "{}", wrong.join("\n"));
        starts.push(([(Some(m), "start box"), (board, "START board"), (Some(flag), "flag")], judge));
    }
    if starts.is_empty() {
        return; // (no bricks)
    }
    let v = seen.expect("no vehicles to look at, at any start");
    for (places, judge) in &starts {
        for (p, what) in places.iter().filter_map(|(p, what)| Some((p.as_ref()?, what))) {
            let there = crate::parking::Parked { c: *p, ..v };
            assert!(judge(&there).iter().any(|w| w.ends_with(what)), "a vehicle put at the {what}, {p:.1?}, is not found");
        }
    }
}

/// Every line of the run lies across its street on the bricks, where the road is divided too: each is drawn.
#[test]
fn every_line_of_the_run_is_drawn_on_bricks() {
    for mut g in each() {
        let c = g.course();
        let w = g.sim.world.clone().unwrap();
        let mut wrong = Vec::new();
        for (l, name) in c.split_lines.iter().zip(c.splits.iter().map(|p| &p.name)).chain([(&c.start_line, &c.start.name), (&c.finish_line, &c.finish.name)]) {
            let at = [0, 1].map(|k| 0.5 * (l[0][k] + l[1][k]));
            g.read(at);
            if let Err(e) = c.fits(&road_course::street_of(w.as_ref()), Some(at)) {
                wrong.push(format!("{name}: {e}"));
            }
        }
        assert!(wrong.is_empty(), "{} of {} lines:\n{}", wrong.len(), c.split_lines.len(), wrong.join("\n"));
    }
}

/// The reset key knows the course's street all along the run on the bricks, but for short pieces: it puts the car back
/// to the last spot it knew, never far. On a divided road that is the carriageway that goes the run's way: a car
/// there is put on it, facing along the run, and one on the other carriageway is not on the course.
#[test]
fn the_reset_key_knows_the_course_all_along_on_bricks() {
    let mut all = 0;
    for mut g in each() {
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
            let pair = w.street_at(line[0], line[1], 30.0, Which::Route).and_then(|on| Some((opposite(&w, &on)?, on)));
            let on = if let Some((a, b)) = pair {
                divided += 1;
                let (with, against) = if goes(&a) > 0.0 { (a, b) } else { (b, a) };
                p = with.at.p;
                // (from its own middle, and from that of the other where the two still lie together)
                let on = c.on_course(w.as_ref(), p);
                for (o, from) in [(&on, p), (&c.on_course(w.as_ref(), against.at.p), against.at.p)] {
                    let Some(o) = o else { continue };
                    let (q, yaw, _) = o.lane;
                    let near = (q[0] - from[0]).hypot(q[1] - from[1]);
                    // (it, or the road that goes on where it ends; at a corner the way of either street, 12 m of the
                    // line, a choice)
                    let goes = |f: [f64; 2]| yaw.cos() * f[0] - yaw.sin() * f[1] > 0.5;
                    let along = pts[k.saturating_sub(6)..(k + 7).min(pts.len())].iter().any(|(_, f)| goes(*f));
                    if near > 12.0 || !along || o.road == against.whole().id {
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
        all += divided;
        // (20 m, a choice: about five cars' lengths)
        assert!(unknown.iter().all(|r| back(r) < 20.0), "{}", text.join("\n"));
    }
    assert!(all > 0 || std::env::var_os("M7_WORLD").is_none(), "no divided road on any course");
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
    let entry = list.iter().find(|e| e.id == long().race.id).unwrap();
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
    g.go(&over_the_line(&r), 0.05);
    assert_eq!(g.phase(), Some(Phase::Running));
    g.read(far.0);
    step(&mut g.runs, &mut g.sim, true);
    assert!(g.sim.world_place.is_some(), "the box's ground had gone");
    g.settle();
    assert!(off(&g, r.box_at.0) < 0.2, "back in the box");
    assert_eq!(g.phase(), Some(Phase::Armed), "armed again");

    g.go(&over_the_line(&r), 0.05);
    let left = along(&r.route.pts, 1.0, 1.8)[2_000];
    let t0 = g.runs.run.as_ref().unwrap().1.t0;
    g.go(&along(&r.route.pts, 2.0, 1.8)[6..1_000], 0.05);
    g.read(left.0);
    g.put(left.0, left.1, 0.05);
    // (Inland, to where the road's ground is let go. R goes by the last place still on the course.)
    let away = [left.0[0], left.0[1] + 6_000.0];
    let inland = along(&[left.0, away], 5.0, 0.0);
    let lane = inland.iter().map_while(|q| r.on_course(g.sim.roads().unwrap(), q.0)).last().expect("on the course").lane;
    // (Seen on these bricks: 5 m inland. A choice above it: the course does not reach far off its road.)
    assert!((lane.0[0] - left.0[0]).hypot(lane.0[1] - left.0[1]) < 15.0, "on the course as far as {:?}", lane.0);
    g.go(&inland, 0.05);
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
    let home = road_course::region(&w, &long()).expect("the run's region");
    let list = crate::challenge_list::list();
    let entry = list.iter().find(|e| e.id == long().race.id).unwrap();
    let others: Vec<String> = w.areas.iter().map(|a| a.name.clone()).collect();
    println!("regions {others:?}, the run in {home}");
    for area in others.iter().filter(|a| **a != home) {
        g.sim.set_world_area(area).unwrap();
        g.settle();
        assert!(road_course::here(&g.sim).is_empty(), "{area} has no race");
        assert!(crate::challenge_list::world_builds(entry, g.sim.world.as_ref().unwrap()), "a ring from {area}");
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
    for l in races::races().iter() {
        for name in [&l.race.start, &l.race.id] {
            assert_eq!(crate::sim::area_named(&w.root, name), road_course::region(&w, l), "{name}");
        }
    }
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
    g.go(&over_the_line(&r), 0.05);
    assert_eq!(g.phase(), Some(Phase::Running));
    assert!(course_run::go(&mut g.runs, &mut g.sim, of(Place::Yard)).is_err());
    assert_eq!(g.phase(), Some(Phase::Running), "a run under way holds the scene");
    g.sim.reset_to_start(0);
    g.settle();
    let every: Vec<Place> = races::races().iter().map(|l| l.place).collect();
    for (p, built) in [
        (Place::Yard, vec![Place::Circuit, Place::Yard]),
        (long().place, every),
        (Place::Circuit, vec![Place::Circuit, Place::Yard]),
    ] {
        assert_eq!(course_run::go_refused(&g.runs, &g.sim, of(p)), None, "{p:?}");
        course_run::go(&mut g.runs, &mut g.sim, of(p)).unwrap();
        g.settle();
        assert_eq!(places(&g), built, "Go to {p:?}");
        let (k, run) = g.runs.run.as_ref().unwrap();
        assert_eq!((g.runs.courses[*k].place, run.phase), (p, Phase::Ready), "in its box");
        assert_eq!(g.runs.placed().is_some(), !p.is_race(), "the lot's own metres");
        assert_eq!(g.sim.world.as_ref().unwrap().area == lot, !p.is_race());
    }
}

/// A tool, no check: the ground round the places of `M7_ROUND` (a file, a latitude and a longitude on each line)
/// as the bricks have it, written to `M7_OUT` (JSON, in the coast region's metres): roads with their cross-sections,
/// houses, walls, guard rails and barriers, and the race's own lines and cones. `tools/cone-rows.py` builds rows of cones from it. The
/// file holds the map's data: it stays out of the repository.
#[test]
#[ignore]
fn write_the_ground_round_places() {
    use serde_json::json;
    // (Choice: past the widest crossroads, and what a picture of the place shows.)
    const ROUND: f64 = 150.0;
    let (Ok(places), Ok(out)) = (std::env::var("M7_ROUND"), std::env::var("M7_OUT")) else {
        eprintln!("M7_ROUND and M7_OUT not set: nothing to write");
        return;
    };
    let Some(mut g) = bricks() else { return };
    let c = g.course();
    let w = g.sim.world.clone().unwrap();
    let geo = w.georef();
    let near = |q: &[f64; 2], p: [f64; 2]| (q[0] - p[0]).hypot(q[1] - p[1]) < ROUND;
    let route = along(&c.route.pts, 1.0, 0.0);
    let mut spots = Vec::new();
    for l in std::fs::read_to_string(places).expect("M7_ROUND").lines() {
        let v: Vec<f64> = l.split_whitespace().map(|x| x.parse().expect("latitude longitude")).collect();
        let p = geo.latlon_to_local(v[0], v[1]);
        g.read(p);
        let (mut roads, mut houses, mut walls, mut rails) = (BTreeMap::new(), Vec::new(), Vec::new(), Vec::new());
        for t in w.terrain.tiles_near(p[0], p[1], ROUND) {
            for (i, r) in t.scene.roads.iter().enumerate() {
                let own = roads.entry(t.terrain.piece(i).id).or_insert_with(|| (r.clone(), BTreeMap::new()));
                for q in r.samples.iter().filter(|q| near(&q.p, p)) {
                    let at = json!([q.s, q.p[0], q.p[1], q.n[0], q.n[1], q.hw[0], q.hw[1], q.verge, q.kerb[0], q.kerb[1], q.y, q.flags]);
                    own.1.insert((q.s * 100.0).round() as i64, at);
                }
            }
            let cell = t.scene.buildings.iter().filter(|b| b.pts.iter().any(|q| near(q, p)));
            houses.extend(cell.map(|b| json!(b.pts)));
            let cell = t.scene.walls.iter().filter(|b| b.pts.iter().any(|q| near(q, p)));
            walls.extend(cell.map(|b| json!({"pts": b.pts, "thick": b.thick, "kind": b.kind})));
            let cell = t.scene.rails.iter().chain(&t.scene.barriers).filter(|b| b.pts.iter().any(|q| near(&[q[0], q[2]], p)));
            rails.extend(cell.map(|b| json!(b.pts)));
        }
        let of = |(id, (r, at)): (u32, (m7_scene::format::Road, BTreeMap<i64, serde_json::Value>))| {
            let at: Vec<_> = at.into_values().collect();
            (!at.is_empty()).then(|| json!({"id": id, "name": r.name, "kind": format!("{:?}", r.kind), "osm": r.osm, "oneway": r.oneway, "at": at}))
        };
        let roads: Vec<_> = roads.into_iter().filter_map(of).collect();
        // (the surface every quarter of a metre in a square of 100 m, a letter each: what the car drives on, and what
        // not; a capital where it is the road the run goes on beside it)
        let mut ground = String::with_capacity(400 * 401);
        let run: Vec<_> = route.iter().map(|q| q.0).filter(|q| near(q, p)).collect();
        for k in 0..400 {
            let z = p[1] - 50.0 + 0.25 * (k as f64 + 0.5);
            for i in 0..400 {
                let x = p[0] - 50.0 + 0.25 * (i as f64 + 0.5);
                let t = w.terrain.tile_at(x, z);
                let far = |q: &[f64; 2]| (q[0] - x).hypot(q[1] - z);
                let on = run.iter().min_by(|a, b| far(a).total_cmp(&far(b))).filter(|q| far(q) < 20.0);
                let own = t.as_ref().zip(on).is_some_and(|(t, q)| {
                    let its = t.terrain.owner_road(x, z);
                    its.is_some() && its == t.terrain.owner_road(q[0], q[1])
                });
                let what = match t.map(|t| t.terrain.surface(x, z).0) {
                    Some(m7_scene::Surface::Asphalt | m7_scene::Surface::Paint) => 'a',
                    Some(m7_scene::Surface::Stone) => 's',
                    Some(m7_scene::Surface::Pavement) => 'p',
                    Some(m7_scene::Surface::Island) => 'i',
                    Some(m7_scene::Surface::Verge) => 'v',
                    _ => '.',
                };
                ground.push(if own { what.to_ascii_uppercase() } else { what });
            }
            ground.push('\n');
        }
        println!("{} {}: {} roads, {} houses, {} walls", v[0], v[1], roads.len(), houses.len(), walls.len());
        spots.push(json!({"latlon": [v[0], v[1]], "p": p, "roads": roads, "houses": houses, "walls": walls, "rails": rails, "ground": ground}));
    }
    let o = [0.0, 0.0];
    let all = json!({
        "climb": c.climb.pts, "route": c.route.pts, "ins": c.ins.iter().map(|i| &i.path.pts).collect::<Vec<_>>(),
        "at_line": c.at_line, "in_from": c.ins.iter().map(|i| i.from).collect::<Vec<_>>(),
        "length": c.length(), "splits": c.splits.iter().map(|s| (&s.name, s.m)).collect::<Vec<_>>(),
        "split_lines": c.split_lines, "start_line": c.start_line, "finish_line": c.finish_line, "box": c.box_at,
        "version": c.version, "cones": c.hints, "zero": geo.latlon(o), "spots": spots,
    });
    std::fs::write(out, all.to_string()).expect("M7_OUT");
}

/// Whether the ground at `p` is a road's surface.
fn paved(g: &Ground, p: [f64; 2]) -> bool {
    use m7_scene::Surface;
    let t = g.sim.world.as_ref().and_then(|w| w.terrain.tile_at(p[0], p[1]));
    t.is_some_and(|t| matches!(t.terrain.surface(p[0], p[1]).0, Surface::Asphalt | Surface::Paint | Surface::Stone))
}

/// Whether a house's side is within `by` [m] of `p`.
fn near_a_house(w: &crate::world_store::World, p: [f64; 2], by: f64) -> bool {
    let off = |a: [f64; 2], b: [f64; 2]| {
        let d = [b[0] - a[0], b[1] - a[1]];
        let u = (((p[0] - a[0]) * d[0] + (p[1] - a[1]) * d[1]) / (d[0] * d[0] + d[1] * d[1]).max(1e-9)).clamp(0.0, 1.0);
        (p[0] - a[0] - u * d[0]).hypot(p[1] - a[1] - u * d[1])
    };
    let sides = |b: &m7_scene::format::Building| (0..b.pts.len()).any(|i| off(b.pts[i], b.pts[(i + 1) % b.pts.len()]) < by);
    w.terrain.tiles_near(p[0], p[1], by).iter().any(|t| t.scene.buildings.iter().any(sides))
}

/// The carriageway against `on`, beside it: a one-way main road, and within 30 m (a choice) across it another of the
/// same name that goes the other way.
fn opposite(w: &crate::world_store::World, on: &m7_scene::roads::Stretch) -> Option<m7_scene::roads::Stretch> {
    use m7_scene::format::RoadKind;
    let a = on.road();
    if a.kind != RoadKind::Main || !a.oneway {
        return None;
    }
    let (c, n) = (on.at.p, on.at.n);
    let found = (1..=15).flat_map(|i| [2.0 * i as f64, -2.0 * i as f64]).find_map(|d| {
        let s = w.street_at(c[0] + d * n[0], c[1] + d * n[1], 1.0, Which::Route)?;
        let b = s.road();
        let against = n[0] * s.at.n[0] + n[1] * s.at.n[1] < -0.5;
        (s.whole().id != on.whole().id && b.kind == RoadKind::Main && b.oneway && a.name == b.name && against).then_some(s)
    });
    found
}

/// Where the course's line at `at` (a place, the way it runs) lies on a divided road: the run's own place on it,
/// in the lane of the carriageway that goes its way.
fn own_carriageway(g: &Ground, c: &Resolved, at: ([f64; 2], [f64; 2])) -> Option<[f64; 2]> {
    let w = g.sim.world.as_ref()?;
    let (p, f) = at;
    let on = road_course::street_beside(w.as_ref(), p, None)?;
    let other = opposite(w, &on)?;
    let goes = on.at.n[1] * f[0] - on.at.n[0] * f[1];
    let own = if goes > 0.0 { on.at.p } else { other.at.p };
    let lane = c.on_course(w.as_ref(), own).map_or(own, |o| o.lane.0);
    // (beside the point, not further on or back: past a street's end its nearest point is the end)
    let along = (lane[0] - p[0]) * f[0] + (lane[1] - p[1]) * f[1];
    (along.abs() < 3.0).then_some(lane)
}

/// From behind every row of cones, by one way into the town or the other, the reset key puts the car back where it
/// last was on the course: on a road's surface, facing along the run, which goes on at one reset's penalty.
#[test]
fn the_reset_key_brings_the_car_back_from_behind_every_row() {
    let Some(g) = bricks() else { return };
    let c = g.course();
    let far = |a: [f64; 2], b: [f64; 2]| (a[0] - b[0]).hypot(a[1] - b[1]);
    // (a row: cones that follow each other within 2.5 m, a choice above their spacing; looked at behind its first cone
    // and its last, and every 10 m between)
    let mut places = Vec::new();
    for (k, &q) in c.hints.iter().enumerate() {
        let (starts, ends) = (k == 0 || far(c.hints[k - 1], q) >= 2.5, c.hints.get(k + 1).is_none_or(|&n| far(n, q) >= 2.5));
        if starts || ends || far(*places.last().unwrap(), q) >= 10.0 {
            places.push(q);
        }
    }
    let (mut left, mut over): (Vec<usize>, Vec<usize>) = ((0..places.len()).collect(), Vec::new());
    for way in 0..c.ins.len() {
        let looked = back_from_behind(bricks().unwrap(), way, &places);
        println!("way in {way}: {} of {} places looked at", looked.0.len(), places.len());
        left.retain(|k| !looked.0.contains(k));
        over.extend(looked.1);
    }
    // (a row beside the finish: a car behind it has passed the finish, and the run is over)
    let beside: Vec<_> = left.iter().filter(|k| over.contains(k)).map(|&k| places[k]).collect();
    println!("behind {beside:.1?} the run is over, whichever way in");
    assert!(beside.iter().all(|&q| far(q, c.finish_line[0]) < 20.0), "the run is over far from the finish: {beside:.1?}");
    left.retain(|k| !over.contains(k));
    let left: Vec<_> = left.into_iter().map(|k| places[k]).collect();
    assert!(left.is_empty(), "looked at by no way in: {left:.1?}");
}

/// The places looked at by the way in `way`: those within 60 m of it (a choice: the rows on a way beside the course
/// stand up to 54 m off), and the place, if any, behind which the run was over.
fn back_from_behind(mut g: Ground, way: usize, places: &[[f64; 2]]) -> (Vec<usize>, Option<usize>) {
    let c = g.course();
    let w = g.sim.world.clone().unwrap();
    let line = along(&whole_by(&c, way), 5.0, 0.0);
    // (what lies before the fork is looked at by the course's own way)
    let first = if way == 0 { 0 } else { (c.ins[way].from / 5.0) as usize - 10 };
    let far = |a: [f64; 2], b: [f64; 2]| (a[0] - b[0]).hypot(a[1] - b[1]);
    // (from the line while the run is on: 10 m past the start line at least, and 10 m before the finish, which the
    // line passes by 20 m)
    let on = ((c.at_line + 10.0) / 5.0) as usize..line.len() - 6;
    let mut by = BTreeMap::<usize, Vec<usize>>::new();
    for (k, &q) in places.iter().enumerate() {
        let i = on.clone().min_by(|&a, &b| far(line[a].0, q).total_cmp(&far(line[b].0, q))).unwrap();
        if i >= first && far(line[i].0, q) < 60.0 {
            by.entry(i).or_default().push(k);
        }
    }
    let (mut read, mut looked, mut wrong, mut streets, mut over) = ([f64::MAX; 2], Vec::new(), Vec::new(), 0, None);
    course_run::arm_here(&mut g.runs, &mut g.sim);
    // (how far on along the run the car was put back at most, and where)
    let mut ahead = (0.0f64, [0.0; 2]);
    // (where the car last was on the course: its lane there)
    let mut known = g.at();
    for (i, &(p, f)) in line.iter().enumerate() {
        if far(read, p) > 50.0 {
            g.read(p);
            read = p;
        }
        let here = own_carriageway(&g, &c, (p, f)).unwrap_or(p);
        g.put(here, f, 0.4);
        known = c.on_course(w.as_ref(), here).map_or(known, |o| o.lane.0);
        for k in by.remove(&i).unwrap_or_default() {
            let (q, l) = (places[k], far(p, places[k]).max(0.1));
            let behind = [q[0] + (q[0] - p[0]) / l * 10.0, q[1] + (q[1] - p[1]) / l * 10.0];
            // (from the line each time: a car put back stands on another spot of the course)
            g.put(here, f, 0.4);
            g.put(behind, f, 1.0);
            // (past the finish: the run is over, the other way in looks there)
            if g.phase() == Some(Phase::Done) {
                over = Some(k);
                break;
            }
            // (behind the row is a street of the course too, another part of it: the car is put back on that)
            let street = c.on_course(w.as_ref(), behind).map(|o| o.lane);
            streets += usize::from(street.is_some());
            let resets = |g: &Ground| g.runs.run.as_ref().map_or(0, |r| r.1.road_resets);
            let before = resets(&g);
            g.sim.reset_in_place(0);
            step(&mut g.runs, &mut g.sim, false);
            g.settle();
            looked.push(k);
            let (at, to) = (g.at(), street.map_or(known, |l| l.0));
            let nose = g.sim.cars[0].car.chassis_pose().rotation * Vector3::x();
            // (on another street of the course, that lane's way; else, at a corner the way of either street: of the line
            // within 12 m, a choice)
            let goes = |f: [f64; 2]| nose.x * f[0] + nose.z * f[1] > 0.5;
            let along = match street {
                Some((_, yaw, _)) => goes([yaw.cos(), -yaw.sin()]),
                None => line.iter().any(|(l, f)| far(*l, at) < 12.0 && goes(*f)),
            };
            let paved = paved(&g, at);
            // (to the metre, as it settles on its wheels; 40 m back at most, a choice: the course's street is not known
            // for some metres at a junction or where a divided road begins)
            let on = (at[0] - p[0]) * f[0] + (at[1] - p[1]) * f[1];
            if street.is_none() && on > ahead.0 {
                ahead = (on, p);
            }
            let back = far(at, to) < 1.0 && (street.is_some() || far(to, p) < 40.0);
            if !back || !along || !paved || resets(&g) != before + 1 || g.phase() != Some(Phase::Running) {
                let what = format!("asked at {to:.1?}, along the run {along}, paved {paved}, {} resets, {:?}", resets(&g) - before, g.phase());
                wrong.push(format!("km {:.3}, from {behind:.1?}: at {at:.1?}, {:.1} m from {p:.1?}, {what}", i as f64 * 0.005, far(at, p)));
            }
        }
        if g.phase() == Some(Phase::Done) {
            break;
        }
    }
    println!("way in {way}: behind {streets} places another street of the course");
    println!("way in {way}: put back {:.1} m further on at most, from {:.1?}", ahead.0, ahead.1);
    assert!(wrong.is_empty(), "way in {way}: {} wrong of {}:\n{}", wrong.len(), looked.len(), wrong.join("\n"));
    (looked, over)
}

/// How far off the line its lane is, every half metre, filled in where it is not known: on as before and after, over
/// 60 m at most (a choice).
fn fill(off: &mut [Option<[f64; 2]>]) {
    let found: Vec<usize> = (0..off.len()).filter(|&k| off[k].is_some()).collect();
    for w in found.windows(2).filter(|w| w[1] - w[0] <= 120) {
        let (a, b) = (off[w[0]].unwrap(), off[w[1]].unwrap());
        for k in w[0] + 1..w[1] {
            let u = (k - w[0]) as f64 / (w[1] - w[0]) as f64;
            off[k] = Some([a[0] + u * (b[0] - a[0]), a[1] + u * (b[1] - a[1])]);
        }
    }
}

/// The whole run driven by a script, with the car's physics and the cones out: from the first asphalt, along the course's
/// line at 50 km/h at most, backing up where a corner is too sharp, over the finish. No cone is touched and the run counts as finished. Slow (24 km).
#[test]
#[ignore]
fn a_script_drives_the_whole_run_and_touches_no_cone() {
    // (Choices: the pace on straight road [m/s], the sideways grip used in bends [m/s2], how far round a corner
    // the line is rounded, how far ahead the script looks at least and how far off the line it may be [m], and the
    // cosine of the turn from which a corner is taken by backing up.)
    const PACE: f64 = 50.0 / 3.6;
    const SIDE: f64 = 2.0;
    const ROUND: f64 = 5.0;
    const LOOK: f64 = 4.5;
    const WIDE: f64 = 10.0;
    const SHARP: f64 = -0.4;
    let Some(mut g) = bricks() else { return };
    let c = g.course();
    // (on a divided road, whose two carriageways the course has one line for, in the lane of the run's own; the
    // corners rounded, as a car takes them: each point the middle of the line `ROUND` either way)
    // (`M7_WAY`: the way into the town, the course's own without it)
    let way = std::env::var("M7_WAY").map_or(0, |m| m.parse::<usize>().expect("M7_WAY"));
    let mut sharp = along(&whole_by(&c, way), 0.5, 0.0);
    let mut read = [f64::MAX; 2];
    let mut own = Vec::new();
    for q in &sharp {
        if (q.0[0] - read[0]).hypot(q.0[1] - read[1]) > 50.0 {
            read = q.0;
            g.read(read);
        }
        own.push(own_carriageway(&g, &c, *q).map(|o| [o[0] - q.0[0], o[1] - q.0[1]]));
    }
    // (where one of the two is not found for a few metres, on as before and after)
    fill(&mut own);
    let mut divided = Vec::new();
    for (q, o) in sharp.iter_mut().zip(&own) {
        if let Some(o) = o {
            q.0 = [q.0[0] + o[0], q.0[1] + o[1]];
            divided.push((q.0, *o));
        }
    }
    // (beside a house, closer than a car's half width and a hand, in the street's right-hand lane: the map's line may
    // touch a corner. 1.3 m, a choice)
    let (mut read, mut lanes, mut by) = ([f64::MAX; 2], Vec::new(), Vec::new());
    for (k, q) in sharp.iter().enumerate() {
        if (q.0[0] - read[0]).hypot(q.0[1] - read[1]) > 50.0 {
            read = q.0;
            g.read(read);
        }
        let w = g.sim.world.as_ref().unwrap();
        // (beside the point, as `own_carriageway` has it: where a street goes on in another, the course may already
        // name the next one's start, up to `STREET_REACH` ahead)
        let off = c.on_course(w.as_ref(), q.0).map(|o| [o.lane.0[0] - q.0[0], o.lane.0[1] - q.0[1]]);
        lanes.push(off.filter(|o| (o[0] * q.1[0] + o[1] * q.1[1]).abs() < 3.0));
        if near_a_house(w, q.0, 1.3) {
            by.push(k);
        }
    }
    // (where it is not known for some metres, on as before and after)
    let none = by.iter().filter(|&&k| lanes[k].is_none()).count();
    fill(&mut lanes);
    // (and from `ROUND` and 2 m before it to as far after, or the rounding of the line takes half of it back)
    let reach = (2.0 * (ROUND + 2.0)) as usize;
    let mut housed = 0;
    for (k, q) in sharp.iter_mut().enumerate() {
        if let (true, Some(l)) = (by.iter().any(|b| b.abs_diff(k) <= reach), lanes[k]) {
            q.0 = [q.0[0] + l[0], q.0[1] + l[1]];
            housed += 1;
        }
    }
    eprintln!("{housed} places of the line taken into the lane beside a house, whose lane was not known at {none}");
    let soft: Vec<_> = (0..sharp.len())
        .map(|i| {
            let n = ((2.0 * ROUND) as usize).min(i).min(sharp.len() - 1 - i);
            let sum = sharp[i - n..=i + n].iter().fold([0.0; 2], |s, q| [s[0] + q.0[0], s[1] + q.0[1]]);
            sum.map(|s| s / (2 * n + 1) as f64)
        })
        .collect();
    let line = along(&soft, 0.5, 0.0);
    // (`M7_CAR`: the car, la Scheggia without it; one with a 4x4 lever has it in)
    if let Ok(car) = std::env::var("M7_CAR") {
        // (its ground read first: a car put where there is none waits for it, and the run's clock with it)
        g.read(g.at());
        g.sim.change_car_in_place(0, CarKind::parse(&car).expect("M7_CAR"));
        g.sim.cars[0].toggle_transfer();
        // (and the change seen before the run is armed: a new car ends the run it finds)
        g.settle();
    }
    g.sim.reset_cones();
    course_run::arm_here(&mut g.runs, &mut g.sim);
    // (`M7_FROM`: where on the line the car sets off under its own power [m], carried there from the box. 25: past
    // the beach sand and the grass under the box: known issue, `the_start_box_is_on_asphalt`)
    let from = std::env::var("M7_FROM").map_or(25.0, |m| m.parse::<f64>().expect("M7_FROM"));
    // (`M7_TO`: where the drive ends without a finish [m])
    let to = std::env::var("M7_TO").map_or(f64::MAX, |m| m.parse::<f64>().expect("M7_TO"));
    assert!(to > from + 10.0 && 2.0 * from + 20.0 < line.len() as f64, "M7_FROM {from}, M7_TO {to}: nothing to drive");
    let mut i = (2.0 * from) as usize;
    g.go(&line[..i], 0.05);
    g.read(line[i].0);
    g.put(line[i].0, line[i].1, 0.05);
    let (mut read, mut still, mut far, mut shift, mut tick) = (g.at(), 0, 0.0f64, 0, 0u64);
    let mut since = (0, 0);
    let (mut back, mut backed, mut until) = (None::<([f64; 2], u64)>, 0, 0);
    let mut hit = std::collections::BTreeSet::new();
    let (mut split, mut strip) = (0, Vec::new());
    let mut foot = 0.2;
    while g.phase() != Some(Phase::Done) && i + 4 < line.len() && (i as f64) < 2.0 * to {
        let car = &g.sim.cars[0].car;
        let (tl, pose, wb) = (*car.telemetry(), car.chassis_pose(), car.params().wheelbase);
        let lock = car.info().full_lock_deg.abs().to_radians();
        let f = pose.rotation * Vector3::x();
        let p = g.at();
        let off = |k: usize| (line[k].0[0] - p[0]).hypot(line[k].0[1] - p[1]);
        while i + 1 < line.len() && off(i + 1) <= off(i) {
            i += 1;
        }
        far = far.max(off(i));
        // (a minute at one place: what is there)
        since = if i > since.0 { (i, tick) } else { since };
        // (what is there, for a car that does not go on)
        let there = |g: &Ground| {
            let next: Vec<_> = line[i.saturating_sub(20)..].iter().step_by(10).take(9).map(|q| q.0).collect();
            let gone = |q: [f64; 2]| (q[0] - p[0]).hypot(q[1] - p[1]);
            let near = |o: &&crate::layout::Obstacle| match o.shape {
                crate::layout::Shape::Circle { c, r } => gone(c) < r + 6.0,
                crate::layout::Shape::Aabb { c, half } | crate::layout::Shape::Turned { c, half, .. } => gone(c) < half[0].hypot(half[1]) + 6.0,
                crate::layout::Shape::Segment { a, b, .. } => gone(a) + gone(b) < (a[0] - b[0]).hypot(a[1] - b[1]) + 6.0,
            };
            let solid: Vec<_> = g.sim.layout.obstacles.iter().filter(near).collect();
            format!("km {:.3}: {p:.1?} facing {:.2?}, the line {next:.1?}, solid near: {solid:.1?}", i as f64 * 0.0005, [f.x, f.z])
        };
        assert!(tick <= since.1 + 60_000, "a minute at {}", there(&g));
        assert!(off(i) < WIDE, "{:.1} m off the line at km {:.3}: {p:.1?}", off(i), i as f64 * 0.0005);
        let v = tl.speed;
        let at = line[(i + (2.0 * (0.6 * v).max(LOOK)) as usize).min(line.len() - 1)];
        // (where its place on the line is on a divided road, the car is on asphalt, and on the run's side of the
        // course's line, which runs between the two carriageways; the side where they lie 3 m apart from it or more)
        let here = line[i].0;
        if let Some((own, o)) = divided.iter().find(|(q, _)| (q[0] - here[0]).hypot(q[1] - here[1]) < 1.0) {
            split += 1;
            let side = (p[0] - own[0] + o[0]) * o[0] + (p[1] - own[1] + o[1]) * o[1];
            if !paved(&g, p) || o[0].hypot(o[1]) > 3.0 && side <= 0.0 {
                strip.push((i as f64 * 0.0005, p));
            }
        }
        let rel = [at.0[0] - p[0], at.0[1] - p[1]];
        let (l, h) = (rel[0].hypot(rel[1]).max(0.1), f.x.hypot(f.z));
        let sin = (rel[1] * f.x - rel[0] * f.z) / (l * h);
        let ahead = rel[0] * f.x + rel[1] * f.z;
        let turn = if ahead > 0.0 { (2.0 * wb * sin / l).atan() } else { sin.signum() * lock };
        // (the tightest bend within the braking distance)
        let mut want = PACE;
        for k in (0..(2.0 * (8.0 + v * v / 4.0)) as usize).step_by(4) {
            let (Some(a), Some(b)) = (line.get(i + k), line.get(i + k + 16)) else { break };
            let bend = (a.1[0] * b.1[1] - a.1[1] * b.1[0]).atan2(a.1[0] * b.1[0] + a.1[1] * b.1[1]).abs() / 8.0;
            let there = (SIDE / bend.max(1e-4)).sqrt().max(2.5);
            want = want.min((there * there + 2.0 * 2.0 * 0.5 * k as f64).sqrt());
        }
        let e = want - v;
        // (a corner too sharp for one sweep: stop, back up on the other lock, go on)
        let gear = tl.gear;
        // (the fastest wheel's rim no more than 25 % and 0.1 m/s ahead of the car, as the drivers on soil in `training`)
        let r = [car.params().tyre_front.radius, car.params().tyre_rear.radius];
        let rim = (0..4).map(|k| tl.wheels[k].spin_speed * r[k / 2]).fold(f64::MIN, f64::max);
        foot = (foot + (1.25 * v.max(0.0) + 0.1 - rim) * 0.01).clamp(0.0, 1.0);
        let askew = sin.atan2(ahead / (l * h));
        let behind = &line[i.saturating_sub(16)].1;
        let turns = (0..32).step_by(4).filter_map(|k| line.get(i + k)).any(|q| q.1[0] * behind[0] + q.1[1] * behind[1] < SHARP);
        let limit = if turns { 0.9 } else { 1.5 };
        if back.is_none() && tick > until && gear > 0 && v < 4.0 && askew.abs() > limit {
            back = Some((p, tick));
            backed += 1;
        }
        if let Some((b, since)) = back {
            // (a soft verge may hold the wheels: then on again, forwards)
            let stuck = tick > since + 7_000;
            if gear < 0 && (askew.abs() < 0.3 || (p[0] - b[0]).hypot(p[1] - b[1]) > 5.0 || stuck) {
                back = None;
                until = if stuck { tick + 4_000 } else { 0 };
            }
        }
        let mut raw = crate::controls::shaping::RawInput {
            direct_steer: true,
            direct_pedals: true,
            steer: (turn / lock).clamp(-1.0, 1.0),
            // (a light foot off the line: on the beach's loose sand a wheel spins, and digs down to the firm)
            throttle: if i < 100 { foot.min((0.2 + 0.3 * e).clamp(0.0, 0.8)) } else { (0.2 + 0.3 * e).clamp(0.0, 0.8) },
            brake: (-0.25 * e - 0.1).clamp(0.0, 1.0),
            ..Default::default()
        };
        if back.is_some() || gear <= 0 {
            let go = back.is_some() && gear < 0;
            raw.steer = if go { -raw.steer.signum() } else { raw.steer };
            raw.throttle = if go && v < 1.5 { 0.35 } else { 0.0 };
            raw.brake = if go { 0.0 } else { 0.5 };
        }
        if back.is_some() {
            if gear >= 0 && v < 0.3 && tick >= shift + 700 {
                g.sim.cars[0].queue_shift(false);
                shift = tick;
            }
        } else if tick >= shift + 700 {
            // (by the car's speed: wheels that spin on the beach's sand are no reason for the next gear)
            if tl.gear <= 0 || tl.rpm > 4500.0 && tl.gear < 4 && v > 5.0 * tl.gear as f64 {
                g.sim.cars[0].queue_shift(true);
                shift = tick;
            } else if tl.rpm < 1800.0 && tl.gear > 1 {
                g.sim.cars[0].queue_shift(false);
                shift = tick;
            }
        }
        for _ in 0..10 {
            g.sim.tick(&raw);
        }
        tick += 10;
        step(&mut g.runs, &mut g.sim, false);
        still = if v < 0.3 { still + 1 } else { 0 };
        assert!(still < 3000, "stands still, gear {} at {:.0} rpm, at {}", tl.gear, tl.rpm, there(&g));
        for (k, q) in g.sim.hint_cones.iter().enumerate() {
            if q.hit && hit.insert(k) {
                eprintln!("cone {k} hit at km {:.3}, {p:.1?}", i as f64 * 0.0005);
            }
        }
        if (p[0] - read[0]).hypot(p[1] - read[1]) > 50.0 {
            g.read(p);
            g.sim.stand_cones();
            read = p;
        }
        if tick % 60_000 == 0 {
            eprintln!("{:4} s  km {:.2}  {:.0} km/h  {:?}", tick / 1000, i as f64 * 0.0005, v * 3.6, g.phase());
        }
    }
    let run = g.runs.run.as_ref().map(|r| (r.1.phase, r.1.result, r.1.penalties()));
    eprintln!("{} cones out, {} hit, {far:.2} m off the line at most, backed up {backed} times, {run:?}", c.hints.len(), hit.len());
    let end = if to < f64::MAX { Phase::Running } else { Phase::Done };
    assert_eq!(g.phase(), Some(end), "the clock runs at M7_TO, or the run is finished");
    assert!(hit.is_empty(), "cones touched: {hit:?}");
    eprintln!("{split} looks on the divided road, {} off its asphalt: {:.3?}", strip.len(), &strip[..strip.len().min(9)]);
    assert!(strip.is_empty(), "off the run's own carriageway");
    assert!(split > 0 || divided.is_empty() || from > 25.0 || to < f64::MAX, "the divided road was not looked at");
}

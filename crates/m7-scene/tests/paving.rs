//! Baked bricks, joined as the game joins them: nothing stands on the paving a car drives on.
//!
//! `M7_BRICKS=FOLDER cargo test --release -p m7-scene --test paving -- --ignored`, where `FOLDER`
//! has the folders `osm/` and `open/` of bricks of format v12.

mod on_paving;

use m7_cells::s2cell::Cell;
use m7_open_format::Ground;
use m7_osm_format::{land, Brick};
use m7_scene::format::wall;
use m7_scene::join::{self, Base, Piece, Records, Rim};
use m7_scene::Scene;
use on_paving::{crossings, standing, Stands, P2};
use std::sync::Arc;
use std::collections::{BTreeMap, BTreeSet};

/// All bricks of a folder.
struct Bricks {
    maps: BTreeMap<Cell, Brick>,
    grounds: BTreeMap<Cell, Arc<Ground>>,
    rims: BTreeMap<Cell, Rim>,
}

impl Bricks {
    fn read(folder: &str) -> Bricks {
        let files = |sub: &str, end: &str| -> Vec<(Cell, Vec<u8>)> {
            let all = std::fs::read_dir(format!("{folder}/{sub}/11")).unwrap().map(|e| e.unwrap().path());
            let of = |p: std::path::PathBuf| {
                let n = p.file_name()?.to_str()?.to_owned();
                n.ends_with(end).then(|| (Cell::from_token(n.split('.').next().unwrap()).unwrap(), std::fs::read(&p).unwrap()))
            };
            all.filter_map(of).collect()
        };
        let maps = files("osm", ".map.m7z").into_iter().map(|(c, b)| (c, Brick::read(&m7_osm_format::Object::from_bytes(&b).unwrap()).unwrap())).collect();
        let grounds: BTreeMap<Cell, Arc<Ground>> = files("open", ".ground.m7z").into_iter().map(|(c, b)| (c, Arc::new(Ground::of(&m7_open_format::Object::from_bytes(&b).unwrap()).unwrap()))).collect();
        let rims = grounds.iter().map(|(c, g)| (*c, Rim::of(*c, g))).collect();
        Bricks { maps, grounds, rims }
    }

    fn base<T>(&self, c: Cell, f: impl FnOnce(Base) -> T) -> T {
        let none = Brick::default();
        let map = |c: &Cell| (*c, self.maps.get(c).unwrap_or(&none));
        let beside = join::beside(c);
        let mut maps: Vec<(Cell, &Brick)> = [c].iter().chain(&beside).map(map).collect();
        loop {
            let next = join::further(c, &maps);
            if next.is_empty() {
                break;
            }
            maps.extend(next.iter().map(map));
        }
        let past = join::leans_on(c, &maps).iter().filter_map(|n| self.grounds.get(n).cloned()).collect();
        let rims: Vec<&Rim> = beside.iter().filter_map(|n| self.rims.get(n)).collect();
        let bricks: BTreeSet<Cell> = beside.iter().copied().filter(|n| self.grounds.contains_key(n)).chain([c]).collect();
        f(Base::new(c, Records { maps: &maps, ground: &self.grounds[&c], rims: &rims, past, bricks }))
    }

    fn scene(&self, c: Cell) -> Scene {
        let round: Vec<Vec<Piece>> = join::beside(c).into_iter().chain([c]).filter(|o| self.grounds.contains_key(o)).map(|o| self.base(o, |b| b.edge())).collect();
        let round: Vec<&[Piece]> = round.iter().map(|p| &p[..]).collect();
        self.base(c, |b| {
            let inner = b.inner();
            b.scene(inner, &round)
        })
    }
}

/// Runs over all bricks, a few at a time.
fn each(b: &Bricks, one: impl Fn(Cell, Scene) -> Vec<String> + Sync) -> Vec<String> {
    let cells: Vec<Cell> = b.grounds.keys().copied().collect();
    let next = std::sync::atomic::AtomicUsize::new(0);
    std::thread::scope(|s| {
        let run = || std::iter::from_fn(|| cells.get(next.fetch_add(1, std::sync::atomic::Ordering::Relaxed))).flat_map(|c| one(*c, b.scene(*c))).collect::<Vec<_>>();
        (0..4).map(|_| s.spawn(run)).collect::<Vec<_>>().into_iter().flat_map(|t| t.join().unwrap()).collect()
    })
}

/// A place of a brick's frame, north and east [degrees].
fn place(c: Cell, p: P2) -> String {
    let l = m7_scene::s2cell::latlon_of_xyz(m7_osm_format::frame_of(c).xyz(p[0], p[1]));
    format!("{:.6}, {:.6}", l[0], l[1])
}

/// No wall and no rail stands on a road, a junction or a car park. A wall of the map's may stand on
/// a square for people on foot and on a car park's edge.
#[test]
#[ignore = "reads baked bricks: M7_BRICKS"]
fn nothing_stands_on_the_paving_a_car_drives_on() {
    let b = Bricks::read(&std::env::var("M7_BRICKS").expect("M7_BRICKS"));
    let found = each(&b, |c, s| {
        let maps: Vec<&Brick> = join::beside(c).iter().chain([&c]).filter_map(|c| b.maps.get(c)).collect();
        let areas: Vec<(bool, Vec<P2>)> = maps
            .iter()
            .flat_map(|m| &m.land)
            .filter(|l| matches!(l.kind, land::SQUARE | land::PARKING))
            .map(|l| (l.kind == land::SQUARE, l.rings[0].iter().map(|p| p.map(|v| v as f64 * 0.01)).collect()))
            .collect();
        let allowed = |q: &Stands| {
            let mapped = matches!((q.kind, q.thick), (wall::FREE | wall::RETAINING, 0.35 | 0.8));
            mapped && q.road.is_none() && areas.iter().any(|(square, ring)| *square && inside(ring, q.at) || edge(ring, q.at) < 0.5 * q.thick + 0.1)
        };
        standing(&s).iter().filter(|q| !allowed(q)).map(|q| format!("{} kind {} {:.2} m in, road {:?}", place(c, q.at), q.kind, q.deep, q.road)).collect()
    });
    assert!(found.is_empty(), "{} places:\n{}", found.len(), found.join("\n"));
}

/// The earth behind a wall that holds ground lies on no road.
#[test]
#[ignore = "reads baked bricks: M7_BRICKS"]
fn no_earth_behind_a_wall_lies_on_a_road() {
    let b = Bricks::read(&std::env::var("M7_BRICKS").expect("M7_BRICKS"));
    let found = each(&b, |c, mut s| {
        let t = join::set_down(&mut s);
        let mut out = Vec::new();
        for q in s.roads.iter().flat_map(|r| &r.samples) {
            for f in [-0.9, -0.5, 0.0, 0.5, 0.9] {
                let d = f * q.hw[(f > 0.0) as usize];
                let p = [q.p[0] + d * q.n[0], q.p[1] + d * q.n[1]];
                let bare = t.level_height_bare(p[0], p[1], q.y + 0.6);
                let over = t.level_height_model(p[0], p[1], q.y + 0.6) - bare;
                // (inside a bend tighter than the road is wide there is no paving at its edge)
                if over > 0.05 && (bare - q.y).abs() < 0.5 {
                    out.push(format!("{} {over:.2} m of earth, road at {:.2} {:.2} {:.2}", place(c, p), p[0], p[1], q.y));
                }
            }
        }
        out
    });
    assert!(found.is_empty(), "{} places:\n{}", found.len(), found.join("\n"));
}

/// Wherever a railway crosses a road at its level the rails lie flush with it, and no wheel meets
/// a step.
#[test]
#[ignore = "reads baked bricks: M7_BRICKS"]
fn every_level_crossing_is_flush() {
    let b = Bricks::read(&std::env::var("M7_BRICKS").expect("M7_BRICKS"));
    let all = each(&b, |c, mut s| {
        let t = join::set_down(&mut s);
        // (the steepest the track gets on its way down to the road and back)
        let steep = |p: P2| {
            let near = s.railway.iter().flat_map(|l| l.pts.windows(2)).filter(|w| (w[0][0] - p[0]).hypot(w[0][2] - p[1]) < 45.0);
            near.map(|w| (w[1][1] - w[0][1]).abs() / (w[1][0] - w[0][0]).hypot(w[1][2] - w[0][2])).fold(0.0, f64::max)
        };
        let line = |(_, p, known, step): &(usize, P2, bool, f64)| {
            let flush = if *known && *step < 0.03 { "flush" } else { "NOT" };
            format!("{} {flush}, step {:.0} mm, track {:.1} % at most", place(c, *p), step * 1000.0, 100.0 * steep(*p))
        };
        let all = crossings(&s, &t);
        let huts = t.crossings().iter().filter(|c| c.hut(&t, &s).is_some()).count();
        assert_eq!((t.crossings().len(), huts), (all.len(), all.len()), "one crossing for each, with its hut");
        all.iter().map(line).collect()
    });
    println!("{} crossings:\n{}", all.len(), all.join("\n"));
    assert!(!all.iter().any(|l| l.contains("NOT")), "{}", all.join("\n"));
}

fn inside(ring: &[P2], p: P2) -> bool {
    (0..ring.len()).filter(|&i| {
        let (a, b) = (ring[i], ring[(i + 1) % ring.len()]);
        (a[1] > p[1]) != (b[1] > p[1]) && p[0] < a[0] + (p[1] - a[1]) / (b[1] - a[1]) * (b[0] - a[0])
    }).count() % 2 == 1
}

fn edge(ring: &[P2], p: P2) -> f64 {
    let to = |a: P2, b: P2| {
        let v = [b[0] - a[0], b[1] - a[1]];
        let t = (((p[0] - a[0]) * v[0] + (p[1] - a[1]) * v[1]) / (v[0] * v[0] + v[1] * v[1]).max(1e-12)).clamp(0.0, 1.0);
        (p[0] - a[0] - t * v[0]).hypot(p[1] - a[1] - t * v[1])
    };
    (0..ring.len()).map(|i| to(ring[i], ring[(i + 1) % ring.len()])).fold(f64::MAX, f64::min)
}

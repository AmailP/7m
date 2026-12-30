//! Baked bricks, joined as the game joins them: nothing stands on the paving a car drives on.
//!
//! `M7_BRICKS=FOLDER cargo test --release -p m7-scene --test paving -- --ignored`, where `FOLDER`
//! has the folders `osm/` and `open/` of bricks of format v12.

mod on_paving;
#[path = "built/rails.rs"]
mod rails;
#[path = "built/solids.rs"]
mod solids;

use m7_cells::s2cell::Cell;
use m7_open_format::Ground;
use m7_osm_format::{key, land, way, Brick};
use m7_scene::format::{prop, wall, Wall};
use m7_scene::join::{self, Base, Piece, Records, Rim, Source};
use m7_scene::{RoadKind, Scene};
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
        // (`M7_HOUSES`: the map's houses or the open ones everywhere, in place of the common rule)
        let source = match std::env::var("M7_HOUSES").as_deref() {
            Ok("map") => Source::Map,
            Ok("open") => Source::Open,
            Ok(other) => panic!("M7_HOUSES={other}: map or open"),
            Err(_) => Source::Common,
        };
        f(Base::with_houses(c, Records { maps: &maps, ground: &self.grounds[&c], rims: &rims, past, bricks, clear: &[], kinds: &[] }, &|_| source))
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

/// Runs over the bricks, a few at a time.
fn each(b: &Bricks, one: impl Fn(Cell, Scene) -> Vec<String> + Sync) -> Vec<String> {
    // (`M7_ONLY`: the tokens of some of them, with commas between)
    let only = std::env::var("M7_ONLY").ok().map(|v| v.split(',').map(|t| Cell::from_token(t).expect("a brick's token")).collect::<BTreeSet<_>>());
    let cells: Vec<Cell> = b.grounds.keys().copied().filter(|c| only.as_ref().is_none_or(|o| o.contains(c))).collect();
    let next = std::sync::atomic::AtomicUsize::new(0);
    std::thread::scope(|s| {
        let run = || std::iter::from_fn(|| cells.get(next.fetch_add(1, std::sync::atomic::Ordering::Relaxed))).flat_map(|c| one(*c, b.scene(*c))).collect::<Vec<_>>();
        (0..4).map(|_| s.spawn(run)).collect::<Vec<_>>().into_iter().flat_map(|t| t.join().unwrap()).collect()
    })
}

/// A place of a brick's frame, north and east [degrees].
fn place(c: Cell, p: P2) -> String {
    let (north, east) = degrees(c, p);
    format!("{north:.6}, {east:.6}")
}

fn degrees(c: Cell, p: P2) -> (f64, f64) {
    let l = m7_scene::s2cell::latlon_of_xyz(m7_osm_format::frame_of(c).xyz(p[0], p[1]));
    (l[0], l[1])
}

/// No road has a step: a metre that climbs far more than the road does 3 m before it and 3 m after it (a step may lie over two or
/// three metres). A hill's street may be steep; a step of more than this is a wall to a wheel. The figure is a street's
/// own limit in a metre (`steepest`), which a lane between two streets climbs at.
#[test]
#[ignore = "reads baked bricks: M7_BRICKS"]
fn no_road_has_a_step() {
    const STEP: f64 = 0.36;
    let b = Bricks::read(&std::env::var("M7_BRICKS").expect("M7_BRICKS"));
    let found = each(&b, |c, s| {
        let mut steps = Vec::new();
        for r in &s.roads {
            let climb: Vec<f64> = r.samples.windows(2).map(|w| (w[1].y - w[0].y).abs()).collect();
            for (i, up) in climb.iter().enumerate().filter(|(_, up)| **up > STEP) {
                let beside = [i.checked_sub(3), Some(i + 3)].into_iter().flatten().filter_map(|k| climb.get(k)).fold(0.0, |a: f64, b| a.max(*b));
                let p = r.samples[i].p;
                if up - beside > STEP && m7_osm_format::frame_of(c).cell(p[0], p[1], c.level) == c {
                    steps.push(format!("{} {:?}: {up:.2} m in a metre, {beside:.2} beside it", place(c, p), r.name));
                }
            }
        }
        steps
    });
    assert!(found.is_empty(), "{} steps:\n{}", found.len(), found.join("\n"));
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

/// Where the ground of two bricks differs at their line, and by how much at most [m]: a pool whose level each
/// measures from the part it sees; and two places where the one brick is read a few metres past its line.
const APART: &[([f64; 2], f64)] = &[([45.925931, 10.819825], 0.20), ([38.002992, 14.239662], 0.05), ([45.915999, 10.922181], 0.03)];

/// Two bricks beside each other, each joined alone, have the same roads, ground, walls, trees and houses at
/// their line; and a brick joined twice is the same scene.
#[test]
#[ignore = "reads baked bricks: M7_BRICKS"]
fn neighbouring_bricks_agree_at_their_line() {
    let b = Bricks::read(&std::env::var("M7_BRICKS").expect("M7_BRICKS"));
    let first = *b.grounds.keys().next().expect("a brick");
    assert!(b.scene(first) == b.scene(first), "{} joined twice differs", first.token());
    let pairs: Vec<[Cell; 2]> = b.grounds.keys().flat_map(|c| join::beside(*c).into_iter().filter(|n| n > c && b.grounds.contains_key(n)).map(|n| [*c, n])).collect();
    let next = std::sync::atomic::AtomicUsize::new(0);
    let one = |[c, n]: [Cell; 2]| {
        let f = m7_osm_format::frame_of(c);
        // (the side both have; none for two that meet at a corner)
        let ends: Vec<P2> = f.corners(c).into_iter().filter(|p| f.corners(n).iter().any(|q| (p[0] - q[0]).hypot(p[1] - q[1]) < 0.5)).collect();
        let [p, q] = ends[..] else { return None };
        let [s, t] = [c, n].map(|c| {
            let mut s = b.scene(c);
            let t = join::set_down(&mut s);
            (s, t)
        });
        let long = (q[0] - p[0]).hypot(q[1] - p[1]);
        let u = [(q[0] - p[0]) / long, (q[1] - p[1]) / long];
        let off = |a: P2| ((a[0] - p[0]) * u[1] - (a[1] - p[1]) * u[0]).abs();
        let on = |a: P2| (40.0..long - 40.0).contains(&((a[0] - p[0]) * u[0] + (a[1] - p[1]) * u[1])) && off(a) < 8.0;
        let mut worst = (0.0, p);
        let mut over = 0;
        for (k, d) in (20..(long / 2.0) as usize - 20).flat_map(|k| [-6.0, 0.0, 6.0].map(|d| (k, d))) {
            let at = [p[0] + 2.0 * k as f64 * u[0] + d * u[1], p[1] + 2.0 * k as f64 * u[1] - d * u[0]];
            let by = (s.1.ground_at(at[0], at[1]) - t.1.ground_at(at[0], at[1])).abs();
            let (n, e) = degrees(c, at);
            let known = APART.iter().any(|(k, most)| (k[0] - n).abs() < 1e-4 && (k[1] - e).abs() < 1e-4 && by <= *most);
            over += usize::from(by > 0.02 && !known);
            if by > worst.0 {
                worst = (by, at);
            }
        }
        let trees = [&s.0, &t.0].map(|s| s.trees.iter().map(|t| t.p.map(f64::from)).filter(|p| on([p[0], p[2]])).collect::<Vec<_>>());
        let lone = |a: &[[f64; 3]], b: &[[f64; 3]]| a.iter().filter(|p| !b.iter().any(|q| (0..3).all(|i| (p[i] - q[i]).abs() < 0.05))).map(|p| [p[0], p[2]]).collect::<Vec<P2>>();
        let trees_apart = [lone(&trees[0], &trees[1]), lone(&trees[1], &trees[0])].concat();
        let houses = [&s.0, &t.0].map(|s| s.buildings.iter().filter(|h| h.pts.iter().any(|p| on(*p))).collect::<Vec<_>>());
        let both = houses[0].iter().map(|h| (h, 1)).chain(houses[1].iter().map(|h| (h, 0)));
        let apart: Vec<(P2, f64)> = both.filter_map(|(h, other)| {
            let twin = houses[other].iter().find(|o| (o.pts[0][0] - h.pts[0][0]).hypot(o.pts[0][1] - h.pts[0][1]) < 0.05);
            let by = twin.map_or(f64::INFINITY, |o| (o.floor - h.floor).abs().max((o.floor + o.height - h.floor - h.height).abs()));
            // (one both have is counted once)
            (by > 0.05 && (other == 1 || by.is_infinite())).then_some((h.pts[0], by))
        }).collect();
        // (both have a road's points at the same places, a metre apart: those on either side of the line, by the
        // road's number. Further over, a brick's copy of its neighbour's road is limited in its grade as if it
        // were its own: it is neither drawn nor driven)
        let roads = [&s.0, &t.0].map(|s| s.world.roads.iter().zip(&s.roads).flat_map(|(id, r)| r.samples.iter().map(|q| (id.id, q.p, q.y))).filter(|q| on(q.1) && off(q.1) < 1.5).collect::<Vec<(u32, P2, f64)>>());
        let step = |(id, p, y): &(u32, P2, f64), b: &[(u32, P2, f64)]| {
            let twins = b.iter().filter(|(i, q, _)| i == id && (p[0] - q[0]).hypot(p[1] - q[1]) < 0.05);
            twins.map(|(_, _, v)| (y - v).abs()).min_by(f64::total_cmp).unwrap_or(f64::INFINITY)
        };
        let steps: Vec<(P2, f64)> = [(0, 1), (1, 0)].iter().flat_map(|&(a, b)| roads[a].iter().map(move |q| (q, b))).map(|(q, b)| (q.1, step(q, &roads[b]))).filter(|s| s.1 > 0.03).collect();
        if let Some((p, by)) = steps.iter().max_by(|a, b| a.1.total_cmp(&b.1)) {
            println!("ROAD APART {} {}: {by:.2} m at {}, {} points", c.token(), n.token(), place(c, *p), steps.len());
        }
        // (walls by their points, feet and tops, both ways; each brick has its own place for where one begins)
        let walls = [&s.0, &t.0].map(|s| s.walls.iter().flat_map(|w| (1..w.pts.len()).map(|i| (w.pts[i - 1], w.pts[i], w.foot[i], w.top[i]))).filter(|w| on(w.0) && on(w.1)).collect::<Vec<_>>());
        let missed = |a: &[(P2, P2, f64, f64)], b: &[(P2, P2, f64, f64)]| {
            let far = |p: P2, w: &(P2, P2, f64, f64)| {
                let d = [w.1[0] - w.0[0], w.1[1] - w.0[1]];
                let k = (((p[0] - w.0[0]) * d[0] + (p[1] - w.0[1]) * d[1]) / (d[0] * d[0] + d[1] * d[1]).max(1e-9)).clamp(0.0, 1.0);
                (p[0] - w.0[0] - k * d[0]).hypot(p[1] - w.0[1] - k * d[1])
            };
            a.iter().filter(|w| !b.iter().any(|v| far(w.1, v) < 0.05 && (w.2 - v.2).abs() < 0.3 && (w.3 - v.3).abs() < 0.3)).map(|w| (place(c, w.1), (w.3 - w.2) as f32)).collect::<Vec<_>>()
        };
        let walls_apart = [missed(&walls[0], &walls[1]), missed(&walls[1], &walls[0])].concat();
        println!("walls {} apart {} {:?}", walls[0].len(), walls_apart.len(), &walls_apart[..walls_apart.len().min(6)]);
        println!("{} {}: ground {:.3} at {}, {over} over 2 cm; trees {} apart {} {}; houses {} apart {} {:?}", c.token(), n.token(), worst.0, place(c, worst.1), trees[0].len(), trees_apart.len(), trees_apart.first().map_or(String::new(), |p| place(c, *p)), houses[0].len(), apart.len(), apart.iter().map(|(p, by)| (place(c, *p), (by * 100.0).round() / 100.0)).collect::<Vec<_>>());
        Some((worst.0, over + trees_apart.len(), apart.len(), steps.len(), walls_apart.len(), roads[0].len()))
    };
    let run = || std::iter::from_fn(|| pairs.get(next.fetch_add(1, std::sync::atomic::Ordering::Relaxed))).filter_map(|p| one(*p)).collect::<Vec<_>>();
    let all: Vec<(f64, usize, usize, usize, usize, usize)> = std::thread::scope(|s| (0..4).map(|_| s.spawn(run)).collect::<Vec<_>>().into_iter().flat_map(|t| t.join().unwrap()).collect());
    println!("{} pairs, ground {:.3} m apart at most, ground or trees at {} places, houses {}", all.len(), all.iter().map(|a| a.0).fold(0.0, f64::max), all.iter().map(|a| a.1).sum::<usize>(), all.iter().map(|a| a.2).sum::<usize>());
    // (as it is: nine houses that stand over a line
    // have their floor or their eaves from the ground of one side, all in and beside Arco)
    assert!(!all.is_empty());
    assert!(all.iter().all(|a| a.1 == 0), "ground or trees differ at a line");
    let [roads, walls, points] = [3, 4, 5].map(|i| all.iter().map(|a| [0, a.1, a.2, a.3, a.4, a.5][i]).sum::<usize>());
    println!("roads: {roads} of {points} points apart; walls: {walls} apart");
    assert!(points > 0 && roads == 0, "a road's height differs at a line: ROAD APART above");
    assert!(walls == 0, "walls differ at a line: above");
    assert!(all.iter().map(|a| a.2).sum::<usize>() <= 9, "more houses differ at a line");
}

/// Where the track lies too low over a road for a lorry, in the lidar and in the game: the least the
/// thinnest deck leaves there [m] (0.6 m under girders of 1.2 m).
const LOW: &[([f64; 2], f64, &str)] = &[
    ([-85568.6, -37944.8], 2.6, "the SS113 at 38.021603, 14.057887"),
    ([-66858.0, -36442.0], 3.1, "a lane at 38.009629, 14.271082"),
    ([-68514.0, -36336.0], 3.1, "Via Nazario Sauro"),
    ([-67930.7, -36297.0], 2.1, "Via San Giovanni Bosco, two tracks: about 2.6 and 3.1 m in the lidar"),
    ([-68607.9, -36439.0], 1.7, "Via Cesare Battisti: signed 2.8 m"),
    ([-89234.0, -39186.0], 2.2, "Via Filippo Juvara, two tracks"),
];

/// A railway's bridge leaves the roads under it their room, and so do its portals beside a road.
#[test]
#[ignore = "reads baked bricks: M7_BRICKS"]
fn a_railways_bridges_clear_the_roads_under_them() {
    let b = Bricks::read(&std::env::var("M7_BRICKS").expect("M7_BRICKS"));
    let count = std::sync::atomic::AtomicUsize::new(0);
    let bad = each(&b, |c, mut s| {
        let t = join::set_down(&mut s);
        let (n, bad) = rails::under_rails(&s, &t, LOW, 0.0);
        count.fetch_add(n, std::sync::atomic::Ordering::Relaxed);
        bad.into_iter().map(|w| format!("{}: {w}", c.token())).collect()
    });
    println!("{count:?} crossings, {} problems:\n{}", bad.len(), bad.join("\n"));
    assert!(count.into_inner() > 0 && bad.is_empty(), "{}", bad.join("\n"));
}

/// A no-exit sign stands at the mouth of a street that ends: beside it, on the right going in and
/// facing the traffic, and no other road begins where the street ends. It has its street's number.
#[test]
#[ignore = "reads baked bricks: M7_BRICKS"]
fn a_no_exit_sign_stands_at_the_mouth_of_a_street_that_ends() {
    let b = Bricks::read(&std::env::var("M7_BRICKS").expect("M7_BRICKS"));
    let count = std::sync::atomic::AtomicUsize::new(0);
    let bad = each(&b, |c, mut s| {
        let t = join::set_down(&mut s);
        let line = m7_osm_format::frame_of(c).corners(c);
        let mut out = Vec::new();
        for sign in s.props.iter().filter(|p| p.kind == prop::NO_EXIT) {
            let at = [sign.p[0], sign.p[2]];
            if !inside(&line, at) || edge(&line, at) < 150.0 {
                continue;
            }
            count.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
            let face = [sign.yaw.cos(), -sign.yaw.sin()];
            // Its street, by the number it has, and the nearest point of that where it stands as it should.
            let ri = sign.value as usize;
            let Some(r) = s.roads.get(ri).filter(|r| sign.value >= 0.0 && r.kind == RoadKind::Street) else {
                out.push(format!("{} its number {} is no street", place(c, at), sign.value));
                continue;
            };
            let near = |q: &m7_scene::format::RoadSample| (q.p[0] - at[0]).hypot(q.p[1] - at[1]);
            let along = |q: &m7_scene::format::RoadSample| face[0] * q.n[1] - face[1] * q.n[0];
            let stands = |q: &&m7_scene::format::RoadSample| {
                let right = ((at[0] - q.p[0]) * q.n[0] + (at[1] - q.p[1]) * q.n[1]) * along(q) < 0.0;
                let beside = near(q) < q.hw[0].max(q.hw[1]) + q.verge.max(q.kerb[0]).max(q.kerb[1]) + 1.5;
                along(q).abs() > 0.9 && right && beside
            };
            let Some(q) = r.samples.iter().filter(stands).min_by(|a, b| near(a).total_cmp(&near(b))) else {
                out.push(format!("{} not beside its street '{}', on the right going in", place(c, at), r.name));
                continue;
            };
            // At its mouth: the join looks for a place within 30 points, some 1 m each, of the other end.
            let into = if along(q) < 0.0 { q.s - r.samples[0].s } else { r.samples[r.samples.len() - 1].s - q.s };
            if into > 35.0 {
                out.push(format!("{} {into:.0} m into its street '{}'", place(c, at), r.name));
                continue;
            }
            // What lies at the end it is for: a road whose paving the end reaches, at its height.
            let end = &r.samples[if along(q) < 0.0 { r.samples.len() - 1 } else { 0 }];
            let goes_on = |h: &&m7_scene::terrain::Hit| {
                let o = &s.roads[h.road].samples[h.seg];
                h.road != ri && h.beyond <= 0.0 && h.d.abs() < o.hw[usize::from(h.d >= 0.0)] + 1.0 && (o.y - end.y).abs() < 1.5
            };
            let on = t.hits(end.p[0], end.p[1]).iter().flatten().filter(goes_on).count();
            if on > 0 {
                out.push(format!("{} other roads at the end of its street '{}': {on}", place(c, at), r.name));
            }
        }
        out
    });
    println!("{count:?} signs, {} wrong:\n{}", bad.len(), bad.join("\n"));
    assert!(count.into_inner() > 0 && bad.is_empty(), "{}", bad.join("\n"));
}

/// A one-way road's stations grow the way its traffic goes, by the map's own points.
#[test]
#[ignore = "reads baked bricks: M7_BRICKS"]
fn one_way_roads_run_with_the_traffic() {
    let b = Bricks::read(&std::env::var("M7_BRICKS").expect("M7_BRICKS"));
    let count = std::sync::atomic::AtomicUsize::new(0);
    let bad = each(&b, |c, mut s| {
        let t = join::set_down(&mut s);
        let mut out = Vec::new();
        for r in b.maps.get(&c).iter().flat_map(|m| &m.roads) {
            for (n, w) in r.ways.iter().enumerate() {
                let way = w.tags.get(key::ONEWAY).unwrap_or(0);
                // (its points here, a cut at the brick's side before them or not)
                let here = |from: u32| (from.saturating_sub(r.first) as usize + usize::from(r.cut[0])).min(r.pts.len() - 1);
                let last = r.ways.get(n + 1).map_or(r.pts.len() - 1, |x| here(x.from));
                if way == 0 {
                    continue;
                }
                let pts: Vec<P2> = r.pts[here(w.from)..=last].iter().map(|p| p.map(|v| v as f64 * 0.01)).collect();
                for (ri, road) in s.roads.iter().enumerate().filter(|(_, q)| q.osm.iter().any(|o| *o as u64 == w.id)) {
                    let on: Vec<(P2, f64)> = pts.iter().filter_map(|p| Some((*p, t.nearest_on(ri, p[0], p[1])?))).filter(|(_, q)| q.1.abs() < 1.0).map(|(p, q)| (p, q.0)).collect();
                    // (most of its steps say; the one over the seam of a closed loop jumps farther than
                    // the road goes there)
                    let jumps = |w: &[(P2, f64)]| road.samples.last().is_some_and(|l| (w[1].1 - w[0].1).abs() > 0.5 * l.s && (w[1].0[0] - w[0].0[0]).hypot(w[1].0[1] - w[0].0[1]) < 0.4 * l.s);
                    let steps: Vec<f64> = on.windows(2).filter(|w| !jumps(w)).map(|w| w[1].1 - w[0].1).filter(|d| d.abs() > 0.5).collect();
                    let along = steps.iter().map(|d| d.signum()).sum::<f64>();
                    if steps.is_empty() || on.len() == 2 && steps[0].abs() < 2.0 {
                        continue;
                    }
                    count.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
                    if !road.oneway || along * way as f64 <= 0.0 {
                        out.push(format!("{} way {} {}: stations {:.0?}, one way {}", place(c, pts[0]), w.id, road.name, on.iter().map(|q| q.1).collect::<Vec<_>>(), road.oneway));
                    }
                }
            }
        }
        out
    });
    println!("{count:?} ways, {} wrong:\n{}", bad.len(), bad.join("\n"));
    assert!(count.into_inner() > 100 && bad.is_empty(), "{}", bad.join("\n"));
}

/// Steeper than their type's limit, with no room for less: a slip road of 24 m between two roads 4 m
/// apart where only the coarse model has heights (north and east, in two bricks), and a lane of 40 % for
/// 12 m between two hairpins, on ground as steep.
const STEEPER: [[f64; 2]; 3] = [[38.0058, 14.0997], [38.0065, 14.0995], [38.0149, 14.0466]];

/// The map's motorways in a brick, a pair of points at a time (as rings, for `edge`).
fn motorways(map: &Brick) -> Vec<[P2; 2]> {
    let roads = map.roads.iter().filter(|r| r.ways.iter().all(|w| w.kind == way::MOTORWAY));
    roads.flat_map(|r| r.pts.windows(2).map(|w| [w[0], w[1]].map(|p| p.map(|v| v as f64 * 0.01)))).collect()
}

/// No road a car drives on is steeper over 10 m than a road of its type is (`steepest` in the join's
/// roads says what each limit rests on), but for the `STEEPER` ones; and up to half as steep again in
/// the 40 m before a line between two bricks, where both leave a road as the ground has it.
#[test]
#[ignore = "reads baked bricks: M7_BRICKS"]
fn no_road_is_steeper_than_its_type() {
    let b = Bricks::read(&std::env::var("M7_BRICKS").expect("M7_BRICKS"));
    let all = each(&b, |c, s| {
        let mut out = Vec::new();
        // (a brick without a map has the roads of those beside it alone)
        let motorways = b.maps.get(&c).map(motorways).unwrap_or_default();
        for r in &s.roads {
            let q = r.samples[r.samples.len() / 2].p;
            let most = match r.kind {
                RoadKind::Main if motorways.iter().any(|l| edge(l, q) < 1.0) => 0.07,
                RoadKind::Main => 0.12,
                RoadKind::Link => 0.10,
                RoadKind::Side => 0.20,
                RoadKind::Street => 0.35,
            };
            let at = |i: usize| {
                let j = (i + 10).min(r.samples.len() - 1);
                let (a, b) = (&r.samples[i], &r.samples[j]);
                ((b.y - a.y).abs() / (b.s - a.s).max(1e-6), i)
            };
            let line = m7_osm_format::frame_of(c).corners(c);
            // (the worst of the places nothing excuses)
            let excused = |i: usize, grade: f64| {
                let (n, e) = degrees(c, r.samples[i].p);
                grade <= 1.5 * most + 0.01 && edge(&line, r.samples[i].p) < 40.0 || grade < 0.42 && STEEPER.iter().any(|k| (k[0] - n).abs() < 2e-4 && (k[1] - e).abs() < 2e-4)
            };
            let over = (0..r.samples.len().saturating_sub(10)).map(at).filter(|(grade, i)| *grade > most + 0.01 && !excused(*i, *grade));
            if let Some((grade, i)) = over.max_by(|a, b| a.0.total_cmp(&b.0)) {
                out.push(format!("{} {:?} {:.0} %, limit {:.0} %", place(c, r.samples[i].p), r.kind, 100.0 * grade, 100.0 * most));
            }
        }
        out
    });
    println!("{} places:\n{}", all.len(), all.join("\n"));
    assert!(all.is_empty(), "{}", all.join("\n"));
}

/// Inside a tight bend the paving is one surface: across a road, from one wheel to the other, it
/// tilts no more than the road does, but where another road overlaps it. (Not in a road's last 2 m,
/// where the map's line may end in a hook.)
#[test]
#[ignore = "reads baked bricks: M7_BRICKS"]
fn no_step_on_the_inside_of_a_tight_bend() {
    let b = Bricks::read(&std::env::var("M7_BRICKS").expect("M7_BRICKS"));
    let all = each(&b, |c, mut s| {
        let t = join::set_down(&mut s);
        let mut out = Vec::new();
        for (ri, r) in s.roads.iter().enumerate() {
            let q = &r.samples;
            for i in (2..q.len().saturating_sub(2)).step_by(2) {
                let (a, b) = (&q[i.saturating_sub(4)], &q[(i + 4).min(q.len() - 1)]);
                if a.n[0] * b.n[0] + a.n[1] * b.n[1] > 0.5 || s.structures.iter().any(|w| w.road as usize == ri && (w.s[0] - 1.0..=w.s[1] + 1.0).contains(&q[i].s)) {
                    continue;
                }
                let [l, r] = [-0.7 * q[i].hw[0], 0.7 * q[i].hw[1]].map(|d| [q[i].p[0] + d * q[i].n[0], q[i].p[1] + d * q[i].n[1]]);
                if [l, r].iter().any(|p| t.hits(p[0], p[1]).iter().flatten().any(|h| h.road != ri) || t.patch_sdf(p[0], p[1]).is_some()) {
                    continue;
                }
                let tilt = (t.height_at(r[0], r[1]) - t.height_at(l[0], l[1])) / (0.7 * (q[i].hw[0] + q[i].hw[1]));
                if (tilt - q[i].slope).abs() > 0.1 {
                    out.push(format!("{} {:.0} %", place(c, q[i].p), 100.0 * tilt));
                }
            }
        }
        out
    });
    println!("{} places:\n{}", all.len(), all.join("\n"));
    assert!(all.is_empty(), "{}", all.join("\n"));
}

/// Where the map cuts a road in two, or two roads end at one place, they end at one height, but for the
/// metre a junction's paving evens out.
#[test]
#[ignore = "reads baked bricks: M7_BRICKS"]
fn roads_that_end_at_one_place_end_at_one_height() {
    let b = Bricks::read(&std::env::var("M7_BRICKS").expect("M7_BRICKS"));
    let all = each(&b, |c, s| {
        let mut at: BTreeMap<[i64; 2], Vec<(f64, P2)>> = BTreeMap::new();
        let own = |p: P2| m7_osm_format::frame_of(c).cell(p[0], p[1], 11) == c;
        for q in s.roads.iter().flat_map(|r| [&r.samples[0], &r.samples[r.samples.len() - 1]]).filter(|q| own(q.p)) {
            at.entry(q.p.map(|v| (v * 20.0).round() as i64)).or_default().push((q.y, q.p));
        }
        let apart = |v: &Vec<(f64, P2)>| v.iter().map(|q| q.0).fold(f64::MIN, f64::max) - v.iter().map(|q| q.0).fold(f64::MAX, f64::min);
        at.values().filter(|v| apart(v) > 1.0).map(|v| format!("{} {:.2} m apart", place(c, v[0].1), apart(v))).collect()
    });
    println!("{} places:\n{}", all.len(), all.join("\n"));
    assert!(all.is_empty(), "{}", all.join("\n"));
}

/// A level crossing's barrier and crossed boards stand beside the road on both ways up to it, on the
/// ground at the road's level: not on paving, not on the track, and with no wall or house between
/// the road and them, under them or over them.
#[test]
#[ignore = "reads baked bricks: M7_BRICKS"]
fn a_crossings_signs_stand_beside_the_road() {
    let b = Bricks::read(&std::env::var("M7_BRICKS").expect("M7_BRICKS"));
    let all = each(&b, |c, mut s| {
        let t = join::set_down(&mut s);
        let mut out = Vec::new();
        for (x, side) in t.crossings().iter().flat_map(|x| x.posts(&t, &s).into_iter().map(move |p| (x, p))) {
            let Some(stands) = side else {
                out.push(format!("{} NOT: no place", place(c, x.centre)));
                continue;
            };
            for (q, what) in stands.iter().zip(["barrier", "boards"]) {
                let at = |f: f64| [0, 1].map(|d| q.at[d] - f * q.out[d]);
                // (the road's own line, by its samples)
                let near = s.roads[x.road].samples.iter().map(|r| ((r.p[0] - q.at[0]).hypot(r.p[1] - q.at[1]), r)).min_by(|a, b| a.0.total_cmp(&b.0)).unwrap().1;
                let up = t.height_at_bare(q.at[0], q.at[1]) - near.y;
                let from = (near.p[0] - q.at[0]).hypot(near.p[1] - q.at[1]);
                let gap = |w: &m7_scene::format::Wall, p: P2| w.pts.windows(2).map(|e| edge(&[e[0], e[1]], p)).fold(f64::MAX, f64::min) - 0.5 * w.thick;
                let wall = s.walls.iter().map(|w| (0..8).map(|k| gap(w, at(0.1 * k as f64))).fold(f64::MAX, f64::min)).fold(f64::MAX, f64::min);
                let track = s.railway.iter().flat_map(|l| l.pts.windows(2)).map(|e| edge(&[[e[0][0], e[0][2]], [e[1][0], e[1][2]]], q.at)).fold(f64::MAX, f64::min);
                let paved = t.hits(q.at[0], q.at[1]).iter().flatten().any(|h| h.beyond == 0.0 && h.d.abs() < h.lat.asphalt(h.d)) || t.patch_sdf(q.at[0], q.at[1]).is_some_and(|p| p.1 < 0.0);
                let house = s.buildings.iter().any(|b| inside(&b.pts, q.at));
                let ok = up.abs() < 0.6 && wall > 0.1 && track > 2.4 && !paved && !house && from < q.half + 1.6;
                out.push(format!("{} {what} {}: ground {up:.2} m over the road, {:.1} m past its edge, {wall:.1} m from a wall, {track:.1} m from the track{}{}", place(c, q.at), if ok { "stands" } else { "NOT" }, from - q.half, if paved { ", on paving" } else { "" }, if house { ", in a house" } else { "" }));
            }
        }
        out
    });
    println!("{} places:\n{}", all.len(), all.join("\n"));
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

/// The houses that reach more than 0.15 m onto the paving, for a person to read, with each brick's count of houses
/// and its metres of wall. (A lane between two old houses may leave none of them room.)
#[test]
#[ignore = "reads baked bricks: M7_BRICKS"]
fn houses_on_the_paving_are_listed() {
    let b = Bricks::read(&std::env::var("M7_BRICKS").expect("M7_BRICKS"));
    let found = each(&b, |c, mut s| {
        let long = |w: &Wall| w.pts.windows(2).map(|p| (p[1][0] - p[0][0]).hypot(p[1][1] - p[0][1])).sum::<f64>();
        let walls: f64 = s.walls.iter().filter(|w| w.kind == wall::RETAINING).map(long).sum();
        // (each house's outline as a wall without thickness)
        let of = |h: &m7_scene::format::Building| {
            let pts = [&h.pts[..], &h.pts[..1]].concat();
            Wall { kind: wall::FREE, thick: 0.0, foot: vec![h.foot; pts.len()], top: vec![h.floor + h.height; pts.len()], pts, behind: None }
        };
        s.walls = s.buildings.iter().map(of).collect();
        s.rails.clear();
        let mut deep: BTreeMap<usize, (f64, P2)> = BTreeMap::new();
        for q in standing(&s).into_iter().filter(|q| q.deep > 0.15) {
            let n = (0..s.buildings.len()).min_by(|a, b| edge(&s.buildings[*a].pts, q.at).total_cmp(&edge(&s.buildings[*b].pts, q.at))).unwrap();
            let e = deep.entry(n).or_insert((q.deep, q.at));
            if q.deep > e.0 {
                *e = (q.deep, q.at);
            }
        }
        let head = format!("{}: {} houses, {} on the paving, {} of them over 1 m, {walls:.0} m of retaining wall", c.token(), s.buildings.len(), deep.len(), deep.values().filter(|d| d.0 > 1.0).count());
        [head].into_iter().chain(deep.values().map(|(d, at)| format!("  {} {d:.2} m in at {}", c.token(), place(c, *at)))).collect()
    });
    println!("{}", found.join("\n"));
}

/// What the lidar shows in the towns and the map does not have, for a person to read: written to the file
/// `$M7_UNMAPPED`, a line each, the likeliest houses first. In the game trees stand there.
#[test]
#[ignore = "reads baked bricks: M7_BRICKS; writes the list M7_UNMAPPED"]
fn what_the_map_does_not_have_is_listed() {
    let Ok(to) = std::env::var("M7_UNMAPPED") else {
        eprintln!("*** SKIPPED: no file to write (M7_UNMAPPED) ***");
        return;
    };
    let b = Bricks::read(&std::env::var("M7_BRICKS").expect("M7_BRICKS"));
    let mut all: Vec<(f64, String)> = Vec::new();
    for c in b.grounds.keys() {
        let f = m7_osm_format::frame_of(*c);
        let own = b.base(*c, |s| s.unmapped()).into_iter().filter(|u| f.cell(u.at[0], u.at[1], c.level) == *c);
        all.extend(own.map(|u| (u.even, format!("{}\t{:.0}\t{:.1}\t{:.2}\t{}", place(*c, u.at).replace(", ", "\t"), u.area, u.height, u.even, c.token()))));
    }
    all.sort_by(|a, b| b.0.total_cmp(&a.0).then_with(|| a.1.cmp(&b.1)));
    let lines: Vec<String> = all.into_iter().map(|l| l.1).collect();
    println!("{} things the map does not have", lines.len());
    let head = "north\teast\tarea m2\theight m\teven share\tbrick";
    std::fs::write(to, format!("{head}\n{}\n", lines.join("\n"))).unwrap();
}

/// The made-up area, baked by both bakers and joined: the looks and the houses from the heights are
/// those its rule files say, and without a rule there are none (`tools/test-made-up-area.sh` bakes both sets).
#[test]
#[ignore = "reads the made-up area's bricks: M7_MADE_UP and M7_MADE_UP_PLAIN"]
fn an_area_of_files_alone_is_joined_with_its_rules() {
    let area = concat!(env!("CARGO_MANIFEST_DIR"), "/../../tools/made-up-area/expected.json");
    let want: serde_json::Value = serde_json::from_slice(&std::fs::read(area).unwrap()).unwrap();
    let pair = |v: &serde_json::Value| (v[0].as_f64().unwrap(), v[1].as_f64().unwrap());
    // Metres between two places in degrees.
    let apart = |a: (f64, f64), b: (f64, f64)| 111_195.0 * (a.0 - b.0).hypot((a.1 - b.1) * a.0.to_radians().cos());
    let middle = |c: Cell, pts: &[P2]| {
        let of = |d: usize| pts.iter().map(|p| p[d]).fold((f64::MAX, f64::MIN), |m, v| (m.0.min(v), m.1.max(v)));
        degrees(c, [of(0), of(1)].map(|m| 0.5 * (m.0 + m.1)))
    };
    for (folder, told) in [("M7_MADE_UP", true), ("M7_MADE_UP_PLAIN", false)] {
        let folder = std::env::var(folder).expect(folder);
        let b = Bricks::read(&folder);
        // Every house of the map that is drawn, and every other house.
        let mut seen: BTreeMap<String, BTreeSet<bool>> = BTreeMap::new();
        let mut cut: Vec<(Cell, (f64, f64))> = Vec::new();
        for c in b.grounds.keys() {
            let maps = join::beside(*c).into_iter().chain([*c]).filter_map(|c| b.maps.get(&c));
            let known: Vec<(u64, (f64, f64))> = maps.flat_map(|m| &m.houses).map(|h| (h.id, middle(*c, &h.pts.iter().map(|p| p.map(|v| v as f64 * 0.01)).collect::<Vec<_>>()))).collect();
            for h in b.scene(*c).buildings {
                let at = middle(*c, &h.pts);
                match known.iter().find(|k| apart(k.1, at) < 0.5) {
                    Some(k) => {
                        seen.entry(k.0.to_string()).or_default().insert(h.marks.in_rows);
                    }
                    None => cut.push((*c, at)),
                }
            }
        }
        let houses: BTreeMap<String, BTreeSet<bool>> = want["houses"].as_object().unwrap().iter().map(|(id, tags)| (id.clone(), [told && !tags["7m:houses_in_rows"].is_null()].into())).collect();
        assert_eq!(seen, houses, "{folder}");
        // The houses from the heights: each by the middle of its block, which is one of those in the area.
        let blocks: Vec<((f64, f64), bool)> = want["blocks"].as_array().unwrap().iter().map(|b| (pair(&b["middle"]), b["houses"].as_bool().unwrap())).collect();
        let mut of = vec![0; blocks.len()];
        for (c, at) in &cut {
            let n = (0..blocks.len()).min_by(|i, k| apart(blocks[*i].0, *at).total_cmp(&apart(blocks[*k].0, *at))).unwrap();
            assert!(apart(blocks[n].0, *at) < 60.0, "{folder}: a house of no block at {at:?} in {}", c.token());
            of[n] += 1;
        }
        for (n, (at, houses)) in blocks.iter().enumerate() {
            assert_eq!(of[n] > 1, told && *houses, "{folder}: {} houses of the block at {at:?}", of[n]);
        }
    }
}

/// Behind a wall of the map the ground a car feels is the measured ground. Listed is where it lies more than
/// 0.6 m under it (the difference the nodes, 2 m apart, make in a steep bank), but beside a road that runs
/// behind the wall, whose own bank the ground is there; none of these is deeper than the ones known.
#[test]
#[ignore = "reads baked bricks: M7_BRICKS"]
fn no_trench_behind_a_wall_of_the_map() {
    const DIP: f64 = 0.6;
    let b = Bricks::read(&std::env::var("M7_BRICKS").expect("M7_BRICKS"));
    let looked = std::sync::Mutex::new(0usize);
    let found = each(&b, |c, mut s| {
        let t = join::set_down(&mut s);
        let nodes = &b.grounds[&c].nodes;
        let raw = |p: P2| -> Option<f64> {
            let (u, v) = (p[0] / 2.0, p[1] / 2.0);
            let (i, k) = (u.floor() as i64, v.floor() as i64);
            let (fu, fv) = (u - u.floor(), v - v.floor());
            let g = |a, b| nodes.get(i + a, k + b).map(|h| h as f64 * 0.01);
            Some((g(0, 0)? * (1.0 - fu) + g(1, 0)? * fu) * (1.0 - fv) + (g(0, 1)? * (1.0 - fu) + g(1, 1)? * fu) * fv)
        };
        let housed = |p: P2| s.buildings.iter().any(|h| m7_scene::backfill::inside_ring(&h.pts, p));
        let road = |p: P2| s.roads.iter().flat_map(|r| &r.samples).any(|q| (q.p[0] - p[0]).hypot(q.p[1] - p[1]) < q.hw[0].max(q.hw[1]) + 1.5);
        let (mut out, mut n) = (Vec::new(), 0);
        // (the map's walls are 0.35 m thick, a town's 0.8: the game's own are others)
        // How far behind wall `n` the next one of the map stands.
        let met = |n: usize, a: P2, b: P2| -> Option<f64> {
            let v = [b[0] - a[0], b[1] - a[1]];
            let on = |p: P2, q: P2| {
                let (w, u) = ([q[0] - p[0], q[1] - p[1]], [p[0] - a[0], p[1] - a[1]]);
                let across = v[0] * w[1] - v[1] * w[0];
                let (f, g) = ((u[0] * w[1] - u[1] * w[0]) / across, (u[0] * v[1] - u[1] * v[0]) / across);
                ((0.0..=1.0).contains(&f) && (0.0..=1.0).contains(&g)).then_some(f * v[0].hypot(v[1]))
            };
            let others = s.walls.iter().enumerate().filter(|(i, w)| *i != n && w.kind == wall::RETAINING && (w.thick == 0.35 || w.thick == 0.8));
            others.flat_map(|(_, w)| w.pts.windows(2)).filter_map(|q| on(q[0], q[1])).filter(|d| *d > 0.4).min_by(f64::total_cmp)
        };
        for (wi, w) in s.walls.iter().enumerate().filter(|(_, w)| w.kind == wall::RETAINING && (w.thick == 0.35 || w.thick == 0.8)) {
            // One place a run: places up to 5 m apart are one.
            let mut runs: Vec<(f64, f64, P2, f64)> = Vec::new();
            let mut along = 0.0;
            for q in w.pts.windows(2) {
                let l = (q[1][0] - q[0][0]).hypot(q[1][1] - q[0][1]);
                let d = [(q[1][0] - q[0][0]) / l.max(1e-9), (q[1][1] - q[0][1]) / l.max(1e-9)];
                for m in 0..l.ceil() as usize {
                    let a = [q[0][0] + d[0] * m as f64, q[0][1] + d[1] * m as f64];
                    let at = |o: f64| [a[0] - d[1] * o, a[1] + d[0] * o];
                    let (Some(left), Some(right)) = (raw(at(-4.0)), raw(at(4.0))) else { continue };
                    if (left - right).abs() < 1.0 {
                        continue;
                    }
                    n += 1;
                    let behind = |o: f64| at((o + 0.5 * w.thick).copysign(right - left));
                    // (before a second wall the ground is that of the terrace between the two: the lidar's 2 m
                    // smear that wall's face over it. What lies behind the second one is looked at from there)
                    let next = met(wi, a, behind(6.0));
                    let dip = |o: f64| {
                        let level = match next {
                            Some(d) if o >= d => return 0.0,
                            Some(d) => raw(behind(o.min(0.5 * d))).zip(raw(behind(o))).map(|(a, b)| a.min(b)),
                            None => raw(behind(o)),
                        };
                        level.map_or(0.0, |h| h - t.level_height_model(behind(o)[0], behind(o)[1], h + 1.0))
                    };
                    // (under a house nobody meets the ground)
                    let open = |v: &(f64, f64)| v.0 > DIP && !road(behind(v.1)) && !housed(behind(v.1));
                    let Some(worst) = (1..=8).map(|o| 0.5 * o as f64).map(|o| (dip(o), o)).filter(open).max_by(|a, b| a.0.total_cmp(&b.0)) else { continue };
                    let here = along + m as f64;
                    match runs.last_mut().filter(|r| here - r.0 <= 5.0) {
                        Some(r) => *r = if worst.0 > r.1 { (here, worst.0, a, worst.1) } else { (here, r.1, r.2, r.3) },
                        None => runs.push((here, worst.0, a, worst.1)),
                    }
                }
                along += l;
            }
            out.extend(runs.iter().map(|r| format!("{:.2} m, {:.1} m behind the wall at {}", r.1, r.3, place(c, r.2))));
        }
        *looked.lock().unwrap() += n;
        out
    });
    let n = *looked.lock().unwrap();
    println!("{n} m of wall, {} trenches", found.len());
    println!("{}", found.join("\n"));
    // (known: where a road's bank reaches past the wall, and at a few houses between two roads, some are left;
    // on 28 December 2026 the deepest of 108 in all the bricks, with 17.4 km of wall, is 3.98 m)
    const MOST: f64 = 4.0;
    let deep: Vec<_> = found.iter().filter(|f| f.split(' ').next().and_then(|d| d.parse::<f64>().ok()).is_none_or(|d| d > MOST)).collect();
    assert!(n > 0 && deep.is_empty(), "deeper than {MOST} m: {deep:?}");
}

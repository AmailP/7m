//! Made-up places, joined as the game joins its bricks: the helpers that make a map and a ground, and
//! one small town that has something of everything the ground set and the setts are tested on.
#![allow(dead_code)] // (each test file takes what it needs)

use m7_open_format::{frame_of, Ground, Nodes, NODE, POSTS};
use m7_osm_format::{barrier, house, key, land, line, over, step, surface, way, Brick, Land, Line, Road, Stretch, Tags};
use m7_scene::join::{self, Records};
use m7_scene::s2cell::Cell;
use m7_scene::{Scene, SceneTerrain};
use std::sync::{Arc, OnceLock};

pub type P2 = [f64; 2];

pub fn cell() -> Cell {
    Cell::from_token("13173bc").unwrap()
}

/// The middle of a cell on whole nodes [m].
pub fn middle(c: Cell) -> P2 {
    let b = frame_of(c).bbox(c);
    [(b[0] + b[1]) / 4.0, (b[2] + b[3]) / 4.0].map(|v| v.round() * 2.0)
}

/// A brick's ground: its height, what stands on it and flat surfaces over it [m], by place.
pub fn ground(c: Cell, h: impl Fn(P2) -> Option<f64>, stands: impl Fn(P2) -> f64, flat: impl Fn(P2) -> Option<f64>) -> Ground {
    ground_with(c, &h, stands, flat, |p| h(p).unwrap_or(0.0))
}

/// The same with the coarse model's own heights, which fill its holes.
pub fn ground_with(c: Cell, h: impl Fn(P2) -> Option<f64>, stands: impl Fn(P2) -> f64, flat: impl Fn(P2) -> Option<f64>, posts: impl Fn(P2) -> f64) -> Ground {
    let b = frame_of(c).bbox(c);
    let all = [b[0], b[2], b[1], b[3]].map(|v| (v / NODE) as i64);
    let all = [all[0] - 1, all[1] - 1, all[2] + 1, all[3] + 1];
    let frame = frame_of(c);
    let of = |f: &dyn Fn(P2) -> Option<i32>| {
        Nodes::of(all, |i, k| {
            let p = [i as f64 * NODE, k as f64 * NODE];
            (frame.cell(p[0], p[1], c.level) == c).then(|| f(p)).flatten()
        })
    };
    Ground {
        nodes: of(&|p| h(p).map(|v| (v * 100.0).round() as i32)),
        stands: of(&|p| Some((stands(p) * 4.0).round() as i32).filter(|q| *q >= 10)),
        flat: of(&|p| flat(p).map(|v| (v * 100.0).round() as i32)),
        posts: {
            // (a post each arc second, as the coarse model has them round a hole)
            let f = frame_of(c);
            let ll = m7_scene::s2cell::latlon_of_xyz(f.xyz(0.5 * (b[0] + b[1]), 0.5 * (b[2] + b[3])));
            let (i, k) = ((ll[1] * POSTS) as i64, (-ll[0] * POSTS) as i64);
            Nodes::of([i - 120, k - 120, i + 120, k + 120], |i, k| {
                let p = f.local_of(m7_scene::s2cell::xyz_of_latlon(-k as f64 / POSTS, i as f64 / POSTS));
                Some((posts(p) * 100.0) as i32)
            })
        },
        ..Default::default()
    }
}

pub fn ring(from: P2, to: P2) -> Vec<[i32; 2]> {
    // (counter-clockwise seen from above, z to the south)
    [[from[0], from[1]], [to[0], from[1]], [to[0], to[1]], [from[0], to[1]]].map(|p| p.map(|v| (v * 100.0).round() as i32)).to_vec()
}

/// A road 6 m wide through points [m].
pub fn through(id: u32, pts: &[P2]) -> Road {
    let pts: Vec<[i32; 2]> = pts.iter().map(|p| p.map(|v| (v * 100.0).round() as i32)).collect();
    Road {
        key: id,
        cut: [false; 2],
        first: 0,
        count: pts.len() as u32,
        start: 0,
        length: pts.windows(2).map(|w| step(w[0], w[1])).sum(),
        ways: vec![Stretch { from: 0, id: id as u64, kind: way::SECONDARY, tags: tags(&[(key::WIDTH, 600)]) }],
        pts,
    }
}

/// One from `a` east for `long` metres, a point every 20 m.
pub fn road(a: P2, long: usize) -> Road {
    through(7, &(0..=long / 20).map(|i| [a[0] + 20.0 * i as f64, a[1]]).collect::<Vec<_>>())
}

pub fn tags(v: &[(u8, i32)]) -> Tags {
    let mut t = Tags::default();
    v.iter().for_each(|(k, v)| t.set(*k, *v));
    t
}

pub fn joined(map: &Brick, g: &Ground) -> Scene {
    let b = join::Base::new(cell(), Records { maps: &[(cell(), map)], ground: g, rims: &[], past: Vec::new(), bricks: [cell()].into() });
    let edge = b.edge();
    let inner = b.inner();
    b.scene(inner, &[&edge])
}

/// The town's railway runs north at this distance east of its middle [m].
pub const TRACK: f64 = 100.0;

/// A small town, in metres east and south of the brick's middle. A road lies in a cutting along
/// z = 0; the railway along x = `TRACK` crosses it on a bridge, another in a cutting at z = -800 on a
/// skewed one (the road turned by 27 degrees), a third at z = -150 on the level,
/// and has a station at z = -350 with a siding that runs in beside its platform. A street at x = 290
/// passes under a wall that holds 3 m of ground. South of the cutting lie streets in setts, one that
/// turns to asphalt between two junctions, one all in asphalt, and a square in setts that the street
/// at x = 60 crosses.
/// Two of the wider roads meet at (200, -150).
pub fn town() -> &'static (Scene, Arc<SceneTerrain>) {
    static TOWN: OnceLock<(Scene, Arc<SceneTerrain>)> = OnceLock::new();
    TOWN.get_or_init(|| {
        let m = middle(cell());
        let cm = |p: P2| [m[0] + p[0], m[1] + p[1]].map(|v| (v * 100.0).round() as i32);
        let height = |p: P2| {
            let (x, z) = (p[0] - m[0], p[1] - m[1]);
            let bank = |d: f64| 7.0 * ((d.abs() - 6.0) / 5.0).clamp(0.0, 1.0);
            // (the second road runs 2 m east for 1 m south)
            let askew = if (0.0..200.0).contains(&x) { bank((x - TRACK - 2.0 * (z + 800.0)) / 5f64.sqrt()) } else { 7.0 };
            let cutting = bank(z).min(askew);
            let terrace = if x > 295.0 && (-420.0..-200.0).contains(&z) { 3.0 } else { 0.0 };
            Some(20.0 + 0.01 * x + cutting + terrace)
        };
        // (a point every 20 m: roads that cross at one of them share it, as the map's do)
        let along = |id: u32, kind: u8, made: &[(u32, i32)], a: P2, b: P2| {
            let n = ((b[0] - a[0]).hypot(b[1] - a[1]) / 20.0).round() as usize;
            let at = |i: usize| [0, 1].map(|k| m[k] + a[k] + (b[k] - a[k]) * i as f64 / n as f64);
            let mut r = through(id, &(0..=n).map(at).collect::<Vec<_>>());
            r.ways = made.iter().map(|&(from, s)| Stretch { from, id: 100 * id as u64 + from as u64, kind, tags: tags(&[(key::WIDTH, if kind == way::SECONDARY { 700 } else { 500 }), (key::SURFACE, s)]) }).collect();
            r
        };
        let (setts, asphalt) = ([(0, surface::SETT)], [(0, surface::ASPHALT)]);
        let roads = vec![
            along(1, way::SECONDARY, &asphalt, [-100.0, 0.0], [260.0, 0.0]),
            along(2, way::SECONDARY, &asphalt, [-60.0, -150.0], [260.0, -150.0]),
            along(3, way::RESIDENTIAL, &asphalt, [290.0, -430.0], [290.0, -190.0]),
            along(4, way::RESIDENTIAL, &setts, [0.0, 100.0], [0.0, 340.0]),
            along(5, way::RESIDENTIAL, &setts, [60.0, 100.0], [60.0, 340.0]),
            along(6, way::RESIDENTIAL, &setts, [120.0, 100.0], [120.0, 340.0]),
            along(7, way::RESIDENTIAL, &setts, [-60.0, 160.0], [180.0, 160.0]),
            along(8, way::RESIDENTIAL, &[(0, surface::SETT), (5, surface::ASPHALT)], [-60.0, 220.0], [180.0, 220.0]),
            along(9, way::RESIDENTIAL, &asphalt, [-60.0, 280.0], [180.0, 280.0]),
            along(10, way::SECONDARY, &asphalt, [200.0, -150.0], [200.0, -50.0]),
            along(11, way::SECONDARY, &asphalt, [20.0, -840.0], [180.0, -760.0]),
        ];
        let rail = |id: u64, x: f64, z: P2, t: Tags| Line { id, kind: line::RAILWAY, tags: t, cut: [false; 2], pts: z.map(|z| cm([x, z])).to_vec() };
        let lines = vec![
            rail(5, TRACK, [-1000.0, -806.5], Tags::default()),
            rail(6, TRACK, [-806.5, -793.5], tags(&[(key::OVER, over::BRIDGE)])),
            rail(1, TRACK, [-793.5, -6.5], Tags::default()),
            rail(2, TRACK, [-6.5, 6.5], tags(&[(key::OVER, over::BRIDGE)])),
            rail(3, TRACK, [6.5, 60.0], Tags::default()),
            rail(4, TRACK + 5.0, [-290.0, -200.0], Tags::default()),
        ];
        let box_of = |a: P2, b: P2| ring([m[0] + a[0], m[1] + a[1]], [m[0] + b[0], m[1] + b[1]]);
        let map = Brick {
            roads,
            lines,
            houses: vec![Line { id: 1, kind: house::STATION, pts: box_of([108.0, -365.0], [118.0, -335.0]), ..Default::default() }],
            barriers: vec![Line { id: 1, kind: barrier::RETAINING, pts: vec![cm([294.9, -400.0]), cm([294.9, -220.0])], ..Default::default() }],
            land: vec![Land { kind: land::SQUARE, tags: tags(&[(key::SURFACE, surface::SETT)]), rings: vec![box_of([18.0, 178.0], [66.0, 204.0])] }],
            ..Default::default()
        };
        let mut s = joined(&map, &ground(cell(), height, |_| 0.0, |_| None));
        let t = join::set_down(&mut s);
        (s, Arc::new(t))
    })
}

/// Where the road with the two bends lies on its bridge, in metres along it.
pub const BRIDGE: std::ops::Range<f64> = 45.0..57.0;

/// The middle line of the road with the two bends, each metre of it with its place east and south of the brick's
/// middle: east from -120 m, from 12 m a left bend of 45 m radius to 36 m, from 51 m a right one of 22 m to 63 m,
/// and on to 180 m. On its left 5 m of ground stand over it as far as 2 m before the bridge (a wall that ends 4 m
/// earlier, and the bridge's parapet after it, 0.8 m nearer to the road); on its right the ground falls 4 m (rails).
pub fn bends() -> Vec<(f64, P2)> {
    let (mut p, mut h) = ([-120.0, 700.0], 0.0f64);
    (-120..=180)
        .map(|u| {
            let u = u as f64;
            let here = (u, p);
            let turn = if (12.0..36.0).contains(&u) { -1.0 / 45.0 } else if (51.0..63.0).contains(&u) { 1.0 / 22.0 } else { 0.0 };
            let way = h + 0.5 * turn;
            p = [p[0] + way.cos(), p[1] + way.sin()];
            h += turn;
            here
        })
        .collect()
}

/// How far along that road a place is and how far to its right [m], within 30 m of it.
fn beside(road: &[(f64, P2)], p: P2) -> Option<(f64, f64)> {
    if !(-160.0..220.0).contains(&p[0]) || !(560.0..780.0).contains(&p[1]) {
        return None;
    }
    let off = |a: P2| (p[0] - a[0]).hypot(p[1] - a[1]);
    let n = (0..road.len() - 1).min_by(|a, b| off(road[*a].1).total_cmp(&off(road[*b].1)))?;
    let (a, b) = (road[n].1, road[n + 1].1);
    (off(a) < 30.0).then(|| (road[n].0 + (p[0] - a[0]) * (b[0] - a[0]) + (p[1] - a[1]) * (b[1] - a[1]), (b[0] - a[0]) * (p[1] - a[1]) - (b[1] - a[1]) * (p[0] - a[0])))
}

/// Open country, in metres east and south of the brick's middle: a main road along z = 0, 2 km long
/// and straight. The ground falls 4 m beside it to the south from x = -900 to -500 and from 910 to
/// 980 (a guard rail at each),
/// it crosses a valley 15 m deep on a bridge from x = -320 to -160, goes through a ridge in a tunnel
/// from x = 200 to 480, and has 4 m of ground over it to the north from x = 600 to 900 (a wall).
/// A railway goes through the ridge in a tunnel of its own at z = -200. A straight lane in setts,
/// 320 m long, lies apart at z = 300, and the road with the two bends ([`bends`]) at z = 700.
pub fn country() -> &'static (Scene, Arc<SceneTerrain>) {
    static COUNTRY: OnceLock<(Scene, Arc<SceneTerrain>)> = OnceLock::new();
    COUNTRY.get_or_init(|| {
        let m = middle(cell());
        let twice = bends();
        let height = |p: P2| {
            let (x, z) = (p[0] - m[0], p[1] - m[1]);
            let step = |d: f64| (d - 4.6).clamp(0.0, 1.0);
            if let Some((u, d)) = beside(&twice, [x, z]) {
                return Some(if BRIDGE.contains(&u) {
                    24.0
                } else if d < 0.0 && u < BRIDGE.start - 2.0 {
                    30.0 + 5.0 * step(-d)
                } else if d > 0.0 {
                    30.0 - 4.0 * step(d)
                } else {
                    30.0
                });
            }
            Some(if (-900.0..-500.0).contains(&x) || (910.0..980.0).contains(&x) {
                30.0 - 4.0 * step(z)
            } else if (-312.0..-168.0).contains(&x) {
                15.0
            } else if (208.0..472.0).contains(&x) {
                70.0
            } else if (600.0..900.0).contains(&x) {
                30.0 + 4.0 * step(-z)
            } else {
                30.0
            })
        };
        let straight = |id: u32, a: P2, long: i32, ways: Vec<Stretch>| {
            let mut r = through(id, &(0..=long / 20).map(|i| [m[0] + a[0] + 20.0 * i as f64, m[1] + a[1]]).collect::<Vec<_>>());
            r.ways = ways;
            r
        };
        let of = |from: u32, id: u64, kind: u8, t: &[(u8, i32)]| Stretch { from, id, kind, tags: tags(t) };
        let main = |from: u32, t: &[(u8, i32)]| of(from, 100 + from as u64, way::PRIMARY, &[&[(key::WIDTH, 700)], t].concat());
        let lane = vec![of(0, 2, way::RESIDENTIAL, &[(key::WIDTH, 500), (key::SURFACE, surface::SETT)])];
        // (a point every 20 m from x = -1000: the bridge from the 34th to the 42nd, the tunnel from the 60th to the 74th)
        let ways = vec![main(0, &[]), main(34, &[(key::OVER, over::BRIDGE)]), main(42, &[]), main(60, &[(key::OVER, over::TUNNEL)]), main(74, &[])];
        let roads = vec![
            straight(1, [-1000.0, 0.0], 2000, ways),
            straight(2, [-200.0, 300.0], 320, lane),
            {
                // (a point where the bridge begins and one where it ends)
                let mut at: Vec<f64> = twice.iter().map(|q| q.0).filter(|u| *u % 4.0 == 0.0).collect();
                at.extend([BRIDGE.start, BRIDGE.end]);
                at.sort_by(f64::total_cmp);
                let on = |u: f64| twice.iter().find(|q| q.0 == u).unwrap().1;
                let from = |u: f64| at.iter().position(|q| *q == u).unwrap() as u32;
                let mut r = through(3, &at.iter().map(|u| [m[0] + on(*u)[0], m[1] + on(*u)[1]]).collect::<Vec<_>>());
                let kind = |from: u32, id: u64, t: &[(u8, i32)]| of(from, id, way::SECONDARY, &[&[(key::WIDTH, 750)], t].concat());
                r.ways = vec![kind(0, 301, &[]), kind(from(BRIDGE.start), 302, &[(key::OVER, over::BRIDGE)]), kind(from(BRIDGE.end), 303, &[])];
                r
            },
        ];
        let rail = |id: u64, x: P2, t: Tags| Line { id, kind: line::RAILWAY, tags: t, pts: x.map(|x| [m[0] + x, m[1] - 200.0].map(|v| (v * 100.0).round() as i32)).to_vec(), ..Default::default() };
        let lines = vec![
            rail(1, [100.0, 200.0], Tags::default()),
            rail(2, [200.0, 480.0], tags(&[(key::OVER, over::TUNNEL)])),
            rail(3, [480.0, 580.0], Tags::default()),
        ];
        let mut s = joined(&Brick { roads, lines, ..Default::default() }, &ground(cell(), height, |_| 0.0, |_| None));
        let t = join::set_down(&mut s);
        (s, Arc::new(t))
    })
}

/// A hilly coast, in metres east and south of the brick's middle: hills of 20 to 90 m with knolls and rough
/// ground on them, falling to the sea along z = 850. A road winds from west to east near z = 0, one goes
/// south from it at x = 0. Tracks wind over the hills and across the road, one of them along the terraces
/// of three walls that hold 3 m of ground each over a lane; trees stand every 24 m, shelters and lamps by the road.
pub fn coast() -> &'static (Scene, Arc<SceneTerrain>) {
    static COAST: OnceLock<(Scene, Arc<SceneTerrain>)> = OnceLock::new();
    COAST.get_or_init(|| {
        use m7_open_format::Top;
        use m7_osm_format::{thing, Thing};
        let m = middle(cell());
        let cm = |p: P2| [m[0] + p[0], m[1] + p[1]].map(|v| (v * 100.0).round() as i32);
        let way_z = |x: f64| 90.0 * (x / 210.0).sin();
        // (the terraces step up northward at these lines, from x = -300 to 300)
        const WALLS: [f64; 3] = [-300.0, -330.0, -360.0];
        let height = |p: P2| {
            let (x, z) = (p[0] - m[0], p[1] - m[1]);
            let hills = 55.0 + 24.0 * (x / 170.0).sin() * (z / 210.0).cos() + 5.0 * (x / 47.0 + z / 61.0).sin();
            let rough = if x > 400.0 { 1.2 * (x / 7.0).sin() * (z / 9.0).sin() } else { 0.0 };
            let steps = WALLS.iter().filter(|w| (-300.0..300.0).contains(&x) && z < **w).count() as f64 * 3.0;
            let shore = ((850.0 - z) / 400.0).clamp(-0.02, 1.0);
            Some((hills + rough + steps) * shore)
        };
        let paths = |id: u64, f: &dyn Fn(f64) -> P2, long: usize| Line {
            id,
            kind: way::TRACK,
            pts: (0..=long / 10).map(|i| cm(f(10.0 * i as f64))).collect(),
            ..Default::default()
        };
        let main = through(1, &(0..=100).map(|i| -1000.0 + 20.0 * i as f64).map(|x| [m[0] + x, m[1] + way_z(x)]).collect::<Vec<_>>());
        let south = through(2, &(0..=30).map(|i| [m[0], m[1] + 20.0 * i as f64]).collect::<Vec<_>>());
        // (a lane under each wall)
        let lanes = WALLS.iter().enumerate().map(|(i, z)| {
            let mut r = through(3 + i as u32, &(0..=30).map(|k| [m[0] - 300.0 + 20.0 * k as f64, m[1] + z + 4.2]).collect::<Vec<_>>());
            r.ways[0].kind = way::RESIDENTIAL;
            r.ways[0].tags = tags(&[(key::WIDTH, 500)]);
            r
        });
        let row = |x: i32| cm([40.0 * x as f64, way_z(40.0 * x as f64) + 9.0]);
        let map = Brick {
            roads: [main, south].into_iter().chain(lanes).collect(),
            paths: vec![
                paths(1, &|u| [-900.0 + u, 300.0 + 60.0 * (u / 90.0).sin()], 1800),
                paths(2, &|u| [-500.0 + 70.0 * (u / 80.0).sin(), -700.0 + u], 1400),
                paths(3, &|u| [620.0 + 50.0 * (u / 60.0).sin(), -700.0 + u], 1400),
                paths(4, &|u| [-280.0 + u, -301.7 - 0.002 * u], 560),
            ],
            barriers: WALLS
                .iter()
                .enumerate()
                .map(|(i, z)| Line { id: i as u64 + 1, kind: barrier::RETAINING, pts: vec![cm([-300.0, *z]), cm([300.0, *z])], ..Default::default() })
                .collect(),
            lines: vec![Line { id: 1, kind: line::COAST, pts: vec![cm([1600.0, 850.0]), cm([-1600.0, 850.0])], ..Default::default() }],
            houses: (0..10)
                .map(|i| {
                    let x = -900.0 + 190.0 * i as f64;
                    let z = way_z(x) - 14.0;
                    Line { id: i as u64 + 1, kind: house::SHELTER, pts: ring([m[0] + x, m[1] + z], [m[0] + x + 4.0, m[1] + z + 2.5]), ..Default::default() }
                })
                .collect(),
            things: (-24..=24).map(|x| Thing { kind: thing::LAMP, at: row(x), ..Default::default() }).collect(),
            ..Default::default()
        };
        let mut g = ground(cell(), height, |_| 0.0, |_| None);
        let node = m.map(|v| (v / NODE) as i64);
        g.tops = (-50..=35).flat_map(|k| (-45..=45).map(move |i| Top { k: node[1] + 12 * k, i: node[0] + 12 * i, dm: 60, low: false })).collect();
        let mut s = joined(&map, &g);
        let t = join::set_down(&mut s);
        (s, Arc::new(t))
    })
}

/// 144 houses on a hillside that falls 12 % to the west and 5 % to the north, in rows 60 m apart: twelve outlines
/// (small and large oblongs, corners, a T, a U, a long block, a skewed one, a church, a fort), each at twelve
/// headings, one to six storeys high, their roofs as the map says or as the game chooses.
pub fn quarter() -> &'static (Scene, Arc<SceneTerrain>) {
    static QUARTER: OnceLock<(Scene, Arc<SceneTerrain>)> = OnceLock::new();
    QUARTER.get_or_init(|| {
        use m7_osm_format::roof;
        let m = middle(cell());
        // (metres to the right and up the page, counter-clockwise)
        let outlines: [(u8, &[P2]); 12] = [
            (house::HOUSE, &[[-4.0, -4.5], [4.0, -4.5], [4.0, 4.5], [-4.0, 4.5]]),
            (house::HOUSE, &[[-7.0, -5.5], [7.0, -5.5], [7.0, 5.5], [-7.0, 5.5]]),
            (house::HOUSE, &[[-8.0, -8.0], [8.0, -8.0], [8.0, 0.0], [0.0, 0.0], [0.0, 8.0], [-8.0, 8.0]]),
            (house::HOUSE, &[[-9.0, -3.0], [-3.0, -3.0], [-3.0, -9.0], [3.0, -9.0], [3.0, -3.0], [9.0, -3.0], [9.0, 4.0], [-9.0, 4.0]]),
            (house::HOUSE, &[[-9.0, -7.0], [9.0, -7.0], [9.0, 7.0], [4.0, 7.0], [4.0, -1.0], [-4.0, -1.0], [-4.0, 7.0], [-9.0, 7.0]]),
            (house::APARTMENTS, &[[-22.0, -5.0], [22.0, -5.0], [22.0, 5.0], [-22.0, 5.0]]),
            (house::APARTMENTS, &[[-15.0, -10.0], [15.0, -10.0], [15.0, 10.0], [-15.0, 10.0]]),
            (house::HOUSE, &[[-6.0, -4.0], [5.0, -5.0], [6.5, 4.0], [-4.5, 5.5]]),
            (house::HALL, &[[-20.0, -12.0], [20.0, -12.0], [20.0, 12.0], [-20.0, 12.0]]),
            (house::CHURCH, &[[-12.0, -5.0], [12.0, -5.0], [12.0, 5.0], [-12.0, 5.0]]),
            (house::STRONGHOLD, &[[-6.0, -6.0], [6.0, -6.0], [6.0, 6.0], [-6.0, 6.0]]),
            (house::SHED, &[[-2.0, -1.5], [2.0, -1.5], [2.0, 1.5], [-2.0, 1.5]]),
        ];
        let houses = (0..144usize).map(|n| {
            let (shape, turn) = (n % 12, n / 12);
            let (kind, pts) = outlines[shape];
            let at = [m[0] + 60.0 * (turn as f64 - 5.5), m[1] + 60.0 * (shape as f64 - 5.5)];
            let (s, c) = (turn as f64 * 0.29).sin_cos();
            let pts = pts.iter().map(|p| [at[0] + p[0] * c - p[1] * s, at[1] - p[0] * s - p[1] * c].map(|v| (v * 100.0).round() as i32)).collect();
            let mut t = tags(&[(key::STOREYS, 1 + ((shape + turn) % 6) as i32)]);
            if let Some(r) = [None, Some(roof::FLAT), Some(roof::GABLE), Some(roof::HIP)][turn % 4] {
                t.set(key::ROOF, r);
            }
            Line { id: n as u64 + 1, kind, tags: t, pts, ..Default::default() }
        });
        let map = Brick { houses: houses.collect(), ..Default::default() };
        let hill = |p: P2| Some(100.0 + 0.12 * (p[0] - m[0]) + 0.05 * (p[1] - m[1]));
        let mut s = joined(&map, &ground(cell(), hill, |_| 0.0, |_| None));
        assert_eq!(s.buildings.len(), 144);
        let t = join::set_down(&mut s);
        (s, Arc::new(t))
    })
}

/// The number of the road that runs along z = `z` from the brick's middle, the longest there.
pub fn road_at(s: &Scene, z: f64) -> usize {
    let m = middle(cell());
    let along = |r: &m7_scene::format::Road| r.samples.iter().filter(|q| (q.p[1] - m[1] - z).abs() < 0.5).count();
    let best = (0..s.roads.len()).max_by_key(|&i| along(&s.roads[i])).expect("a road");
    assert!(along(&s.roads[best]) > 100, "no road along z = {z}");
    best
}

/// The number of the road with the two bends and the station of its metre `u` ([`bends`]).
pub fn bends_at(s: &Scene, u: f64) -> (usize, f64) {
    let (m, at) = (middle(cell()), bends().into_iter().find(|q| q.0 >= u).expect("on the road").1);
    let near = |q: &m7_scene::format::RoadSample| (q.p[0] - m[0] - at[0]).hypot(q.p[1] - m[1] - at[1]);
    let all = s.roads.iter().enumerate().flat_map(|(i, r)| r.samples.iter().map(move |q| (i, q)));
    let (i, q) = all.min_by(|a, b| near(a.1).total_cmp(&near(b.1))).expect("a road");
    assert!(near(q) < 1.0, "no road at {u} m");
    (i, q.s)
}

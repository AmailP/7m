//! The join on made-up places: a map with a thing or two on it, and a ground made from
//! functions of the place.

use m7_open_format::{frame_of, Far, Ground, Near, Nodes, Step, Top, NODE, POSTS};
use m7_osm_format::{key, land, line, step, way, Brick, Land, Line, Road, Stretch, Tags};
use m7_scene::format::{roof, StructKind, NO_SEA};
use m7_scene::join;
use m7_scene::s2cell::Cell;
use m7_scene::{Cover, Scene, SceneTerrain};

type P2 = [f64; 2];

fn cell() -> Cell {
    Cell::from_token("13173bc").unwrap()
}

/// The middle of a cell on whole nodes [m].
fn middle(c: Cell) -> P2 {
    let b = frame_of(c).bbox(c);
    [(b[0] + b[1]) / 4.0, (b[2] + b[3]) / 4.0].map(|v| v.round() * 2.0)
}

/// A brick's ground: its height, what stands on it and flat surfaces over it [m], by place.
fn ground(c: Cell, h: impl Fn(P2) -> Option<f64>, stands: impl Fn(P2) -> f64, flat: impl Fn(P2) -> Option<f64>) -> Ground {
    ground_with(c, &h, stands, flat, |p| h(p).unwrap_or(0.0))
}

/// The same with the coarse model's own heights, which fill its holes.
fn ground_with(c: Cell, h: impl Fn(P2) -> Option<f64>, stands: impl Fn(P2) -> f64, flat: impl Fn(P2) -> Option<f64>, posts: impl Fn(P2) -> f64) -> Ground {
    let b = frame_of(c).bbox(c);
    let near = Near::of(c);
    let all = [b[0], b[2], b[1], b[3]].map(|v| (v / NODE) as i64);
    let all = [all[0] - 40, all[1] - 40, all[2] + 40, all[3] + 40];
    let of = |f: &dyn Fn(P2) -> Option<i32>| {
        Nodes::of(all, |i, k| {
            let p = [i as f64 * NODE, k as f64 * NODE];
            near.holds(p).then(|| f(p)).flatten()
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

fn ring(from: P2, to: P2) -> Vec<[i32; 2]> {
    // (counter-clockwise seen from above, z to the south)
    [[from[0], from[1]], [to[0], from[1]], [to[0], to[1]], [from[0], to[1]]].map(|p| p.map(|v| (v * 100.0).round() as i32)).to_vec()
}

/// A road 6 m wide through points [m].
fn through(id: u32, pts: &[P2]) -> Road {
    let pts: Vec<[i32; 2]> = pts.iter().map(|p| p.map(|v| (v * 100.0).round() as i32)).collect();
    Road {
        key: id,
        first: 0,
        count: pts.len() as u32,
        start: 0,
        length: pts.windows(2).map(|w| step(w[0], w[1])).sum(),
        ways: vec![Stretch { from: 0, id: id as u64, kind: way::SECONDARY, tags: tags(&[(key::WIDTH, 600)]) }],
        pts,
    }
}

/// One from `a` east for `long` metres, a point every 20 m.
fn road(a: P2, long: usize) -> Road {
    through(7, &(0..=long / 20).map(|i| [a[0] + 20.0 * i as f64, a[1]]).collect::<Vec<_>>())
}

/// The points `a` to `b` of a road, as a brick has them.
fn piece(r: &Road, a: usize, b: usize) -> Road {
    let start = r.pts[..=a].windows(2).map(|w| step(w[0], w[1])).sum();
    Road { first: a as u32, start, pts: r.pts[a..=b].to_vec(), ..r.clone() }
}

fn tags(v: &[(u8, i32)]) -> Tags {
    let mut t = Tags::default();
    v.iter().for_each(|(k, v)| t.set(*k, *v));
    t
}

fn joined(map: &Brick, g: &Ground) -> Scene {
    let grounds = [g];
    let b = join::Base::new(cell(), &[map], &grounds, [cell()].into());
    let edge = b.edge();
    b.scene(&[&edge])
}

#[test]
fn a_road_lies_on_the_ground_it_crosses() {
    let m = middle(cell());
    let h = |p: P2| 40.0 + 0.05 * (p[0] - m[0]);
    let s = joined(&Brick { roads: vec![road(m, 200)], ..Default::default() }, &ground(cell(), |p| Some(h(p)), |_| 0.0, |_| None));
    assert_eq!(s.roads.len(), 1);
    for q in &s.roads[0].samples[20..180] {
        assert!((q.y - h(q.p)).abs() < 0.03, "{} not {} at {:?}", q.y, h(q.p), q.p);
    }
    assert!(s.structures.is_empty());
}

/// Beside a road the terrain cuts a steep bank back: what stood on it goes down with it.
#[test]
fn what_stands_on_a_bank_cut_back_is_set_down_or_left_out() {
    let m = middle(cell());
    let bank = |p: P2| 10.0 + (3.0 * (p[1] - m[1] - 5.0)).clamp(0.0, 25.0);
    let mut g = ground(cell(), |p| Some(bank(p)), |_| 0.0, |_| None);
    let at = |x: f64, z: f64| [m[0] + x, m[1] + z];
    g.tops = (0..12).map(|i| { let p = at(60.0 + 6.0 * i as f64, 12.0); Top { i: (p[0] / NODE) as i64, k: (p[1] / NODE) as i64, dm: 40, low: false } }).collect();
    let step = |z: f64| { let h = (bank(at(0.0, z)) * 100.0) as i32; Step { pts: [60.0, 64.0, 68.0].map(|x| at(x, z).map(|v| (v * 100.0) as i32)).to_vec(), foot: vec![h; 3], top: vec![h + 150; 3] } };
    g.steps = vec![step(12.0), step(40.0)];
    let mut s = joined(&Brick { roads: vec![road(m, 200)], ..Default::default() }, &g);
    let t = SceneTerrain::new(&s);
    let over = |s: &Scene| s.trees.iter().map(|q| q.p[1] as f64 - t.ground_at(q.p[0] as f64, q.p[2] as f64)).fold(0.0, f64::max);
    assert!(over(&s) > 2.0, "no bank is cut back here: {}", over(&s));
    let trees = s.trees.len();
    join::set_down(&mut s, &t);
    assert!(over(&s) < 0.01 && s.trees.len() == trees, "{}", over(&s));
    let left: Vec<f64> = s.walls.iter().filter(|w| w.kind == m7_scene::format::wall::TERRACE).map(|w| w.pts[0][1] - m[1]).collect();
    assert_eq!(left.iter().map(|z| z.round()).collect::<Vec<_>>(), [40.0]);
}

/// The map has no bridge there, the ground is seen under it and the deck over it.
#[test]
fn a_deck_the_map_leaves_out_carries_the_road() {
    let m = middle(cell());
    let gully = |p: P2| (p[0] - m[0] - 100.0).abs() < 20.0;
    let g = ground(cell(), |p| Some(if gully(p) { 20.0 } else { 30.0 }), |_| 0.0, |p| (gully(p) && (p[1] - m[1]).abs() < 6.0).then_some(30.0));
    let s = joined(&Brick { roads: vec![road(m, 200)], ..Default::default() }, &g);
    let low = s.roads[0].samples.iter().map(|q| q.y).fold(f64::MAX, f64::min);
    assert!(low > 29.5, "the road sinks to {low}");
    assert!(s.structures.iter().any(|t| t.kind == StructKind::Bridge && t.s[0] <= 82.0 && t.s[1] >= 118.0), "{:?}", s.structures.iter().map(|t| t.s).collect::<Vec<_>>());
    // (the ground under it stays low: half a metre over the gully's is the earth at its ends)
    let under = SceneTerrain::new(&s).ground_at(m[0] + 100.0, m[1] + 12.0);
    assert!((20.0..21.0).contains(&under), "{under}");
}

#[test]
fn a_house_is_as_high_as_the_lidar_shows_it_and_else_as_the_map_says() {
    let m = middle(cell());
    let house = |id, x: f64, long: f64, storeys| Line { id, tags: tags(&[(key::STOREYS, storeys)]), pts: ring([m[0] + x, m[1]], [m[0] + x + long, m[1] + 16.0]), ..Default::default() };
    let map = Brick { houses: vec![house(1, 0.0, 20.0, 1), house(2, 100.0, 12.0, 3)], ..Default::default() };
    let over = |p: P2| if p[0] - m[0] < 40.0 && p[0] >= m[0] && p[0] <= m[0] + 20.0 && p[1] >= m[1] && p[1] <= m[1] + 16.0 { 9.0 } else { 0.0 };
    let s = joined(&map, &ground(cell(), |_| Some(10.0), over, |_| None));
    let [a, b] = &s.buildings[..] else { panic!("{} houses", s.buildings.len()) };
    assert_eq!(a.roof, roof::FLAT);
    assert!((a.height - 9.0).abs() < 0.3, "{}", a.height);
    assert!((b.height - 9.5).abs() < 0.01 && b.roof_h > 0.0, "{} + {}", b.height, b.roof_h);
    assert_eq!((a.foot, a.floor), (10.0, 10.0));
}

/// A town's block 60 m by 24 m the map leaves out, a lane beside it.
fn block(top: impl Fn(P2) -> f64, kind: u8) -> (P2, Scene) {
    let m = middle(cell());
    let map = Brick {
        land: vec![Land { kind, tags: Tags::default(), rings: vec![ring([m[0] - 200.0, m[1] - 200.0], [m[0] + 200.0, m[1] + 200.0])] }],
        roads: vec![road([m[0] - 60.0, m[1] - 5.0], 200)],
        ..Default::default()
    };
    let over = |p: P2| {
        let q = [p[0] - m[0], p[1] - m[1]];
        if (0.0..=60.0).contains(&q[0]) && (0.0..=24.0).contains(&q[1]) { top(q) } else { 0.0 }
    };
    (m, joined(&map, &ground(cell(), |_| Some(5.0), over, |_| None)))
}

#[test]
fn a_towns_block_the_map_leaves_out_gets_its_houses() {
    // Pitched roofs, their ridge along the block.
    let (m, s) = block(|q| 9.0 - 0.3 * (q[1] - 12.0).abs(), land::TOWN);
    let area: f64 = s.buildings.iter().map(|b| (0..4).map(|i| (b.pts[i], b.pts[(i + 1) % 4])).map(|(a, b)| a[0] * b[1] - b[0] * a[1]).sum::<f64>().abs() / 2.0).sum();
    assert!((8..=24).contains(&s.buildings.len()), "{} houses", s.buildings.len());
    assert!((1100.0..1700.0).contains(&area), "{area:.0} m2 of about 1,440");
    for b in &s.buildings {
        assert!(b.pts.iter().all(|p| p[1] >= m[1] - 1.3), "a house on the lane: {:?}", b.pts);
        assert!((5.0..10.0).contains(&(b.height + b.roof_h)), "{} + {}", b.height, b.roof_h);
    }
}

#[test]
fn trees_in_a_town_and_roofs_out_of_one_get_no_houses() {
    let crown = |q: P2| 5.0 + 2.5 * (q[0] * 1.3).sin() * (q[1] * 1.1).cos() + 1.5 * (q[0] * 0.7 + q[1] * 1.9).sin();
    assert_eq!(block(crown, land::TOWN).1.buildings.len(), 0);
    assert_eq!(block(|q| 9.0 - 0.3 * (q[1] - 12.0).abs(), land::GRASS).1.buildings.len(), 0);
}

/// A place on the east side of the brick, whole metres, and the brick beyond it.
fn east_side(a: Cell) -> (P2, Cell) {
    let f = frame_of(a);
    let b = f.bbox(a);
    let mut x = 0.5 * (b[0] + b[1]);
    let z = (0.5 * (b[2] + b[3])).round();
    while f.cell(x, z, a.level) == a {
        x += 1.0;
    }
    ([x.round(), z], f.cell(x, z, a.level))
}

/// Two bricks side by side, each from its own map, the other's and its own ground, and the
/// pieces of junctions each made for both.
fn side_by_side(c: [Cell; 2], maps: [&Brick; 2], h: impl Fn(P2) -> Option<f64> + Copy) -> ([Scene; 2], [Vec<join::Piece>; 2]) {
    let grounds = c.map(|c| ground(c, h, |_| 0.0, |_| None));
    let held = [[&grounds[0]], [&grounds[1]]];
    let base = |i: usize| join::Base::new(c[i], &[maps[i], maps[1 - i]], &held[i], c.into());
    let (a, b) = (base(0), base(1));
    let edge = [a.edge(), b.edge()];
    let both: [&[join::Piece]; 2] = [&edge[0], &edge[1]];
    ([a.scene(&both), b.scene(&both)], edge)
}

/// Both bricks at an edge have the same road, the same ground and the same houses there.
#[test]
fn two_bricks_agree_where_they_meet() {
    let a = cell();
    let ([x, z], other) = east_side(a);
    let h = |p: P2| Some(50.0 + 3.0 * (p[0] * 0.01).sin() + 2.0 * (p[1] * 0.013).cos());
    let r = road([x - 200.0, z], 400);
    // (each has its own piece)
    let map = |from, to| Brick { roads: vec![piece(&r, from, to)], houses: vec![Line { id: 9, pts: ring([x - 6.0, z + 10.0], [x + 8.0, z + 20.0]), ..Default::default() }], ..Default::default() };
    let ([p, q], _) = side_by_side([a, other], [&map(0, 14), &map(6, 20)], h);
    let of = |s: &Scene, i: f64| s.roads[0].samples.iter().find(|v| (v.s - i).abs() < 0.01).map(|v| (v.y, v.hw)).unwrap();
    for i in 170..230 {
        let (u, v) = (of(&p, i as f64), of(&q, i as f64));
        assert!((u.0 - v.0).abs() < 1e-6 && u.1 == v.1, "at {i}: {u:?} and {v:?}");
    }
    assert_eq!(format!("{:?}", p.buildings), format!("{:?}", q.buildings));
    let (t, w) = (SceneTerrain::new(&p), SceneTerrain::new(&q));
    for k in -10..10 {
        let at = [x + 3.0 * k as f64, z + 30.0];
        assert!((t.ground_at(at[0], at[1]) - w.ground_at(at[0], at[1])).abs() < 1e-5);
    }
}

/// Junctions on and beside the line between two bricks: each piece has one maker, both bricks
/// have that one, and what is driven is without a step from one brick to the other and from
/// junction to road.
#[test]
fn a_junction_between_two_bricks_is_made_once() {
    let a = cell();
    let ([x, z], other) = east_side(a);
    let h = |p: P2| Some(50.0 + 0.03 * (p[0] - x) + 2.0 * (p[1] * 0.013).cos());
    let main: Vec<P2> = (0..=20).map(|i| [x - 200.0 + 20.0 * i as f64, z]).collect();
    let mut roads = vec![through(7, &main)];
    // (side roads: 60 m inside, on the line, 40 m beyond, one leaving at a slant)
    for (n, at) in [(1, [7, 7]), (2, [10, 10]), (3, [12, 12]), (4, [9, 14])] {
        let p = main[at[0]];
        roads.push(through(n, &[p, [main[at[1]][0], z + if n % 2 == 0 { 80.0 } else { -80.0 }]]));
    }
    let map = Brick { roads, ..Default::default() };
    let ([p, q], edge) = side_by_side([a, other], [&map, &map], h);
    let mut made: Vec<_> = edge.iter().flatten().map(|p| p.square).collect();
    let all = made.len();
    made.sort();
    made.dedup();
    assert!(all > 4 && made.len() == all, "{all} pieces of {} squares", made.len());
    // Near the line both have the same patches.
    let near = |s: &Scene| s.patches.iter().filter(|p| p.x0 < x + 10.0 && p.x0 + 48.0 > x - 10.0).cloned().collect::<Vec<_>>();
    assert!(!near(&p).is_empty() && near(&p) == near(&q));
    let (t, w) = (SceneTerrain::new(&p), SceneTerrain::new(&q));
    // Along each road's middle and near both of its edges, 10 cm at a time.
    for off in [-2.5, 0.0, 2.5] {
        let mut last: Option<f64> = None;
        for i in -1800..1800 {
            let at = [x + 0.1 * i as f64, z + off];
            // (each brick up to the line, and some way past it both)
            let s = if at[0] < x { &t } else { &w };
            let y = s.height_at_bare(at[0], at[1]);
            assert!(last.is_none_or(|l| (y - l).abs() < 0.03), "a step of {:.3} m at {:.1}, {off}", y - last.unwrap(), at[0] - x);
            assert!((y - h(at).unwrap()).abs() < 0.25, "{y:.2} not {:.2} at {:.1}, {off}", h(at).unwrap(), at[0] - x);
            if (at[0] - x).abs() < 30.0 {
                let (u, v) = (t.height_at_bare(at[0], at[1]), w.height_at_bare(at[0], at[1]));
                assert!((u - v).abs() < 1e-3, "{u} and {v} at {:.1}, {off}", at[0] - x);
            }
            last = Some(y);
        }
    }
}

#[test]
fn the_sea_is_right_of_the_coast_and_a_hole_inland_is_not() {
    let m = middle(cell());
    // (land to the north: walking west it lies on the right, so the coast runs east)
    let coast = Line { kind: line::COAST, pts: [[-5000.0, 0.0], [5000.0, 0.0]].map(|p| [m[0] + p[0], m[1] + p[1]].map(|v| (v * 100.0) as i32)).to_vec(), ..Default::default() };
    let hole = |p: P2| (p[0] - m[0]).abs() < 10.0 && (p[1] - m[1] + 100.0).abs() < 10.0;
    let slope = |p: P2| if p[1] < m[1] { 2.0 + 0.1 * (m[1] - p[1]) } else { 0.0 };
    let g = ground_with(cell(), |p| (p[1] < m[1] && !hole(p)).then(|| slope(p)), |_| 0.0, |_| None, slope);
    let s = joined(&Brick { lines: vec![coast], ..Default::default() }, &g);
    assert_eq!(s.sea_level, 0.0);
    let t = SceneTerrain::new(&s);
    assert!(t.ground_at(m[0], m[1] + 100.0) < 0.0);
    assert_eq!(s.cover.at(m[0], m[1] + 100.0), Cover::Sea);
    assert!(t.ground_at(m[0], m[1] - 100.0) > 5.0, "{}", t.ground_at(m[0], m[1] - 100.0));
    assert_eq!(joined(&Brick::default(), &ground(cell(), |_| Some(3.0), |_| 0.0, |_| None)).sea_level, NO_SEA);
}

/// The coast of a cell's middle, land north of it.
fn coast(m: P2) -> Line {
    Line { kind: line::COAST, pts: [[-5000.0, 0.0], [5000.0, 0.0]].map(|p| [m[0] + p[0], m[1] + p[1]].map(|v| (v * 100.0) as i32)).to_vec(), ..Default::default() }
}

/// The lidar has the sea's surface under 0 and a shelf before the coast's line above it: the
/// shelf stays dry.
#[test]
fn a_low_shelf_measured_beyond_the_coasts_line_stays_dry() {
    let m = middle(cell());
    let g = ground(cell(), |p| Some(if p[1] < m[1] { 3.0 } else if p[1] < m[1] + 20.0 { 0.4 } else { -0.4 }), |_| 0.0, |_| None);
    let s = joined(&Brick { lines: vec![coast(m)], ..Default::default() }, &g);
    assert_ne!(s.cover.at(m[0], m[1] + 10.0), Cover::Sea);
    let t = SceneTerrain::new(&s);
    assert!((t.ground_at(m[0], m[1] + 10.0) - 0.4).abs() < 0.05, "{}", t.ground_at(m[0], m[1] + 10.0));
}

/// From far, what no brick measured is the sea's bed on the water side of the coast alone:
/// inland it is left to the panorama.
#[test]
fn a_gap_inland_of_a_coast_is_no_sea_from_far() {
    let map = Brick { lines: vec![coast([0.0, 0.0])], ..Default::default() };
    // (a rock far out: the window goes as far as what was measured)
    let nodes = Nodes::of([-40, -40, 40, 40], |i, k| (k < 0 && !(i.abs() < 9 && (-30..-12).contains(&k)) || (i, k) == (39, 39)).then_some(5000));
    let c = join::coarse(&map, &Far { nodes, ..Default::default() });
    let at = |i: i64, k: i64| c.far.h[(k + 40) as usize * c.far.nx + (i + 40) as usize];
    assert!(at(0, -20).is_nan(), "{}", at(0, -20));
    assert!(at(0, 20) < 0.0, "{}", at(0, 20));
}

/// What two bricks show from far, put side by side: a lake over both has one level.
#[test]
fn a_lake_over_two_bricks_is_one_from_far() {
    let lake = m7_osm_format::Water { id: 5, tags: Tags::default(), rings: vec![ring([-400.0, -400.0], [400.0, 400.0])] };
    let map = Brick { waters: vec![lake], ..Default::default() };
    let part = |i0: i64, surface: i32| {
        let nodes = Nodes::of([i0, -40, i0 + 39, 39], |i, k| Some(if i.abs() < 26 && k.abs() < 26 { surface } else { 9000 }));
        join::coarse(&map, &Far { nodes, ..Default::default() })
    };
    let (a, b) = (part(-40, 6402), part(0, 6398));
    let (list, water) = join::waters(&[&a, &b]);
    assert_eq!(list.iter().map(|w| w.level).collect::<Vec<_>>(), [64.0]);
    let far = join::merged([&a.far, &b.far].into_iter());
    assert_eq!((far.nx, far.nz, water.nx), (80, 80, 80));
    let wet = water.h.iter().filter(|v| **v == 1.0).count();
    assert!((2300..2700).contains(&wet), "{wet} cells of about 2,500");
    assert!(water.h.iter().zip(&far.h).all(|(w, h)| if *w > 0.0 { *h <= 63.0 } else { *h == 90.0 || (*h - 64.0).abs() < 0.1 }));
}

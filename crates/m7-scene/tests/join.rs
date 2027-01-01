//! The join on made-up places: a map with a thing or two on it, and a ground made from
//! functions of the place.

mod made;
mod on_paving;
#[path = "built/rails.rs"]
mod rails;
#[path = "built/solids.rs"]
mod solids;

use made::*;
use on_paving::{crossings, standing};
use m7_open_format::{frame_of, Area, Far, Ground, House, Nodes, Step, Top, NODE};
use m7_cells::cut::Cutter;
use m7_osm_format::{barrier, key, land, line, over, step, surface, thing, way, Brick, Land, Line, Road, Stretch, Tags, Thing, Water};
use m7_scene::format::{flags, prop, roof, wall, RoadSample, StructKind, Tree, Wall, BAYS, NO_SEA};
use m7_scene::join::{self, KindArea, Records, Rim, TreeArea, TreeList, Trees};
use m7_scene::s2cell::Cell;
use m7_scene::{Cover, Scene, SceneTerrain};

/// A map as the bricks `cells` have it: what is long or wide cut at their sides, the rest where its
/// point or its middle lies.
fn shared(cells: &[Cell], all: &Brick) -> Vec<Brick> {
    let m = |p: &[[i32; 2]]| -> Vec<P2> { p.iter().map(|p| p.map(|v| v as f64 / 100.0)).collect() };
    let cm = |p: &[P2]| -> Vec<[i32; 2]> { p.iter().map(|p| p.map(|v| (v * 100.0).round() as i32)).collect() };
    let one = |c: &Cell| {
        let f = frame_of(*c);
        let cut = Cutter::new(&f, *c);
        let road = |r: &Road| {
            let at = |n: usize| r.pts[..=n].windows(2).map(|w| step(w[0], w[1])).sum::<u32>();
            let part = |p: m7_cells::cut::Part| {
                let pts = cm(&p.pts);
                let own = pts.len() - p.cut.iter().filter(|c| **c).count();
                let start = if own > 0 { at(p.first) } else { at(p.first - 1) + step(r.pts[p.first - 1], pts[0]) };
                Road { first: p.first as u32, start, cut: p.cut, pts, ..r.clone() }
            };
            cut.line(&m(&r.pts)).into_iter().map(part).collect::<Vec<_>>()
        };
        let lines = |v: &[Line]| v.iter().flat_map(|l| cut.line(&m(&l.pts)).into_iter().map(|p| Line { cut: p.cut, pts: cm(&p.pts), ..l.clone() })).collect::<Vec<_>>();
        let rings = |r: &[Vec<[i32; 2]>]| r.iter().map(|r| cm(&cut.ring(&m(r)))).filter(|r| r.len() > 2).collect::<Vec<_>>();
        let whole = |p: &[[i32; 2]]| cut.holds(m(&[m7_osm_format::middle(p)])[0]);
        Brick {
            roads: all.roads.iter().flat_map(road).collect(),
            houses: all.houses.iter().filter(|h| whole(&h.pts)).cloned().collect(),
            barriers: lines(&all.barriers),
            lines: lines(&all.lines),
            paths: lines(&all.paths),
            land: all.land.iter().filter(|l| l.kind != land::SQUARE || whole(&l.rings[0])).map(|l| if l.kind == land::SQUARE { l.clone() } else { Land { rings: rings(&l.rings), ..l.clone() } }).filter(|l| !l.rings.is_empty()).collect(),
            waters: all.waters.iter().map(|l| Water { rings: rings(&l.rings), ..l.clone() }).filter(|l| !l.rings.is_empty()).collect(),
            ..Default::default()
        }
    };
    cells.iter().map(one).collect()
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

/// A step in the ground of `high` m along a road that runs east from `m`: from `from` m beside the
/// road's line up over `over` m, where `along` says so.
fn beside(m: P2, high: f64, over: f64, along: impl Fn(f64) -> bool + Copy) -> impl Fn(P2) -> Option<f64> + Copy {
    move |p| Some(20.0 + if along(p[0] - m[0]) { high * ((p[1] - m[1] - 4.1) / over).clamp(0.0, 1.0) } else { 0.0 })
}

/// The walls that hold ground, and how far each reaches along the road from `m`.
fn holding(s: &Scene, m: P2) -> Vec<(&Wall, [f64; 2])> {
    let reach = |w: &Wall| w.pts.iter().fold([f64::MAX, f64::MIN], |a, p| [a[0].min(p[0] - m[0]), a[1].max(p[0] - m[0])]);
    s.walls.iter().filter(|w| w.kind == wall::RETAINING).map(|w| (w, reach(w))).collect()
}

/// Ground too steep for earth over a road's edge is held by a wall, on that side alone and as
/// high as the ground; a slope that stands by itself is not.
#[test]
fn a_steep_bank_over_a_road_is_held_by_a_wall() {
    let m = middle(cell());
    let map = Brick { roads: vec![road(m, 300)], ..Default::default() };
    let with = |high: f64, over: f64| joined(&map, &ground(cell(), beside(m, high, over, |x| (80.0..200.0).contains(&x)), |_| 0.0, |_| None));
    let s = with(6.0, 1.0);
    let w = holding(&s, m);
    assert_eq!(w.len(), 1, "{:?}", w.iter().map(|w| w.1).collect::<Vec<_>>());
    let (w, reach) = w[0];
    assert!(reach[0] < 82.0 && reach[1] > 198.0 && reach[0] > 65.0 && reach[1] < 215.0, "{reach:?}");
    assert!(w.pts.iter().all(|p| (3.0..4.5).contains(&(p[1] - m[1]))));
    let mid = w.pts.iter().position(|p| p[0] - m[0] > 140.0).unwrap();
    assert!((w.top[mid] - 26.0).abs() < 0.1 && w.foot[mid] < 20.0, "{} to {}", w.foot[mid], w.top[mid]);
    let at = |x: usize| s.roads[0].samples[x].flags & (flags::WALL_LEFT | flags::WALL_RIGHT);
    assert_eq!((at(140), at(40)), (flags::WALL_RIGHT, 0));
    // The ground behind the wall keeps its height.
    let t = SceneTerrain::new(&s);
    assert!((t.ground_at(m[0] + 140.0, m[1] + 6.0) - 26.0).abs() < 0.2);
    assert!(holding(&with(8.0, 12.0), m).is_empty(), "a slope of two in three needs no wall");
    assert!(holding(&with(1.2, 1.0), m).is_empty(), "nor does a low step");
}

/// Where a bank of earth holds the ground beside a road there is no wall, on a main road as on a lane,
/// unless the bank would run onto another road, the railway or a house.
#[test]
fn a_bank_that_holds_needs_a_wall_only_where_something_stands_in_it() {
    let m = middle(cell());
    let g = |high: f64| ground(cell(), beside(m, high, 2.5, |x| (40.0..260.0).contains(&x)), |_| 0.0, |_| None);
    let made = |map: &Brick, high: f64| !holding(&joined(map, &g(high)), m).is_empty();
    for kind in [way::PRIMARY, way::TERTIARY, way::RESIDENTIAL] {
        let mut on = road(m, 300);
        on.ways[0].kind = kind;
        let alone = Brick { roads: vec![on], ..Default::default() };
        assert!(made(&alone, 7.0), "{kind}: 7 m over the edge no bank holds");
        assert!(!made(&alone, 3.9), "{kind}: a bank holds 3.9 m");
        // (a thing from `z` metres beside the road's line on; its edge is at 4.1)
        let house = |z: f64| Line { id: 5, pts: ring([m[0] + 100.0, m[1] + z], [m[0] + 130.0, m[1] + z + 9.0]).to_vec(), ..Default::default() };
        let track = |z: f64| Line { id: 6, kind: line::RAILWAY, pts: [40.0, 260.0].map(|x| [m[0] + x, m[1] + z + 2.0].map(|v| (v * 100.0).round() as i32)).to_vec(), ..Default::default() };
        let lane = |z: f64| through(9, &(0..=10).map(|i| [m[0] + 60.0 + 18.0 * i as f64, m[1] + z + 3.0]).collect::<Vec<_>>());
        for (z, want) in [(5.2, true), (14.0, false)] {
            // (a house on falling ground; the ground before one on a bank over the road is cut down to it)
            let by_house = Brick { houses: vec![house(z)], ..alone.clone() };
            assert_eq!(made(&by_house, -3.9), want, "{kind}: a house below at {z}");
            assert!(!made(&by_house, 3.9), "{kind}: a house above at {z}");
            assert_eq!(made(&Brick { lines: vec![track(z)], ..alone.clone() }, 3.9), want, "{kind}: the railway at {z}");
            assert_eq!(made(&Brick { roads: vec![alone.roads[0].clone(), lane(z + 0.8)], ..Default::default() }, 3.9), want, "{kind}: a lane at {z}");
        }
    }
}

/// Through a short break in the ground it holds a wall goes on, past its end it steps down; a long
/// break parts it in two, and at a junction there is none.
#[test]
fn a_wall_goes_through_a_short_gap_and_stops_at_a_junction() {
    let m = middle(cell());
    let with = |map: &Brick, gap: f64| {
        let s = joined(map, &ground(cell(), beside(m, 6.0, 1.0, |x| (40.0..260.0).contains(&x) && (x - 150.0).abs() > 0.5 * gap), |_| 0.0, |_| None));
        holding(&s, m).iter().map(|w| w.1).collect::<Vec<_>>()
    };
    let alone = Brick { roads: vec![road(m, 300)], ..Default::default() };
    assert_eq!(with(&alone, 4.0).len(), 1);
    assert_eq!(with(&alone, 60.0).len(), 2);
    let side = through(9, &(0..=5).map(|i| [m[0] + 160.0, m[1] + 20.0 * i as f64]).collect::<Vec<_>>());
    let walls = with(&Brick { roads: vec![road(m, 300), side], ..Default::default() }, 0.0);
    assert!(!walls.is_empty() && walls.iter().all(|w| w[1] < 158.0 || w[0] > 162.0), "{walls:?}");
}

/// Where the ground falls away beside a road a wall holds the street up in a town; in the open
/// there is a guard rail.
#[test]
fn a_street_over_falling_ground_stands_on_a_wall_in_a_town() {
    let m = middle(cell());
    let g = ground(cell(), beside(m, -4.0, 1.0, |x| (80.0..200.0).contains(&x)), |_| 0.0, |_| None);
    let mut map = Brick { roads: vec![road(m, 300)], ..Default::default() };
    assert!(holding(&joined(&map, &g), m).is_empty());
    assert!(!joined(&map, &g).rails.is_empty());
    map.land = vec![Land { kind: land::TOWN, rings: vec![ring([m[0] - 50.0, m[1] - 100.0], [m[0] + 350.0, m[1] + 100.0])], ..Default::default() }];
    let s = joined(&map, &g);
    let w = holding(&s, m);
    assert_eq!(w.len(), 1, "{w:?}");
    let mid = w[0].0.pts.len() / 2;
    assert!(w[0].0.top[mid] > 20.5 && w[0].0.foot[mid] < 16.0, "{} to {}", w[0].0.foot[mid], w[0].0.top[mid]);
    assert!(s.rails.is_empty(), "no rail where a parapet stands");
}

/// A guard rail runs with the road on its right, on both sides of the road and where the map draws
/// it farther off, whichever way it was drawn: its posts, on its left, stand behind the beam.
#[test]
fn a_guard_rails_posts_stand_away_from_the_road() {
    let m = middle(cell());
    let right = |s: &Scene| {
        assert!(!s.rails.is_empty());
        s.rails.iter().all(|l| {
            l.pts.windows(2).all(|w| {
                let near = s.roads[0].samples.iter().map(|q| q.p).min_by(|a, b| (a[0] - w[0][0]).hypot(a[1] - w[0][2]).total_cmp(&(b[0] - w[0][0]).hypot(b[1] - w[0][2]))).unwrap();
                // (x to the east and z to the south: a quarter turn to the right is (-dz, dx))
                (near[0] - w[0][0]) * (w[0][2] - w[1][2]) + (near[1] - w[0][2]) * (w[1][0] - w[0][0]) > 0.0
            })
        })
    };
    let cliff = ground(cell(), beside(m, -4.0, 1.0, |x| (80.0..200.0).contains(&x)), |_| 0.0, |_| None);
    let level = ground(cell(), |_| Some(20.0), |_| 0.0, |_| None);
    for back in [false, true] {
        // (the fall lies on the road's right, and on its left when the road is drawn the other way)
        let mut r = road(m, 300);
        if back {
            r.pts.reverse();
        }
        assert!(right(&joined(&Brick { roads: vec![r], ..Default::default() }, &cliff)), "road drawn back {back}");
        for off in [-12.0, 12.0] {
            let mut pts = [[100.0, off], [140.0, off]].map(|p| [m[0] + p[0], m[1] + p[1]].map(|v| (v * 100.0).round() as i32)).to_vec();
            if back {
                pts.reverse();
            }
            let map = Brick { roads: vec![road(m, 300)], barriers: vec![Line { id: 9, kind: barrier::GUARD_RAIL, pts, ..Default::default() }], ..Default::default() };
            assert!(right(&joined(&map, &level)), "{off} m off, drawn back {back}");
        }
    }
}

/// Guard rails stand where cars go fast and the ground falls away: beside a provincial road
/// outside a town, not in it, and never beside a lane; there only what the map draws.
#[test]
fn guard_rails_belong_to_fast_roads_over_falling_ground() {
    let m = middle(cell());
    let rails = |kind: u8, town: bool, drawn: bool, g: &Ground| -> Vec<i64> {
        let mut r = road(m, 300);
        r.ways[0].kind = kind;
        let mut map = Brick { roads: vec![r], ..Default::default() };
        if town {
            map.land = vec![Land { kind: land::TOWN, rings: vec![ring([m[0] - 50.0, m[1] - 100.0], [m[0] + 350.0, m[1] + 100.0])], ..Default::default() }];
        }
        if drawn {
            map.barriers = vec![Line { id: 9, kind: barrier::GUARD_RAIL, pts: [[100.0, 5.0], [140.0, 5.0]].map(|p| [m[0] + p[0], m[1] + p[1]].map(|v| (v * 100.0).round() as i32)).to_vec(), ..Default::default() }];
        }
        let s = joined(&map, g);
        let beside = |l: &m7_scene::format::Line3| l.pts.iter().all(|p| s.roads[0].samples.iter().any(|q| (p[2] - q.p[1] - q.hw[1] - 0.4).abs() < 0.05 && (p[1] - q.y).abs() < 0.3));
        assert!(s.rails.iter().all(beside));
        s.rails.iter().map(|l| (l.pts[l.pts.len() - 1][0] - l.pts[0][0]).abs().round() as i64).collect()
    };
    // (the road is 6 m wide, its verge ends 4.1 m from its line)
    let falls = |over: f64| ground(cell(), beside(m, -4.0, over, |x| (80.0..200.0).contains(&x)), |_| 0.0, |_| None);
    let cliff = falls(1.0);
    let long = rails(way::TERTIARY, false, false, &cliff);
    assert!(long.len() == 1 && (125..=140).contains(&long[0]), "{long:?}");
    assert!(rails(way::TERTIARY, true, false, &cliff).is_empty());
    // (too gentle for a wall to hold the road up)
    assert_eq!(rails(way::MOTORWAY, true, false, &falls(5.5)).len(), 1);
    assert!(rails(way::UNCLASSIFIED, false, false, &cliff).is_empty());
    assert!(rails(way::SERVICE, false, false, &cliff).is_empty());
    // (but as wide as a road of two full lanes and its shoulders, by the map, it is one)
    let wide = |cm: i32| {
        let mut r = road(m, 300);
        r.ways[0].kind = way::UNCLASSIFIED;
        r.ways[0].tags = tags(&[(key::WIDTH, cm)]);
        let edge = 0.005 * cm as f64 + 1.1;
        joined(&Brick { roads: vec![r], ..Default::default() }, &ground(cell(), beside(m, -edge, 1.0, |x| (80.0..200.0).contains(&x)), |_| 0.0, |_| None)).rails.len()
    };
    assert_eq!((wide(840), wide(850)), (0, 1));
    // (a rail the map draws beside a road stands at that road's edge)
    let lane = rails(way::SERVICE, false, true, &cliff);
    assert!(lane.len() == 1 && (38..=46).contains(&lane[0]), "{lane:?}");
    // (what the map draws where a rail is due anyway is that rail)
    assert_eq!(rails(way::TERTIARY, false, true, &cliff).len(), 1);
    // (a bank of 1 in 2, level ground, and a drain's mouth need none)
    assert!(rails(way::TERTIARY, false, false, &falls(8.0)).is_empty());
    assert!(rails(way::TERTIARY, false, false, &ground(cell(), |_| Some(20.0), |_| 0.0, |_| None)).is_empty());
    assert!(rails(way::TERTIARY, false, false, &ground(cell(), beside(m, -4.0, 1.0, |x| (80.0..84.0).contains(&x)), |_| 0.0, |_| None)).is_empty());
    // (a short bank has a rail as long as it takes to stop a car; two near ones share one)
    let two = ground(cell(), beside(m, -4.0, 1.0, |x| (80.0..100.0).contains(&x) || (130.0..150.0).contains(&x)), |_| 0.0, |_| None);
    assert_eq!(rails(way::TERTIARY, false, false, &two).len(), 1);
    let one = rails(way::TERTIARY, false, false, &ground(cell(), beside(m, -4.0, 1.0, |x| (100.0..112.0).contains(&x)), |_| 0.0, |_| None));
    assert!(one.len() == 1 && (44..=48).contains(&one[0]), "{one:?}");
}

/// A wall stands only where a bank of 1 in 1 would not do, beside a lane as beside a main road, in a
/// town and out of it: the ground rises well over one.
#[test]
fn a_lane_has_a_wall_only_where_a_bank_would_not_do() {
    let m = middle(cell());
    let held = |kind: u8, town: bool, high: f64, over: f64| {
        let mut r = road(m, 300);
        r.ways[0].kind = kind;
        let mut map = Brick { roads: vec![r], ..Default::default() };
        if town {
            map.land = vec![Land { kind: land::TOWN, rings: vec![ring([m[0] - 50.0, m[1] - 100.0], [m[0] + 350.0, m[1] + 100.0])], ..Default::default() }];
        }
        let s = joined(&map, &ground(cell(), beside(m, high, over, |x| (80.0..200.0).contains(&x)), |_| 0.0, |_| None));
        !holding(&s, m).is_empty()
    };
    // (a bank of 1 in 1, and an upright face)
    for (high, over, wall) in [(6.0, 6.0, false), (6.0, 1.0, true), (-6.0, 6.0, false), (-6.0, 1.0, true)] {
        assert_eq!(held(way::RESIDENTIAL, true, high, over), wall, "in a town, {high} m over {over} m");
        assert_eq!(held(way::PRIMARY, true, high, over), wall, "a main road in a town, {high} m over {over} m");
    }
    for kind in [way::UNCLASSIFIED, way::PRIMARY] {
        assert!(!held(kind, false, 6.0, 6.0) && held(kind, false, 6.0, 1.0), "{kind}");
    }
}

/// Two carriageways that part before a bridge: neither one's parapet stands in the other, and each
/// has its own where they are apart.
#[test]
fn a_bridges_parapet_stops_where_another_carriageway_runs() {
    let m = middle(cell());
    let gully = |p: P2| Some(if (40.0..160.0).contains(&(p[0] - m[0])) { 10.0 } else { 20.0 });
    let bridge = |id: u32, z: f64| {
        let mut r = through(id, &(0..=10).map(|i| [m[0] + 20.0 * i as f64, m[1] + if i < 5 { 2.0 * z } else { z * (2.0 + 0.8 * (i - 5) as f64) }]).collect::<Vec<_>>());
        r.ways[0].tags = tags(&[(key::WIDTH, 600), (key::ONEWAY, 1), (key::OVER, over::BRIDGE)]);
        r
    };
    let s = joined(&Brick { roads: vec![bridge(7, -1.0), bridge(9, 1.0)], ..Default::default() }, &ground(cell(), gully, |_| 0.0, |_| None));
    let of: Vec<&Wall> = s.walls.iter().filter(|w| w.kind == wall::PARAPET).collect();
    assert!(standing(&s).is_empty(), "{:?}", standing(&s)[0]);
    // (across the deck: both outer ones all along, both inner ones at the far end alone)
    let across = |x: f64| of.iter().filter(|w| w.pts.windows(2).any(|p| (p[0][0] - m[0] - x) * (p[1][0] - m[0] - x) <= 0.0)).count();
    assert_eq!((across(70.0), across(199.0)), (2, 4));
}

/// A wall of the map stands where it holds up a road, or the ground over one, on its own line and with
/// none beside it; elsewhere it is not drawn. On the coarse model's ground none is added, and the map's
/// retaining walls stand by their name.
#[test]
fn a_mapped_wall_stands_where_it_holds_a_road() {
    let m = middle(cell());
    // (a step 7 m from the road's line, whose edge is at 4.1, from 40 m on; the wall along it from 0)
    let step = |z: f64, high: f64| move |p: P2| Some(20.0 + if (40.0..260.0).contains(&(p[0] - m[0])) { high * ((p[1] - m[1] - z + 1.0) / 2.0).clamp(0.0, 1.0) } else { 0.0 });
    let made = |kind: u8, z: f64, g: &Ground| {
        let w = Line { id: 3, kind, pts: [0.0, 300.0].map(|x| [m[0] + x, m[1] + z].map(|v| (v * 100.0).round() as i32)).to_vec(), ..Default::default() };
        joined(&Brick { roads: vec![road(m, 300)], barriers: vec![w], ..Default::default() }, g)
    };
    let near = |x: f64, w: &[Wall]| w.iter().filter_map(|w| w.pts.windows(2).find(|p| (p[0][0] - m[0] - x) * (p[1][0] - m[0] - x) <= 0.0)).map(|p| ((p[0][1] - m[1]) * 10.0).round() / 10.0).collect::<Vec<_>>();
    for kind in [barrier::WALL, barrier::RETAINING, barrier::TOWN_WALL] {
        for high in [8.0, -8.0] {
            let s = made(kind, 7.0, &ground(cell(), step(7.0, high), |_| 0.0, |_| None));
            let w = &s.walls;
            assert_eq!((near(150.0, w), near(20.0, w)), (vec![7.0], vec![]), "{kind}, {high} m");
            // (level before one that holds a hill, though the hill begins under the road, the wall down to
            // the road, and the hill as high as it is behind it)
            if high > 0.0 {
                let hill = |p: P2| Some(20.0 + if (40.0..260.0).contains(&(p[0] - m[0])) { (0.4 * (p[1] - m[1] - 1.0)).clamp(0.0, 2.0) + (step(7.0, 6.0)(p).unwrap() - 20.0) } else { 0.0 });
                let s = made(kind, 7.0, &ground(cell(), hill, |_| 0.0, |_| None));
                let foot = s.walls.iter().flat_map(|w| w.foot.iter()).fold(f64::NEG_INFINITY, |a, b| a.max(*b));
                assert!(foot < s.roads[0].samples[150].y, "{foot}");
                let t = SceneTerrain::new(&s);
                let at = |z: f64| t.ground_at(m[0] + 150.0, m[1] + z) - s.roads[0].samples[150].y;
                assert!((44..68).all(|z| at(0.1 * z as f64).abs() < 0.2) && at(12.0) > 7.5, "{} {} {}", at(5.0), at(6.7), at(12.0));
            }
        }
        // (in a field, and beside a road on level ground)
        assert!(made(kind, 30.0, &ground(cell(), step(30.0, 8.0), |_| 0.0, |_| None)).walls.is_empty(), "{kind}");
        assert!(made(kind, 7.0, &ground(cell(), |_| Some(20.0), |_| 0.0, |_| None)).walls.is_empty(), "{kind}");
    }
    // The same ground, known from the coarse model alone.
    let coarse = ground_with(cell(), |_| None, |_| 0.0, |_| None, |p| step(7.0, 8.0)(p).unwrap());
    assert!(made(barrier::WALL, 7.0, &coarse).walls.is_empty());
    assert_eq!(near(150.0, &made(barrier::RETAINING, 7.0, &coarse).walls), [7.0]);
}

/// Of the wall along the road of 300 m at `z` from its line that the map draws from `a` to `b`: the scene,
/// and how high the ground stands over the road at a place.
fn walled(kind: u8, z: f64, [a, b]: [f64; 2], g: &Ground, map: Brick) -> (Scene, impl Fn(f64, f64) -> f64) {
    let m = middle(cell());
    let w = Line { id: 3, kind, pts: [a, b].map(|x| [m[0] + x, m[1] + z].map(|v| (v * 100.0).round() as i32)).to_vec(), ..Default::default() };
    let s = joined(&Brick { roads: vec![road(m, 300)], barriers: vec![w], ..map }, g);
    let (t, y) = (SceneTerrain::new(&s), s.roads[0].samples[150].y);
    (s, move |x: f64, z: f64| t.ground_at(m[0] + x, m[1] + z) - y)
}

/// Where only the coarse model has heights a retaining wall fits its road: one the map draws a little
/// inside the edge stands at the edge, whole, the ground before it is level with the road and what is
/// behind goes from its top to the hill.
#[test]
fn a_retaining_wall_without_the_lidar_fits_its_road() {
    let m = middle(cell());
    // (the road's edge is at 4.1; the hill is 14 m over the road 15 m past it: one slope, as posts 30 m
    // apart can show it. Of a cliff that begins at the road's edge they show less, and the wall is as much
    // lower: 0.9 m over the road, where 14 m stood flat under the road and rose within 15 m of it)
    let hill = |sign: f64| move |p: P2| 40.0 + sign * (p[1] - m[1]) / 19.1 * 14.0;
    // (one below the road is as good 3 m outside the edge: it comes to it, with no trench between)
    for (sign, z) in [(1.0, 3.6), (-1.0, 3.6), (-1.0, 7.1)] {
        let g = ground_with(cell(), |_| None, |_| 0.0, |_| None, hill(sign));
        let (s, at) = walled(barrier::RETAINING, z, [50.0, 250.0], &g, Brick::default());
        assert_eq!(s.walls.len(), 1, "{sign}");
        let w = &s.walls[0];
        assert!(w.pts.iter().all(|p| (4.1..4.9).contains(&(p[1] - m[1]))), "{:?}", w.pts[0]);
        assert!(w.pts[w.pts.len() - 1][0] - w.pts[0][0] > 195.0);
        let y = s.roads[0].samples[150].y;
        let (foot, top) = (w.foot[50] - y, w.top[50] - y);
        match sign > 0.0 {
            true => assert!(foot < 0.0 && (3.0..6.0).contains(&top) && at(150.0, 4.3).abs() < 0.3 && (top..14.0).contains(&at(150.0, 10.0)), "{foot} {top} {} {}", at(150.0, 4.3), at(150.0, 10.0)),
            false => assert!((-6.0..-3.0).contains(&foot) && top.abs() < 0.3 && at(150.0, 4.2) > -0.3, "{foot} {top}"),
        }
    }
}

/// No earth stands out past a wall that holds a street up, whichever way the street runs over the nodes.
#[test]
fn nothing_stands_out_past_a_wall_below_a_street() {
    let m = middle(cell());
    for (ux, uz) in [(1.0, 0.0), (0.8, 0.6), (0.6, 0.8), (0.7071, -0.7071)] {
        let place = move |along: f64, right: f64| [m[0] + along * ux - right * uz, m[1] + along * uz + right * ux];
        let right = move |p: P2| (p[1] - m[1]) * ux - (p[0] - m[0]) * uz;
        let g = ground_with(cell(), |_| None, |_| 0.0, |_| None, move |p| 40.0 - right(p) / 19.1 * 14.0);
        let mut r = through(7, &(0..=15).map(|i| place(20.0 * i as f64, 0.0)).collect::<Vec<_>>());
        r.ways[0].kind = way::RESIDENTIAL;
        let w = Line { id: 3, kind: barrier::RETAINING, pts: [50.0, 250.0].map(|a| place(a, 3.6).map(|v| (v * 100.0).round() as i32)).to_vec(), ..Default::default() };
        let s = joined(&Brick { roads: vec![r], barriers: vec![w], ..Default::default() }, &g);
        assert_eq!(s.walls.len(), 1);
        let t = SceneTerrain::new(&s);
        let w = &s.walls[0];
        let out = w.pts.iter().map(|p| right(*p)).fold(f64::MIN, f64::max);
        for a in 80..220 {
            let c = place(a as f64, 0.0);
            let far = |p: P2| (p[0] - c[0]).hypot(p[1] - c[1]);
            let q = s.roads[0].samples.iter().min_by(|a, b| far(a.p).total_cmp(&far(b.p))).unwrap();
            // (nor is there a gap to fall into between the road's edge and its face)
            assert!(out - 0.5 * w.thick - q.hw[1] - q.verge.max(q.kerb[1]) < 0.05, "way {ux} {uz} at {a}: the wall's middle {out} m out, the edge {:?}", q.hw);
            for past in [0.8, 1.5, 2.5] {
                let p = place(a as f64, out + past);
                let y = t.ground_at(p[0], p[1]) - q.y;
                assert!(y < -2.5, "way {ux} {uz} at {a}, {past} m past the wall: {y}");
            }
        }
    }
}

/// The ground laid below a wall that holds a street up runs out past the wall's ends as a bank does: it does
/// not stop with an upright face in the hillside.
#[test]
fn the_ground_below_a_wall_runs_out_past_its_ends() {
    let m = middle(cell());
    // (a hill the road's own bank meets, and a wall the map says is 5 m high)
    let g = ground_with(cell(), |_| None, |_| 0.0, |_| None, |p| 40.0 - 0.5 * (p[1] - m[1]));
    let mut r = road(m, 300);
    r.ways[0].kind = way::RESIDENTIAL;
    let w = Line { id: 3, kind: barrier::RETAINING, pts: [100.0, 200.0].map(|x| [m[0] + x, m[1] + 3.6].map(|v| (v * 100.0).round() as i32)).to_vec(), tags: tags(&[(key::HEIGHT, 500)]), ..Default::default() };
    let s = joined(&Brick { roads: vec![r], barriers: vec![w], ..Default::default() }, &g);
    assert_eq!(s.walls.len(), 1);
    let t = SceneTerrain::new(&s);
    let at = |x: f64, z: f64| t.ground_at(m[0] + x, m[1] + z);
    // (nearer the road its own bank begins where the wall ends)
    for z in [11.0, 12.0, 13.0, 14.0] {
        let step = (60..240).map(|x| (at(x as f64 + 1.0, z) - at(x as f64, z)).abs()).fold(0.0, f64::max);
        assert!(step < 0.75, "a step of {step} m in one, {z} m out: {:?}", (194..212).step_by(2).map(|x| (at(x as f64, z) * 10.0).round() / 10.0).collect::<Vec<_>>());
    }
}

/// Where the map's line has a kink its wall goes on along the road, as high as beside it.
#[test]
fn a_kink_in_the_maps_wall_leaves_no_slit() {
    let m = middle(cell());
    let g = ground_with(cell(), |_| None, |_| 0.0, |_| None, |p| 40.0 - (p[1] - m[1]) / 19.1 * 14.0);
    let pts = [[50.0, 4.4], [150.0, 4.4], [150.3, 6.4], [250.0, 6.4]].map(|p| [m[0] + p[0], m[1] + p[1]].map(|v| (v * 100.0).round() as i32)).to_vec();
    let w = Line { id: 3, kind: barrier::RETAINING, pts, ..Default::default() };
    let s = joined(&Brick { roads: vec![road(m, 300)], barriers: vec![w], ..Default::default() }, &g);
    assert_eq!(s.walls.len(), 1);
    let w = &s.walls[0];
    for i in 0..w.pts.len() {
        assert!((4.1..4.6).contains(&(w.pts[i][1] - m[1])) && w.top[i] - w.foot[i] > 3.0, "at {:.1}: {:.2} m out, {:.2} m high", w.pts[i][0] - m[0], w.pts[i][1] - m[1], w.top[i] - w.foot[i]);
    }
}

/// Where the hill beside a road goes from above it to below, the map's line 3 m out: each place of the wall
/// stands where what it holds asks for, at the road's edge as soon as it holds the road up.
#[test]
fn a_wall_that_goes_from_above_a_road_to_below_it_changes_place_where_it_changes_side() {
    let m = middle(cell());
    let g = ground_with(cell(), |_| None, |_| 0.0, |_| None, |p| 40.0 + (150.0 - (p[0] - m[0])) / 100.0 * (p[1] - m[1]) / 19.1 * 14.0);
    let (s, _) = walled(barrier::RETAINING, 7.1, [20.0, 280.0], &g, Brick::default());
    let mut sides = [0, 0];
    for w in &s.walls {
        for (i, p) in w.pts.iter().enumerate() {
            let q = s.roads[0].samples.iter().min_by(|a, b| (a.p[0] - p[0]).abs().total_cmp(&(b.p[0] - p[0]).abs())).unwrap();
            let (below, out) = (w.top[i] < q.y + 0.5, p[1] - m[1]);
            sides[usize::from(below)] += 1;
            assert!(if below { out < 4.4 } else { out > 6.9 }, "at {}: {out} m out, below {below}", p[0] - m[0]);
        }
    }
    assert!(sides.iter().all(|n| *n > 40), "{sides:?}");
}

/// A railway behind a wall of the map keeps its height, however near the wall is.
#[test]
fn a_wall_leaves_the_railway_behind_it_where_it_is() {
    let m = middle(cell());
    let g = ground(cell(), |p| Some(20.0 + 5.0 * ((p[1] - m[1] - 6.0) / 2.0).clamp(0.0, 1.0)), |_| 0.0, |_| None);
    let track = |z: f64| Line { id: 8, kind: line::RAILWAY, pts: [0.0, 300.0].map(|x| [m[0] + x, m[1] + z].map(|v| (v * 100.0).round() as i32)).to_vec(), ..Default::default() };
    let height = |walls: bool| {
        let (s, _) = walled(barrier::RETAINING, if walls { 7.0 } else { 60.0 }, [0.0, 300.0], &g, Brick { lines: vec![track(9.6)], ..Default::default() });
        s.railway.iter().flat_map(|l| l.pts.iter()).filter(|p| (p[0] - m[0] - 150.0).abs() < 20.0).map(|p| p[1]).fold(f64::INFINITY, f64::min)
    };
    assert!((height(true) - height(false)).abs() < 0.05, "{} {}", height(true), height(false));
}

/// A short wall of the map stands whole, and none of the game's own in its place.
#[test]
fn a_short_wall_of_the_map_stands() {
    let m = middle(cell());
    let g = ground(cell(), |p| Some(20.0 + 5.0 * ((p[1] - m[1] - 5.0) / 2.0).clamp(0.0, 1.0)), |_| 0.0, |_| None);
    let (s, _) = walled(barrier::RETAINING, 6.0, [147.0, 153.0], &g, Brick::default());
    let over = |w: &Wall| w.pts.windows(2).any(|p| (p[0][0] - m[0] - 150.0) * (p[1][0] - m[0] - 150.0) <= 0.0);
    let at: Vec<f64> = s.walls.iter().filter(|w| over(w)).map(|w| w.pts[0][1] - m[1]).collect();
    assert!(at.len() == 1 && (at[0] - 6.0).abs() < 0.01, "{at:?}");
}

/// How many walls cross the line at `x` between two distances from the road's line.
fn walls_at(s: &Scene, x: f64, z: [f64; 2]) -> usize {
    let m = middle(cell());
    let over = |p: &[P2]| (p[0][0] - m[0] - x) * (p[1][0] - m[0] - x) <= 0.0 && (z[0]..=z[1]).contains(&(p[0][1] - m[1]));
    s.walls.iter().filter(|w| w.pts.windows(2).any(over)).count()
}

/// Between the two legs of a hairpin, 12 m apart and the one 5 m over the other, the map's wall is the wall
/// of both: it holds the ground over the lower leg, and none is added at either edge.
#[test]
fn a_wall_between_a_hairpins_legs_is_the_wall_of_both() {
    let m = middle(cell());
    let g = ground(cell(), |p| Some(20.0 + 5.0 * ((p[1] - m[1] - 5.5) / 2.0).clamp(0.0, 1.0)), |_| 0.0, |_| None);
    let leg = |z: f64| (0..=15).map(move |i| [m[0] + 20.0 * i as f64, m[1] + z]).collect::<Vec<P2>>();
    let bend = [[m[0] + 312.0, m[1] + 6.0]];
    let pts = [leg(0.0), bend.to_vec(), leg(12.0).into_iter().rev().collect()].concat();
    let w = Line { id: 3, kind: barrier::RETAINING, pts: [20.0, 220.0].map(|x| [m[0] + x, m[1] + 6.5].map(|v| (v * 100.0).round() as i32)).to_vec(), ..Default::default() };
    let s = joined(&Brick { roads: vec![through(7, &pts)], barriers: vec![w], ..Default::default() }, &g);
    for x in [60.0, 120.0, 180.0] {
        assert_eq!(walls_at(&s, x, [0.0, 12.0]), 1, "at {x}");
    }
}

/// A wall behind a second road is that road's: the ground under it is not cut to the road below.
#[test]
fn a_wall_is_not_beside_a_road_past_another_one() {
    let m = middle(cell());
    // (the lane between them lies 1.5 m over the road, the hill 5 m over the lane)
    let g = ground(cell(), |p| { let z = p[1] - m[1]; Some(20.0 + 1.5 * ((z - 4.0) / 1.0).clamp(0.0, 1.0) + 5.0 * ((z - 9.0) / 2.0).clamp(0.0, 1.0)) }, |_| 0.0, |_| None);
    let mut lane = through(9, &(0..=15).map(|i| [m[0] + 20.0 * i as f64, m[1] + 7.0]).collect::<Vec<_>>());
    lane.ways[0].kind = way::SERVICE;
    let height = |walls: bool| {
        let w = Line { id: 3, kind: barrier::RETAINING, pts: [0.0, 300.0].map(|x| [m[0] + x, m[1] + if walls { 9.9 } else { 60.0 }].map(|v| (v * 100.0).round() as i32)).to_vec(), ..Default::default() };
        let s = joined(&Brick { roads: vec![road(m, 300), lane.clone()], barriers: vec![w], ..Default::default() }, &g);
        SceneTerrain::new(&s).ground_at(m[0] + 150.0, m[1] + 7.0)
    };
    assert!((height(true) - height(false)).abs() < 0.1, "{} {}", height(true), height(false));
}

/// The walls of the map: 0.35 m thick, the game's own are thicker.
fn of_the_map(s: &Scene) -> Vec<&Wall> {
    s.walls.iter().filter(|w| w.thick == 0.35).collect()
}

/// Behind a wall of the map that holds the ground over a road, the ground lies as it was measured, right up to
/// the wall, however high it is and however the road runs over the nodes, on a line of nodes too; and nothing
/// stands out before it.
#[test]
fn the_ground_behind_a_wall_is_the_measured_ground() {
    let m = middle(cell());
    for (ux, uz) in [(1.0, 0.0), (0.0, 1.0), (0.8, 0.6), (0.6, 0.8), (0.7071, -0.7071)] {
        for (high, at) in [(3.0, 6.0), (10.0, 6.0), (10.0, 7.3), (6.0, 8.0)] {
            let place = move |along: f64, right: f64| [m[0] + along * ux - right * uz, m[1] + along * uz + right * ux];
            let right = move |p: P2| (p[1] - m[1]) * ux - (p[0] - m[0]) * uz;
            let hill = move |p: P2| 20.0 + if right(p) > at { high } else { 0.0 };
            let g = ground(cell(), |p| Some(hill(p)), |_| 0.0, |_| None);
            let r = through(7, &(0..=15).map(|i| place(20.0 * i as f64, 0.0)).collect::<Vec<_>>());
            let w = Line { id: 3, kind: barrier::RETAINING, pts: [50.0, 250.0].map(|a| place(a, at).map(|v| (v * 100.0).round() as i32)).to_vec(), ..Default::default() };
            let s = joined(&Brick { roads: vec![r], barriers: vec![w], ..Default::default() }, &g);
            // (past its ends the game adds its own)
            let wall = of_the_map(&s);
            assert_eq!(wall.len(), 1);
            let t = SceneTerrain::new(&s);
            let y = |a: f64, off: f64| {
                let p = place(a, at + off);
                t.level_height_model(p[0], p[1], 20.0 + high + 1.0) - 20.0
            };
            for a in 70..230 {
                // (a node 2 m apart from the next makes a slope of the face up to a cell's diagonal, 2.83 m,
                // behind it: the wall's top is read there, and the earth goes straight from it to the ground)
                let top = wall[0].top.iter().fold(f64::MAX, |t, y| t.min(*y)) - 20.0;
                assert!(top > 0.8 * high, "way {ux} {uz}, {high} m at {at}: the wall's top {top}");
                for off in [0.5, 1.0, 1.5, 2.0, 2.5] {
                    let h = y(a as f64, off);
                    assert!((top.min(high) - 0.15..high + 0.15).contains(&h), "way {ux} {uz}, {high} m at {at}, along {a}, {off} m behind: {h}, the top {top}");
                }
                // (the earth's far edge lies 5 cm under the ground)
                for off in [3.0, 3.5, 4.0, 5.0, 6.0, 8.0] {
                    let h = y(a as f64, off);
                    assert!((h - high).abs() < 0.15, "way {ux} {uz}, {high} m at {at}, along {a}, {off} m behind: {h}");
                }
                for off in [0.3, 0.8, 1.5] {
                    let h = y(a as f64, -off);
                    assert!(h.abs() < 0.3, "way {ux} {uz}, {high} m at {at}, along {a}, {off} m before: {h}");
                }
            }
        }
    }
}

/// Of two walls of the map one behind the other the ground between is the terrace that was measured, not the
/// road's level, and the ground behind the second is the hill.
#[test]
fn the_ground_between_two_walls_is_the_terrace() {
    let m = middle(cell());
    for (ux, uz) in [(1.0, 0.0), (0.8, 0.6)] {
        for (first, second) in [(5.0, 9.4), (4.8, 7.6)] {
            let place = move |along: f64, right: f64| [m[0] + along * ux - right * uz, m[1] + along * uz + right * ux];
            let right = move |p: P2| (p[1] - m[1]) * ux - (p[0] - m[0]) * uz;
            let g = ground(cell(), |p| Some(20.0 + if right(p) > second { 7.0 } else if right(p) > first { 3.0 } else { 0.0 }), |_| 0.0, |_| None);
            let r = through(7, &(0..=15).map(|i| place(20.0 * i as f64, 0.0)).collect::<Vec<_>>());
            let w = |id: u64, at: f64| Line { id, kind: barrier::RETAINING, pts: [50.0, 250.0].map(|a| place(a, at).map(|v| (v * 100.0).round() as i32)).to_vec(), ..Default::default() };
            let s = joined(&Brick { roads: vec![r], barriers: vec![w(3, first), w(4, second)], ..Default::default() }, &g);
            assert_eq!(of_the_map(&s).len(), 2);
            let t = SceneTerrain::new(&s);
            let y = |a: f64, z: f64| {
                let p = place(a, z);
                t.level_height_model(p[0], p[1], 30.0) - 20.0
            };
            for a in 70..230 {
                let a = a as f64;
                for z in [first + 0.5, 0.5 * (first + second), second - 0.5] {
                    // (between walls 2.8 m apart that run askew the nodes make up to 0.72 m of the second one's slope)
                    assert!((y(a, z) - 3.0).abs() < 0.8, "way {ux} {uz}, walls at {first} and {second}, along {a}, {z} m out: {}", y(a, z));
                }
                for z in [second + 3.0, second + 4.0, second + 6.0] {
                    assert!((y(a, z) - 7.0).abs() < 0.15, "way {ux} {uz}, walls at {first} and {second}, along {a}, {z} m out: {}", y(a, z));
                }
                assert!(y(a, first - 0.5).abs() < 0.3, "way {ux} {uz}, along {a}: {} before the first", y(a, first - 0.5));
            }
        }
    }
}

/// Where a wall of the map ends the ground behind it is the measured ground still, past its end too, and the
/// terrace it holds reaches the end though the wall behind it goes on.
#[test]
fn the_ground_at_a_walls_end_is_the_measured_ground() {
    let m = middle(cell());
    for (ux, uz) in [(1.0, 0.0), (0.8, 0.6)] {
        // (ends all over a cell: along the road, and out from it)
        for step in 0..8 {
            let (first, second, end) = (5.0 + 0.15 * step as f64, 9.4 + 0.15 * step as f64, 150.0 + 0.37 * step as f64);
            let place = move |along: f64, right: f64| [m[0] + along * ux - right * uz, m[1] + along * uz + right * ux];
            let right = move |p: P2| (p[1] - m[1]) * ux - (p[0] - m[0]) * uz;
            let r = through(7, &(0..=15).map(|i| place(20.0 * i as f64, 0.0)).collect::<Vec<_>>());
            let w = |id: u64, at: f64, to: f64| Line { id, kind: barrier::RETAINING, pts: [50.0, to].map(|a| place(a, at).map(|v| (v * 100.0).round() as i32)).to_vec(), ..Default::default() };
            let feet = |walls: Vec<Line>, h: &dyn Fn(P2) -> f64| {
                let g = ground(cell(), |p| Some(20.0 + h(p)), |_| 0.0, |_| None);
                let t = SceneTerrain::new(&joined(&Brick { roads: vec![r.clone()], barriers: walls, ..Default::default() }, &g));
                move |a: f64, z: f64| {
                    let p = place(a, z);
                    t.level_height_model(p[0], p[1], 30.0) - 20.0
                }
            };
            let y = feet(vec![w(3, first, end)], &|p| if right(p) > first { 6.0 } else { 0.0 });
            for a in (0..24).map(|a| end - 6.0 + 0.5 * a as f64) {
                for z in [3.0, 3.5, 4.0, 5.0].map(|z| first + z) {
                    assert!((y(a, z) - 6.0).abs() < 0.15, "way {ux} {uz}, step {step}, {:.1} m past the end, {z} m out: {}", a - end, y(a, z));
                }
            }
            // (past the end, right up to the wall's line: wherever the four nodes round a place all lie on the hill)
            for (a, z) in (1..14).flat_map(|a| (1..12).map(move |z| (end + 0.25 * a as f64, first + 0.25 * z as f64))) {
                let p = place(a, z).map(|v| 2.0 * (v / 2.0).floor());
                if [[0.0, 0.0], [2.0, 0.0], [0.0, 2.0], [2.0, 2.0]].iter().all(|d| right([p[0] + d[0], p[1] + d[1]]) > first) {
                    assert!((y(a, z) - 6.0).abs() < 0.15, "way {ux} {uz}, step {step}, {:.2} m past the end, {:.2} m behind its line: {}", a - end, z - first, y(a, z));
                }
            }
            let y = feet(vec![w(3, first, end), w(4, second, 250.0)], &|p| if right(p) > second { 7.0 } else if right(p) > first { 3.0 } else { 0.0 });
            for a in (0..13).map(|a| end - 6.0 + 0.5 * a as f64) {
                let z = 0.5 * (first + second);
                assert!((y(a, z) - 3.0).abs() < 0.8, "way {ux} {uz}, step {step}, {:.1} m past the end, on the terrace: {}", a - end, y(a, z));
            }
        }
    }
}

/// A wall that bends back beside its own beginning, or closes, holds the ground everywhere but at its ends.
#[test]
fn the_ground_within_a_wall_that_bends_back_is_the_measured_ground() {
    // (off the lines of the ground's nodes by so much, each way)
    for off in [0.0, 0.7, 1.3] {
        let m = middle(cell()).map(|v| v + off);
        // A place `u` along a ring road of 40 m radius, `out` from the road's middle towards the hill inside it.
        const R: f64 = 40.0;
        const HIGH: f64 = 6.0;
        let round = |u: f64, out: f64| [m[0] + (R - out) * (u / R).cos(), m[1] + (R - out) * (u / R).sin()];
        let way = 2.0 * std::f64::consts::PI * R;
        let r = through(7, &(0..=60).map(|i| round(way * i as f64 / 60.0, 0.0)).collect::<Vec<_>>());
        // (one that closes, and two that are open, whose ends look past each other)
        for open in [0.0, 1.0, 25.0] {
            let hill = |p: P2| 20.0 + if (p[0] - m[0]).hypot(p[1] - m[1]) < R - 6.0 { HIGH } else { 0.0 };
            let g = ground(cell(), |p| Some(hill(p)), |_| 0.0, |_| None);
            let pts: Vec<[i32; 2]> = (0..=60).map(|i| round(open + (way - open) * i as f64 / 60.0, 6.0).map(|v| (v * 100.0).round() as i32)).collect();
            let w = Line { id: 3, kind: barrier::RETAINING, pts, ..Default::default() };
            let t = SceneTerrain::new(&joined(&Brick { roads: vec![r.clone()], barriers: vec![w], ..Default::default() }, &g));
            // (all round the closed one; from 5 m past an open one's one end to 5 m before the other)
            let clear = if open > 0.0 { 5.0 } else { 0.0 };
            for u in (0..).map(|k| open + clear + 0.5 * k as f64).take_while(|u| *u < way - clear) {
                let y = |out: f64| {
                    let p = round(u, 6.0 + out);
                    t.level_height_model(p[0], p[1], 20.0 + HIGH + 1.0) - 20.0
                };
                for out in [0.4, 0.8, 1.5] {
                    assert!(y(-out).abs() < 0.3, "{off} m off the nodes, open {open} m, {u} m along, {out} m before the wall: {}", y(-out));
                }
                for out in [3.0, 4.0, 6.0] {
                    assert!((y(out) - HIGH).abs() < 0.3, "{off} m off the nodes, open {open} m, {u} m along, {out} m behind the wall: {}", y(out));
                }
            }
        }
    }
}

/// A tree behind a wall stands on the ground there.
#[test]
fn a_tree_behind_a_wall_stands_on_the_earth() {
    let m = middle(cell());
    let mut g = ground(cell(), |p| Some(if p[1] - m[1] > 6.0 { 26.0 } else { 20.0 }), |_| 0.0, |_| None);
    // (a row of them 4 m behind it, each up to 0.6 m off its node)
    g.tops = (35..115).step_by(5).map(|i| Top { k: (m[1] / NODE) as i64 + 5, i: (m[0] / NODE) as i64 + i, dm: 60, low: false }).collect();
    let w = Line { id: 3, kind: barrier::RETAINING, pts: [50.0, 250.0].map(|x| [m[0] + x, m[1] + 6.0].map(|v| (v * 100.0).round() as i32)).to_vec(), ..Default::default() };
    let mut s = joined(&Brick { roads: vec![road(m, 300)], barriers: vec![w], ..Default::default() }, &g);
    join::set_down(&mut s);
    assert_eq!(s.trees.len(), 16);
    for t in &s.trees {
        assert!((t.p[1] - 26.0).abs() < 0.15, "{:?}", t.p);
    }
}

/// Beside a junction the ground before a wall is level with the road as it is elsewhere.
#[test]
fn the_ground_before_a_wall_is_cut_beside_a_junction_too() {
    let m = middle(cell());
    let g = ground(cell(), |p| Some(20.0 + 5.0 * ((p[1] - m[1] - 5.0) / 2.0).clamp(0.0, 1.0)), |_| 0.0, |_| None);
    // (the side road leaves to the other side)
    let side = through(9, &[[m[0] + 150.0, m[1]], [m[0] + 150.0, m[1] - 40.0], [m[0] + 150.0, m[1] - 90.0]]);
    let w = Line { id: 3, kind: barrier::RETAINING, pts: [0.0, 300.0].map(|x| [m[0] + x, m[1] + 8.0].map(|v| (v * 100.0).round() as i32)).to_vec(), ..Default::default() };
    let s = joined(&Brick { roads: vec![road(m, 300), side], barriers: vec![w], ..Default::default() }, &g);
    let t = SceneTerrain::new(&s);
    let at = |x: f64, z: f64| t.ground_at(m[0] + x, m[1] + z) - s.roads[0].samples[x as usize].y;
    for x in [140.0, 150.0, 160.0, 230.0] {
        assert!(at(x, 6.5).abs() < 0.3, "{} at {x}", at(x, 6.5));
    }
}

/// A wall of the map along a road that goes into a tunnel or over a bridge stands beside the road before it
/// and past it, not over the one nor under the other, and the ground there is as it was.
#[test]
fn a_mapped_wall_ends_at_a_tunnels_mouth_and_at_a_bridges_end() {
    let m = middle(cell());
    for (kind, between, side) in [(over::TUNNEL, 40.0, 5.0), (over::BRIDGE, 8.0, -5.0)] {
        let g = ground(cell(), |p| {
            let (x, z) = (p[0] - m[0], p[1] - m[1]);
            Some(if (108.0..292.0).contains(&x) { between } else { 20.0 + side * ((z - 5.0) / 2.0).clamp(0.0, 1.0) })
        }, |_| 0.0, |_| None);
        let part = |id: u32, a: i32, b: i32, t: &[(u8, i32)]| {
            let mut r = through(id, &(a..=b).map(|i| [m[0] + 20.0 * i as f64, m[1]]).collect::<Vec<_>>());
            r.ways[0].tags = tags(&[&[(key::WIDTH, 600)], t].concat());
            r
        };
        let roads = vec![part(7, 0, 5, &[]), part(8, 5, 15, &[(key::OVER, kind)]), part(9, 15, 20, &[])];
        let w = Line { id: 3, kind: barrier::RETAINING, pts: [0.0, 400.0].map(|x| [m[0] + x, m[1] + 7.0].map(|v| (v * 100.0).round() as i32)).to_vec(), ..Default::default() };
        let s = joined(&Brick { roads, barriers: vec![w], ..Default::default() }, &g);
        for (x, n) in [(50.0, 1), (150.0, 0), (200.0, 0), (250.0, 0), (350.0, 1)] {
            assert_eq!(walls_at(&s, x, [6.9, 7.1]), n, "kind {kind} at {x}");
        }
        let t = SceneTerrain::new(&s);
        assert!((t.ground_at(m[0] + 200.0, m[1] + 6.0) - between).abs() < 0.1, "kind {kind}");
    }
}

/// Two bricks have a wall of the map that crosses their line, and what goes on past the end of one near
/// it, the same.
#[test]
fn a_mapped_wall_over_two_bricks_is_one() {
    let (m, east) = east_side(cell());
    let from = [m[0] - 160.0, m[1]].map(|v| (0.5 * v).round() * 2.0);
    let h = |p: P2| Some(20.0 + 5.0 * ((p[1] - from[1] - 5.0) / 2.0).clamp(0.0, 1.0));
    for end in [320.0, 165.0] {
        let w = Line { id: 3, kind: barrier::RETAINING, pts: [0.0, end].map(|x| [from[0] + x, from[1] + 6.0].map(|v| (v * 100.0).round() as i32)).to_vec(), ..Default::default() };
        let ([a, b], _) = side_by_side([cell(), east], &Brick { roads: vec![road(from, 320)], barriers: vec![w], ..Default::default() }, h);
        let points = |s: &Scene| -> Vec<[i64; 4]> {
            let near = |p: &P2| (p[0] - m[0]).abs() < 20.0;
            let mut v: Vec<_> = s.walls.iter().flat_map(|w| (0..w.pts.len()).filter(|&i| near(&w.pts[i])).map(|i| [w.pts[i][0], w.pts[i][1], w.foot[i], w.top[i]].map(|v| (v * 100.0).round() as i64)).collect::<Vec<_>>()).collect();
            v.sort();
            v
        };
        let (a, b) = (points(&a), points(&b));
        assert!(a.len() > 5, "{}", a.len());
        assert_eq!(a, b, "to {end}");
    }
}

/// A wall cut in its middle, because something of ours stands for that part, leaves two walls that stand: they have one
/// number, and the one that goes on over the bricks' line is still one with its other half. Both bricks have the same.
#[test]
fn a_wall_cut_in_its_middle_leaves_both_its_pieces() {
    let (m, east) = east_side(cell());
    let from = [m[0] - 160.0, m[1]].map(|v| (0.5 * v).round() * 2.0);
    let h = |p: P2| Some(20.0 + 3.0 * ((p[1] - from[1] - 5.0) / 2.0).clamp(0.0, 1.0));
    let cm = |x: f64| [m[0] + x, from[1] + 6.0].map(|v| (v * 100.0).round() as i32);
    let w = Line { id: 3, kind: barrier::WALL, pts: vec![cm(-60.0), cm(60.0)], ..Default::default() };
    let map = Brick { roads: vec![road(from, 320)], barriers: vec![w], ..Default::default() };
    let line = (vec![[m[0] - 32.0, from[1] + 6.0], [m[0] - 18.0, from[1] + 6.0]], 1.0);
    let cut: Vec<Brick> = shared(&[cell(), east], &map).iter().map(|b| join::without(b, &Default::default(), std::slice::from_ref(&line)).0).collect();
    assert_eq!(cut.iter().map(|b| b.barriers.len()).collect::<Vec<_>>(), [2, 1]);
    let ([a, b], _) = side_by_side_of([cell(), east], cut, h);
    let at = |s: &Scene, x: f64| s.walls.iter().filter(|w| w.thick == 0.35).any(|w| w.pts.windows(2).any(|p| (p[0][0] - m[0] - x) * (p[1][0] - m[0] - x) <= 0.0));
    for x in [-55.0, -45.0, -36.0, -25.0, -14.0, -5.0, 0.5, 5.0, 40.0] {
        let (stands, both) = (x != -25.0, (-60.0..60.0).contains(&x));
        assert_eq!((at(&a, x), both && at(&b, x)), (stands, stands), "{x} m from the line");
    }
}

/// A wall the map draws over a street or a car park is left out there; over a square it stays, but
/// for the street that crosses it.
#[test]
fn a_mapped_wall_leaves_the_paving_a_car_drives_on() {
    let m = middle(cell());
    let at = |x: f64, z: f64| [m[0] + x, m[1] + z];
    let side = through(9, &[at(100.0, 0.0), at(100.0, 40.0), at(100.0, 90.0)]);
    let cm = |p: P2| p.map(|v| (v * 100.0) as i32);
    let across = |kind: u8| {
        let area = Land { kind, rings: vec![ring(at(80.0, 5.0), at(120.0, 60.0))], ..Default::default() };
        // (it holds the ground over the road, 3 m higher)
        let g = ground(cell(), |p| Some(20.0 + 3.0 * ((p[1] - m[1] - 6.0) / 2.0).clamp(0.0, 1.0)), |_| 0.0, |_| None);
        let w = Line { id: 3, kind: barrier::WALL, pts: vec![cm(at(60.0, 7.0)), cm(at(140.0, 7.0))], ..Default::default() };
        let s = joined(&Brick { roads: vec![road(m, 200), side.clone()], land: vec![area], barriers: vec![w], ..Default::default() }, &g);
        let walls: Vec<Vec<P2>> = s.walls.iter().filter(|w| w.thick == 0.35).map(|w| w.pts.clone()).collect();
        assert!(standing(&s).iter().all(|q| q.road.is_none()));
        move |x: f64| walls.iter().any(|w| w.windows(2).any(|p| (p[0][0] - m[0] - x) * (p[1][0] - m[0] - x) <= 0.0))
    };
    let (square, park) = (across(land::SQUARE), across(land::PARKING));
    assert_eq!([74.0, 88.0, 100.0, 112.0, 126.0].map(&square), [true, true, false, true, true]);
    assert_eq!([74.0, 88.0, 100.0, 112.0, 126.0].map(&park), [true, false, false, false, true]);
}

/// The wall that holds the hill over one leg of a hairpin does not run out over the other.
#[test]
fn a_hairpins_wall_keeps_off_its_other_leg() {
    let m = middle(cell());
    let h = |p: P2| Some(50.0 + 1.0 * (p[1] - m[1]));
    let leg = |z: f64, i: std::ops::Range<i32>| i.map(move |i| [m[0] + 10.0 * i as f64, m[1] + z * i as f64 / 14.0]).collect::<Vec<P2>>();
    let mut pts = leg(1.0, 0..15);
    pts.splice(0..0, leg(9.0, 1..15).into_iter().rev());
    let s = joined(&Brick { roads: vec![through(7, &pts)], ..Default::default() }, &ground(cell(), h, |_| 0.0, |_| None));
    assert!(s.walls.iter().any(|w| w.kind == wall::RETAINING) && !s.rails.is_empty());
    assert!(standing(&s).is_empty(), "{:?}", standing(&s)[0]);
}

/// Two bricks make the wall along a road that crosses their line from the same points.
#[test]
fn a_wall_over_two_bricks_is_one() {
    let (m, east) = east_side(cell());
    // (on the ground's nodes)
    let from = [m[0] - 160.0, m[1]].map(|v| (0.5 * v).round() * 2.0);
    let ([a, b], _) = side_by_side([cell(), east], &Brick { roads: vec![road(from, 320)], ..Default::default() }, beside(from, 6.0, 1.0, |_| true));
    let points = |s: &Scene| -> Vec<[i64; 4]> {
        let near = |p: &P2| (p[0] - m[0]).abs() < 20.0;
        holding(s, m).iter().flat_map(|(w, _)| (0..w.pts.len()).filter(|&i| near(&w.pts[i])).map(|i| [w.pts[i][0], w.pts[i][1], w.foot[i], w.top[i]].map(|v| (v * 100.0).round() as i64)).collect::<Vec<_>>()).collect()
    };
    let (a, b) = (points(&a), points(&b));
    assert!(a.len() > 15);
    assert_eq!(a, b);
}

/// Where a way on foot leaves a street of a town three posts stand across it, off the street; out
/// of a town none.
#[test]
fn a_footway_off_a_street_is_closed_by_bollards() {
    let m = middle(cell());
    let foot = Line { id: 3, kind: way::FOOTWAY, tags: Default::default(), cut: [false; 2], pts: [[100.0, 0.0], [100.0, 60.0]].map(|p| [m[0] + p[0], m[1] + p[1]].map(|v| (v * 100.0).round() as i32)).to_vec() };
    let mut map = Brick { roads: vec![road(m, 200)], paths: vec![foot], ..Default::default() };
    let posts = |map: &Brick| -> Vec<P2> {
        let s = joined(map, &ground(cell(), |_| Some(20.0), |_| 0.0, |_| None));
        s.walls.iter().filter(|w| w.kind == wall::FREE && w.pts.len() == 2).map(|w| [w.pts[0][0] - m[0], w.pts[0][1] - m[1]]).collect()
    };
    assert!(posts(&map).is_empty());
    map.land = vec![Land { kind: land::TOWN, rings: vec![ring([m[0] - 50.0, m[1] - 100.0], [m[0] + 250.0, m[1] + 100.0])], ..Default::default() }];
    let p = posts(&map);
    assert_eq!(p.len(), 3, "{p:?}");
    assert!(p.iter().all(|p| (p[0] - 100.0).abs() < 1.2 && (3.1..4.5).contains(&p[1])), "{p:?}");
    // (they stand on the street's bank, not on the ground it is cut into)
    let s = joined(&map, &ground(cell(), |p| Some(if p[1] - m[1] > 2.0 { 25.0 } else { 20.0 }), |_| 0.0, |_| None));
    let y = s.roads[0].samples[100].y;
    let on: Vec<&Wall> = s.walls.iter().filter(|w| w.kind == wall::FREE && w.pts.len() == 2).collect();
    assert!(on.len() == 3 && on.iter().all(|w| (w.top[0] - y - 0.9).abs() < 0.5), "{y} {:?}", on.iter().map(|w| w.top[0]).collect::<Vec<_>>());
}

/// The signs of a road 400 m long going east in a village's eastern half: (kind, how far along, how
/// far right of the middle, value, whether its face looks west).
fn signs(road: Road, things: Vec<Thing>, name: &str) -> (Scene, Vec<(u8, f64, f64, f32, bool)>) {
    let m = middle(cell());
    let house = |x: f64| Line { id: x as u64, kind: 0, tags: Default::default(), cut: [false; 2], pts: ring([m[0] + x, m[1] - 30.0], [m[0] + x + 10.0, m[1] - 20.0]) };
    let map = Brick { roads: vec![road], things, houses: (0..8).map(|n| house(230.0 + 20.0 * n as f64)).collect(), texts: vec![name.into()], ..Default::default() };
    let s = joined(&map, &ground(cell(), |_| Some(20.0), |_| 0.0, |_| None));
    let mut out: Vec<_> = s.props.iter().map(|p| (p.kind, p.p[0] - m[0], p.p[2] - m[1], p.value, p.yaw.cos() < 0.0)).collect();
    out.sort_by(|a, b| (a.0, a.2).partial_cmp(&(b.0, b.2)).unwrap());
    (s, out)
}

fn mapped(kind: u8, x: f64, z: f64, t: &[(u8, i32)]) -> Thing {
    let m = middle(cell());
    Thing { kind, tags: tags(t), at: [m[0] + x, m[1] + z].map(|v| (v * 100.0).round() as i32) }
}

#[test]
fn a_towns_name_stands_at_its_edge_for_both_ways() {
    let (s, p) = signs(road(middle(cell()), 400), vec![mapped(thing::TOWN_SIGN, 200.0, 5.0, &[(key::NAME, 0)])], "Borgo");
    assert_eq!(p.iter().map(|p| (p.0, p.4)).collect::<Vec<_>>(), [(prop::TOWN_IN, true), (prop::TOWN_OUT, false)], "{p:?}");
    // (each on the right of the traffic it is for, off the road)
    assert!((3.2..5.0).contains(&p[0].2) && (-5.0..-3.2).contains(&p[1].2) && p.iter().all(|p| (p.1 - 200.0).abs() < 2.0), "{p:?}");
    assert_eq!(s.places[p[0].3 as usize].name, "Borgo");
}

#[test]
fn a_new_limit_has_its_sign_for_the_traffic_that_enters_it() {
    let mut r = road(middle(cell()), 400);
    let with = |from: u32, v: i32| Stretch { from, id: 9 + from as u64, kind: way::SECONDARY, tags: tags(&[(key::WIDTH, 600), (key::SPEED, v)]) };
    r.ways = vec![with(0, 90), with(10, 50)];
    let (_, p) = signs(r.clone(), vec![], "");
    assert_eq!(p.iter().map(|p| (p.0, p.3, p.4)).collect::<Vec<_>>(), [(prop::SPEED_LIMIT, 90.0, false), (prop::SPEED_LIMIT, 50.0, true)], "{p:?}");
    // One the map has itself is the one that stands there, and a one-way road has none for the other way.
    r.ways.iter_mut().for_each(|w| w.tags.set(key::ONEWAY, 1));
    let (_, p) = signs(r, vec![mapped(thing::SPEED_SIGN, 210.0, 4.5, &[(key::SPEED, 50)])], "");
    assert_eq!(p.iter().map(|p| (p.0, p.3, p.4)).collect::<Vec<_>>(), [(prop::SPEED_LIMIT, 50.0, true)], "{p:?}");
}

/// A road's edge lines go on through a junction where the open road has them, from the one side of the junction's squares to the
/// other: on a carriageway with a paved shoulder as on a narrow road.
#[test]
fn an_edge_line_goes_on_through_a_junction() {
    use m7_scene::{format::paint, terrain::shoulder};
    let m = middle(cell());
    for (kind, lanes) in [(way::MOTORWAY, 2), (way::MOTORWAY, 3), (way::PRIMARY, 2), (way::TERTIARY, 2)] {
        let mut main = through(7, &[[m[0], m[1]], [m[0] + 155.3, m[1]], [m[0] + 310.0, m[1]]]);
        (main.ways[0].kind, main.ways[0].tags) = (kind, tags(&[(key::LANES, lanes), (key::ONEWAY, 1)]));
        let mut slip = through(8, &[[m[0] + 155.3, m[1]], [m[0] + 190.0, m[1] + 30.0], [m[0] + 230.0, m[1] + 60.0]]);
        slip.ways[0].kind = way::MOTORWAY_LINK;
        let s = joined(&Brick { roads: vec![main, slip], ..Default::default() }, &ground(cell(), |_| Some(20.0), |_| 0.0, |_| None));
        let hw = s.roads[s.world.roads.iter().position(|r| r.id == 7).unwrap()].samples[20].hw[0];
        let boxes: Vec<[f64; 4]> = s.patches.iter().flat_map(|p| p.within.clone()).collect();
        let [from, to] = [boxes.iter().map(|b| b[0]).fold(f64::MAX, f64::min), boxes.iter().map(|b| b[1]).fold(f64::MIN, f64::max)];
        // (the side the slip road does not leave on)
        let line: Vec<P2> = s.paint.iter().filter(|p| p.kind == paint::LINE && p.pts.iter().all(|q| q[1] - m[1] < -1.0)).flat_map(|p| p.pts.clone()).collect();
        let off = line.iter().map(|q| (m[1] - q[1] - hw + shoulder(hw)).abs()).fold(0.0, f64::max);
        assert!(!line.is_empty() && off < 0.02, "way {kind}, {lanes} lanes, {hw} m to each side: {off:.2} m beside the open road's line");
        let ends = [line.iter().map(|q| q[0]).fold(f64::MAX, f64::min) - from, to - line.iter().map(|q| q[0]).fold(f64::MIN, f64::max)];
        assert!(ends.iter().all(|e| e.abs() < 0.02), "way {kind}, {lanes} lanes: {ends:.2?} m short of the junction's sides");
        let solid = s.paint.iter().filter(|p| p.kind == paint::LINE && p.dash[0] == 0.0 && p.pts.iter().all(|q| q[1] - m[1] < -1.0));
        let long: f64 = solid.map(|p| p.pts.windows(2).map(|w| (w[1][0] - w[0][0]).abs()).sum::<f64>()).sum();
        assert!((long - (to - from)).abs() < 0.05, "way {kind}, {lanes} lanes: {long:.2} m of line in {:.2} m", to - from);
    }
}

#[test]
fn a_one_way_road_has_the_lines_the_map_says() {
    use m7_scene::format::flags::NO_EDGE;
    let lines = |said: &[(u8, i32)]| {
        let mut r = road(middle(cell()), 400);
        r.ways[0].kind = way::SECONDARY;
        r.ways[0].tags = tags(&[&[(key::ONEWAY, 1)], said].concat());
        let s = joined(&Brick { roads: vec![r], ..Default::default() }, &ground(cell(), |_| Some(20.0), |_| 0.0, |_| None));
        s.roads.iter().flat_map(|r| &r.samples).all(|q| q.flags & NO_EDGE == 0)
    };
    assert!(lines(&[]) && lines(&[(key::PAINTED, 1)]));
    assert!(!lines(&[(key::PAINTED, 0)]), "the map says it has no markings");
}

/// A one-way street has arrows on it only where the map says that its lanes are marked.
#[test]
fn a_one_way_street_has_arrows_where_the_map_says_it_is_marked() {
    let arrows = |said: &[(u8, i32)]| {
        let mut r = road(middle(cell()), 400);
        r.ways[0].kind = way::RESIDENTIAL;
        r.ways[0].tags = tags(&[&[(key::ONEWAY, 1)], said].concat());
        joined(&Brick { roads: vec![r], ..Default::default() }, &ground(cell(), |_| Some(20.0), |_| 0.0, |_| None)).roads.iter().all(|r| r.oneway && r.arrows)
    };
    assert!(arrows(&[(key::PAINTED, 1)]));
    assert!(!arrows(&[(key::PAINTED, 0)]), "the map says it has no markings");
    assert!(!arrows(&[]), "the map says nothing of markings");
}

#[test]
fn a_crossing_has_a_sign_for_each_way_and_a_stop_one_for_its_own() {
    let cross = |v: i32| signs(road(middle(cell()), 400), vec![mapped(thing::CROSSING, 100.0, 0.0, &[(key::PAINTED, v)])], "").1;
    assert_eq!(cross(1).iter().map(|p| (p.0, p.2 > 0.0, p.4)).collect::<Vec<_>>(), [(prop::CROSSING, false, false), (prop::CROSSING, true, true)]);
    assert!(cross(0).is_empty(), "nothing marks it");
    let stop = signs(road(middle(cell()), 400), vec![mapped(thing::STOP, 390.0, 0.0, &[(key::TRAFFIC, 90)])], "").1;
    assert_eq!(stop.iter().map(|p| (p.0, p.2 > 3.0, p.4)).collect::<Vec<_>>(), [(prop::STOP, true, true)], "{stop:?}");
}

#[test]
fn a_street_that_ends_in_a_town_says_so_at_its_mouth() {
    let m = middle(cell());
    let mut dead = through(8, &(0..=6).map(|i| [m[0] + 260.0, m[1] + 20.0 * i as f64]).collect::<Vec<_>>());
    dead.ways[0].kind = way::RESIDENTIAL;
    let mut map = Brick { roads: vec![road(m, 400), dead], ..Default::default() };
    let made = |map: &Brick| joined(map, &ground(cell(), |_| Some(20.0), |_| 0.0, |_| None)).props.iter().filter(|p| p.kind == prop::NO_EXIT).map(|p| [p.p[0] - m[0] - 260.0, p.p[2] - m[1]]).collect::<Vec<_>>();
    assert!(made(&map).is_empty(), "a lane in the fields has none");
    map.land = vec![Land { kind: land::TOWN, rings: vec![ring([m[0], m[1] - 100.0], [m[0] + 400.0, m[1] + 200.0])], ..Default::default() }];
    let p = made(&map);
    // (going south, the right is the west)
    assert!(p.len() == 1 && p[0][0] < -3.0 && (3.0..30.0).contains(&p[0][1]), "{p:?}");
    // It says which street it is for: that one's place among the scene's roads, whether the bricks number it before the
    // other or after it, and whether the other is the larger road or one like it.
    for (key, other, place) in [(8, way::SECONDARY, 1), (3, way::SECONDARY, 1), (3, way::RESIDENTIAL, 0)] {
        let mut map = map.clone();
        (map.roads[0].ways[0].kind, map.roads[1].key) = (other, key);
        let s = joined(&map, &ground(cell(), |_| Some(20.0), |_| 0.0, |_| None));
        let of: Vec<_> = s.props.iter().filter(|p| p.kind == prop::NO_EXIT).map(|p| p.value).collect();
        assert_eq!(of, [place as f32]);
        assert_eq!(s.roads[place].osm, [map.roads[1].ways[0].id]);
    }
    // One that goes on over there is no dead end.
    map.roads.push(through(9, &(0..=10).map(|i| [m[0] + 200.0 + 12.0 * i as f64, m[1] + 120.0]).collect::<Vec<_>>()));
    assert!(made(&map).is_empty());
    // (nor one whose end lies on the paving of a road the map does not join to it)
    map.roads[2] = through(9, &(0..=10).map(|i| [m[0] + 205.0 + 12.0 * i as f64, m[1] + 121.0]).collect::<Vec<_>>());
    assert!(made(&map).is_empty());
}

/// Under a deck the lidar sees nothing: its ground there is the banks', carried across.
#[test]
fn a_road_goes_on_level_under_a_railway_bridge() {
    let m = middle(cell());
    // (its foot runs out 9 m from the deck's edge)
    let bank = |p: P2| Some(20.0 + [(5.0, 3.0), (1.0, 9.0)].map(|(high, wide)| high * (1.0 - ((p[0] - m[0] - 100.0).abs() - 5.0) / wide).clamp(0.0, 1.0)).iter().sum::<f64>());
    let rail = |over: bool| {
        let t = if over { tags(&[(key::OVER, over::BRIDGE)]) } else { Tags::default() };
        Line { id: 5, kind: line::RAILWAY, tags: t, cut: [false; 2], pts: [[100.0, -10.0], [100.0, 10.0]].map(|p| [m[0] + p[0], m[1] + p[1]].map(|v| (v * 100.0).round() as i32)).to_vec() }
    };
    let top = |rail: Line| {
        let s = joined(&Brick { roads: vec![road(m, 200)], lines: vec![rail], ..Default::default() }, &ground(cell(), bank, |_| 0.0, |_| None));
        s.roads[0].samples.iter().map(|q| q.y).fold(f64::MIN, f64::max)
    };
    assert!(top(rail(true)) < 20.05, "{}", top(rail(true)));
    // (a hump with no bridge over it is a hump)
    assert!(top(rail(false)) > 23.0);
}

/// The steepest a road gets from one of its points to the next.
fn steepest(r: &m7_scene::format::Road) -> f64 {
    r.samples.windows(2).map(|w| (w[1].y - w[0].y).abs() / (w[1].s - w[0].s)).fold(0.0, f64::max)
}

/// Past the lidar's end the coarse model has the cliff beside a road for the road: it goes on no
/// steeper than a road of its kind is built, and as the lidar has it before.
#[test]
fn a_road_keeps_its_grade_where_the_lidar_ends() {
    let m = middle(cell());
    let lidar = |p: P2| (p[0] < m[0] + 200.0).then_some(20.0);
    let coarse = |p: P2| 20.0 + 25.0 * (1.0 - ((p[0] - m[0] - 260.0).abs() - 10.0).clamp(0.0, 20.0) / 20.0);
    let g = ground_with(cell(), lidar, |_| 0.0, |_| None, coarse);
    let mut r = road(m, 400);
    r.ways[0].kind = way::PRIMARY;
    let s = joined(&Brick { roads: vec![r], ..Default::default() }, &g);
    assert!(steepest(&s.roads[0]) < 0.125, "{}", steepest(&s.roads[0]));
    let at = |x: f64| s.roads[0].samples.iter().find(|q| q.p[0] >= m[0] + x).unwrap().y;
    assert!((at(80.0) - 20.0).abs() < 0.05, "{}", at(80.0));
}

/// A lane that leaves a road held up on the coarse model's cliff comes down no steeper than a lane does.
#[test]
fn a_lane_leaves_a_road_no_steeper_than_a_lane_is() {
    let m = middle(cell());
    let bank = |p: P2| Some(if p[1] - m[1] < 6.0 { 32.0 } else { 20.0 });
    let mut lane = through(9, &(0..=10).map(|i| [m[0] + 100.0, m[1] + 20.0 * i as f64]).collect::<Vec<_>>());
    lane.ways[0].kind = way::RESIDENTIAL;
    let s = joined(&Brick { roads: vec![road(m, 200), lane], ..Default::default() }, &ground(cell(), bank, |_| 0.0, |_| None));
    let lane = &s.roads[s.world.roads.iter().position(|r| r.id == 9).unwrap()];
    assert!((lane.samples[0].y - 32.0).abs() < 0.3, "it begins at the road: {}", lane.samples[0].y);
    assert!(steepest(lane) < 0.36, "{}", steepest(lane));
}

/// A lane turns back on itself tighter than it is wide, on a slope: the paving inside the turn is
/// one surface, with no step between the leg that comes and the one that goes.
#[test]
fn a_hairpin_has_no_step_on_its_inside() {
    let m = middle(cell());
    let hill = |p: P2| Some(20.0 + 0.25 * (p[1] - m[1]));
    let turn = (0..=8).map(|i| (i as f64 / 8.0 * std::f64::consts::PI).sin_cos()).map(|(s, c)| [m[0] + 80.0 + 2.0 * s, m[1] + 42.0 - 2.0 * c]);
    let pts: Vec<P2> = [[m[0], m[1]]].into_iter().chain(turn).chain([[m[0], m[1] + 84.0]]).collect();
    let mut lane = through(9, &pts);
    lane.ways[0].kind = way::RESIDENTIAL;
    let mut s = joined(&Brick { roads: vec![lane], ..Default::default() }, &ground(cell(), hill, |_| 0.0, |_| None));
    let t = join::set_down(&mut s);
    // (inside the turn, on the paving: along lines across both legs)
    let mut most = (0.0, [0.0; 2]);
    for x in (60..=82).map(|x| m[0] + x as f64) {
        let h: Vec<(f64, f64)> = (0..200).map(|k| m[1] + 38.0 + 0.04 * k as f64).map(|z| (z, t.height_at(x, z))).filter(|(z, _)| s.roads[0].samples.iter().any(|q| (q.p[0] - x).hypot(q.p[1] - z) < 2.8)).collect();
        for w in h.windows(2).filter(|w| w[1].0 - w[0].0 < 0.05) {
            if (w[1].1 - w[0].1).abs() > most.0 {
                most = ((w[1].1 - w[0].1).abs(), [x - m[0], w[0].0 - m[1]]);
            }
        }
    }
    assert!(most.0 < 0.03, "a step of {:.2} m at {:?}", most.0, most.1);
    assert!(steepest(&s.roads[0]) < 0.36, "{}", steepest(&s.roads[0]));
}

/// A tunnel that begins at a bridge's end begins at the deck's height, not at that of the hillside before
/// its mouth; one that begins on the ground is as it was.
#[test]
fn a_tunnel_at_a_bridges_end_begins_at_the_decks_height() {
    let m = middle(cell());
    let on = move |p: P2| (100.0..298.0).contains(&(p[0] - m[0]));
    let land = move |p: P2| {
        let x = p[0] - m[0];
        Some(if x < 100.0 { 30.0 } else if x < 285.0 { 5.0 } else if x < 500.0 { 42.0 } else { 36.0 })
    };
    let g = ground(cell(), land, move |p| if on(p) { 25.0 } else { 0.0 }, move |p| on(p).then_some(30.0));
    let mut r = through(7, &(0..=30).map(|i| [m[0] + 20.0 * i as f64, m[1]]).collect::<Vec<_>>());
    let of = |from: u32, t: &[(u8, i32)]| Stretch { from, id: 7 + from as u64, kind: way::SECONDARY, tags: tags(&[&[(key::WIDTH, 600)], t].concat()) };
    r.ways = vec![of(0, &[]), of(5, &[(key::OVER, over::BRIDGE)]), of(15, &[(key::OVER, over::TUNNEL)]), of(25, &[])];
    let s = joined(&Brick { roads: vec![r], ..Default::default() }, &g);
    let y: Vec<f64> = s.roads[0].samples.iter().filter(|q| (150.0..550.0).contains(&(q.p[0] - m[0]))).map(|q| q.y).collect();
    // (the bridge and the bore's first half; at its other end the bore is at the ground's height)
    assert!(y.len() > 390 && y[..150].iter().all(|y| (y - 30.0).abs() < 0.5), "{:?}", y.iter().step_by(20).collect::<Vec<_>>());
    assert!((y[350] - 36.0).abs() < 0.5 && (31.0..35.0).contains(&y[250]), "{} {}", y[250], y[350]);
}

/// A bridge is as wide as its road, whichever side of a tunnel it is on.
#[test]
fn a_bridge_beside_a_tunnel_is_as_wide_as_its_road() {
    let m = middle(cell());
    let half = |[a, b]: [i32; 2]| {
        let mut r = through(7, &(0..=30).map(|i| [m[0] + 20.0 * i as f64, m[1]]).collect::<Vec<_>>());
        let of = |from: u32, t: &[(u8, i32)]| Stretch { from, id: 7 + from as u64, kind: way::SECONDARY, tags: tags(&[&[(key::WIDTH, 600)], t].concat()) };
        r.ways = vec![of(0, &[]), of(5, &[(key::OVER, a)]), of(15, &[(key::OVER, b)]), of(25, &[])];
        // (a gully under the bridge)
        let gully = if a == over::BRIDGE { 120.0..280.0 } else { 320.0..480.0 };
        let land = move |p: P2| Some(if gully.contains(&(p[0] - m[0])) { 10.0 } else { 30.0 });
        let s = joined(&Brick { roads: vec![r], ..Default::default() }, &ground(cell(), land, |_| 0.0, |_| None));
        s.structures.iter().find(|t| t.kind == StructKind::Bridge).unwrap().half
    };
    let (first, last) = (half([over::BRIDGE, over::TUNNEL]), half([over::TUNNEL, over::BRIDGE]));
    // (3 m of paving, 0.3 m beside it, 0.35 m of parapet)
    assert!([first, last].iter().flatten().all(|h| (h - 3.65).abs() < 0.01), "{first:?} before a tunnel, {last:?} behind one");
}

/// The map cuts a road in two at a tunnel's mouth: the bore begins at the height of the road that
/// leads into it, not at that of its other end.
#[test]
fn a_tunnel_begins_at_the_height_of_the_road_before_it() {
    let m = middle(cell());
    let hill = |p: P2| {
        let x = p[0] - m[0];
        Some(if x < 100.0 { 30.0 } else if x < 300.0 { 60.0 } else { 10.0 })
    };
    let part = |id: u32, a: i32, b: i32, t: &[(u8, i32)]| {
        let mut r = through(id, &(a..=b).map(|i| [m[0] + 20.0 * i as f64, m[1]]).collect::<Vec<_>>());
        r.ways[0].tags = tags(&[&[(key::WIDTH, 600)], t].concat());
        r
    };
    let roads = vec![part(7, 0, 5, &[]), part(8, 5, 15, &[(key::OVER, over::TUNNEL)]), part(9, 15, 20, &[])];
    let s = joined(&Brick { roads, ..Default::default() }, &ground(cell(), hill, |_| 0.0, |_| None));
    let ends = |id: u32| {
        let q = &s.roads[s.world.roads.iter().position(|r| r.id == id).unwrap()].samples;
        [q[0].y, q[q.len() - 1].y]
    };
    let (before, bore, after) = (ends(7), ends(8), ends(9));
    assert!((bore[0] - before[1]).abs() < 0.1 && (bore[1] - after[0]).abs() < 0.1, "{before:?} {bore:?} {after:?}");
    assert!((bore[0] - 30.0).abs() < 1.5 && (bore[1] - 10.0).abs() < 1.5, "{bore:?}");
}

/// The same with a road that climbs hard up to the mouth: evened out it would end well below it.
#[test]
fn a_steep_road_ends_where_the_tunnel_begins() {
    let m = middle(cell());
    let hill = |p: P2| {
        let x = p[0] - m[0];
        Some(if x < 100.0 { 30.0 - 0.6 * (92.0 - x).clamp(0.0, 20.0) } else { 60.0 })
    };
    let part = |id: u32, a: i32, b: i32, t: &[(u8, i32)]| {
        let mut r = through(id, &(a..=b).map(|i| [m[0] + 20.0 * i as f64, m[1]]).collect::<Vec<_>>());
        r.ways[0].tags = tags(&[&[(key::WIDTH, 600)], t].concat());
        r
    };
    let roads = vec![part(7, 5, 15, &[(key::OVER, over::TUNNEL)]), part(8, 0, 5, &[])];
    let s = joined(&Brick { roads, ..Default::default() }, &ground(cell(), hill, |_| 0.0, |_| None));
    let of = |id: u32| &s.roads[s.world.roads.iter().position(|r| r.id == id).unwrap()].samples;
    let (before, bore) = (of(8).last().unwrap().y, of(7)[0].y);
    assert!((bore - before).abs() < 0.1, "{before} {bore}");
}

/// The map cuts a road in two at a bridge's end: the part before it comes up to the deck, though the
/// ground beside the abutment is lower.
#[test]
fn a_road_comes_up_to_the_deck_it_leads_onto() {
    let m = middle(cell());
    let valley = |p: P2| Some(if (100.0..300.0).contains(&(p[0] - m[0])) { 5.0 } else { 18.0 });
    let deck = |p: P2| ((p[1] - m[1]).abs() < 5.0 && (100.0..=300.0).contains(&(p[0] - m[0]))).then_some(20.0);
    let part = |id: u32, a: i32, b: i32, t: &[(u8, i32)]| {
        let mut r = through(id, &(a..=b).map(|i| [m[0] + 20.0 * i as f64, m[1]]).collect::<Vec<_>>());
        r.ways[0].tags = tags(&[&[(key::WIDTH, 600)], t].concat());
        r
    };
    let roads = vec![part(7, 0, 5, &[]), part(8, 5, 15, &[(key::OVER, over::BRIDGE)]), part(9, 15, 20, &[])];
    let s = joined(&Brick { roads, ..Default::default() }, &ground(cell(), valley, |_| 0.0, deck));
    let ends = |id: u32| {
        let q = &s.roads[s.world.roads.iter().position(|r| r.id == id).unwrap()].samples;
        [q[0].y, q[q.len() - 1].y]
    };
    let (before, on, after) = (ends(7), ends(8), ends(9));
    assert!((on[0] - before[1]).abs() < 0.1 && (on[1] - after[0]).abs() < 0.1, "{before:?} {on:?} {after:?}");
    assert!((on[0] - 20.0).abs() < 0.3 && (on[1] - 20.0).abs() < 0.3, "{on:?}");
}

/// Where one deck crosses over another the lidar sees the upper one alone.
#[test]
fn a_deck_does_not_climb_to_the_one_that_crosses_over_it() {
    let m = middle(cell());
    let valley = |p: P2| Some(if (40.0..260.0).contains(&(p[0] - m[0])) || (p[1] - m[1]).abs() > 30.0 { 5.0 } else { 20.0 });
    let deck = |p: P2| {
        let (x, z) = (p[0] - m[0], p[1] - m[1]);
        if (x - 150.0).abs() < 5.0 { Some(32.0) } else { (z.abs() < 5.0 && (40.0..260.0).contains(&x)).then_some(20.0) }
    };
    let over = tags(&[(key::WIDTH, 600), (key::OVER, over::BRIDGE)]);
    let mut low = road(m, 300);
    let on = low.ways[0].clone();
    low.ways = vec![on.clone(), Stretch { from: 2, tags: over.clone(), ..on.clone() }, Stretch { from: 13, ..on }];
    let mut high = through(9, &(-5..=5).map(|i| [m[0] + 150.0, m[1] + 20.0 * i as f64]).collect::<Vec<_>>());
    high.ways[0].tags = over;
    let s = joined(&Brick { roads: vec![low, high], ..Default::default() }, &ground(cell(), valley, |_| 0.0, deck));
    let y = |id: u32, x: f64, z: f64| {
        let q = &s.roads[s.world.roads.iter().position(|r| r.id == id).unwrap()].samples;
        q.iter().map(|q| ((q.p[0] - m[0] - x).hypot(q.p[1] - m[1] - z), q.y)).min_by(|a, b| a.0.total_cmp(&b.0)).unwrap().1
    };
    assert!((y(7, 150.0, 0.0) - 20.0).abs() < 0.3, "the lower one: {}", y(7, 150.0, 0.0));
    assert!((y(9, 150.0, 0.0) - 32.0).abs() < 0.3, "the upper one: {}", y(9, 150.0, 0.0));
}

/// The lidar's ground under and in front of a house runs from the road up to the hill behind it.
#[test]
fn a_house_beside_a_road_stands_at_the_roads_level() {
    let m = middle(cell());
    // (the road's verge ends 4 m from its line, the house begins 4 m further, the hill at once)
    let hill = |p: P2| 20.0 + (p[1] - m[1] - 4.0).clamp(0.0, 12.0) * 0.4;
    let ring: Vec<[i32; 2]> = [[200.0, 8.0], [212.0, 8.0], [212.0, 16.0], [200.0, 16.0]].map(|p| [m[0] + p[0], m[1] + p[1]].map(|v| (v * 100.0) as i32)).to_vec();
    let on = |p: P2| (200.0..=212.0).contains(&(p[0] - m[0])) && (8.0..=16.0).contains(&(p[1] - m[1]));
    let house = Line { id: 5, pts: ring, ..Default::default() };
    // (its flat roof lies at 32 m)
    let g = ground(cell(), |p| Some(hill(p)), |p| if on(p) { 32.0 - hill(p) } else { 0.0 }, |_| None);
    let s = joined(&Brick { roads: vec![road(m, 400)], houses: vec![house], ..Default::default() }, &g);
    let t = SceneTerrain::new(&s);
    let up = |x: f64, z: f64| t.ground_at(m[0] + x, m[1] + z);
    assert!(up(206.0, 6.5) < 20.3, "in front of it: {}", up(206.0, 6.5));
    let h = &s.buildings[0];
    assert!(h.foot < 20.3 && h.floor < 21.0, "(24 m before) {h:?}");
    assert!((h.floor + h.height + h.roof_h - 32.0).abs() < 1.0, "its roof stays where the lidar has it: {h:?}");
    assert!((up(206.0, 24.0) - 24.8).abs() < 0.1, "the hill behind it: {}", up(206.0, 24.0));
    assert!(up(100.0, 8.0) > 21.0, "the bank further on: {}", up(100.0, 8.0));
}

/// A house behind a wall of the map that holds the ground over the road stands on that ground: the road past the
/// wall does not seat it, and nothing is dug behind the wall. One on its other side, with no wall, does.
#[test]
fn a_house_behind_a_wall_stands_on_the_ground_it_holds() {
    let m = middle(cell());
    // (the verge ends 4 m from the road's line, the wall stands at 5, the house from 8 to 16, its flat roof at 32 m)
    let rises = |p: P2| if p[1] - m[1] > 5.0 { 23.0 } else { 20.0 };
    let on = |p: P2| (200.0..=212.0).contains(&(p[0] - m[0])) && (8.0..=16.0).contains(&(p[1] - m[1]));
    let cm = |p: [f64; 2]| [m[0] + p[0], m[1] + p[1]].map(|v| (v * 100.0).round() as i32);
    let of = |wall: bool, second: bool, h: &dyn Fn(P2) -> f64| {
        let house = Line { id: 5, pts: [[200.0, 8.0], [212.0, 8.0], [212.0, 16.0], [200.0, 16.0]].map(cm).to_vec(), ..Default::default() };
        let w = Line { id: 3, kind: barrier::RETAINING, pts: [[150.0, 5.0], [260.0, 5.0]].map(cm).to_vec(), ..Default::default() };
        let mut roads = vec![road(m, 400)];
        if second {
            roads.push(through(8, &(0..=20).map(|i| [m[0] + 20.0 * i as f64, m[1] + 24.0]).collect::<Vec<_>>()));
        }
        let g = ground(cell(), |p| Some(h(p)), |p| if on(p) { 32.0 - h(p) } else { 0.0 }, |_| None);
        let s = joined(&Brick { roads, houses: vec![house], barriers: if wall { vec![w] } else { vec![] }, ..Default::default() }, &g);
        let t = SceneTerrain::new(&s);
        (s.buildings[0].clone(), move |x: f64, z: f64| t.level_height_model(m[0] + x, m[1] + z, 33.0))
    };
    let (h, up) = of(false, false, &rises);
    assert!(h.foot < 20.3 && up(206.0, 7.0) < 20.4, "without a wall the road seats it: {h:?}, {} before it", up(206.0, 7.0));

    let (h, up) = of(true, false, &rises);
    assert!((h.floor - 23.0).abs() < 0.1 && (h.foot - 23.0).abs() < 0.3, "{h:?}");
    assert!((h.floor + h.height + h.roof_h - 32.0).abs() < 1.0, "its roof stays where the lidar has it: {h:?}");
    for x in (196..=216).map(|x| x as f64) {
        for z in [5.8, 6.5, 7.0, 7.9, 12.0, 16.5, 18.0] {
            assert!((up(x, z) - 23.0).abs() < 0.2, "{x} along, {z} out: {}", up(x, z));
        }
        assert!(up(x, 4.0) < 20.3, "the road's side of the wall: {}", up(x, 4.0));
    }

    // (a second road 24 m out, at 20 m, and a hill of 23 m between the two)
    let back = |p: P2| if (5.0..19.0).contains(&(p[1] - m[1])) { 23.0 } else { 20.0 };
    let (h, up) = of(true, true, &back);
    assert!(h.foot < 20.4, "the second road seats it: {h:?}");
    assert!(up(206.0, 17.0) < 20.4, "before it on that side: {}", up(206.0, 17.0));
    for x in [202.0, 206.0, 210.0] {
        assert!((up(x, 6.5) - 23.0).abs() < 0.2, "behind the wall, {x} along: {}", up(x, 6.5));
    }
}

/// A long house on a climbing street: the ground follows the street along it.
#[test]
fn the_ground_under_a_long_house_climbs_with_its_street() {
    let m = middle(cell());
    let street = |x: f64| 20.0 + 0.05 * (x - m[0]).clamp(0.0, 400.0);
    // (a metre of earth over the street, from the end of its verge on)
    let hill = |p: P2| street(p[0]) + (p[1] - m[1] - 4.0).clamp(0.0, 1.0);
    let ring: Vec<[i32; 2]> = [[150.0, 8.0], [250.0, 8.0], [250.0, 16.0], [150.0, 16.0]].map(|p| [m[0] + p[0], m[1] + p[1]].map(|v| (v * 100.0) as i32)).to_vec();
    let house = Line { id: 5, pts: ring, ..Default::default() };
    let s = joined(&Brick { roads: vec![road(m, 400)], houses: vec![house], ..Default::default() }, &ground(cell(), |p| Some(hill(p)), |_| 0.0, |_| None));
    let t = SceneTerrain::new(&s);
    // (read over some 25 m of a street that climbs 5 cm a metre)
    for x in [155.0, 200.0, 245.0] {
        let d = street(m[0] + x) - t.ground_at(m[0] + x, m[1] + 14.0);
        assert!((0.0..1.8).contains(&d), "{x} m on, {d:.2} m under the street");
    }
}

/// The highest node over the ground may be the edge of a deck or a roof.
#[test]
fn the_edge_of_a_deck_is_no_tree() {
    let m = middle(cell());
    let deck = |p: P2| (p[1] - m[1]).abs() < 5.0;
    let mut g = ground(cell(), |_| Some(21.0), |_| 0.0, |p| deck(p).then_some(30.0));
    let top = |z: f64, dm: u32| Top { i: ((m[0] + 40.0) / NODE) as i64, k: ((m[1] + z) / NODE) as i64, dm, low: false };
    let trees = |g: &Ground| joined(&Brick::default(), g).trees.iter().map(|t| t.height).collect::<Vec<_>>();
    g.tops = vec![top(6.0, 92)];
    assert!(trees(&g).is_empty(), "{:?}", trees(&g));
    // (one that stands beside it, taller or lower, is a tree; so is one further off)
    g.tops = vec![top(6.0, 120), top(-6.0, 50), top(20.0, 92)];
    assert_eq!(trees(&g).len(), 3);
}

/// Where the ground falls away under a road or a terrace, the surface still lies at its level a node
/// further out: that is the edge of the level ground above.
#[test]
fn the_edge_of_a_bank_is_no_tree() {
    let m = middle(cell());
    // (level at 30 m up to 10 m south of the middle, then down 1.4 m a metre to 21 m)
    let hill = |p: P2| (30.0 - 1.4 * (p[1] - m[1] - 10.0).max(0.0)).max(21.0);
    let mut g = ground(cell(), |p| Some(hill(p)), |_| 0.0, |_| None);
    let top = |z: f64, up: f64| {
        let k = ((m[1] + z) / NODE) as i64;
        Top { i: ((m[0] + 40.0) / NODE) as i64, k, dm: ((up - hill([0.0, k as f64 * NODE])) * 10.0).round() as u32, low: false }
    };
    let trees = |g: &Ground| joined(&Brick::default(), g).trees.iter().map(|t| t.height).collect::<Vec<_>>();
    g.tops = vec![top(14.0, 30.2)];
    assert!(trees(&g).is_empty(), "{:?}", trees(&g));
    // (on the bank a taller one and a lower one are trees, and so is one of that level further down)
    g.tops = vec![top(14.0, 33.0), top(15.9, 27.0), top(24.0, 30.2)];
    assert_eq!(trees(&g).len(), 3);
}

/// The lidar finds the top of the track's bed, the road over it included: the rails are flush with
/// every road they cross at its level, narrow, oblique, sloping or a main one.
#[test]
fn a_railway_crosses_a_road_flush_with_it() {
    let m = middle(cell());
    let bed = |p: P2| Some(20.0 + 0.02 * (p[0] - m[0]) + 0.03 * (p[1] - m[1]) + 0.5 * (1.0 - ((p[0] - m[0] - 100.0 - 0.4 * (p[1] - m[1])).abs() - 1.5) / 2.0).clamp(0.0, 1.0) * f64::from((p[1] - m[1]).abs() > 5.0));
    let rail = Line { id: 5, kind: line::RAILWAY, tags: Tags::default(), cut: [false; 2], pts: [[60.0, -100.0], [140.0, 100.0]].map(|p| [m[0] + p[0], m[1] + p[1]].map(|v| (v * 100.0).round() as i32)).to_vec() };
    for kind in [way::PRIMARY, way::RESIDENTIAL, way::SERVICE] {
        let mut r = road(m, 200);
        r.ways[0].kind = kind;
        let mut s = joined(&Brick { roads: vec![r], lines: vec![rail.clone()], ..Default::default() }, &ground(cell(), bed, |_| 0.0, |_| None));
        let t = join::set_down(&mut s);
        let all = crossings(&s, &t);
        assert!(all.len() == 1 && all[0].2 && all[0].3 < 0.02, "kind {kind}: {all:?}");
        // (the track climbs back to its bed: no jolt; the road and its hump take 5 % and more of it here)
        let steep = s.railway[0].pts.windows(2).map(|w| ((w[1][1] - w[0][1]) / (w[1][0] - w[0][0]).hypot(w[1][2] - w[0][2])).abs()).fold(0.0, f64::max);
        assert!(steep < 0.1, "kind {kind}: {steep}");
    }
}

/// The map cuts a track where something about it changes, in the middle of a road too: that is one
/// crossing, and its hut stands off the road and off the track.
#[test]
fn a_track_cut_on_a_road_crosses_it_once() {
    let m = middle(cell());
    let part = |id: u64, pts: [P2; 2]| Line { id, kind: line::RAILWAY, tags: Tags::default(), cut: [false; 2], pts: pts.map(|p| [m[0] + p[0], m[1] + p[1]].map(|v| (v * 100.0).round() as i32)).to_vec() };
    // (oblique: 45 degrees; the second part is drawn the same way round, then the other)
    for second in [[[100.0, 0.0], [160.0, 60.0]], [[160.0, 60.0], [100.0, 0.0]]] {
        let lines = vec![part(5, [[40.0, -60.0], [100.0, 0.0]]), part(6, second)];
        let mut s = joined(&Brick { roads: vec![road(m, 200)], lines, ..Default::default() }, &ground(cell(), |_| Some(20.0), |_| 0.0, |_| None));
        let t = join::set_down(&mut s);
        assert_eq!((s.railway.len(), t.crossings().len()), (1, 1));
        let hut = t.crossings()[0].hut(&t, &s).expect("a place for it");
        assert!(t.formation_gap(hut[0], hut[1]) > 1.0);
        assert!(s.railway[0].pts.iter().all(|p| (p[0] - hut[0]).hypot(p[2] - hut[1]) > 3.5));
    }
}

/// The lidar's ground falls away a few metres before a bridge's ends; the rails do not.
#[test]
fn a_railway_bridge_lies_at_the_level_of_its_bank() {
    let m = middle(cell());
    let bank = |p: P2| Some(20.0 + 6.0 * (((p[1] - m[1]).abs() - 5.0) / 6.0).clamp(0.0, 1.0));
    let rail = |id: u64, z: [f64; 2], t: Tags| Line { id, kind: line::RAILWAY, tags: t, cut: [false; 2], pts: z.map(|z| [m[0] + 100.0, m[1] + z].map(|v| (v * 100.0).round() as i32)).to_vec() };
    let lines = vec![rail(1, [-80.0, -8.0], Tags::default()), rail(2, [-8.0, 8.0], tags(&[(key::OVER, over::BRIDGE)])), rail(3, [8.0, 80.0], Tags::default())];
    let s = joined(&Brick { roads: vec![road(m, 200)], lines, ..Default::default() }, &ground(cell(), bank, |_| 0.0, |_| None));
    let deck = &s.scenery[0];
    assert!(deck.pts.iter().all(|p| (p[1] - 26.0).abs() < 0.05), "{:?}", deck.pts);
    assert!(s.railway.iter().flat_map(|l| &l.pts).all(|p| (p[1] - 26.0).abs() < 0.35), "{:?}", s.railway);
}

/// A railway's bridge stands on blocks beside the road under it, however askew it crosses and however
/// short the map has it, and a long one has no pier on it.
#[test]
fn a_railway_bridge_stands_clear_of_the_road_under_it() {
    let m = middle(cell());
    let cutting = |p: P2| Some(20.0 + 7.0 * (((p[1] - m[1]).abs() - 6.0) / 5.0).clamp(0.0, 1.0));
    let valley = |p: P2| Some(20.0 + 12.0 * (((p[1] - m[1]).abs() - 35.0) / 10.0).clamp(0.0, 1.0));
    let made = |half: f64, askew: f64, h: &dyn Fn(P2) -> Option<f64>| {
        let u = [askew.to_radians().sin(), askew.to_radians().cos()];
        let rail = |id: u64, a: [f64; 2], t: Tags| Line { id, kind: line::RAILWAY, tags: t, cut: [false; 2], pts: a.map(|a| [m[0] + 100.0 + a * u[0], m[1] + a * u[1]].map(|v| (v * 100.0).round() as i32)).to_vec() };
        let lines = vec![rail(1, [-120.0, -half], Tags::default()), rail(2, [-half, half], tags(&[(key::OVER, over::BRIDGE)])), rail(3, [half, 120.0], Tags::default())];
        let mut s = joined(&Brick { roads: vec![road(m, 200)], lines, ..Default::default() }, &ground(cell(), h, |_| 0.0, |_| None));
        let t = join::set_down(&mut s);
        (rails::under_rails(&s, &t, &[], 0.0), s.scenery)
    };
    for (half, askew) in [(6.5, 0.0), (6.5, 49.0), (3.0, 20.0), (12.0, -49.0)] {
        let ((n, bad), _) = made(half, askew, &cutting);
        assert!(n == 1 && bad.is_empty(), "{half} m each way, {askew} degrees: {n} crossings, {bad:?}");
    }
    let ((_, bad), built) = made(50.0, 0.0, &valley);
    assert!(bad.is_empty() && built.iter().any(|b| b.kind == m7_scene::format::scenery::RAIL_ARCH), "{bad:?}, {built:?}");
}

#[test]
fn a_railway_tunnels_mouth_has_a_wall_on_each_side_that_holds_the_hill() {
    let m = middle(cell());
    // (a cutting 8 m wide into a hill, the tunnel from its end on)
    let hill = |p: P2| Some(20.0 + if p[1] > m[1] + 60.0 { 12.0 } else { (0.8 * ((p[0] - m[0] - 100.0).abs() - 4.0)).clamp(0.0, 12.0) });
    let rail = |id: u64, z: [f64; 2], t: Tags| Line { id, kind: line::RAILWAY, tags: t, cut: [false; 2], pts: z.map(|z| [m[0] + 100.0, m[1] + z].map(|v| (v * 100.0).round() as i32)).to_vec() };
    let lines = vec![rail(1, [0.0, 58.0], Tags::default()), rail(2, [58.0, 140.0], tags(&[(key::OVER, over::TUNNEL)]))];
    let s = joined(&Brick { lines, ..Default::default() }, &ground(cell(), hill, |_| 0.0, |_| None));
    assert_eq!(s.scenery.len(), 1, "one mouth in the open");
    let w: Vec<&Wall> = s.walls.iter().filter(|w| w.kind == wall::RETAINING).collect();
    assert_eq!(w.len(), 2, "{w:?}");
    assert!(w.iter().all(|w| w.pts.iter().all(|p| p[1] < m[1] + 58.0 && ((p[0] - m[0] - 100.0).abs() - 5.3).abs() < 0.1)), "beside the track, before the mouth: {w:?}");
    assert!(w.iter().all(|w| (0..w.pts.len()).all(|i| w.foot[i] < 20.0 && w.top[i] > 21.5)), "{w:?}");
}

/// The wall round a railway tunnel's mouth stands beside a road that passes near it: over the tunnel,
/// or before it.
#[test]
fn a_railway_tunnels_mouth_stands_clear_of_a_road() {
    let m = middle(cell());
    let hill = |p: P2| Some(20.0 + if p[1] > m[1] + 60.0 { 12.0 } else { 0.0 });
    let rail = |id: u64, z: [f64; 2], t: Tags| Line { id, kind: line::RAILWAY, tags: t, cut: [false; 2], pts: z.map(|z| [m[0] + 100.0, m[1] + z].map(|v| (v * 100.0).round() as i32)).to_vec() };
    for z in [61.0, 57.5] {
        let lines = vec![rail(1, [0.0, 58.0], Tags::default()), rail(2, [58.0, 140.0], tags(&[(key::OVER, over::TUNNEL)]))];
        let mut s = joined(&Brick { roads: vec![road([m[0], m[1] + z], 200)], lines, ..Default::default() }, &ground(cell(), hill, |_| 0.0, |_| None));
        let t = join::set_down(&mut s);
        let (_, bad) = rails::under_rails(&s, &t, &[], 0.0);
        assert!(bad.is_empty(), "a road at {z}: {bad:?}");
        let mouth = s.scenery.iter().find(|b| b.kind == m7_scene::format::scenery::PORTAL).expect("a mouth").pts[0];
        assert!((mouth[2] - m[1] - 58.0).abs() < 10.5 && (mouth[2] - m[1] - 58.0).abs() > 0.4, "{mouth:?}");
        assert!(s.railway.iter().flat_map(|l| &l.pts).any(|p| (p[2] - mouth[2]).abs() < 1.0) || mouth[2] < m[1] + 58.0, "the track ends before its tunnel");
        assert!(t.ground_at(mouth[0], mouth[2] - 1.0) < mouth[1] + 0.3, "the ground lies before the mouth");
    }
    // One moved out of the hill stands at the track's height there.
    let slope = |p: P2| Some(20.0 + (0.5 * (p[1] - m[1] - 50.0)).clamp(0.0, 12.0));
    let lines = vec![rail(1, [0.0, 58.0], Tags::default()), rail(2, [58.0, 140.0], tags(&[(key::OVER, over::TUNNEL)]))];
    let s = joined(&Brick { roads: vec![road([m[0], m[1] + 61.0], 200)], lines, ..Default::default() }, &ground(cell(), slope, |_| 0.0, |_| None));
    let mouth = s.scenery[0].pts[0];
    assert!(mouth[2] < m[1] + 57.0 && (mouth[1] - slope([mouth[0], mouth[2]]).unwrap()).abs() < 0.3, "{mouth:?}");
}

#[test]
fn a_stream_goes_under_a_road_in_a_culvert() {
    let m = middle(cell());
    let stream = Line { id: 3, kind: line::STREAM, pts: [[100.0, -50.0], [104.0, 50.0]].map(|p| [m[0] + p[0], m[1] + p[1]].map(|v| (v * 100.0) as i32)).to_vec(), ..Default::default() };
    let made = |r: Road, deep: f64| {
        let valley = |p: P2| Some(20.0 - if (60.0..140.0).contains(&(p[0] - m[0])) { deep } else { 0.0 });
        joined(&Brick { roads: vec![r], lines: vec![stream.clone()], ..Default::default() }, &ground(cell(), valley, |_| 0.0, |_| None)).structures
    };
    let c = made(road(m, 200), 0.0);
    assert_eq!(c.iter().map(|c| (c.kind, c.road, (0.5 * (c.s[0] + c.s[1])).round())).collect::<Vec<_>>(), [(StructKind::Culvert, 0, 102.0)]);
    // Under a bridge it needs none.
    let mut over = road(m, 200);
    let on = over.ways[0].clone();
    over.ways = vec![on.clone(), Stretch { from: 2, tags: tags(&[(key::WIDTH, 600), (key::OVER, over::BRIDGE)]), ..on.clone() }, Stretch { from: 8, ..on }];
    assert_eq!(made(over, 8.0).iter().map(|c| c.kind).collect::<Vec<_>>(), [StructKind::Bridge]);
}

#[test]
fn a_road_over_a_step_in_the_ground_bends_no_tighter_than_a_car_can_follow() {
    let m = middle(cell());
    let s = joined(&Brick { roads: vec![road(m, 200)], ..Default::default() }, &ground(cell(), |p| Some(if p[0] < m[0] + 60.0 { 20.0 } else { 26.0 }), |_| 0.0, |_| None));
    let y: Vec<f64> = s.roads[0].samples.iter().map(|q| q.y).collect();
    let bend = y.windows(3).map(|w| (w[0] - 2.0 * w[1] + w[2]).abs()).fold(0.0, f64::max);
    assert!(bend < 1.0 / 24.0, "a radius of {:.1} m", 1.0 / bend);
    assert!((y[0] - 20.0).abs() < 0.05 && (y[120] - 26.0).abs() < 0.05, "{} {}", y[0], y[120]);
}

/// The lidar's steps in the ground draw no wall: a field's edge is the ground's own shape.
#[test]
fn a_step_in_the_ground_is_no_wall() {
    let m = middle(cell());
    let at = |x: f64, z: f64| [m[0] + x, m[1] + z].map(|v| (v * 100.0).round() as i32);
    let mut g = ground(cell(), |p| Some(if p[1] > m[1] + 36.0 { 21.5 } else { 20.0 }), |_| 0.0, |_| None);
    g.steps = [12.0, 36.0].map(|z| Step { pts: [60.0, 64.0, 68.0].map(|x| at(x, z)).to_vec(), foot: vec![2000; 3], top: vec![2150; 3] }).to_vec();
    let s = joined(&Brick { roads: vec![road(m, 200)], ..Default::default() }, &g);
    assert!(s.walls.is_empty(), "{:?}", s.walls);
}

/// A road high on the hill beside a main road, a lane or its like: its bank ends at the main road's
/// edge, whichever of the two the map holds first.
#[test]
fn a_roads_bank_never_lies_on_another_road() {
    let m = middle(cell());
    let g = ground(cell(), |p| Some(20.0 + (4.0 * (p[1] - m[1] - 5.0)).clamp(0.0, 12.0)), |_| 0.0, |_| None);
    let mut lane = through(1, &(0..=10).map(|i| [m[0] + 20.0 * i as f64, m[1] + 11.0]).collect::<Vec<_>>());
    let mut main = road(m, 200);
    main.ways[0].kind = way::PRIMARY;
    for (kind, first) in [(way::UNCLASSIFIED, 1), (way::UNCLASSIFIED, 30), (way::PRIMARY, 1), (way::PRIMARY, 30)] {
        (lane.ways[0].kind, lane.key) = (kind, first);
        let mut roads = vec![lane.clone(), main.clone()];
        roads.sort_by_key(|r| r.key);
        let mut s = joined(&Brick { roads, ..Default::default() }, &g);
        let t = join::set_down(&mut s);
        let r = s.roads.iter().min_by(|a, b| (a.samples[50].p[1] - m[1]).abs().total_cmp(&(b.samples[50].p[1] - m[1]).abs())).unwrap();
        for q in &r.samples[20..180] {
            for d in [-0.9, 0.0, 0.9].map(|f| f * q.hw[1]) {
                let y = t.level_height(q.p[0] + d * q.n[0], q.p[1] + d * q.n[1], q.y + 0.6);
                assert!((y - q.y).abs() < 0.4, "kind {kind}, {first}: {:.2} m over the road, {d:.1} m from its line", y - q.y);
            }
        }
    }
}

/// A road for cars tilts as the lidar shows its strip, 7 % at most; where its line lies on no strip
/// it is a straight road's crown.
#[test]
fn a_road_tilts_as_its_strip_does() {
    let m = middle(cell());
    let slope = |strip: f64, hill: f64| {
        // (the strip 5 m to each side of the line, the hill beyond it)
        let h = move |p: P2| {
            let d = p[1] - m[1];
            Some(50.0 + strip * d.clamp(-5.0, 5.0) + hill * (d - d.clamp(-5.0, 5.0)))
        };
        let mut r = road(m, 200);
        r.ways[0].kind = way::SECONDARY;
        let s = joined(&Brick { roads: vec![r], ..Default::default() }, &ground(cell(), h, |_| 0.0, |_| None));
        let q = s.roads[0].samples[100];
        q.slope * q.n[1].signum()
    };
    for (strip, hill, is) in [(0.04, 0.5, 0.04), (-0.04, 0.5, -0.04), (0.0, 0.5, 0.0), (0.09, 0.0, 0.07), (0.5, 0.5, 0.0)] {
        let found = slope(strip, hill);
        assert!((found - is).abs() < 0.004, "a strip of {strip} on a hill of {hill}: {found:.3}");
    }
}

/// Two roads that meet on a hillside at a sharp angle are at one height before their paving
/// touches, whichever comes first, and the one that gives way comes back to its own ground.
#[test]
fn roads_are_at_one_height_before_they_meet() {
    let m = middle(cell());
    let g = ground(cell(), |p| Some(50.0 + 0.3 * (p[1] - m[1])), |_| 0.0, |_| None);
    for (kind, first) in [(way::SECONDARY, 1), (way::SECONDARY, 30), (way::RESIDENTIAL, 1), (way::RESIDENTIAL, 30)] {
        let mut lead = road([m[0] - 100.0, m[1]], 200);
        lead.ways[0].kind = way::SECONDARY;
        // (it leaves the other one's point at 100 m, 20 m aside over 80 m)
        let mut r = through(first, &(0..=4).map(|i| [m[0] + 20.0 * i as f64, m[1] + 5.0 * i as f64]).collect::<Vec<_>>());
        r.ways[0].kind = kind;
        let mut roads = vec![lead, r];
        roads.sort_by_key(|r| r.key);
        let s = joined(&Brick { roads, ..Default::default() }, &g);
        let (a, b) = if s.roads[0].samples.len() > s.roads[1].samples.len() { (&s.roads[0], &s.roads[1]) } else { (&s.roads[1], &s.roads[0]) };
        for q in &b.samples {
            let l = a.samples.iter().min_by(|x, y| (x.p[0] - q.p[0]).abs().total_cmp(&(y.p[0] - q.p[0]).abs())).unwrap();
            let apart = (l.p[1] - q.p[1]).abs();
            if apart < l.hw[1] + q.hw[1] {
                assert!((l.y - q.y).abs() < 0.07 * apart + 0.05, "kind {kind}, {first}: {:.2} m apart in height, {apart:.1} m from line to line", l.y - q.y);
            }
        }
        let end = b.samples.iter().max_by(|x, y| x.p[1].total_cmp(&y.p[1])).unwrap();
        assert!((end.y - (50.0 + 0.3 * (end.p[1] - m[1]))).abs() < 0.2, "its far end at {:.2}", end.y);
    }
}

/// A short lane down a hillside from street to street, each street's paving ending where the next one's begins: the lane
/// goes from the height of the one to that of the other as a lane does, with no step, and is at each where it meets it. So does
/// one between the two legs of a hairpin.
#[test]
fn a_lane_between_two_streets_has_no_step() {
    let m = middle(cell());
    let street = |key, pts: &[P2]| {
        let mut r = through(key, pts);
        r.ways[0].kind = way::RESIDENTIAL;
        r
    };
    for (apart, streets, fall, hairpin) in [(9.0, 2, 0.2, false), (8.0, 3, 0.2, false), (9.0, 2, 0.3, false), (9.0, 2, 0.3, true)] {
        let hill = |p: P2| 50.0 - fall * (p[1] - m[1]);
        let g = ground(cell(), |p| Some(hill(p)), |_| 0.0, |_| None);
        let z = |i: usize| m[1] + apart * i as f64;
        let turn = [m[0] + 100.0, m[1] + 0.5 * apart];
        let legs = [[m[0] - 100.0, z(0)], [m[0], z(0)], [turn[0], z(0)], [turn[0] + 5.0, turn[1]], [turn[0], z(1)], [m[0], z(1)], [m[0] - 100.0, z(1)]];
        let mut roads: Vec<_> = if hairpin { vec![street(1, &legs)] } else { (0..streets).map(|i| street(1 + i as u32, &[-100.0, 0.0, 100.0].map(|x| [m[0] + x, z(i)]))).collect() };
        roads.push(street(9, &(0..streets).map(|i| [m[0], z(i)]).collect::<Vec<_>>()));
        let s = joined(&Brick { roads, ..Default::default() }, &g);
        let lane = &s.roads[s.world.roads.iter().position(|r| r.id == 9).unwrap()];
        assert!(steepest(lane) < 0.36, "{streets} streets {apart} m apart, hairpin {hairpin}: {:.2}", steepest(lane));
        for i in 0..streets {
            let q = lane.samples.iter().min_by(|a, b| (a.p[1] - z(i)).abs().total_cmp(&(b.p[1] - z(i)).abs())).unwrap();
            assert!((q.y - hill([m[0], z(i)])).abs() < 0.1, "{streets} streets {apart} m apart, hairpin {hairpin}, at number {i}: {:.2} m off", q.y - hill([m[0], z(i)]));
        }
    }
}

/// Beside a road the terrain cuts a steep bank back: what stood on it goes down with it.
#[test]
fn what_stands_on_a_bank_cut_back_is_set_down_or_left_out() {
    let m = middle(cell());
    // (up to a shelf 12 m over the road, level where they stand: on the bank itself nothing does)
    let bank = |p: P2| 10.0 + (3.0 * (p[1] - m[1] - 7.0)).clamp(0.0, 12.0);
    let mut g = ground(cell(), |p| Some(bank(p)), |_| 0.0, |_| None);
    let at = |x: f64, z: f64| [m[0] + x, m[1] + z];
    g.tops = (0..12).map(|i| { let p = at(60.0 + 6.0 * i as f64, 12.0); Top { i: (p[0] / NODE) as i64, k: (p[1] / NODE) as i64, dm: 40, low: false } }).collect();
    let mut s = joined(&Brick { roads: vec![road(m, 200)], ..Default::default() }, &g);
    let t = SceneTerrain::new(&s);
    let over = |s: &Scene| s.trees.iter().map(|q| q.p[1] as f64 - t.ground_at(q.p[0] as f64, q.p[2] as f64)).fold(0.0, f64::max);
    assert!(over(&s) > 2.0, "no bank is cut back here: {}", over(&s));
    let trees = s.trees.len();
    join::set_down(&mut s);
    assert!(over(&s) < 0.01 && s.trees.len() == trees, "{}", over(&s));
    s.props.push(m7_scene::format::Prop { kind: prop::SPEED_LIMIT, p: [m[0] + 100.0, 50.0, m[1] + 12.0], yaw: 0.0, value: 50.0 });
    let t = join::set_down(&mut s);
    assert!((s.props[0].p[1] - t.height_at(m[0] + 100.0, m[1] + 12.0)).abs() < 1e-9);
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

#[test]
fn a_historic_house_has_walls_of_bare_stone_under_its_own_roof() {
    let m = middle(cell());
    let house = |id, x: f64, t: &[(u8, i32)]| Line { id, tags: tags(t), pts: ring([m[0] + x, m[1]], [m[0] + x + 20.0, m[1] + 16.0]), ..Default::default() };
    let s = joined(&Brick { houses: vec![house(1, 0.0, &[(key::HISTORIC, 1)]), house(2, 100.0, &[])], ..Default::default() }, &ground(cell(), |_| Some(10.0), |_| 0.0, |_| None));
    let stone = |c: [u8; 3]| m7_scene::format::STONE_WALLS.contains(&c);
    assert_eq!(s.buildings.iter().map(|b| (stone(b.wall_rgb), stone(b.roof_rgb))).collect::<Vec<_>>(), [(true, false), (false, false)]);
}

/// A castle or a fort stands as high as the lidar shows it, its wall's top level behind merlons,
/// whatever roof the map gives it; a town's gate or a bell tower the same without merlons, 6 to 7 m high where
/// nothing says how high; a ruin has no roof and low broken walls, as high as the map says where it does.
#[test]
fn a_castle_has_battlements_a_gate_a_level_top_and_a_ruin_a_broken_one() {
    use m7_osm_format::{house, roof as said};
    let m = middle(cell());
    let house = |id, x: f64, kind, t: &[(u8, i32)]| Line { id, kind, tags: tags(t), pts: ring([m[0] + x, m[1]], [m[0] + x + 20.0, m[1] + 16.0]), ..Default::default() };
    let map = Brick { houses: vec![house(1, 0.0, house::STRONGHOLD, &[]), house(2, 100.0, house::STRONGHOLD, &[(key::ROOF, said::GABLE)]), house(3, 200.0, house::RUIN, &[]), house(4, 300.0, house::PLAIN_TOWER, &[]), house(5, 400.0, house::PLAIN_TOWER, &[]), house(6, 500.0, house::RUIN, &[]), house(7, 600.0, house::RUIN, &[(key::HEIGHT, 800)])], ..Default::default() };
    let over = |p: P2| if [0.0, 300.0, 500.0, 600.0].iter().any(|x| (0.0..=20.0).contains(&(p[0] - m[0] - x))) && (0.0..=16.0).contains(&(p[1] - m[1])) { 13.0 } else { 0.0 };
    let s = joined(&map, &ground(cell(), |_| Some(10.0), over, |_| None));
    assert_eq!(s.buildings.iter().map(|b| b.roof).collect::<Vec<_>>(), [roof::BASTION, roof::BASTION, roof::NONE, roof::BASTION, roof::BASTION, roof::NONE, roof::NONE]);
    assert_eq!(s.buildings.iter().map(|b| b.roof_h > 0.0).collect::<Vec<_>>(), [true, true, false, false, false, false, false]);
    let high = |i: usize| s.buildings[i].height;
    assert!((high(0) - 13.0).abs() < 0.3 && (high(3) - 13.0).abs() < 0.3 && (6.0..=7.0).contains(&high(4)), "{} {} {}", high(0), high(3), high(4));
    // (whatever the lidar shows over it)
    let low = |i: usize| (1.6..=3.2).contains(&high(i));
    assert!(low(2) && low(5) && (high(6) - 8.0).abs() < 0.3, "{} {} {}", high(2), high(5), high(6));
    assert!(s.buildings.iter().all(|b| m7_scene::format::STONE_WALLS.contains(&b.wall_rgb)));
}

/// A town's block 60 m by 24 m the map leaves out, a lane beside it.
fn block(top: impl Fn(P2) -> f64, kind: u8) -> (P2, Scene) {
    block_in(&[], top, kind)
}

/// The same, its ground with these areas.
fn block_in(areas: &[Area], top: impl Fn(P2) -> f64, kind: u8) -> (P2, Scene) {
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
    let mut g = ground(cell(), |_| Some(5.0), over, |_| None);
    // (its tops, as the baker finds them: one in 12 m here)
    let tops = (1..5).flat_map(|i| [6.0, 18.0].map(|z| [m[0] + 12.0 * i as f64, m[1] + z]));
    g.tops = tops.map(|p| Top { k: (p[1] / NODE).round() as i64, i: (p[0] / NODE).round() as i64, dm: (over(p) * 10.0) as u32, low: false }).collect();
    g.tops.sort();
    g.areas = areas.to_vec();
    (m, joined(&map, &g))
}

/// Houses come from the map alone: what the lidar shows besides, with a roof's surface or a crown's, has
/// trees at its tops.
#[test]
fn a_block_the_map_leaves_out_has_trees_and_no_house() {
    let crown = |q: P2| 5.0 + 2.5 * (q[0] * 1.3).sin() * (q[1] * 1.1).cos() + 1.5 * (q[0] * 0.7 + q[1] * 1.9).sin();
    let roof = |q: P2| 9.0 - 0.3 * (q[1] - 12.0).abs();
    for (m, s) in [block(roof, land::TOWN), block(crown, land::TOWN)] {
        assert_eq!(s.buildings.len(), 0);
        let on = s.trees.iter().filter(|t| (0.0..=60.0).contains(&(t.p[0] as f64 - m[0])) && (0.0..=24.0).contains(&(t.p[2] as f64 - m[1]))).count();
        assert!(on >= 3, "{on} trees");
    }
}

/// A flat roof the map does not have shows no tops: it is growth all the same, not bare ground.
#[test]
fn something_flat_the_map_leaves_out_has_vegetation() {
    let m = middle(cell());
    let map = Brick { roads: vec![road([m[0] - 60.0, m[1] - 5.0], 200)], ..Default::default() };
    let on = |p: P2| (0.0..=60.0).contains(&(p[0] - m[0])) && (0.0..=24.0).contains(&(p[1] - m[1]));
    let g = ground(cell(), |_| Some(5.0), |p| if on(p) { 6.0 } else { 0.0 }, |p| on(p).then_some(11.0));
    let s = joined(&map, &g);
    let trees = s.trees.iter().filter(|t| on([t.p[0] as f64, t.p[2] as f64])).count();
    assert!(trees >= 15 && trees == s.trees.len(), "{trees} trees of {}", s.trees.len());
    assert!(s.buildings.is_empty());
}

/// An area with houses from the lidar whose outline is a box in the frame, `a` to `b`.
fn area(a: P2, b: P2) -> Area {
    Area { outline: ring(a, b), houses_from_lidar: true }
}

/// A house whose tag says so is a row of houses, in any town; one without the tag is not, and neither is a tall
/// block or a station that has it.
#[test]
fn a_house_that_is_said_to_be_a_row_is_marked() {
    use m7_osm_format::house;
    use m7_scene::format::Marks;
    let m = middle(cell());
    let house = |x: f64, height: i32, kind: u8, rows: &[(u8, i32)]| Line { id: x as u64 + 1, kind, tags: tags(&[&[(key::HEIGHT, height)], rows].concat()), pts: ring([m[0] + x, m[1]], [m[0] + x + 20.0, m[1] + 16.0]), ..Default::default() };
    let rows = [(key::IN_ROWS, 1)];
    let map = Brick { houses: vec![house(0.0, 700, house::HOUSE, &rows), house(45.0, 700, house::HOUSE, &[]), house(90.0, 2000, house::HOUSE, &rows), house(135.0, 700, house::STATION, &rows)], ..Default::default() };
    let s = joined(&map, &ground(cell(), |_| Some(10.0), |_| 0.0, |_| None));
    let mut v: Vec<(f64, Marks)> = s.buildings.iter().map(|b| (b.pts[0][0], b.marks)).collect();
    v.sort_by(|a, b| a.0.total_cmp(&b.0));
    let none = Marks::default();
    assert_eq!(v.into_iter().map(|q| q.1).collect::<Vec<_>>(), [Marks { in_rows: true, ..none }, none, none, none]);
}

/// Where the ground has an area with houses from the lidar its blocks get them, and nothing outside does:
/// a house across the outline goes by its middle.
#[test]
fn an_area_of_the_ground_gets_houses_from_the_lidar() {
    let roof = |q: P2| 9.0 - 0.3 * (q[1] - 12.0).abs();
    let m = middle(cell());
    let at = |a: &Area, kind: u8| {
        let mut v: Vec<P2> = block_in(std::slice::from_ref(a), roof, kind).1.buildings.iter().map(|b| b.pts.iter().fold([0.0; 2], |s, p| [s[0] + (p[0] - m[0]) / 4.0, s[1] + (p[1] - m[1]) / 4.0])).collect();
        v.sort_by(|a, b| a[0].total_cmp(&b[0]).then(a[1].total_cmp(&b[1])));
        v
    };
    let all = at(&area([m[0] - 100.0, m[1] - 100.0], [m[0] + 100.0, m[1] + 100.0]), land::TOWN);
    assert!((8..=24).contains(&all.len()), "{} houses", all.len());
    let half = at(&area([m[0] - 100.0, m[1] - 100.0], [m[0] + 30.0, m[1] + 100.0]), land::TOWN);
    assert_eq!(half, all.iter().copied().filter(|p| p[0] < 30.0).collect::<Vec<_>>());
    assert!(!half.is_empty() && half.len() < all.len());
    assert!(at(&area([m[0] + 500.0, m[1]], [m[0] + 600.0, m[1] + 100.0]), land::TOWN).is_empty());
    assert!(at(&area([m[0] - 100.0, m[1] - 100.0], [m[0] + 100.0, m[1] + 100.0]), land::GRASS).is_empty());
}

/// The houses both bricks make of a block over the line between them (30 m to each side) with this area, a box from
/// the line's point; where each brick's middle of a house lies, from that point.
fn both_sides(whole: [P2; 2]) -> [Vec<(P2, String)>; 2] {
    let a = cell();
    let ([x, z], other) = east_side(a);
    let on = |p: P2| (-30.0..=30.0).contains(&(p[0] - x)) && (0.0..=24.0).contains(&(p[1] - z));
    let map = Brick {
        land: vec![Land { kind: land::TOWN, tags: Tags::default(), rings: vec![ring([x - 200.0, z - 200.0], [x + 200.0, z + 200.0])] }],
        roads: vec![road([x - 100.0, z - 5.0], 200)],
        ..Default::default()
    };
    let parts = shared(&[a, other], &map);
    let maps = [(a, &parts[0]), (other, &parts[1])];
    // (each brick's ground has the part of the area in its cell)
    let part = |c: Cell| {
        let f = frame_of(c);
        let [from, to] = whole.map(|p| [x + p[0], z + p[1]]);
        let cut = Cutter::new(&f, c).ring(&[from, [from[0], to[1]], to, [to[0], from[1]]]);
        (cut.len() >= 3).then(|| Area { outline: cut.iter().map(|p| p.map(|v| (v * 100.0).round() as i32)).collect(), houses_from_lidar: true })
    };
    let grounds = [a, other].map(|c| Ground { areas: part(c).into_iter().collect(), ..ground(c, |_| Some(5.0), |p| if on(p) { 9.0 - 0.3 * (p[1] - z - 12.0).abs() } else { 0.0 }, |_| None) });
    let rims = [Rim::of(a, &grounds[0]), Rim::of(other, &grounds[1])];
    let base = |n: usize| join::Base::new([a, other][n], Records { maps: &maps, ground: &grounds[n], rims: &[&rims[1 - n]], past: Vec::new(), bricks: [a, other].into(), clear: &[], kinds: &[] });
    let edges = [base(0).edge(), base(1).edge()];
    [0, 1].map(|n| {
        let b = base(n);
        let inner = b.inner();
        let middle = |b: &m7_scene::format::Building| {
            let of = |d: usize| b.pts.iter().map(|p| p[d]).fold((f64::MAX, f64::MIN), |m, v| (m.0.min(v), m.1.max(v)));
            [0.5 * (of(0).0 + of(0).1) - x, 0.5 * (of(1).0 + of(1).1) - z]
        };
        let mut v: Vec<(P2, String)> = b.scene(inner, &[&edges[0], &edges[1]]).buildings.iter().map(|b| (middle(b), format!("{b:?}"))).collect();
        v.sort_by(|a, b| a.1.cmp(&b.1));
        v
    })
}

/// An outline over the line between two bricks: each house is one, the same from both, and belongs to one.
#[test]
fn an_area_over_two_bricks_gives_each_house_once() {
    let [one, two] = both_sides([[-100.0, -100.0], [100.0, 100.0]]);
    assert!(one.len() >= 8 && one == two, "{} and {}", one.len(), two.len());
    assert!(one.windows(2).all(|w| w[0].1 != w[1].1));
}

/// An area that lies in the neighbour alone, and reaches further into it than a brick sees: the brick beside it
/// has no part of it, and still gives the houses near the line that the neighbour gives.
#[test]
fn an_area_past_the_line_is_the_same_from_both_bricks() {
    let all = both_sides([[-100.0, -100.0], [100.0, 100.0]])[0].clone();
    let [one, two] = both_sides([[12.0, -100.0], [400.0, 100.0]]);
    assert_eq!(one, two);
    // (the same houses as of an area over both. The floor of those by the outline may differ: the ground between
    // two houses beside a street is cut down to it, and here the house next door is not there)
    let places = |v: &[(P2, String)], from: f64| v.iter().map(|h| h.0).filter(|p| p[0] > from).collect::<Vec<_>>();
    assert_eq!(places(&one, 12.0), places(&all, 12.0));
    let whole = |v: &[(P2, String)]| v.iter().filter(|h| h.0[0] > 14.0).cloned().collect::<Vec<_>>();
    assert!(whole(&one).len() >= 4);
    assert_eq!(whole(&one), whole(&all));
    assert!(!one.is_empty() && one.len() < all.len());
}

/// A long house over the line, its middle further out than the other brick sees the ground: a row from both.
#[test]
fn a_house_whose_middle_lies_past_the_ground_has_its_marks() {
    let a = cell();
    let ([x, z], other) = east_side(a);
    let map = Brick { houses: vec![Line { id: 1, tags: tags(&[(key::HEIGHT, 700), (key::IN_ROWS, 1)]), pts: ring([x - 10.0, z], [x + 260.0, z + 12.0]), ..Default::default() }], ..Default::default() };
    let parts = shared(&[a, other], &map);
    let maps = [(a, &parts[0]), (other, &parts[1])];
    let grounds = [a, other].map(|c| ground(c, |_| Some(5.0), |_| 0.0, |_| None));
    let rims = [Rim::of(a, &grounds[0]), Rim::of(other, &grounds[1])];
    let base = |n: usize| join::Base::new([a, other][n], Records { maps: &maps, ground: &grounds[n], rims: &[&rims[1 - n]], past: Vec::new(), bricks: [a, other].into(), clear: &[], kinds: &[] });
    let edges = [base(0).edge(), base(1).edge()];
    for n in 0..2 {
        let b = base(n);
        let inner = b.inner();
        let s = b.scene(inner, &[&edges[0], &edges[1]]);
        assert_eq!(s.buildings.iter().map(|b| b.marks.in_rows).collect::<Vec<_>>(), [true], "brick {n}");
    }
}

/// Houses at the line between two bricks, one of them across it: both bricks draw each the same way, those
/// that are rows as rows, the one that is not as none.
#[test]
fn a_house_at_the_line_has_the_same_marks_in_both_bricks() {
    use m7_scene::format::Marks;
    let a = cell();
    let ([x, z], other) = east_side(a);
    let house = |id, d: f64| Line { id, tags: tags(if id < 4 { &[(key::HEIGHT, 700), (key::IN_ROWS, 1)] } else { &[(key::HEIGHT, 700)] }), pts: ring([x + d, z], [x + d + 14.0, z + 10.0]), ..Default::default() };
    let map = Brick { houses: vec![house(1, -30.0), house(2, -8.0), house(3, 16.0), house(4, 36.0)], ..Default::default() };
    let parts = shared(&[a, other], &map);
    let maps = [(a, &parts[0]), (other, &parts[1])];
    let grounds = [a, other].map(|c| ground(c, |_| Some(5.0), |_| 0.0, |_| None));
    let rims = [Rim::of(a, &grounds[0]), Rim::of(other, &grounds[1])];
    let base = |n: usize| join::Base::new([a, other][n], Records { maps: &maps, ground: &grounds[n], rims: &[&rims[1 - n]], past: Vec::new(), bricks: [a, other].into(), clear: &[], kinds: &[] });
    let edges = [base(0).edge(), base(1).edge()];
    // (by where they stand, from the line)
    let houses = |n: usize| {
        let b = base(n);
        let inner = b.inner();
        let s = b.scene(inner, &[&edges[0], &edges[1]]);
        let mut v: Vec<(i64, Marks)> = s.buildings.iter().map(|b| (b.pts.iter().map(|p| (p[0] - x).round() as i64).min().unwrap(), b.marks)).collect();
        v.sort_by_key(|h| h.0);
        v
    };
    let (one, two) = (houses(0), houses(1));
    assert_eq!(one.iter().map(|h| h.0).collect::<Vec<_>>(), [-30, -8, 16, 36]);
    assert_eq!(one, two);
    assert!(one[..3].iter().all(|(_, m)| *m == Marks { in_rows: true, ..Marks::default() }));
    assert_eq!(one[3].1, Marks::default());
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

/// Two bricks side by side, each from the parts of a map and of a ground that both have, and the
/// pieces of junctions each made for both.
fn side_by_side(c: [Cell; 2], map: &Brick, h: impl Fn(P2) -> Option<f64> + Copy) -> ([Scene; 2], [Vec<join::Piece>; 2]) {
    side_by_side_of(c, shared(&c, map), h)
}

/// The same from each brick's own map.
fn side_by_side_of(c: [Cell; 2], maps: Vec<Brick>, h: impl Fn(P2) -> Option<f64> + Copy) -> ([Scene; 2], [Vec<join::Piece>; 2]) {
    let maps = [(c[0], &maps[0]), (c[1], &maps[1])];
    let grounds = c.map(|c| ground(c, h, |_| 0.0, |_| None));
    let rims = [0, 1].map(|i| Rim::of(c[i], &grounds[i]));
    let held = [[&rims[1]], [&rims[0]]];
    let base = |i: usize| join::Base::new(c[i], Records { maps: &maps, ground: &grounds[i], rims: &held[i], past: Vec::new(), bricks: c.into(), clear: &[], kinds: &[] });
    let (a, b) = (base(0), base(1));
    let edge = [a.edge(), b.edge()];
    let both: [&[join::Piece]; 2] = [&edge[0], &edge[1]];
    let (ia, ib) = (a.inner(), b.inner());
    // (with only the pieces the one beside it holds a part of, the same scene)
    let (sa, sb) = (a.shared(c[1]), b.shared(c[0]));
    let less = [base(0).scene(ia.clone(), &[&edge[0], &sb]), base(1).scene(ib.clone(), &[&sa, &edge[1]])];
    let made = [a.scene(ia, &both), b.scene(ib, &both)];
    assert!(less == made, "a brick needs only the shared pieces of the one beside it");
    (made, edge)
}

/// Both bricks at an edge have the same road, the same ground and the same houses there.
#[test]
fn two_bricks_agree_where_they_meet() {
    let a = cell();
    let ([x, z], other) = east_side(a);
    let h = |p: P2| Some(50.0 + 3.0 * (p[0] * 0.01).sin() + 2.0 * (p[1] * 0.013).cos());
    let r = road([x - 200.0, z], 400);
    let map = Brick { roads: vec![r], houses: vec![Line { id: 9, pts: ring([x - 6.0, z + 10.0], [x + 8.0, z + 20.0]), ..Default::default() }], ..Default::default() };
    let ([p, q], _) = side_by_side([a, other], &map, h);
    assert_eq!(p.buildings.len(), 1);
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

/// A hairpin whose bend lies far in the one brick, its two legs over the line on a steep hill: the
/// other brick has the same ground between them.
#[test]
fn a_hairpins_legs_shape_the_same_ground_in_two_bricks() {
    let a = cell();
    let ([x, z], other) = east_side(a);
    let h = |p: P2| Some(50.0 + 0.6 * (p[1] - z));
    let leg = |z: f64, i: std::ops::Range<i32>| i.map(move |i| [x - 200.0 + 20.0 * i as f64, z]).collect::<Vec<P2>>();
    let mut pts = leg(z - 12.0, 0..18);
    pts.extend([[x + 155.0, z - 9.0], [x + 162.0, z], [x + 155.0, z + 9.0]]);
    pts.extend(leg(z + 12.0, 0..18).into_iter().rev());
    let ([p, q], _) = side_by_side([a, other], &Brick { roads: vec![through(7, &pts)], ..Default::default() }, h);
    let (t, w) = (SceneTerrain::new(&p), SceneTerrain::new(&q));
    for (i, k) in (-6..=6).flat_map(|i| (-14..=14).map(move |k| (i, k))) {
        let at = [x + 3.0 * i as f64, z + k as f64];
        let (u, v) = (t.height_at_bare(at[0], at[1]), w.height_at_bare(at[0], at[1]));
        assert!((u - v).abs() < 1e-3, "{u} and {v} at {} m past the line, {k} m from the middle", 3 * i);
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
    let ([p, q], edge) = side_by_side([a, other], &map, h);
    let mut made: Vec<_> = edge.iter().flatten().map(|p| p.square).collect();
    let all = made.len();
    made.sort();
    made.dedup();
    assert!(all > 4 && made.len() == all, "{all} pieces of {} squares", made.len());
    // Near the line both have the same patches.
    let near = |s: &Scene| s.patches.iter().filter(|p| p.x0 < x + 10.0 && p.x0 + 48.0 > x - 10.0).cloned().collect::<Vec<_>>();
    assert!(!near(&p).is_empty() && near(&p) == near(&q));
    let (t, w) = (SceneTerrain::new(&p), SceneTerrain::new(&q));
    // (one copy of each in memory, whoever holds it)
    assert!(near(&p).iter().zip(near(&q)).all(|(a, b)| std::sync::Arc::ptr_eq(a, &b)));
    assert!(p.patches.iter().zip(t.patches()).all(|(a, b)| std::ptr::eq(&**a, b)));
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

/// The coarse model's posts, thirty metres apart, carry the shore's height far out.
#[test]
fn unmeasured_ground_beyond_the_coasts_line_is_sea_however_high_the_coarse_model_has_it() {
    let m = middle(cell());
    let g = ground_with(cell(), |p| (p[1] < m[1] + 10.0).then_some(if p[1] < m[1] { 3.0 } else { -0.4 }), |_| 0.0, |_| None, |_| 6.0);
    let s = joined(&Brick { lines: vec![coast(m)], ..Default::default() }, &g);
    let t = SceneTerrain::new(&s);
    assert!(t.ground_at(m[0], m[1] + 40.0) < 0.0, "{}", t.ground_at(m[0], m[1] + 40.0));
}

/// The map's coast ends where its extract does, and the lidar too: the hills beyond are no sea.
#[test]
fn unmeasured_hills_past_the_end_of_the_coasts_line_stay_dry() {
    let m = middle(cell());
    let to = |x: f64| [[-5000.0, 0.0], [x, 0.0]].map(|p| [m[0] + p[0], m[1] + p[1]].map(|v| (v * 100.0) as i32)).to_vec();
    let line = Line { pts: to(200.0), ..coast(m) };
    // (sea to the south, hills to the north from the shore up, nothing measured east of 150 m)
    let hill = |p: P2| (0.3 * (m[1] - p[1])).max(0.0);
    let g = ground_with(cell(), |p| (p[0] < m[0] + 150.0).then_some(if p[1] < m[1] { hill(p) } else { -0.4 }), |_| 0.0, |_| None, hill);
    let s = joined(&Brick { lines: vec![line], ..Default::default() }, &g);
    let t = SceneTerrain::new(&s);
    let (dry, sea) = ([m[0] + 400.0, m[1] - 300.0], [m[0] + 400.0, m[1] + 100.0]);
    assert!((t.ground_at(dry[0], dry[1]) - 90.0).abs() < 1.0, "{}", t.ground_at(dry[0], dry[1]));
    assert!(t.ground_at(sea[0], sea[1]) < 0.0);
}

/// A bed between two bricks, its shore too far off for the second to know of it.
#[test]
fn a_bed_is_as_deep_in_both_bricks_at_their_line() {
    let a = cell();
    let ([x, z], other) = east_side(a);
    let shore = x - 100.0;
    let north = Line { kind: line::COAST, pts: [[shore, z + 5000.0], [shore, z - 5000.0]].map(|p| p.map(|v| (v * 100.0) as i32)).to_vec(), ..Default::default() };
    let ([p, q], _) = side_by_side([a, other], &Brick { lines: vec![north], ..Default::default() }, |p| (p[0] < shore).then_some(3.0));
    let (t, w) = (SceneTerrain::new(&p), SceneTerrain::new(&q));
    for k in -20..20 {
        let at = [x, z + 5.0 * k as f64];
        let (u, v) = (t.ground_at(at[0], at[1]), w.ground_at(at[0], at[1]));
        assert!(u < -1.0 && (u - v).abs() < 1e-5, "{u} and {v} at {at:?}");
    }
}

/// From far, what no brick measured is the sea's bed on the water side of the coast alone:
/// inland it is left to the panorama.
#[test]
fn a_gap_inland_of_a_coast_is_no_sea_from_far() {
    let map = Brick { lines: vec![coast([0.0, 0.0])], ..Default::default() };
    // (a rock far out: the window goes as far as what was measured)
    let nodes = Nodes::of([-40, -40, 40, 40], |i, k| (k < 0 && !(i.abs() < 9 && (-30..-12).contains(&k)) || (i, k) == (39, 39)).then_some(5000));
    let c = join::coarse(cell(), &[(cell(), &map)], &Far { nodes, ..Default::default() }, &[], &[], &[], |_| None);
    let at = |i: i64, k: i64| c.far.h[(k * 16 - c.far.z0 as i64) as usize / 16 * c.far.nx + (i * 16 - c.far.x0 as i64) as usize / 16];
    assert!(at(0, -20).is_nan(), "{}", at(0, -20));
    assert!(at(0, 20) < 0.0, "{}", at(0, 20));
}

/// What two bricks show from far, put side by side: a lake over both has one level.
#[test]
fn a_lake_over_two_bricks_is_one_from_far() {
    let lake = m7_osm_format::Water { id: 5, tags: Tags::default(), rings: vec![ring([-400.0, -400.0], [400.0, 400.0])] };
    let map = Brick { waters: vec![lake], ..Default::default() };
    let part = |i0: i64, surface: i32| Far { nodes: Nodes::of([i0, -40, i0 + 39, 39], |i, k| Some(if i.abs() < 26 && k.abs() < 26 { surface } else { 9000 })), ..Default::default() };
    let (a, b) = (part(-40, 6402), part(0, 6398));
    let of = |a, b| join::coarse(cell(), &[(cell(), &map)], a, &[b], &[], &[], |id| join::Lake::of(&[(cell(), &map)], id)?.level(a));
    let (a, b) = (of(&a, &b), of(&b, &a));
    let (list, water) = join::waters(&[&a, &b]);
    assert_eq!(list.iter().map(|w| w.level).collect::<Vec<_>>(), [64.0]);
    let far = join::merged([&a.far, &b.far].into_iter());
    assert_eq!((far.nx, far.nz, water.nx), (82, 82, 82));
    let wet = water.h.iter().filter(|v| **v == 1.0).count();
    assert!((2300..2700).contains(&wet), "{wet} cells of about 2,500");
    assert!(water.h.iter().zip(&far.h).all(|(w, h)| if *w > 0.0 { *h <= 63.0 } else { h.is_nan() || *h == 90.0 || (*h - 64.0).abs() < 0.1 }));
}

/// A lake is water to its shore, as the sea is: its surface and its shallows are drawn there.
#[test]
fn a_lake_is_water_on_the_ground_too() {
    let [x, z] = middle(cell());
    let map = Brick { waters: vec![Water { id: 5, tags: Tags::default(), rings: vec![ring([x - 100.0, z - 60.0], [x + 100.0, z + 60.0])] }], ..Default::default() };
    let s = joined(&map, &ground(cell(), |p| Some(if (p[0] - x).abs() <= 101.0 && (p[1] - z).abs() <= 61.0 { 65.0 } else { 66.0 }), |_| 0.0, |_| None));
    let at = |dx: f64| s.cover.at(x + dx, z);
    assert_eq!([0.0, 60.0, 92.0].map(at), [Cover::Sea; 3]);
    assert_ne!(at(110.0), Cover::Sea);
}

/// The outline is a drawing: a harbour at the lake's level that opens on it is part of it, a mole
/// within it stands dry, and so does a pond behind a bank.
#[test]
fn a_lakes_shore_is_where_the_ground_rises_from_its_level() {
    let [x, z] = middle(cell());
    let map = Brick { waters: vec![Water { id: 5, tags: Tags::default(), rings: vec![ring([x - 100.0, z - 60.0], [x + 100.0, z + 60.0])] }], ..Default::default() };
    let within = |p: P2, b: [f64; 4]| (b[0]..=b[1]).contains(&(p[0] - x)) && (b[2]..=b[3]).contains(&(p[1] - z));
    // (the lake, its harbour 100 to 140 m east, a mole, a pond)
    let low = move |p: P2| within(p, [-101.0, 101.0, -61.0, 61.0]) && !within(p, [40.0, 50.0, -20.0, 20.0]) || within(p, [99.0, 140.0, -10.0, 10.0]) || within(p, [120.0, 140.0, 20.0, 40.0]);
    let s = joined(&map, &ground(cell(), move |p| Some(if low(p) { 65.0 } else { 66.5 }), |_| 0.0, |_| None));
    let t = SceneTerrain::new(&s);
    let at = |dx: f64, dz: f64| (s.cover.at(x + dx, z + dz) == Cover::Sea, t.height_at_bare(x + dx, z + dz) < 65.0);
    assert_eq!(at(0.0, 0.0), (true, true), "the lake");
    assert_eq!(at(125.0, 0.0), (true, true), "the harbour");
    assert_eq!(at(45.0, 0.0), (false, false), "the mole");
    assert_eq!(at(130.0, 30.0), (false, false), "the pond");
}

/// What crosses the line between two bricks: a road, a railway's bridge, walls, a track, a lake, woods.
fn across(x: f64, z: f64) -> Brick {
    let line = |id, kind, t: &[(u8, i32)], pts: &[P2]| Line { id, kind, tags: tags(t), pts: pts.iter().map(|p| p.map(|v| (v * 100.0).round() as i32)).collect(), ..Default::default() };
    let mut under = through(9, &[[x - 90.0, z], [x + 40.0, z - 160.0], [x - 60.0, z - 260.0], [x + 60.0, z - 290.0]]);
    let on = under.ways[0].clone();
    under.ways = vec![on.clone(), Stretch { from: 1, id: 90, tags: tags(&[(key::OVER, over::TUNNEL)]), ..on.clone() }, Stretch { from: 2, id: 91, ..on }];
    Brick {
        roads: vec![through(7, &[[x - 333.0, z + 7.0], [x - 90.0, z], [x + 310.0, z + 21.0]]), under],
        houses: vec![line(9, 0, &[], &[]), line(10, 0, &[], &[])].into_iter().zip([[x - 6.0, z + 30.0], [x - 30.0, z + 60.0]]).map(|(l, p)| Line { pts: ring(p, [p[0] + 25.0, p[1] + 14.0]), ..l }).collect(),
        barriers: vec![line(20, barrier::WALL, &[], &[[x - 70.0, z + 90.0], [x + 33.0, z + 95.0], [x - 40.0, z + 120.0]])],
        lines: vec![line(30, line::RAILWAY, &[(key::OVER, over::BRIDGE)], &[[x - 45.0, z - 80.0], [x + 55.0, z - 85.0]]), line(31, line::RAILWAY, &[], &[[x + 55.0, z - 85.0], [x + 300.0, z - 90.0]])],
        paths: vec![line(40, way::TRACK, &[], &[[x - 100.0, z + 150.0], [x + 100.0, z + 157.0]])],
        waters: vec![Water { id: 5, tags: Tags::default(), rings: vec![ring([x - 40.0, z + 200.0], [x + 45.0, z + 260.0])] }],
        land: vec![
            Land { kind: land::TREES, tags: Tags::default(), rings: vec![ring([x - 200.0, z - 200.0], [x + 200.0, z + 200.0])] },
            Land { kind: land::ORCHARD, tags: Tags::default(), rings: vec![ring([x - 90.0, z + 300.0], [x + 95.0, z + 360.0])] },
            Land { kind: land::SQUARE, tags: Tags::default(), rings: vec![ring([x - 30.0, z - 30.0], [x + 20.0, z - 10.0])] },
        ],
        ..Default::default()
    }
}

/// Everything in a scene as text, to compare; its place in the list apart.
fn said(s: &Scene) -> Vec<(&'static str, String)> {
    let all = |v: Vec<String>| {
        let mut v = v;
        v.sort();
        v.join("\n")
    };
    macro_rules! of {
        ($($f:ident),*) => { vec![$((stringify!($f), all(s.$f.iter().map(|v| format!("{v:?}")).collect()))),*] };
    }
    let mut out = of!(roads, structures, patches, islands, paint, buildings, walls, railway, minor, scenery, trees, rails);
    out.push(("ground", format!("{:?}", s.grid.fine)));
    out.push(("cover", format!("{:?}", s.cover.cells)));
    out
}

/// A brick read from the parts that it and its neighbours have is the one read from whole shapes,
/// in whatever order the parts come.
#[test]
fn cut_shapes_are_whole_again_in_any_order() {
    let a = cell();
    let ([x, z], other) = east_side(a);
    let h = |p: P2| Some(50.0 + 3.0 * (p[0] * 0.01).sin() + 2.0 * (p[1] * 0.013).cos());
    let map = across(x, z);
    let parts = shared(&[a, other], &map);
    let grounds = [a, other].map(|c| ground(c, h, |_| 0.0, |_| None));
    let rim = Rim::of(other, &grounds[1]);
    let rims = [&rim];
    let made = |maps: &[(Cell, &Brick)]| {
        let of = |c: Cell, g: usize| join::Base::new(c, Records { maps, ground: &grounds[g], rims: if g == 0 { &rims } else { &[] }, past: Vec::new(), bricks: [a, other].into(), clear: &[], kinds: &[] });
        let base = of(a, 0);
        let edge = base.edge();
        let inner = base.inner();
        said(&base.scene(inner, &[&edge]))
    };
    let whole = made(&[(a, &map), (other, &Brick::default())]);
    let one = made(&[(a, &parts[0]), (other, &parts[1])]);
    let two = made(&[(other, &parts[1]), (a, &parts[0])]);
    for (w, (o, t)) in whole.iter().zip(one.iter().zip(&two)) {
        assert!(!w.1.is_empty() || w.0 == "rails" || w.0 == "islands" || w.0 == "trees", "{}: none", w.0);
        assert!(o.1 == t.1, "{}: another order, another brick", w.0);
        assert!(w.1 == o.1, "{}: whole\n{:.1500}\nand from its parts\n{:.1500}", w.0, w.1, o.1);
    }
}

/// A bridge that leaves the brick is read on until its end is there, and the ground it ends on.
#[test]
fn a_long_bridge_is_followed_to_its_end() {
    let a = cell();
    let ([x, z], b) = east_side(a);
    let f = frame_of(a);
    let (mut far, mut c) = (x, b);
    while c == b {
        far += 10.0;
        c = f.cell(far, z, a.level);
    }
    let mut r = through(7, &[[x - 200.0, z], [x - 100.0, z], [far + 300.0, z], [far + 400.0, z]]);
    let on = r.ways[0].clone();
    r.ways = vec![on.clone(), Stretch { from: 1, tags: tags(&[(key::OVER, over::BRIDGE)]), ..on.clone() }, Stretch { from: 2, ..on }];
    let parts = shared(&[a, b, c], &Brick { roads: vec![r], ..Default::default() });
    let at_hand = [(a, &parts[0]), (b, &parts[1])];
    let more = join::further(a, &at_hand);
    assert!(more.contains(&c), "{more:?}");
    let all = [at_hand[0], at_hand[1], (c, &parts[2])];
    assert!(join::further(a, &all).iter().all(|m| *m != c) && join::leans_on(a, &all).contains(&c));
}

/// A road's tunnel that ends in a brick far off, at a place the lidar left out: the coarse model has
/// the ground there, for this brick as for that one.
#[test]
fn a_tunnel_ends_on_the_coarse_ground_of_a_brick_far_off() {
    let a = cell();
    let ([x, z], b) = east_side(a);
    let mut r = through(7, &[[x - 1200.0, z], [x - 1000.0, z], [x + 1000.0, z], [x + 1200.0, z]]);
    let on = r.ways[0].clone();
    r.ways = vec![on.clone(), Stretch { from: 1, tags: tags(&[(key::OVER, over::TUNNEL)]), ..on.clone() }, Stretch { from: 2, ..on }];
    let parts = shared(&[a, b], &Brick { roads: vec![r], ..Default::default() });
    let h = |p: P2| if p[0] < x + 900.0 { 90.0 } else { 40.0 };
    let measured = |p: P2| (p[0] < x + 900.0 || p[0] > x + 1300.0).then(|| h(p));
    let (ga, gb) = (ground(a, |p| Some(h(p)), |_| 0.0, |_| None), ground_with(b, measured, |_| 0.0, |_| None, h));
    let maps = [(a, &parts[0]), (b, &parts[1])];
    assert!(join::leans_on(a, &maps).contains(&b));
    let rim = join::Rim::of(a, &gb);
    let past = vec![std::sync::Arc::new(gb)];
    let base = join::Base::new(a, Records { maps: &maps, ground: &ga, rims: &[&rim], past, bricks: [a, b].into(), clear: &[], kinds: &[] });
    let edge = base.edge();
    let inner = base.inner();
    let s = base.scene(inner, &[&edge]);
    let q = s.roads[0].samples.iter().find(|q| (q.p[0] - x).abs() < 0.6).unwrap();
    assert!((q.y - 65.0).abs() < 1.0, "half way between 90 m and 40 m, not {}", q.y);
}

/// A bore over the line between two bricks whose road ends at its mouth, in the one brick: the other reads the
/// roads that go on from there too, and both have it at one height. So they do where what goes on is a second
/// bore with a road of its own, and where two roads begin at the mouth. The bore, or the two as one, runs
/// straight from the one mouth to the other; from a bridge's deck where one ends at the mouth, and past a road
/// too short to have a height of its own.
#[test]
fn a_bore_whose_road_ends_at_its_mouth_is_at_one_height_in_both_bricks() {
    let a = cell();
    let ([x, z], b) = east_side(a);
    let bore = |id: u32, from: f64, to: f64| {
        let mut r = through(id, &[[from, z], [0.5 * (from + to), z], [to, z]]);
        r.ways[0].tags = tags(&[(key::OVER, over::TUNNEL)]);
        r
    };
    let open = |id: u32, pts: &[P2]| through(id, pts);
    let h = |p: P2| if p[0] < x - 300.0 { 90.0 } else if p[0] < x + 250.0 { 120.0 } else { 40.0 };
    let west = open(1, &[[x - 1200.0, z], [x - 1100.0, z], [x - 1000.0, z]]);
    let one = vec![west.clone(), bore(2, x - 1000.0, x + 300.0), open(3, &[[x + 300.0, z], [x + 400.0, z], [x + 500.0, z]])];
    let two = vec![west.clone(), bore(2, x - 1000.0, x + 300.0), bore(3, x + 300.0, x + 700.0), open(4, &[[x + 700.0, z], [x + 800.0, z], [x + 900.0, z]])];
    let fork = [&one[..], &[open(5, &[[x + 300.0, z], [x + 380.0, z + 60.0], [x + 460.0, z + 120.0]])]].concat();
    let three = vec![west.clone(), bore(2, x - 1000.0, x + 300.0), bore(3, x + 300.0, x + 310.0), bore(6, x + 310.0, x + 700.0), two[3].clone()];
    let stub = vec![west.clone(), bore(2, x - 1000.0, x + 300.0), open(3, &[[x + 300.0, z], [x + 304.5, z], [x + 309.0, z]]), open(4, &[[x + 309.0, z], [x + 400.0, z], [x + 500.0, z]])];
    // (a bridge at 90 m over a valley at 60 m, and the bore after it on the same road)
    let mut over = through(2, &[[x - 1100.0, z], [x - 1000.0, z], [x + 300.0, z]]);
    let way = over.ways[0].clone();
    over.ways = vec![Stretch { tags: tags(&[(key::OVER, over::BRIDGE)]), ..way.clone() }, Stretch { from: 1, tags: tags(&[(key::OVER, over::TUNNEL)]), ..way }];
    let deck = vec![open(1, &[[x - 1200.0, z], [x - 1150.0, z], [x - 1100.0, z]]), over, two[2].clone(), two[3].clone()];
    // (from 90 m to 40 m over 1,300 m or 1,700 m: the height at the line, 1,000 m in, and where the first bore ends)
    let (short, long) = ([90.0 - 50.0 * 1000.0 / 1300.0, 40.0], [90.0 - 50.0 * 1000.0 / 1700.0, 90.0 - 50.0 * 1300.0 / 1700.0]);
    for (name, roads, by_hand) in [("one", one, short), ("two", two, long), ("fork", fork, short), ("three", three, long), ("stub", stub, short), ("deck", deck, long)] {
        let valley = |p: P2| name == "deck" && (x - 1095.0..x - 1000.5).contains(&p[0]);
        let h = |p: P2| if valley(p) { 60.0 } else { h(p) };
        let flat = |p: P2| valley(p).then_some(90.0);
        let parts = shared(&[a, b], &Brick { roads, ..Default::default() });
        let maps = [(a, &parts[0]), (b, &parts[1])];
        let grounds = [a, b].map(|c| ground(c, |p| Some(h(p)), |_| 0.0, flat));
        let at = |i: usize| {
            let c = [a, b];
            assert!(join::leans_on(c[i], &maps).contains(&c[1 - i]), "{name}: {i}");
            let rim = Rim::of(c[1 - i], &grounds[1 - i]);
            let past = vec![std::sync::Arc::new(ground(c[1 - i], |p| Some(h(p)), |_| 0.0, flat))];
            let base = join::Base::new(c[i], Records { maps: &maps, ground: &grounds[i], rims: &[&rim], past, bricks: [a, b].into(), clear: &[], kinds: &[] });
            let (edge, inner) = (base.edge(), base.inner());
            let s = base.scene(inner, &[&edge]);
            let near = |x: f64| s.roads.iter().flat_map(|r| &r.samples).filter(|q| (q.p[1] - z).abs() < 0.5).min_by(|q, r| (q.p[0] - x).abs().total_cmp(&(r.p[0] - x).abs())).unwrap().y;
            [0.0, 295.0, 305.0].map(|d| near(x + d))
        };
        let (p, q) = (at(0), at(1));
        assert!(p.iter().zip(&q).all(|(p, q)| (p - q).abs() < 0.01), "{name}: {p:?} and {q:?}");
        println!("{name}: {p:?}, by hand {by_hand:?}");
        assert!([0, 1, 1].iter().zip(&p).all(|(k, p)| (p - by_hand[*k]).abs() < 0.5), "{name}: {p:?}, not {by_hand:?}");
    }
}

/// A street that comes round and passes in a tunnel under itself: a car stands on either, and the
/// ground over the bore is the street above.
#[test]
fn a_street_that_passes_under_itself_has_both_its_heights() {
    let m = middle(cell());
    // (level at 100 m where it goes first, down to 88 m on its way round, and through the hill at 88 m)
    let hill = |p: P2| {
        let (x, z) = (p[0] - m[0], p[1] - m[1]);
        Some(if x > 50.0 { 100.0 - 12.0 * ((z - 20.0) / 100.0).clamp(0.0, 1.0) } else if z.abs() < 40.0 { 100.0 } else { 88.0 })
    };
    let round = [[-100.0, 0.0], [0.0, 0.0], [100.0, 0.0], [100.0, 130.0], [0.0, 130.0], [0.0, 60.0], [0.0, -60.0], [0.0, -140.0]];
    let mut r = through(7, &round.map(|p| [m[0] + p[0], m[1] + p[1]]));
    let of = |from: u32, t: &[(u8, i32)]| Stretch { from, id: 7 + from as u64, kind: way::RESIDENTIAL, tags: tags(&[&[(key::WIDTH, 600)], t].concat()) };
    r.ways = vec![of(0, &[]), of(5, &[(key::OVER, over::TUNNEL)]), of(6, &[])];
    let s = joined(&Brick { roads: vec![r], ..Default::default() }, &ground(cell(), hill, |_| 0.0, |_| None));
    let t = m7_scene::SceneTerrain::new(&s);
    let near = |a: usize, b: usize| s.roads[0].samples[a..b].iter().min_by(|q, r| (q.p[0] - m[0]).hypot(q.p[1] - m[1]).total_cmp(&(r.p[0] - m[0]).hypot(r.p[1] - m[1]))).unwrap().y;
    let (over, under) = (near(0, 200), near(400, s.roads[0].samples.len()));
    assert!((over - 100.0).abs() < 0.5 && (under - 88.0).abs() < 1.5, "{over} over {under}");
    // (on the street above, and beside it, where the hill is as high)
    for (x, z) in [(0.0, 0.0), (1.5, 1.5), (-2.0, 1.0), (2.5, -2.5), (0.0, 6.0), (1.0, -7.0), (-1.0, 12.0)] {
        let on = |y: f64| t.level_height(m[0] + x, m[1] + z, y + 0.3);
        assert!((on(over) - over).abs() < 0.3 && (on(under) - under).abs() < 0.3, "({x}, {z}): {} and {}, not {over} and {under}", on(over), on(under));
    }
}

/// A street over a tunnel less than a whole bore up keeps its own height, for the eye and the wheels: the bore is as
/// high as there is room for under its lowest place, less the roof.
#[test]
fn a_street_close_over_a_tunnel_stays_where_it_is() {
    let m = middle(cell());
    let bore = |up: f64| {
        let mut r = road(m, 400);
        let way = r.ways[0].clone();
        r.ways = vec![way.clone(), Stretch { from: 5, tags: tags(&[(key::OVER, over::TUNNEL)]), ..way.clone() }, Stretch { from: 15, ..way.clone() }];
        // (across it, half way along)
        let mut o = through(8, &(0..=6).map(|i| [m[0] + 200.0, m[1] - 60.0 + 20.0 * i as f64]).collect::<Vec<_>>());
        o.ways[0].id = 77;
        o.ways[0].kind = way::RESIDENTIAL;
        let hill = |p: P2| if (m[0] + 102.0..m[0] + 298.0).contains(&p[0]) { 10.0 + up } else { 10.0 };
        let s = joined(&Brick { roads: vec![r, o], ..Default::default() }, &ground(cell(), |p| Some(hill(p)), |_| 0.0, |_| None));
        let t = SceneTerrain::new(&s);
        let street = s.roads.iter().find(|r| r.osm == [77]).unwrap();
        for q in &street.samples {
            for d in [-q.hw[0] + 0.1, 0.0, q.hw[1] - 0.1] {
                let y = q.y - q.crown * d.abs() + q.slope * d;
                let car = t.level_height_bare(q.p[0] + d * q.n[0], q.p[1] + d * q.n[1], y + 0.3);
                assert!((car - y).abs() < 0.05, "{up} m up, {:.0} m along, {d:.1} across: a car stands {:.2} m off", q.s, car - y);
            }
        }
        let bores: Vec<f64> = s.structures.iter().filter(|g| g.kind == StructKind::Tunnel).map(|g| g.height).collect();
        assert_eq!(bores.len(), 1);
        bores[0]
    };
    let low = bore(3.5);
    assert!((2.6..3.0).contains(&low), "{low}");
    assert_eq!(bore(9.0), 5.0);
}

/// A house on the hill over a tunnel takes nothing of the road under it.
#[test]
fn a_house_over_a_tunnel_leaves_its_road_as_wide_as_it_is() {
    let m = middle(cell());
    let mut r = road(m, 400);
    let way = r.ways[0].clone();
    r.ways = vec![way.clone(), Stretch { from: 5, tags: tags(&[(key::WIDTH, 600), (key::OVER, over::TUNNEL)]), ..way.clone() }, Stretch { from: 15, ..way }];
    let house = Line { id: 9, pts: ring([m[0] + 190.0, m[1] - 5.0], [m[0] + 210.0, m[1] + 1.0]), ..Default::default() };
    let hill = |p: P2| if (m[0] + 102.0..m[0] + 298.0).contains(&p[0]) { 30.0 } else { 10.0 };
    let s = joined(&Brick { roads: vec![r], houses: vec![house], ..Default::default() }, &ground(cell(), |p| Some(hill(p)), |_| 0.0, |_| None));
    assert_eq!((s.structures.len(), s.buildings.len()), (1, 1));
    // (and its floor goes from wall to wall)
    let bore = &s.structures[0];
    assert!(s.roads[0].samples.iter().filter(|q| q.s >= bore.s[0] && q.s <= bore.s[1]).all(|q| [0, 1].iter().all(|k| q.hw[*k] + q.verge > bore.half[*k] - 0.01)));
    assert!(s.roads[0].samples.iter().all(|q| q.hw.iter().all(|h| (h - 3.0).abs() < 0.01)), "{:?}", s.roads[0].samples.iter().map(|q| q.hw).fold([9.0f64; 2], |a, b| [0, 1].map(|k| a[k].min(b[k]))));
}

/// A main road goes over to the middle of what the houses leave, as a street does, and gently, one way or both; a
/// motorway's line stays, and that of a one-way road that has another beside it: the other carriageway, a slip road.
#[test]
fn a_main_road_goes_round_a_house_beside_it() {
    let m = middle(cell());
    // (`beside`: the way that another road goes, 10 m off on the free side)
    let of = |kind: u8, more: &[(u8, i32)], beside: Option<[f64; 2]>| {
        let mut r = road(m, 400);
        r.ways[0].kind = kind;
        r.ways[0].tags = tags(&[&[(key::WIDTH, 700)], more].concat());
        let more = beside.map(|d| {
            let mut o = through(8, &(0..=20).map(|i| (i as f64 - 10.0) * 20.0).map(|a| [m[0] + 200.0 + a * d[0], m[1] - 10.0 + a * d[1]]).collect::<Vec<_>>());
            o.ways[0].kind = kind;
            o.ways[0].tags = r.ways[0].tags.clone();
            o
        });
        let house = Line { id: 9, pts: ring([m[0] + 180.0, m[1] + 2.0], [m[0] + 220.0, m[1] + 12.0]), ..Default::default() };
        let s = joined(&Brick { roads: std::iter::once(r).chain(more).collect(), houses: vec![house], ..Default::default() }, &ground(cell(), |_| Some(10.0), |_| 0.0, |_| None));
        s.roads[s.world.roads.iter().position(|r| r.id == 7).unwrap()].samples.clone()
    };
    let main = of(way::PRIMARY, &[], None);
    let least = main.iter().flat_map(|q| q.hw).fold(9.0, f64::min);
    assert!(least > 1.9, "{least:.2} m of the lane left");
    let aside = main.iter().map(|q| m[1] - q.p[1]).fold(0.0, f64::max);
    assert!((1.2..1.55).contains(&aside), "{aside:.2} m to the side");
    let turn = main.windows(3).map(|w| (w[2].p[1] - 2.0 * w[1].p[1] + w[0].p[1]).abs() / (w[1].p[0] - w[0].p[0]).powi(2)).fold(0.0, f64::max);
    assert!(turn < 1.0 / 85.0, "a bend of {:.0} m", 1.0 / turn);
    let stays = |road: Vec<RoadSample>| road.iter().all(|q| (q.p[1] - m[1]).abs() < 0.01);
    let one = [(key::ONEWAY, 1)];
    assert!(stays(of(way::MOTORWAY, &[], None)));
    assert!(stays(of(way::PRIMARY, &one, Some([-1.0, 0.0]))) && stays(of(way::PRIMARY, &one, Some([1.0, 0.0]))));
    // (alone, or with a road across it, it goes over)
    assert!(!stays(of(way::PRIMARY, &one, None)) && !stays(of(way::PRIMARY, &one, Some([0.0, 0.02]))));
}

/// A main road along the middle of the cell with houses beside it, and a street.
fn beside_houses(houses: &[[f64; 4]], street: &[P2], h: impl Fn(P2) -> f64) -> [Vec<RoadSample>; 2] {
    let m = middle(cell());
    let mut main = road(m, 400);
    main.ways[0].kind = way::PRIMARY;
    main.ways[0].tags = tags(&[(key::WIDTH, 700)]);
    let mut lane = through(9, &street.iter().map(|p| [m[0] + p[0], m[1] + p[1]]).collect::<Vec<_>>());
    lane.ways[0].kind = way::PEDESTRIAN;
    let houses = houses.iter().zip(20..).map(|(b, id)| Line { id, pts: ring([m[0] + b[0], m[1] + b[1]], [m[0] + b[2], m[1] + b[3]]), ..Default::default() }).collect();
    let s = joined(&Brick { roads: vec![main, lane], houses, ..Default::default() }, &ground(cell(), |p| Some(h([p[0] - m[0], p[1] - m[1]])), |_| 0.0, |_| None));
    [7, 9].map(|id| s.roads[s.world.roads.iter().position(|r| r.id == id).unwrap()].samples.clone())
}

/// How far `p` lies from the line of a road, and how wide its paving is on that side.
fn from_line(road: &[RoadSample], p: P2) -> (f64, f64, f64) {
    let q = road.iter().min_by(|a, b| (a.p[0] - p[0]).hypot(a.p[1] - p[1]).total_cmp(&(b.p[0] - p[0]).hypot(b.p[1] - p[1]))).unwrap();
    let off = (p[0] - q.p[0]) * q.n[0] + (p[1] - q.p[1]) * q.n[1];
    (off.abs(), q.hw[usize::from(off >= 0.0)], q.y + q.slope * off)
}

/// A lane that ends short of a road in the map, on lower ground, does not meet it because the road went over to it
/// for a house on its other side.
#[test]
fn a_road_that_moves_meets_no_lane_the_map_keeps_apart() {
    let lane: Vec<P2> = (0..=4).map(|i| [200.0, -41.7 + 10.0 * i as f64]).collect();
    let low = |p: P2| if p[1] < -0.8 && (p[0] - 200.0).abs() < 4.0 { 6.0 } else { 10.0 };
    let [_, alone] = beside_houses(&[], &lane, low);
    let [main, beside] = beside_houses(&[[180.0, 2.0, 220.0, 12.0]], &lane, low);
    let end = beside.last().unwrap();
    let (off, _, y) = from_line(&main, end.p);
    assert!(off < 1.0 && y - alone.last().unwrap().y > 1.5, "the road comes to {off:.2} m, {:.2} m above it", y - alone.last().unwrap().y);
    let most = alone.iter().zip(&beside).map(|(a, b)| (a.y - b.y).abs()).fold(0.0, f64::max);
    assert!(most < 0.1, "the lane goes up by {most:.2} m");
}

/// A lane that ends on a road in the map still meets it where houses have moved the road away from its end: at its
/// height, and as far as its paving.
#[test]
fn a_road_that_moves_keeps_the_lanes_that_end_on_it() {
    let lane: Vec<P2> = (0..=4).map(|i| [200.0, 40.0 - 10.0 * i as f64]).collect();
    let low = |p: P2| if p[1] > 3.0 { 10.0 - (p[1] - 3.0).min(4.0) } else { 10.0 };
    let houses = [[170.0, 0.5, 197.0, 12.0], [203.0, 0.5, 230.0, 12.0], [170.0, -15.0, 230.0, -5.0]];
    let [main, lane] = beside_houses(&houses, &lane, low);
    let end = lane.last().unwrap();
    let (off, paved, y) = from_line(&main, end.p);
    assert!(off > 1.0, "the road has moved by {off:.2} m");
    assert!(off < paved + 0.02, "{:.2} m between the lane and the paving", off - paved);
    assert!((y - end.y).abs() < 0.05, "{:.2} m between their heights", y - end.y);
}

/// A square paved in setts is stone past the end of a street that stops on it, where the street's
/// lane would run on; the street itself keeps its asphalt.
#[test]
fn a_square_in_setts_is_stone_past_a_streets_end() {
    use m7_scene::terrain::Surface;
    let m = middle(cell());
    let square = Land { kind: land::SQUARE, tags: tags(&[(key::SURFACE, surface::SETT)]), rings: vec![ring([m[0] + 60.0, m[1] - 20.0], [m[0] + 140.0, m[1] + 20.0])] };
    let mut street = road(m, 100);
    street.ways[0].kind = way::RESIDENTIAL;
    street.ways[0].tags = tags(&[(key::WIDTH, 500), (key::SURFACE, surface::ASPHALT)]);
    let mut s = joined(&Brick { roads: vec![street], land: vec![square], ..Default::default() }, &ground(cell(), |_| Some(20.0), |_| 0.0, |_| None));
    let t = join::set_down(&mut s);
    let at = |x: f64, z: f64| t.surface(m[0] + x, m[1] + z).0;
    for x in (106..=134).step_by(2) {
        for z in [-1.5, 0.0, 1.5] {
            assert_eq!(at(x as f64, z), Surface::Stone, "{x} m along, {z} m off");
        }
    }
    assert_eq!(at(80.0, 1.0), Surface::Asphalt);
}

/// A level platform of the rules stands over the brick's ground and over nothing measured: a wheel is
/// on it at its height, under it on what lies there, and beside it on the ground.
#[test]
fn a_platform_is_felt_on_top_and_not_from_below() {
    use m7_open_format::platform::{Platform, Surface};
    let c = cell();
    let m = middle(c);
    let of = |p: P2, surface| Platform { outline: ring([p[0] - 200.0, p[1] - 100.0], [p[0] + 200.0, p[1] + 100.0]), top: 4000, thick: 400, surface };
    let mut s = joined(&Brick::default(), &ground(c, |_| Some(10.0), |_| 0.0, |_| None));
    s.world.decks = join::decks(c, &[(c, vec![of(m, Surface::Concrete), of([m[0], m[1] + 300.0], Surface::Asphalt)])]);
    assert_eq!(s.world.decks.iter().map(|d| (d.top, d.thick, d.asphalt)).collect::<Vec<_>>(), [(40.0, 4.0, false), (40.0, 4.0, true)]);
    let t = SceneTerrain::new(&s);
    // (all over it, across the squares it is cut into)
    for k in -9..=9 {
        for i in -19..=19 {
            let p = [m[0] + 10.3 * i as f64, m[1] + 10.3 * k as f64];
            assert_eq!(t.level_height(p[0], p[1], 40.0), 40.0, "{p:?}");
            assert!((t.level_height(p[0], p[1], 11.0) - 10.0).abs() < 0.2, "under it at {p:?}");
        }
    }
    assert!((t.level_height(m[0] + 210.0, m[1], 40.0) - 10.0).abs() < 0.2, "beside it");
    assert_eq!(t.surface_near(m[0], m[1], 40.0).0, m7_scene::terrain::Surface::Ground(Cover::Paved));
    assert_eq!(t.surface_near(m[0], m[1] + 300.0, 40.0).0, m7_scene::terrain::Surface::Asphalt);
    // Where another ground lies on it, it is not there.
    s.world.decks[0].covered = vec![vec![[m[0] - 50.0, m[1] - 50.0], [m[0] + 50.0, m[1] - 50.0], [m[0] + 50.0, m[1] + 50.0], [m[0] - 50.0, m[1] + 50.0]]];
    let t = SceneTerrain::new(&s);
    assert!((t.level_height(m[0], m[1], 40.0) - 10.0).abs() < 0.2);
    assert_eq!(t.level_height(m[0] + 60.0, m[1], 40.0), 40.0);
    // The brick beside holds what comes near it, a brick far off nothing.
    let f = frame_of(c);
    let b = f.bbox(c);
    let away = f.cell(b[1] + 9000.0, m[1], c.level);
    assert!(join::decks(away, &[(c, vec![of(m, Surface::Concrete)])]).is_empty());
}

/// From far a platform is level ground at its height, over open sea too, where nothing was measured.
#[test]
fn a_platform_is_seen_from_far() {
    let deck = m7_scene::decks::Deck { outline: vec![[4000.0, 4000.0], [4400.0, 4000.0], [4400.0, 4200.0], [4000.0, 4200.0]], top: 90.0, thick: 4.0, ..Default::default() };
    let c = join::coarse(cell(), &[(cell(), &Brick::default())], &Far::default(), &[], std::slice::from_ref(&deck), &[], |_| None);
    assert!(c.far.nx < 40 && c.far.nz < 40, "{} by {} nodes", c.far.nx, c.far.nz);
    assert_eq!((c.far.sample(4208.0, 4096.0), c.cover.sample(4208.0, 4096.0)), (90.0, Cover::Paved as u8 as f64));
    assert_eq!((c.far.nx, c.far.nz), (c.water.nx, c.water.nz));
    // The sea round it, where nothing was measured: there, and its bed too deep to be seen.
    let mut far = c.far.clone();
    let mut cover = c.cover.clone();
    let round = join::panorama(&m7_open_format::frame_of(cell()), cell().parent(9), &[&Far::default()]);
    assert!(join::open_water(&round));
    join::over_panorama(&mut far, &mut cover, &round, true);
    let sea = (0..far.h.len()).filter(|&m| c.far.h[m].is_nan()).collect::<Vec<_>>();
    assert!(!sea.is_empty() && sea.iter().all(|&m| far.h[m] < -3.0 && cover.h[m] == Cover::Sea as u8 as f32));
    // A brick with nothing measured and no platform has no grid at all.
    assert!(join::coarse(cell(), &[], &Far::default(), &[], &[], &[], |_| None).far.is_empty());
}

/// On what is kept clear no tree of the lidar's grows, nor within 2 m of it, and in an area that has houses from the
/// lidar none is made there; beside it all is as it was. Nothing kept clear changes nothing.
#[test]
fn what_is_kept_clear_has_no_tree_and_no_house_of_the_lidar() {
    let m = middle(cell());
    let map = Brick {
        land: vec![Land { kind: land::TOWN, tags: Tags::default(), rings: vec![ring([m[0] - 200.0, m[1] - 200.0], [m[0] + 200.0, m[1] + 200.0])] }],
        roads: vec![road([m[0] - 60.0, m[1] - 5.0], 200)],
        ..Default::default()
    };
    // (a block 60 m by 24 with a roof's surface, its tops one in 12 m, and trees apart from it)
    let over = |p: P2| {
        let q = [p[0] - m[0], p[1] - m[1]];
        if (0.0..=60.0).contains(&q[0]) && (0.0..=24.0).contains(&q[1]) { 9.0 - 0.3 * (q[1] - 12.0).abs() } else { 0.0 }
    };
    let mut g = ground(cell(), |_| Some(5.0), over, |_| None);
    let at = |x: f64, z: f64| Top { k: ((m[1] + z) / NODE).round() as i64, i: ((m[0] + x) / NODE).round() as i64, dm: 70, low: false };
    g.tops = (0..10).flat_map(|i| [40.0, 60.0].map(|z| at(8.0 * i as f64, z))).collect();
    g.tops.sort();
    g.areas = vec![area([m[0] - 100.0, m[1] - 100.0], [m[0] + 100.0, m[1] + 100.0])];
    let joined = |clear: &[Vec<P2>]| {
        let b = join::Base::new(cell(), Records { maps: &[(cell(), &map)], ground: &g, rims: &[], past: Vec::new(), bricks: [cell()].into(), clear, kinds: &[] });
        let (edge, inner) = (b.edge(), b.inner());
        b.scene(inner, &[&edge])
    };
    let square = |x: P2, z: P2| vec![[m[0] + x[0], m[1] + z[0]], [m[0] + x[1], m[1] + z[0]], [m[0] + x[1], m[1] + z[1]], [m[0] + x[0], m[1] + z[1]]];
    let bare = joined(&[]);
    // (the western half of the block, and the trees' first row up to x 30)
    let s = joined(&[square([-5.0, 30.0], [-2.0, 30.0]), square([-5.0, 30.0], [38.0, 42.0])]);
    let houses = |s: &Scene, from: f64, to: f64| s.buildings.iter().filter(|b| b.pts.iter().all(|p| (from..=to).contains(&(p[0] - m[0])))).count();
    assert!(houses(&bare, -1.0, 30.5) > 0 && houses(&bare, 30.0, 61.0) > 0, "no houses to begin with");
    assert_eq!(s.buildings.iter().filter(|b| b.pts.iter().any(|p| p[0] - m[0] < 29.5)).count(), 0);
    assert!(houses(&s, 29.0, 61.0) > 0);
    let trees = |s: &Scene, x: P2, z: P2| s.trees.iter().map(|t| [t.p[0] as f64 - m[0], t.p[2] as f64 - m[1]]).filter(|p| (x[0]..=x[1]).contains(&p[0]) && (z[0]..=z[1]).contains(&p[1])).count();
    assert!(trees(&bare, [-7.0, 32.0], [36.0, 44.0]) >= 4);
    assert_eq!(trees(&s, [-7.0, 32.0], [36.0, 44.0]), 0);
    assert_eq!(trees(&s, [-7.0, 80.0], [55.0, 65.0]), trees(&bare, [-7.0, 80.0], [55.0, 65.0]));
    assert!(trees(&s, [-7.0, 80.0], [55.0, 65.0]) >= 8);
}

/// An open house, a box from and to [m from the brick's middle], and how high it stands [m].
fn open_house(b: [f64; 4], up: f64) -> House {
    let m = middle(cell());
    House { up: (up * 10.0) as u32, outline: ring([m[0] + b[0], m[1] + b[1]], [m[0] + b[2], m[1] + b[3]]) }
}

/// The least corner of each house, from the brick's middle, in order.
fn corners(s: &Scene) -> Vec<[i64; 2]> {
    let m = middle(cell());
    let least = |b: &m7_scene::format::Building, d: usize| b.pts.iter().map(|p| (p[d] - m[d]).round() as i64).min().unwrap();
    let mut v: Vec<_> = s.buildings.iter().map(|b| [least(b, 0), least(b, 1)]).collect();
    v.sort();
    v
}

/// The open houses stand where the map has none: a place, an S2 cell of level 14, has the houses of one source, and an
/// open one that a house of the next place stands on is left out.
#[test]
fn a_place_has_the_maps_houses_or_the_open_ones() {
    let m = middle(cell());
    let f = frame_of(cell());
    let place = |x: f64| f.cell(m[0] + x, m[1] + 8.0, 14);
    let side = (1..).map(f64::from).find(|x| place(*x) != place(0.0)).unwrap();
    assert!(f.cell(m[0] + side + 80.0, m[1] + 8.0, 11) == cell() && side > 40.0);
    let map = |b: [f64; 4]| Line { id: 1, tags: tags(&[(key::HEIGHT, 700)]), pts: open_house(b, 0.0).outline, ..Default::default() };
    let g = Ground {
        houses: vec![open_house([0.0, 0.0, 20.0, 16.0], 6.0), open_house([side - 4.0, 0.0, side + 30.0, 16.0], 6.0), open_house([side + 50.0, 0.0, side + 70.0, 16.0], 6.0)],
        ..ground(cell(), |_| Some(5.0), |_| 0.0, |_| None)
    };
    let s = side as i64;
    let of = |houses| corners(&joined(&Brick { houses, ..Default::default() }, &g));
    assert_eq!(of(vec![]), [[0, 0], [s - 4, 0], [s + 50, 0]]);
    assert_eq!(of(vec![map([side - 30.0, 0.0, side + 8.0, 16.0])]), [[s - 30, 0], [s + 50, 0]]);
    assert_eq!(of(vec![map([side + 90.0, 0.0, side + 100.0, 16.0])]), [[0, 0], [s + 90, 0]]);
}

/// A place can be told whose houses it has; the open ones only where there are any.
#[test]
fn a_place_can_be_given_the_source_of_its_houses() {
    use m7_scene::join::Source;
    let map = Line { id: 1, tags: tags(&[(key::HEIGHT, 700)]), pts: open_house([0.0, 0.0, 10.0, 10.0], 0.0).outline, ..Default::default() };
    let map = Brick { houses: vec![map], ..Default::default() };
    let bare = ground(cell(), |_| Some(5.0), |_| 0.0, |_| None);
    let of = |map: &Brick, houses: Vec<House>, source: Source| {
        let g = Ground { houses, ..bare.clone() };
        let b = join::Base::with_houses(cell(), Records { maps: &[(cell(), map)], ground: &g, rims: &[], past: Vec::new(), bricks: [cell()].into(), clear: &[], kinds: &[] }, &|_| source);
        let edge = b.edge();
        let inner = b.inner();
        corners(&b.scene(inner, &[&edge]))
    };
    let open = || vec![open_house([20.0, 0.0, 30.0, 10.0], 6.0)];
    assert_eq!(of(&map, open(), Source::Common), [[0, 0]]);
    assert_eq!(of(&map, open(), Source::Open), [[20, 0]]);
    assert_eq!(of(&map, vec![], Source::Open), [[0, 0]]);
    assert_eq!(of(&Brick::default(), open(), Source::Common), [[20, 0]]);
    assert!(of(&Brick::default(), open(), Source::Map).is_empty());
}

/// One outline over roofs at two heights is as high as the most of it; a house of the map goes by its highest.
#[test]
fn an_open_house_is_as_high_as_its_middle() {
    let m = middle(cell());
    let b = [0.0, 0.0, 30.0, 16.0];
    let over = |p: P2| match [p[0] - m[0], p[1] - m[1]] {
        [x, z] if (0.0..=30.0).contains(&x) && (0.0..=16.0).contains(&z) => if x < 10.0 { 12.0 } else { 6.0 },
        _ => 0.0,
    };
    let bare = || ground(cell(), |_| Some(5.0), over, |_| None);
    let map = Brick { houses: vec![Line { id: 1, pts: open_house(b, 0.0).outline, ..Default::default() }], ..Default::default() };
    let mapped = joined(&map, &bare()).buildings[0].clone();
    assert!((mapped.height + mapped.roof_h - 12.0).abs() < 0.3, "{mapped:?}");
    let open = joined(&Brick::default(), &Ground { houses: vec![open_house(b, 6.0)], ..bare() }).buildings[0].clone();
    assert!((open.height + 0.5 * open.roof_h - 6.0).abs() < 0.3, "{open:?}");
    // (where the surface shows nothing, the baker's own figure)
    let told = joined(&Brick::default(), &Ground { houses: vec![open_house(b, 8.0)], ..ground(cell(), |_| Some(5.0), |_| 0.0, |_| None) }).buildings[0].clone();
    assert!((told.height + 0.5 * told.roof_h - 8.0).abs() < 0.01, "{told:?}");
}

/// An open house drawn over a road keeps the larger part beside it, one on the road goes, and one over a tunnel stays
/// whole, right up to both its mouths; one that reaches out of a mouth is cut across it, one before
/// it along the road.
#[test]
fn an_open_house_stands_off_the_paving() {
    let m = middle(cell());
    let houses = vec![open_house([100.0, -8.0, 116.0, 20.0], 6.0), open_house([200.0, -2.0, 204.0, 2.0], 6.0), open_house([300.0, 30.0, 316.0, 40.0], 6.0)];
    let g = Ground { houses, ..ground(cell(), |_| Some(5.0), |_| 0.0, |_| None) };
    let s = joined(&Brick { roads: vec![road(m, 400)], ..Default::default() }, &g);
    assert_eq!(s.buildings.len(), 2, "{:?}", corners(&s));
    for b in &s.buildings {
        for p in &b.pts {
            let (off, half, _) = from_line(&s.roads[0].samples, *p);
            assert!(off > half - 0.16, "{off:.2} m from the line of a road {half:.2} m wide");
        }
    }
    let far = |b: &m7_scene::format::Building| b.pts.iter().map(|p| p[1] - m[1]).fold(f64::MIN, f64::max);
    assert!(s.buildings.iter().any(|b| (far(b) - 20.0).abs() < 0.1), "the larger part");

    let mut r = road(m, 400);
    let way = r.ways[0].clone();
    r.ways = vec![way.clone(), Stretch { from: 5, tags: tags(&[(key::WIDTH, 600), (key::OVER, over::TUNNEL)]), ..way.clone() }, Stretch { from: 15, ..way }];
    let hill = |p: P2| if (m[0] + 102.0..m[0] + 298.0).contains(&p[0]) { 30.0 } else { 10.0 };
    let g = Ground { houses: vec![open_house([101.0, -5.0, 121.0, 1.0], 6.0), open_house([190.0, -5.0, 210.0, 1.0], 6.0), open_house([279.0, -5.0, 300.6, 1.0], 6.0), open_house([301.0, -8.0, 307.0, 1.0], 6.0)], ..ground(cell(), |p| Some(hill(p)), |_| 0.0, |_| None) };
    let s = joined(&Brick { roads: vec![r], ..Default::default() }, &g);
    assert_eq!(corners(&s), [[101, -5], [190, -5], [279, -5], [301, -8]]);
    // (0.6 m of the third reach out of the mouth; the middle line is on whole centimetres)
    let end = |x: f64| s.buildings.iter().find(|b| b.pts.iter().any(|p| (p[0] - m[0] - x).abs() < 0.1)).map(far).unwrap();
    assert!([101.0, 190.0, 300.0].iter().all(|x| (end(*x) - 1.0).abs() < 0.02), "whole over the tunnel");
    assert!(end(301.0) < -2.8, "cut before the mouth: {:.2}", end(301.0));
}

/// A street that ends just inside a house's wall takes the strip it reaches, not all that lies beside its line; the wing
/// of a house that no road touches stays.
#[test]
fn a_street_that_ends_at_an_open_house_takes_its_end_alone() {
    let m = middle(cell());
    let at = |x: f64, z: f64| [m[0] + x, m[1] + z].map(|v| (v * 100.0).round() as i32);
    let street = through(3, &(0..=20).map(|i| [m[0] + 5.0 * i as f64, m[1]]).collect::<Vec<_>>());
    let area = |pts: &[P2]| 0.5 * (0..pts.len()).map(|i| (pts[i], pts[(i + 1) % pts.len()])).map(|(a, b)| a[0] * b[1] - b[0] * a[1]).sum::<f64>().abs();
    let of = |house: House| {
        let g = Ground { houses: vec![house], ..ground(cell(), |_| Some(5.0), |_| 0.0, |_| None) };
        let s = joined(&Brick { roads: vec![street.clone()], ..Default::default() }, &g);
        area(&s.buildings[0].pts)
    };
    let left = of(open_house([99.4, -6.0, 111.4, 6.0], 6.0));
    assert!((135.0..139.0).contains(&left), "{left:.0} m² of 144");
    // (an L, its foot at the end of the street, its long wing beyond it to the north)
    let l = [at(99.4, -4.0), at(99.4, 4.0), at(120.0, 4.0), at(120.0, -30.0), at(110.0, -30.0), at(110.0, -4.0)];
    let left = of(House { up: 60, outline: l.to_vec() });
    assert!((418.0..422.0).contains(&left), "{left:.0} m² of 425");
}

/// Open houses at the line between two bricks: one across it, one the map's house beyond it stands on, and a long one a
/// road touches farther from the line than a brick holds. Both bricks have the same.
#[test]
fn an_open_house_at_the_line_is_the_same_in_both_bricks() {
    let a = cell();
    let ([x, z], other) = east_side(a);
    let f = frame_of(a);
    let house = |b: [f64; 4]| House { up: 60, outline: ring([x + b[0], z + b[1]], [x + b[2], z + b[3]]) };
    // (the map's house has its middle in the next place, the open one beside it reaches onto it)
    let mapped = Line { id: 1, tags: tags(&[(key::HEIGHT, 700)]), pts: house([2.0, 60.0, 22.0, 70.0]).outline, ..Default::default() };
    let map = Brick { roads: vec![road([x - 300.0, z - 5.0], 200)], houses: vec![mapped], ..Default::default() };
    let parts = shared(&[a, other], &map);
    let maps = [(a, &parts[0]), (other, &parts[1])];
    // (the long one: 40 m of it within the margin, on the road at its far end)
    // (the next place beyond the line, where the map has none)
    let place = |p: P2| f.cell(p[0], p[1], 14);
    let next = (100..1500).map(|d| {
        let z = z + d as f64;
        let x = (-200..200).map(|d| x + d as f64).find(|x| f.cell(*x, z, 11) == other).unwrap();
        [x + 10.0, z]
    });
    let next = next.clone().find(|p| place(*p) != place([x + 12.0, z + 65.0]) && f.cell(p[0], p[1], 11) == other && f.cell(p[0] + 7.0, p[1] + 5.0, 11) == other && place(*p) == place([p[0] + 14.0, p[1] + 10.0])).unwrap();
    let next = [next[0] - x, next[1] - z, next[0] - x + 14.0, next[1] - z + 10.0];
    let all = [next, [-30.0, 0.0, -16.0, 10.0], [-8.0, 0.0, 6.0, 10.0], [-10.0, 60.0, 4.0, 70.0], [-124.0, -8.0, -24.0, 24.0]].map(house);
    let of = |h: &House| { let p = m7_osm_format::middle(&h.outline).map(|v| v as f64 / 100.0); f.cell(p[0], p[1], 11) };
    let grounds = [a, other].map(|c| Ground { houses: all.iter().filter(|h| of(h) == c).cloned().collect(), ..ground(c, |_| Some(5.0), |_| 0.0, |_| None) });
    let rims = [Rim::of(a, &grounds[0]), Rim::of(other, &grounds[1])];
    let base = |n: usize| join::Base::new([a, other][n], Records { maps: &maps, ground: &grounds[n], rims: &[&rims[1 - n]], past: Vec::new(), bricks: [a, other].into(), clear: &[], kinds: &[] });
    let edges = [base(0).edge(), base(1).edge()];
    let [one, two] = [0, 1].map(|n| {
        let b = base(n);
        let inner = b.inner();
        let mut v = b.scene(inner, &[&edges[0], &edges[1]]).buildings;
        v.sort_by(|a, b| a.pts[0][0].total_cmp(&b.pts[0][0]).then(a.pts[0][1].total_cmp(&b.pts[0][1])));
        v
    });
    let least = |b: &m7_scene::format::Building, d: usize| b.pts.iter().map(|p| p[d] - [x, z][d]).fold(f64::MAX, f64::min);
    let there = |b: [f64; 4]| one.iter().filter(|h| (least(h, 0) - b[0]).abs() < 0.02 && (least(h, 1) - b[1]).abs() < 0.02).count();
    // (the map's own and all the open ones but the one it stands on; the long one off the road)
    assert_eq!((one.len(), there(next), there([2.0, 60.0, 0.0, 0.0]), there([-10.0, 60.0, 0.0, 0.0])), (5, 1, 1, 0));
    let long = |b: &m7_scene::format::Building| (least(b, 0) + 124.0).abs() < 0.02;
    let cut = one.iter().find(|b| long(b)).unwrap();
    assert!((-2.0..0.0).contains(&least(cut, 1)), "{cut:?}");
    // (a house is seated by the roads a brick holds: one that reaches past them agrees in its outline alone)
    let of = |v: &[m7_scene::format::Building]| v.iter().map(|b| if long(b) { format!("{:?}", b.pts) } else { format!("{b:?}") }).collect::<Vec<_>>();
    assert_eq!(of(&one), of(&two));
}

/// Two roads at two heights with a bank between them, an open house beside the upper one: it stands at that one's level,
/// and the bank stays as it is without the house.
#[test]
fn an_open_house_across_the_street_does_not_dig_away_the_bank_below_it() {
    let m = middle(cell());
    // (a narrow street 3 m from the edge of the road below it, the house 6 m from that edge)
    let bank = beside(m, 3.0, 1.0, |_| true);
    let mut upper = through(8, &(0..=20).map(|i| [m[0] + 20.0 * i as f64, m[1] + 8.4]).collect::<Vec<_>>());
    upper.ways[0].kind = way::RESIDENTIAL;
    upper.ways[0].tags = tags(&[(key::WIDTH, 240)]);
    let house = open_house([200.0, 10.2, 212.0, 19.0], 6.0);
    let of = |houses| joined(&Brick { roads: vec![road(m, 400), upper.clone()], ..Default::default() }, &Ground { houses, ..ground(cell(), bank, |_| 0.0, |_| None) });
    let (with, without) = (of(vec![house]), of(vec![]));
    assert!((with.buildings[0].floor - 23.0).abs() < 0.4, "{:?}", with.buildings[0]);
    let [a, b] = [&with, &without].map(|s| SceneTerrain::new(s));
    for (x, z) in (190..=222).flat_map(|x| [3.0, 4.5, 5.0, 6.0, 7.0, 8.4].map(|z| (m[0] + x as f64, m[1] + z))) {
        assert!((a.ground_at(x, z) - b.ground_at(x, z)).abs() < 0.01, "{:.0}, {:.1}: {} and {} without the house", x - m[0], z - m[1], a.ground_at(x, z), b.ground_at(x, z));
    }
}

/// A place for trees, in metres east and south of the brick's middle: woods to the west (x under 0) and a meadow to the
/// east, both with tops every 12 m, 4 to 19 m high, and bushes between them; a road through both along z = 0, a house at (60, 60),
/// an orchard far to the south, and something flat and high the map does not have, far to the north.
fn grove() -> (Brick, Ground) {
    let m = middle(cell());
    let at = |p: P2| [m[0] + p[0], m[1] + p[1]];
    let of = |kind: u8, a: P2, b: P2| Land { kind, tags: Tags::default(), rings: vec![ring(at(a), at(b))] };
    let map = Brick {
        roads: vec![road(at([-200.0, 0.0]), 400)],
        houses: vec![Line { id: 1, kind: m7_osm_format::house::HOUSE, pts: ring(at([55.0, 55.0]), at([65.0, 65.0])), ..Default::default() }],
        land: vec![of(land::TREES, [-150.0, -150.0], [0.0, 150.0]), of(land::GRASS, [0.0, -150.0], [150.0, 150.0]), of(land::ORCHARD, [-60.0, 200.0], [60.0, 260.0])],
        ..Default::default()
    };
    let grown = move |p: P2| (-60.0..60.0).contains(&(p[0] - m[0])) && (-260.0..-200.0).contains(&(p[1] - m[1]));
    let mut g = ground(cell(), |_| Some(20.0), move |p| if grown(p) { 6.0 } else { 0.0 }, move |p| grown(p).then_some(26.0));
    let node = m.map(|v| (v / NODE) as i64);
    let one = |i: i64, k: i64, dm: u32, low: bool| Top { k: node[1] + k, i: node[0] + i, dm, low };
    g.tops = (-12..12).flat_map(|k| (-12..12).map(move |i| (i, k))).flat_map(|(i, k)| [one(6 * i, 6 * k, 40 + ((i * 7 + k * 13).rem_euclid(16) * 10) as u32, false), one(6 * i + 3, 6 * k + 3, 15, true)]).collect();
    (map, g)
}

/// Counts of the kinds, by number.
fn kinds(s: &Scene) -> [usize; 10] {
    std::array::from_fn(|k| s.trees.iter().filter(|t| t.kind as usize == k).count())
}

/// Without rules and lists the trees are those there were before either was known (30 December 2026): how many of
/// each kind everywhere, and to the bit where they were recorded.
#[test]
fn without_rules_the_trees_are_those_of_before() {
    let (map, g) = grove();
    let s = joined(&map, &g);
    let mut h = 0xcbf2_9ce4_8422_2325u64;
    for t in &s.trees {
        for v in [t.p[0].to_bits(), t.p[1].to_bits(), t.p[2].to_bits(), t.height.to_bits(), t.kind as u32] {
            h = (h ^ u64::from(v)).wrapping_mul(0x0000_0100_0000_01b3);
        }
    }
    assert_eq!(kinds(&s), [609, 77, 28, 573, 257, 0, 0, 0, 0, 0]);
    assert!(!cfg!(all(target_os = "macos", target_arch = "aarch64")) || h == 0xd9f7_8220_0818_fd89, "{h:#x}");
}

/// The grove's scene with these trees of ours.
fn planted(trees: Trees) -> Scene {
    planted_round(trees, &[])
}

/// The same with these outlines kept clear.
fn planted_round(trees: Trees, clear: &[Vec<P2>]) -> Scene {
    let (map, g) = grove();
    let b = join::Base::new(cell(), Records { maps: &[(cell(), &map)], ground: &g, rims: &[], past: Vec::new(), bricks: [cell()].into(), clear, kinds: &[] }).with_trees(trees);
    let (edge, inner) = (b.edge(), b.inner());
    b.scene(inner, &[&edge])
}

/// A box about the brick's middle as an outline.
fn boxed(a: P2, b: P2) -> Vec<P2> {
    let m = middle(cell());
    [[a[0], a[1]], [b[0], a[1]], [b[0], b[1]], [a[0], b[1]]].map(|p| [m[0] + p[0], m[1] + p[1]]).to_vec()
}

fn shares(shares: &[(u8, f64)], any: bool, outline: Vec<P2>) -> TreeArea {
    TreeArea { shares: shares.to_vec(), to: Vec::new(), any, outline }
}

/// Each tree of the grove with what it was without the areas; its place from the brick's middle.
fn beside_todays(areas: Vec<TreeArea>) -> Vec<(P2, Tree, Tree)> {
    let (map, g) = grove();
    let (today, s) = (joined(&map, &g), planted(Trees { areas, ..Default::default() }));
    let m = middle(cell());
    assert_eq!(today.trees.len(), s.trees.len());
    let all = today.trees.iter().zip(&s.trees).map(|(a, b)| {
        assert_eq!((a.p, a.height), (b.p, b.height), "an area moves no tree");
        ([a.p[0] as f64 - m[0], a.p[2] as f64 - m[1]], *a, *b)
    });
    // (not by the edge of the woods, where the ground's kind is one or the other)
    all.filter(|t| t.0[0].abs() > 4.0).collect()
}

/// In an area the tall trees in woods have its kinds; the bushes, the meadow's trees and those outside stay.
#[test]
fn an_area_gives_the_tall_trees_of_its_woods_their_kind() {
    let all = beside_todays(vec![shares(&[(6, 1.0)], false, boxed([-150.0, -150.0], [150.0, -1.0]))]);
    let mine = |p: P2, t: &Tree| p[0] < 0.0 && (-150.0..-1.0).contains(&p[1]) && t.kind < 3;
    assert!(all.iter().filter(|(p, a, _)| mine(*p, a)).count() > 50);
    for (p, a, b) in &all {
        assert_eq!(b.kind, if mine(*p, a) { 6 } else { a.kind }, "{p:?}");
    }
}

/// `any`: the trees of its meadows too. (What grows where the map has nothing is no top: it stays round.)
#[test]
fn an_area_may_have_a_say_whatever_the_ground_is() {
    let all = beside_todays(vec![shares(&[(6, 1.0)], true, boxed([-150.0, -400.0], [150.0, -1.0]))]);
    let grown = |p: P2| p[1] < -190.0;
    assert!(all.iter().filter(|t| grown(t.0)).count() > 20 && all.iter().filter(|t| t.0[0] > 0.0 && t.2.kind == 6).count() > 50);
    for (p, a, b) in &all {
        let mine = p[1] < -1.0 && a.kind < 3 && !grown(*p);
        assert_eq!(b.kind, if mine { 6 } else { a.kind }, "{p:?}");
    }
}

/// A kind with a greatest height does not grow higher in its area: a higher top gets another of the area's kinds, or one
/// of the default's.
#[test]
fn a_kind_grows_no_higher_than_its_area_says() {
    let all = boxed([-150.0, -150.0], [150.0, 150.0]);
    let of = |shared: &[(u8, f64)], to: &[(u8, f64)]| {
        let all = beside_todays(vec![TreeArea { to: to.to_vec(), ..shares(shared, true, all.clone()) }]);
        all.into_iter().filter(|t| t.1.kind < 3 && t.0[0].abs() < 149.0 && t.0[1].abs() < 149.0).collect::<Vec<_>>()
    };
    // (the grove's tops are of whole metres: one of 7 m is an olive, one of 8 m is what it was)
    let trees = of(&[(6, 1.0)], &[(6, 7.0)]);
    let at = |h: f32| trees.iter().filter(|t| (t.1.height - h).abs() < 0.01).count();
    assert!(at(7.0) > 5 && at(8.0) > 5, "{} {}", at(7.0), at(8.0));
    for (p, a, b) in &trees {
        assert_eq!(b.kind, if a.height < 7.5 { 6 } else { a.kind }, "{p:?}, {} m", a.height);
    }
    // The area's other kind keeps its share above it and takes nothing of what is left there.
    let trees = of(&[(6, 0.7), (7, 0.3)], &[(6, 7.0)]);
    let share = |tall: bool, kind: u8| {
        let of: Vec<_> = trees.iter().filter(|t| (t.1.height > 7.5) == tall).collect();
        of.iter().filter(|t| t.2.kind == kind).count() as f64 / of.len() as f64
    };
    assert!(share(true, 6) == 0.0 && (share(true, 7) - 0.3).abs() < 0.1, "{} {}", share(true, 6), share(true, 7));
    assert!((share(false, 6) - 0.7).abs() < 0.12 && (share(false, 7) - 0.3).abs() < 0.12, "{} {}", share(false, 6), share(false, 7));
    // A kind of the default's is not to come back above it either.
    let trees = of(&[(2, 0.5)], &[(2, 7.0)]);
    assert!(trees.iter().all(|t| t.2.kind != 2 || t.1.height < 7.5) && trees.iter().any(|t| t.2.kind == 2));
    // But where no other kind is left it does, as every top has one: in the meadow the default is round alone.
    let trees = of(&[(0, 1.0)], &[(0, 7.0)]);
    let (woods, meadow): (Vec<&(P2, Tree, Tree)>, Vec<_>) = trees.iter().filter(|t| t.1.height > 7.5).partition(|t| t.0[0] < 0.0);
    assert!(woods.len() > 20 && meadow.len() > 20);
    assert!(meadow.iter().all(|t| t.2.kind == 0));
    // (in woods up to 9 m that is cypress, over it umbrella pine too)
    assert!(woods.iter().all(|t| t.2.kind == 2 || t.2.kind == 1 && t.1.height > 9.0));
}

/// Of areas that lie over each other the last has the word, whole: it is given the smallest last.
#[test]
fn the_smaller_area_has_the_word() {
    let small = boxed([-100.0, -100.0], [-20.0, -20.0]);
    let all = beside_todays(vec![shares(&[(6, 1.0)], false, boxed([-150.0, -150.0], [150.0, 150.0])), shares(&[(2, 0.5)], false, small)]);
    let inside = |p: P2| (-100.0..-20.0).contains(&p[0]) && (-100.0..-20.0).contains(&p[1]);
    let mut of = [0; 10];
    for (p, a, b) in all.iter().filter(|t| t.0[0] < 0.0 && t.0[1].abs() < 150.0 && t.1.kind < 3) {
        if inside(*p) {
            of[b.kind as usize] += 1;
        } else {
            assert_eq!(b.kind, 6, "{p:?} was {}", a.kind);
        }
    }
    assert!(of[6] == 0 && of[2] > 10 && of[0] > 0 && of[1] > 0, "{of:?}");
    // One of woods alone takes nothing from a larger one in the meadow, where it has no say.
    let all = beside_todays(vec![shares(&[(6, 1.0)], true, boxed([-150.0, -150.0], [150.0, 150.0])), shares(&[(2, 1.0)], false, boxed([-100.0, -100.0], [100.0, 100.0]))]);
    let near = |p: P2| p[0].abs() < 99.0 && p[1].abs() < 99.0;
    for (p, a, b) in all.iter().filter(|t| t.1.kind < 3 && near(t.0)) {
        assert_eq!(b.kind, if p[0] < 0.0 { 2 } else { 6 }, "{p:?} was {}", a.kind);
    }
}

/// Two bricks side by side in a wood of tall tops, each with its own ground and the rim of the other's, and the
/// trees of ours that both are given; (their line's place, their scenes)
fn both(trees: &Trees) -> (P2, [Scene; 2]) {
    both_on(|_| 20.0, trees)
}

/// The same on ground of this height by how far a place lies from the line's place.
fn both_on(h: impl Fn(P2) -> f64, trees: &Trees) -> (P2, [Scene; 2]) {
    let a = cell();
    let ([x, z], other) = east_side(a);
    let map = Brick { land: vec![Land { kind: land::TREES, tags: Tags::default(), rings: vec![ring([x - 200.0, z - 200.0], [x + 200.0, z + 200.0])] }], ..Default::default() };
    let parts = shared(&[a, other], &map);
    let maps = [(a, &parts[0]), (other, &parts[1])];
    let f = frame_of(a);
    let of = |c: Cell| {
        let mut g = ground(c, |p| Some(h([p[0] - x, p[1] - z])), |_| 0.0, |_| None);
        let node = [x, z].map(|v| (v / NODE).round() as i64);
        let all = (-20..20).flat_map(|k| (-20..20).map(move |i| Top { k: node[1] + 5 * k, i: node[0] + 5 * i, dm: 120, low: false }));
        g.tops = all.filter(|t| f.cell(t.i as f64 * NODE, t.k as f64 * NODE, c.level) == c).collect();
        g
    };
    let grounds = [a, other].map(of);
    let rims = [Rim::of(a, &grounds[0]), Rim::of(other, &grounds[1])];
    let scene = |n: usize| {
        let b = join::Base::new([a, other][n], Records { maps: &maps, ground: &grounds[n], rims: &[&rims[1 - n]], past: Vec::new(), bricks: [a, other].into(), clear: &[], kinds: &[] }).with_trees(trees.clone());
        let (edge, inner) = (b.edge(), b.inner());
        b.scene(inner, &[&edge])
    };
    ([x, z], [scene(0), scene(1)])
}

/// The trees of a scene within `by` metres of the line x, in an order of their own.
fn at_the_line(s: &Scene, x: f64, by: f64) -> Vec<Tree> {
    let mut v: Vec<Tree> = s.trees.iter().filter(|t| (t.p[0] as f64 - x).abs() < by).copied().collect();
    v.sort_by(|a, b| a.p.partial_cmp(&b.p).unwrap());
    v
}

#[test]
fn a_tree_by_the_line_between_two_bricks_has_one_kind_in_both() {
    let ([x, z], _) = east_side(cell());
    let mine = vec![[x - 90.0, z - 60.0], [x + 90.0, z - 60.0], [x + 70.0, z + 80.0], [x - 90.0, z + 40.0]];
    let (_, [a, b]) = both(&Trees { areas: vec![shares(&[(2, 0.3), (6, 0.3)], false, mine)], ..Default::default() });
    let (a, b) = (at_the_line(&a, x, 40.0), at_the_line(&b, x, 40.0));
    assert!(a.len() > 200 && a.iter().filter(|t| t.kind == 6).count() > 20);
    assert_eq!(a, b);
}

/// A list over a box about the brick's middle, its trees' places from there.
fn listed(a: P2, b: P2, trees: &[(P2, f64, u8)]) -> Trees {
    let m = middle(cell());
    Trees { lists: vec![TreeList { outline: boxed(a, b), trees: trees.iter().map(|(p, h, k)| ([m[0] + p[0], m[1] + p[1]], *h, *k)).collect() }], ..Default::default() }
}

/// The trees of a scene, their places from the brick's middle.
fn trees_of(s: &Scene) -> Vec<(P2, Tree)> {
    let m = middle(cell());
    s.trees.iter().map(|t| ([t.p[0] as f64 - m[0], t.p[2] as f64 - m[1]], *t)).collect()
}

/// In a list's outline its trees stand and none of the lidar's tall ones; its bushes stay, and outside all is as it was.
#[test]
fn a_list_takes_the_place_of_the_tall_trees_in_its_outline() {
    let (a, b) = ([-100.0, -140.0], [-20.0, -20.0]);
    let mine = [([-60.0, -60.0], 7.5, 6), ([-31.0, -90.0], 30.0, 2), ([-90.0, -30.5], 0.3, 9), ([-10.0, -60.0], 5.0, 6)];
    let s = trees_of(&planted(listed(a, b, &mine)));
    let (map, g) = grove();
    let today = trees_of(&joined(&map, &g));
    let inside = |p: P2| (a[0]..b[0]).contains(&p[0]) && (a[1]..b[1]).contains(&p[1]);
    let of = |all: &[(P2, Tree)], keep: &dyn Fn(P2, u8) -> bool| -> Vec<Tree> { all.iter().filter(|t| keep(t.0, t.1.kind)).map(|t| t.1).collect() };
    let gone = of(&today, &|p, k| inside(p) && k != 3);
    assert!(gone.len() > 30, "{}", gone.len());
    let stays = |p: P2, k: u8| !inside(p) || k == 3;
    assert_eq!(of(&today, &stays), of(&s, &stays), "the bushes, and all outside the outline");
    let mut there: Vec<(P2, f32, f32, u8)> = s.iter().filter(|t| !stays(t.0, t.1.kind)).map(|(p, t)| (*p, t.p[1], t.height, t.kind)).collect();
    there.sort_by(|a, b| a.partial_cmp(b).unwrap());
    // (one of 30 m stands at 22, one of 0.3 m at 0.8, as a top would; the last lies outside the outline)
    assert_eq!(there, [([-90.0, -30.5], 20.0, 0.8, 9), ([-60.0, -60.0], 20.0, 7.5, 6), ([-31.0, -90.0], 20.0, 22.0, 2)]);
}

/// A listed tree stands where a tall one of the lidar could: not on a road, by a house or on what is kept clear.
#[test]
fn a_listed_tree_stands_only_where_a_tree_can() {
    let mine = [([-50.0, 0.5], 6.0, 6), ([60.0, 60.0], 6.0, 6), ([67.0, 60.0], 6.0, 6), ([100.0, -100.0], 6.0, 6), ([100.0, 100.0], 6.0, 6)];
    let s = planted_round(listed([-150.0, -150.0], [150.0, 150.0], &mine), &[boxed([90.0, -110.0], [110.0, -90.0])]);
    let there: Vec<P2> = trees_of(&s).iter().filter(|t| t.1.kind == 6).map(|t| t.0).collect();
    assert_eq!(there, [[100.0, 100.0]]);
}

/// What grows where the map has nothing goes with the tall trees; an orchard's rows are the map's and stay.
#[test]
fn a_list_leaves_the_orchards_and_no_growth() {
    let (map, g) = grove();
    let today = kinds(&joined(&map, &g));
    let s = trees_of(&planted(listed([-150.0, -400.0], [150.0, -190.0], &[])));
    assert!(s.iter().all(|t| t.0[1] > -190.0 || t.1.kind == 3));
    let north = trees_of(&joined(&map, &g)).iter().filter(|t| t.0[1] < -190.0).count();
    assert!(north > 20 && s.len() + north == today.iter().sum::<usize>());
    assert_eq!(kinds(&planted(listed([-150.0, 150.0], [150.0, 400.0], &[]))), today);
}

/// Each brick has the listed trees within its margin, its neighbour's among them, as it has the lidar's.
#[test]
fn a_listed_tree_by_the_line_between_two_bricks_is_in_both() {
    let ([x, z], _) = east_side(cell());
    let outline = vec![[x - 90.0, z - 60.0], [x + 90.0, z - 60.0], [x + 90.0, z + 60.0], [x - 90.0, z + 60.0]];
    let trees: Vec<(P2, f64, u8)> = (-8..=8).map(|i| ([x + 10.0 * i as f64, z + 3.0 * (i % 5) as f64], 6.0 + 0.5 * i as f64, 6)).collect();
    let (_, [a, b]) = both(&Trees { lists: vec![TreeList { outline, trees }], ..Default::default() });
    let olives = |s: &Scene, by: f64| at_the_line(s, x, by).into_iter().filter(|t| t.kind == 6).collect::<Vec<_>>();
    assert_eq!(olives(&a, 45.0).len(), 9);
    assert_eq!(at_the_line(&a, x, 45.0), at_the_line(&b, x, 45.0));
    assert!(olives(&a, 85.0).len() < 17 && olives(&b, 85.0).len() < 17, "past its margin a brick has none");
}

/// How many trees of each source stand on a hillside that rises 60 m to the south as steeply as this (rise over run): tall
/// tops, bushes, what grows where something flat stands, listed trees and an orchard's rows, each in a strip of its own.
fn on_a_slope(rise: f64) -> [usize; 5] {
    const STRIPS: [P2; 5] = [[0.0, 40.0], [60.0, 100.0], [120.0, 160.0], [180.0, 220.0], [240.0, 280.0]];
    let m = middle(cell());
    let within = |p: P2, n: usize| (STRIPS[n][0]..=STRIPS[n][1]).contains(&p[0]) && (10.0..=46.0).contains(&p[1]);
    let of = |p: P2| [p[0] - m[0], p[1] - m[1]];
    let hill = |p: P2| 20.0 + rise * of(p)[1].clamp(0.0, 60.0);
    let mut g = ground(cell(), |p| Some(hill(p)), |p| if within(of(p), 2) { 6.0 } else { 0.0 }, |p| within(of(p), 2).then(|| hill(p) + 6.0));
    let node = m.map(|v| (v / NODE) as i64);
    let tops = |n: usize, dm: u32, low: bool| (1..=3).flat_map(move |k| (0..=3).map(move |i| Top { k: node[1] + 6 * k, i: node[0] + STRIPS[n][0] as i64 / 2 + 2 + 5 * i, dm, low }));
    g.tops = tops(0, 60, false).chain(tops(1, 15, true)).collect();
    let rows = Land { kind: land::ORCHARD, tags: Tags::default(), rings: vec![ring([m[0] + STRIPS[4][0], m[1] + 10.0], [m[0] + STRIPS[4][1], m[1] + 46.0])] };
    let map = Brick { land: vec![rows], ..Default::default() };
    let mine: Vec<(P2, f64, u8)> = (0..8).map(|i| ([184.0 + 4.0 * i as f64, 14.0 + 4.0 * i as f64], 6.0, 6)).collect();
    let b = join::Base::new(cell(), Records { maps: &[(cell(), &map)], ground: &g, rims: &[], past: Vec::new(), bricks: [cell()].into(), clear: &[], kinds: &[] });
    let b = b.with_trees(listed([STRIPS[3][0], 10.0], [STRIPS[3][1], 46.0], &mine));
    let (edge, inner) = (b.edge(), b.inner());
    let all = trees_of(&b.scene(inner, &[&edge]));
    // (a tree stands up to a metre and a half off its strip)
    std::array::from_fn(|n| all.iter().filter(|t| (STRIPS[n][0] - 5.0..STRIPS[n][1] + 5.0).contains(&t.0[0])).count())
}

/// Whatever a tree comes from, it stands on a slope and not on a wall (35 and 70 degrees); a list's trees alone do.
#[test]
fn no_tree_stands_on_a_wall_but_a_lists() {
    let [tall, low, grown, listed, rows] = on_a_slope(0.7);
    assert!((tall, low, listed) == (12, 12, 8) && grown > 10 && rows > 30, "{tall} {low} {grown} {listed} {rows}");
    assert_eq!(on_a_slope(2.75), [0, 0, 0, 8, 0]);
}

/// The figure: 60 degrees, a rise of 1.73 m a metre.
#[test]
fn a_wall_begins_at_60_degrees() {
    let tall = |rise: f64| on_a_slope(rise)[0];
    assert_eq!((tall(1.70), tall(1.76)), (12, 0));
}

/// Two bricks say the same of a tree by their line, on a wall that runs across it and on the slope under it: on the wall
/// a list's trees stand in both and no top beside them does.
#[test]
fn a_wall_over_two_bricks_has_a_lists_trees_alone_in_both() {
    let face = |p: P2| 20.0 + 0.7 * p[1].clamp(-60.0, 0.0) + 2.75 * p[1].clamp(0.0, 60.0);
    let ([x, z], _) = east_side(cell());
    let outline = vec![[x - 30.0, z - 60.0], [x + 30.0, z - 60.0], [x + 30.0, z + 60.0], [x - 30.0, z + 60.0]];
    let trees: Vec<(P2, f64, u8)> = (-5..=5).map(|i| ([x + 5.0 * i as f64, z + 10.0 * i as f64 + 5.0], 6.0, 6)).collect();
    for (ours, on_the_wall) in [(Trees::default(), 0), (Trees { lists: vec![TreeList { outline, trees }], ..Default::default() }, 6)] {
        let (_, [a, b]) = both_on(face, &ours);
        let (a, b) = (at_the_line(&a, x, 40.0), at_the_line(&b, x, 40.0));
        assert_eq!(a, b);
        let between = |from: f64, to: f64| a.iter().filter(|t| (from..to).contains(&(t.p[2] as f64 - z))).collect::<Vec<_>>();
        assert!(between(-56.0, -4.0).len() > 5, "{}", between(-56.0, -4.0).len());
        let wall = between(4.0, 56.0);
        assert!(wall.len() == on_the_wall && wall.iter().all(|t| t.kind == 6), "{wall:?}");
    }
}

/// An area of ours of a kind of ground, `land::*`.
fn kind(kind: u8, outline: Vec<P2>) -> KindArea {
    KindArea { kind, surface: None, grows: None, outline }
}

/// A map on its ground with areas of ours laid over it.
fn laid(map: &Brick, g: &Ground, kinds: &[KindArea]) -> Scene {
    let b = join::Base::new(cell(), Records { maps: &[(cell(), map)], ground: g, rims: &[], past: Vec::new(), bricks: [cell()].into(), clear: &[], kinds });
    let (edge, inner) = (b.edge(), b.inner());
    b.scene(inner, &[&edge])
}

/// The cover's cells 4 m apart in a box about the brick's middle: their places from there and their kinds.
fn cells(s: &Scene, half: i32) -> Vec<(P2, Cover)> {
    let m = middle(cell());
    let n = half / 4;
    (-n..=n).flat_map(|k| (-n..=n).map(move |i| [4.0 * i as f64 + 1.0, 4.0 * k as f64 + 1.0])).map(|p| (p, s.cover.at(m[0] + p[0], m[1] + p[1]))).collect()
}

/// Whether a place lies in a box, `by` metres and more from its sides (below 0: up to so far outside it).
fn within(p: P2, a: P2, b: P2, by: f64) -> bool {
    p[0] >= a[0] + by && p[0] <= b[0] - by && p[1] >= a[1] + by && p[1] <= b[1] - by
}

/// An area lies on what the map has there, the later of two on the earlier; outside them all is as it was.
#[test]
fn an_area_gives_the_ground_its_kind() {
    let (map, g) = grove();
    let (a, b, c, d) = ([-100.0, -100.0], [100.0, -20.0], [20.0, -80.0], [80.0, -40.0]);
    let (was, is) = (joined(&map, &g), laid(&map, &g, &[kind(land::ROCK, boxed(a, b)), kind(land::GRAVEL, boxed(c, d))]));
    let mut seen = [0; 3];
    for ((p, was), (_, is)) in cells(&was, 180).into_iter().zip(cells(&is, 180)) {
        // (a cell is 4 m wide: not at the outlines)
        let want = match () {
            _ if within(p, c, d, 4.0) => (0, Cover::Gravel),
            _ if within(p, a, b, 4.0) && !within(p, c, d, -4.0) => (1, Cover::Rock),
            _ if !within(p, a, b, -4.0) => (2, was),
            _ => continue,
        };
        assert_eq!(is, want.1, "{p:?}, {was:?} before");
        seen[want.0] += 1;
    }
    assert!(seen.iter().all(|n| *n > 80), "{seen:?}");
}

/// Ground steeper than the join's own figure is rock whatever an area calls it.
#[test]
fn an_area_on_a_steep_slope_is_rock() {
    let m = middle(cell());
    let of = |rise: f64| cells(&laid(&Brick::default(), &ground(cell(), |p| Some(200.0 + rise * (p[1] - m[1]).clamp(-60.0, 60.0)), |_| 0.0, |_| None), &[kind(land::WETLAND, boxed([-50.0, -50.0], [50.0, 50.0]))]), 40);
    assert!(of(0.5).iter().all(|c| c.1 == Cover::Wetland));
    assert!(of(1.73).iter().all(|c| c.1 == Cover::Rock));
}

/// What grows goes by the area's kind: no tree on its sand, and the wood's others stand as they did, to the last one.
#[test]
fn no_tree_grows_on_an_areas_sand() {
    let (map, g) = grove();
    let (a, b) = ([-100.0, -100.0], [-20.0, -20.0]);
    let (was, is) = (trees_of(&joined(&map, &g)), trees_of(&laid(&map, &g, &[kind(land::SAND, boxed(a, b))])));
    assert!(was.iter().filter(|t| within(t.0, a, b, 4.0)).count() > 30 && !is.iter().any(|t| within(t.0, a, b, 4.0)));
    let outside = |all: &[(P2, Tree)]| all.iter().filter(|t| !within(t.0, a, b, -4.0)).map(|t| t.1).collect::<Vec<_>>();
    assert_eq!(outside(&was), outside(&is));
}

/// The least distance between two trees of an orchard [m].
fn nearest(all: &[P2]) -> f64 {
    let to = |i: usize| all[i + 1..].iter().map(|q| (all[i][0] - q[0]).hypot(all[i][1] - q[1])).fold(f64::INFINITY, f64::min);
    (0..all.len()).map(to).fold(f64::INFINITY, f64::min)
}

/// The rows of an orchard, by their trees' places from the brick's middle.
fn rows(s: &Scene) -> Vec<P2> {
    trees_of(s).into_iter().filter(|t| t.1.kind == 4).map(|t| t.0).collect()
}

/// An area of orchard has its rows; over an orchard of the map, or over another such area, they are its own and no others.
#[test]
fn an_orchard_over_an_orchard_has_its_rows_once() {
    let (map, g) = grove();
    let bare = Brick { land: map.land.iter().filter(|l| l.kind != land::ORCHARD).cloned().collect(), ..map.clone() };
    // (the map's lies from -60 to 60 and from 200 to 260; this one goes round it, turned by some 17 degrees)
    let m = middle(cell());
    let askew: Vec<P2> = [[-120.0, 160.0], [100.0, 230.0], [70.0, 330.0], [-150.0, 260.0]].map(|p: P2| [m[0] + p[0], m[1] + p[1]]).to_vec();
    let own = rows(&laid(&bare, &g, &[kind(land::ORCHARD, askew.clone())]));
    assert!(own.len() > 500 && nearest(&own) > 4.0, "{} trees, {:.1} m", own.len(), nearest(&own));
    // (those of the map that the area leaves outside stay)
    let mine = |p: &P2| {
        let p = [m[0] + p[0], m[1] + p[1]];
        (0..4).all(|i| {
            let (a, b) = (askew[i], askew[(i + 1) % 4]);
            (b[0] - a[0]) * (p[1] - a[1]) - (b[1] - a[1]) * (p[0] - a[0]) > 0.0
        })
    };
    // (at its edge a tree more may stand, where the ground beside it is orchard too)
    let once = |all: &[P2]| {
        let in_it: Vec<P2> = all.iter().filter(|p| mine(p)).copied().collect();
        assert!(own.iter().filter(|p| mine(p)).all(|p| in_it.contains(p)) && nearest(&in_it) > 4.0, "{} trees, {:.1} m", in_it.len(), nearest(&in_it));
    };
    once(&rows(&laid(&map, &g, &[kind(land::ORCHARD, askew.clone())])));
    let wide = kind(land::ORCHARD, boxed([-200.0, 150.0], [200.0, 350.0]));
    let two = rows(&laid(&map, &g, &[wide.clone(), kind(land::ORCHARD, askew.clone())]));
    once(&two);
    assert!(two.len() > own.len() + 500, "the wide one's rows stand round it: {}", two.len());
}

/// An orchard as wide as a country has the rows here that one round the brick has: a brick walks its own part.
#[test]
fn a_very_wide_orchard_has_its_rows_here() {
    let (map, g) = grove();
    let near = |s: Scene| rows(&s).into_iter().filter(|p| within(*p, [-400.0, -400.0], [400.0, 400.0], 0.0)).collect::<Vec<_>>();
    let of = |half: f64| near(laid(&map, &g, &[kind(land::ORCHARD, boxed([-half, -0.5 * half], [half, 0.5 * half]))]));
    let (small, large) = (of(8000.0), of(3_000_000.0));
    assert!(small.len() > 10_000, "{}", small.len());
    assert_eq!(small, large);
}

/// An orchard of ours over the line between two bricks: both have the same rows there, each tree once.
#[test]
fn an_areas_orchard_over_two_bricks_is_one() {
    let a = cell();
    let ([x, z], other) = east_side(a);
    let area = kind(land::ORCHARD, vec![[x - 150.0, z - 60.0], [x + 130.0, z - 20.0], [x + 120.0, z + 70.0], [x - 160.0, z + 30.0]]);
    let grounds = [a, other].map(|c| ground(c, |_| Some(20.0), |_| 0.0, |_| None));
    let rims = [Rim::of(a, &grounds[0]), Rim::of(other, &grounds[1])];
    let none = Brick::default();
    let maps = [(a, &none), (other, &none)];
    let scene = |n: usize| {
        let b = join::Base::new([a, other][n], Records { maps: &maps, ground: &grounds[n], rims: &[&rims[1 - n]], past: Vec::new(), bricks: [a, other].into(), clear: &[], kinds: std::slice::from_ref(&area) });
        let (edge, inner) = (b.edge(), b.inner());
        b.scene(inner, &[&edge])
    };
    let [p, q] = [0, 1].map(|n| at_the_line(&scene(n), x, 50.0));
    assert!(p.len() > 200, "{}", p.len());
    assert_eq!(p, q);
    assert!(nearest(&p.iter().map(|t| [t.p[0] as f64, t.p[2] as f64]).collect::<Vec<_>>()) > 4.0);
}

/// Paving of ours, `surface::*`.
fn yard(surface: i32, outline: Vec<P2>) -> KindArea {
    KindArea { kind: land::SQUARE, surface: Some(surface), grows: None, outline }
}

/// What a wheel finds at a place, from the brick's middle.
fn felt(t: &SceneTerrain, p: P2) -> m7_scene::Surface {
    let m = middle(cell());
    t.surface(m[0] + p[0], m[1] + p[1]).0
}

/// A street of the map from the west that ends 10 m inside the place of a yard, 30 m by 20 m about the brick's middle.
fn yards_street() -> Brick {
    let m = middle(cell());
    Brick { roads: vec![road([m[0] - 205.0, m[1]], 200)], ..Default::default() }
}

const YARD: [P2; 2] = [[-15.0, -10.0], [15.0, 10.0]];

/// Ground that is nowhere level.
fn uneven(p: P2) -> f64 {
    let m = middle(cell());
    50.0 + 0.03 * (p[0] - m[0]) + 1.5 * ((p[1] - m[1]) * 0.02).sin()
}

/// A car park of the map in the place of the yard.
fn park(kind: u8) -> Land {
    let m = middle(cell());
    Land { kind, tags: Tags::default(), rings: vec![ring([m[0] + YARD[0][0], m[1] + YARD[0][1]], [m[0] + YARD[1][0], m[1] + YARD[1][1]])] }
}

/// Paving of ours is asphalt under a wheel all over, whether a street runs into it or none is near; it lies on the ground,
/// and the street comes in without a step.
#[test]
fn a_yard_is_asphalt_with_a_street_and_without() {
    use m7_scene::Surface;
    let m = middle(cell());
    let g = ground(cell(), |p| Some(uneven(p)), |_| 0.0, |_| None);
    let inside = (-14..=14).flat_map(|x| (-9..=9).map(move |z| [x as f64, z as f64]));
    for map in [yards_street(), Brick::default()] {
        let bare = SceneTerrain::new(&laid(&map, &g, &[]));
        assert!(!matches!(felt(&bare, [0.0, 6.0]), Surface::Asphalt | Surface::Paint));
        let s = laid(&map, &g, &[yard(surface::ASPHALT, boxed(YARD[0], YARD[1]))]);
        assert!(cells(&s, 40).iter().filter(|c| within(c.0, YARD[0], YARD[1], 2.0)).all(|c| c.1 == Cover::Paved));
        let t = SceneTerrain::new(&s);
        for p in inside.clone() {
            assert!(matches!(felt(&t, p), Surface::Asphalt | Surface::Paint), "{p:?}: {:?}", felt(&t, p));
        }
        for p in inside.clone().filter(|p| map.roads.is_empty() || p[0] > 8.0) {
            let (y, h) = (t.ground_at(m[0] + p[0], m[1] + p[1]), uneven([m[0] + p[0], m[1] + p[1]]));
            assert!((y - h).abs() < 0.06, "{p:?}: at {y:.2}, the ground at {h:.2}");
        }
        for z in [-2.0, 0.0, 2.0] {
            let y = |i: i32| t.height_at_bare(m[0] - 40.0 + 0.1 * i as f64, m[1] + z);
            let worst = (1..530).map(|i| (y(i) - y(i - 1)).abs()).fold(0.0, f64::max);
            assert!(worst < 0.03, "a step of {worst:.3} m, {z} m off the street's middle");
        }
        // Beside it the ground is what it was.
        assert_eq!(felt(&t, [0.0, 13.0]), felt(&bare, [0.0, 13.0]));
    }
}

/// Where a street that lies lower than the ground beside it passes a yard, the yard rises from the street's edge to the ground
/// evenly: a start box may stand there. (In a car park of the map it lies at the street's level for 6 m, and then goes up at once.)
#[test]
fn a_yard_beside_a_lower_street_has_no_ledge() {
    let m = middle(cell());
    let g = ground(cell(), |p| Some(20.0 + 0.25 * ((p[1] - m[1] - 3.0) / 2.0).clamp(0.0, 1.0)), |_| 0.0, |_| None);
    let map = Brick { roads: vec![road([m[0] - 200.0, m[1]], 400)], ..Default::default() };
    let u = SceneTerrain::new(&laid(&map, &g, &[yard(surface::ASPHALT, boxed([-15.0, 0.0], [15.0, 25.0]))]));
    // (beside a car park of the map its surface is the same)
    let park = SceneTerrain::new(&laid(&Brick { land: vec![Land { kind: land::PARKING, tags: Tags::default(), rings: vec![ring([m[0] - 15.0, m[1]], [m[0] + 15.0, m[1] + 25.0])] }], ..map.clone() }, &g, &[]));
    let y = |t: &SceneTerrain, x: f64, z: f64| t.height_at_bare(m[0] + x, m[1] + z);
    for x in [-10.0, 0.0, 10.0] {
        for z in [-2.5, 0.0, 2.5] {
            assert_eq!(y(&park, x, z), y(&u, x, z), "the street at {x}, {z}");
        }
        let steps = (0..240).map(|k| (0.1 * k as f64, y(&u, x, 0.1 * (k + 1) as f64) - y(&u, x, 0.1 * k as f64)));
        let worst = steps.max_by(|a, b| a.1.abs().total_cmp(&b.1.abs())).unwrap();
        // (0.25 m over 5 m, by a smooth step: 7.5 % at its steepest, and some 4 % more where the ground itself still rises)
        assert!(worst.1.abs() < 0.013, "{:.0} mm in 10 cm, {:.1} m from the street's middle", 1000.0 * worst.1, worst.0);
        assert!((y(&u, x, 12.0) - 20.25).abs() < 0.02);
    }
}

/// A street through a yard is the street it was, and a yard of setts is stone beside it.
#[test]
fn a_street_through_a_yard_stays_and_setts_are_stone() {
    use m7_scene::Surface;
    let m = middle(cell());
    let g = ground(cell(), |p| Some(uneven(p)), |_| 0.0, |_| None);
    let map = Brick { roads: vec![road([m[0] - 200.0, m[1]], 400)], ..Default::default() };
    let was = laid(&map, &g, &[]);
    for (s, stone) in [(surface::ASPHALT, false), (surface::SETT, true)] {
        let is = laid(&map, &g, &[yard(s, boxed(YARD[0], YARD[1]))]);
        assert_eq!(was.roads.len(), is.roads.len());
        assert!(was.roads[0].samples.iter().zip(&is.roads[0].samples).all(|(a, b)| (a.p, a.y, a.hw) == (b.p, b.y, b.hw)));
        let t = SceneTerrain::new(&is);
        assert_eq!(felt(&t, [5.0, 7.0]), if stone { Surface::Stone } else { Surface::Asphalt });
        assert!(matches!(felt(&t, [5.0, 1.0]), Surface::Asphalt | Surface::Paint));
    }
}

/// A house of the map in a yard stands; a top of the lidar in it gives no tree, tall or low.
#[test]
fn a_yard_takes_away_nothing_but_trees() {
    let m = middle(cell());
    let at = |p: P2| [m[0] + p[0], m[1] + p[1]];
    let mut g = ground(cell(), |_| Some(20.0), |_| 0.0, |_| None);
    let node = m.map(|v| (v / NODE) as i64);
    g.tops = [(-4, -3, false), (3, 3, true), (-2, 12, false)].map(|(i, k, low)| Top { i: node[0] + i, k: node[1] + k, dm: if low { 15 } else { 60 }, low }).to_vec();
    let house = Line { id: 1, kind: m7_osm_format::house::HOUSE, pts: ring(at([5.0, -8.0]), at([12.0, -2.0])), ..Default::default() };
    let map = Brick { houses: vec![house], ..Default::default() };
    let (was, is) = (laid(&map, &g, &[]), laid(&map, &g, &[yard(surface::ASPHALT, boxed(YARD[0], YARD[1]))]));
    assert_eq!((was.trees.len(), is.trees.len()), (3, 1));
    assert!(trees_of(&is)[0].0[1] > 20.0);
    assert_eq!((was.buildings.len(), &was.buildings), (1, &is.buildings));
}

/// The raised pavement of a street that passes a yard is as wide as it was: the ground between it and the yard stays ground.
#[test]
fn a_yard_makes_no_streets_pavement_wider() {
    use m7_scene::Surface;
    let m = middle(cell());
    let at = |p: P2| [m[0] + p[0], m[1] + p[1]];
    let g = ground(cell(), |_| Some(20.0), |_| 0.0, |_| None);
    // (two houses 2.5 m from the street's edge give it a pavement, over the gap between them too; the yard lies in the gap)
    let house = |id: u64, a: f64, b: f64| Line { id, kind: m7_osm_format::house::HOUSE, pts: ring(at([a, 5.5]), at([b, 16.0])), ..Default::default() };
    let mut street = road([m[0] - 200.0, m[1]], 400);
    street.ways[0].kind = way::RESIDENTIAL;
    let map = Brick { roads: vec![street], houses: vec![house(1, -24.0, -3.0), house(2, 3.0, 24.0)], ..Default::default() };
    let was = SceneTerrain::new(&laid(&map, &g, &[]));
    let is = SceneTerrain::new(&laid(&map, &g, &[yard(surface::ASPHALT, boxed([-2.5, 9.0], [2.5, 30.0]))]));
    let wide = |t: &SceneTerrain, x: f64| (0..90).filter(|k| felt(t, [x, 0.1 * *k as f64]) == Surface::Pavement).count();
    for x in [-2.0, 0.0, 2.0] {
        assert!((15..=21).contains(&wide(&was, x)), "at {x}: {} dm wide without the yard", wide(&was, x));
        // (the paving's net has a node every half metre)
        assert!(wide(&is, x).abs_diff(wide(&was, x)) <= 5, "at {x}: {} dm wide beside the yard, {} without", wide(&is, x), wide(&was, x));
        assert_eq!(felt(&is, [x, 12.0]), Surface::Asphalt);
    }
}

/// A wall of the map beside a street stands on through a yard, where a car park of the map cuts it.
#[test]
fn a_wall_of_the_map_stands_on_in_a_yard() {
    let m = middle(cell());
    let at = |x: f64, z: f64| [m[0] + x, m[1] + z];
    // (it holds the ground over the street, 3 m higher)
    let g = ground(cell(), |p| Some(20.0 + 3.0 * ((p[1] - m[1] - 6.0) / 2.0).clamp(0.0, 1.0)), |_| 0.0, |_| None);
    let w = Line { id: 3, kind: barrier::WALL, pts: [at(60.0, 7.0), at(140.0, 7.0)].map(|p| p.map(|v| (v * 100.0) as i32)).to_vec(), ..Default::default() };
    let map = Brick { roads: vec![road(m, 200)], barriers: vec![w], ..Default::default() };
    let s = laid(&map, &g, &[yard(surface::ASPHALT, boxed([80.0, 5.0], [120.0, 60.0]))]);
    let stands = |x: f64| s.walls.iter().filter(|w| w.thick == 0.35).any(|w| w.pts.windows(2).any(|p| (p[0][0] - m[0] - x) * (p[1][0] - m[0] - x) <= 0.0));
    assert_eq!([74.0, 88.0, 100.0, 112.0, 126.0].map(stands), [true; 5]);
}

/// Wider than a paved square may be it is the kind of ground alone, as on the map.
#[test]
fn a_very_wide_yard_is_paved_ground_and_no_square() {
    use m7_scene::Surface;
    let s = laid(&yards_street(), &ground(cell(), |_| Some(20.0), |_| 0.0, |_| None), &[yard(surface::ASPHALT, boxed([-150.0, -30.0], [150.0, 30.0]))]);
    assert_eq!(felt(&SceneTerrain::new(&s), [100.0, 10.0]), Surface::Ground(Cover::Paved));
    assert!(join::too_wide(&boxed([-150.0, -30.0], [150.0, 30.0])) && !join::too_wide(&boxed([-120.0, -30.0], [120.0, 30.0])));
}

/// An area lies on the paving under it: what it covers wholly, a car park of the map or a yard of ours, is none any more; what
/// it covers in part stays.
#[test]
fn an_area_over_a_car_park_covers_it() {
    use m7_scene::Surface;
    let g = ground(cell(), |_| Some(20.0), |_| 0.0, |_| None);
    let map = Brick { land: vec![park(land::PARKING)], ..yards_street() };
    let grass = |half: P2| kind(land::GRASS, boxed([-half[0], -half[1]], half));
    let at = |map: &Brick, kinds: &[KindArea]| felt(&SceneTerrain::new(&laid(map, &g, kinds)), [8.0, 7.0]);
    assert_eq!(at(&map, &[]), Surface::Asphalt);
    assert_eq!(at(&map, &[grass([20.0, 15.0])]), Surface::Ground(Cover::Grass));
    assert_eq!(at(&map, &[grass([20.0, 9.0])]), Surface::Asphalt);
    // (a yard of ours under a smaller lawn: the lawn's place in the list is after it)
    let mine = yard(surface::ASPHALT, boxed(YARD[0], YARD[1]));
    assert_eq!(at(&yards_street(), &[mine.clone(), grass([20.0, 15.0])]), Surface::Ground(Cover::Grass));
    assert_eq!(at(&yards_street(), &[grass([20.0, 15.0]), mine.clone()]), Surface::Asphalt);
    // Stone of the map under our asphalt is asphalt.
    let mut setts = map.clone();
    (setts.land[0].kind, setts.land[0].tags) = (land::SQUARE, tags(&[(key::SURFACE, surface::SETT)]));
    assert_eq!((at(&setts, &[]), at(&setts, &[yard(surface::ASPHALT, boxed([-20.0, -15.0], [20.0, 15.0]))])), (Surface::Stone, Surface::Asphalt));
}

/// A square of the map says in the scene's paint that it is one, as before; asphalt of ours says nothing there and is drawn
/// as a street's.
#[test]
fn a_square_of_the_map_is_marked_and_our_asphalt_is_not() {
    use m7_scene::format::paint;
    let g = ground(cell(), |_| Some(20.0), |_| 0.0, |_| None);
    let kinds_of = |s: Scene| s.paint.iter().map(|p| p.kind).filter(|k| [paint::SQUARE, paint::SETTS].contains(k)).collect::<Vec<_>>();
    assert_eq!(kinds_of(laid(&Brick { land: vec![park(land::PARKING)], ..yards_street() }, &g, &[])), [paint::SQUARE]);
    assert_eq!(kinds_of(laid(&yards_street(), &g, &[yard(surface::ASPHALT, boxed(YARD[0], YARD[1]))])), Vec::<u8>::new());
    assert_eq!(kinds_of(laid(&yards_street(), &g, &[yard(surface::SETT, boxed(YARD[0], YARD[1]))])), [paint::SETTS]);
}

/// A yard over the line between two bricks, a street running into it: both have the same squares of paving, the same
/// cover and the same ground there.
#[test]
fn a_yard_over_two_bricks_is_one() {
    let a = cell();
    let ([x, z], other) = east_side(a);
    let h = |p: P2| Some(50.0 + 0.03 * (p[0] - x) + 2.0 * (p[1] * 0.013).cos());
    let maps = shared(&[a, other], &Brick { roads: vec![road([x - 220.0, z], 200)], ..Default::default() });
    let maps = [(a, &maps[0]), (other, &maps[1])];
    let grounds = [a, other].map(|c| ground(c, h, |_| 0.0, |_| None));
    let rims = [Rim::of(a, &grounds[0]), Rim::of(other, &grounds[1])];
    let area = [yard(surface::ASPHALT, vec![[x - 30.0, z - 20.0], [x + 25.0, z - 20.0], [x + 25.0, z + 20.0], [x - 30.0, z + 20.0]])];
    let base = |n: usize| join::Base::new([a, other][n], Records { maps: &maps, ground: &grounds[n], rims: &[&rims[1 - n]], past: Vec::new(), bricks: [a, other].into(), clear: &[], kinds: &area });
    let edge = [base(0).edge(), base(1).edge()];
    let [p, q] = [0, 1].map(|n| {
        let b = base(n);
        let inner = b.inner();
        b.scene(inner, &[&edge[0], &edge[1]])
    });
    let (t, w) = (SceneTerrain::new(&p), SceneTerrain::new(&q));
    for (i, k) in (-28..=23).flat_map(|i| (-18..=18).map(move |k| (i, k))) {
        let at = [x + i as f64, z + k as f64];
        let on = [&t, &w].map(|t| t.surface(at[0], at[1]).0);
        assert!(on.iter().all(|s| matches!(s, m7_scene::Surface::Asphalt | m7_scene::Surface::Paint)), "{on:?} at {i}, {k}");
        assert!((t.ground_at(at[0], at[1]) - w.ground_at(at[0], at[1])).abs() < 1e-3);
        assert_eq!(p.cover.at(at[0], at[1]), q.cover.at(at[0], at[1]));
    }
}

/// Water in or under an outline by the map alone: a lake, the sea right of a coast's line; not the land beside them.
#[test]
fn paving_on_open_water_is_found() {
    let m = middle(cell());
    let lake = Water { id: 5, tags: Tags::default(), rings: vec![ring([m[0] - 40.0, m[1] - 40.0], [m[0] + 40.0, m[1] + 40.0])] };
    let map = Brick { waters: vec![lake], lines: vec![coast([m[0], m[1] + 300.0])], ..Default::default() };
    let wet = |a: P2, b: P2| join::on_water(&[(cell(), &map)], &boxed(a, b));
    // (in the lake, round it, over its shore; over the coast, out at sea)
    assert!(wet([-5.0, -5.0], [5.0, 5.0]) && wet([-50.0, -50.0], [50.0, 50.0]) && wet([30.0, -10.0], [60.0, 10.0]) && wet([-60.0, -5.0], [60.0, 5.0]));
    assert!(wet([0.0, 290.0], [20.0, 310.0]) && wet([0.0, 400.0], [20.0, 420.0]));
    assert!(!wet([60.0, -10.0], [90.0, 10.0]) && !wet([0.0, 260.0], [20.0, 290.0]));
}

/// A yard beside a street that is cut into a hill, and what it costs: within 9 m of the yard the street has no holding wall of
/// the join's, as at a junction, and the hill runs up from its edge.
#[test]
fn a_street_on_a_hillside_beside_a_yard() {
    let m = middle(cell());
    let map = Brick { roads: vec![road([m[0] - 200.0, m[1]], 400)], ..Default::default() };
    let g = ground(cell(), beside(m, 6.0, 1.0, |_| true), |_| 0.0, |_| None);
    let reach = |s: &Scene| -> Vec<bool> { (-10..=10).map(|k| holding(s, m).iter().any(|(_, r)| r[0] <= 10.0 * k as f64 && r[1] >= 10.0 * k as f64)).collect() };
    let (was, is) = (laid(&map, &g, &[]), laid(&map, &g, &[yard(surface::ASPHALT, boxed([-15.0, -30.0], [15.0, -8.0]))]));
    assert!(reach(&was).iter().all(|h| *h), "{:?}", reach(&was));
    let gone: Vec<i32> = reach(&is).iter().zip(-10..).filter(|h| !h.0).map(|h| 10 * h.1).collect();
    assert_eq!(gone, [-20, -10, 0, 10, 20]);
    let t = SceneTerrain::new(&is);
    assert!((t.ground_at(m[0], m[1]) - 20.0).abs() < 0.05 && matches!(felt(&t, [0.0, 1.0]), m7_scene::Surface::Asphalt | m7_scene::Surface::Paint));
}

/// From far the ground has an area's kind at the nodes that lie in it, 16 m apart, and everywhere else what it had: rock
/// over a hillside, and a yard's paving at the few it holds.
#[test]
fn an_area_gives_the_ground_its_kind_from_far() {
    let m = middle(cell());
    let map = Brick { land: vec![Land { kind: land::GRASS, tags: Tags::default(), rings: vec![ring([m[0] - 500.0, m[1] - 500.0], [m[0] + 500.0, m[1] + 500.0])] }], ..Default::default() };
    let k = m.map(|v| (v / 16.0).round() as i64);
    let own = Far { nodes: Nodes::of([k[0] - 50, k[1] - 50, k[0] + 50, k[1] + 50], |i, _| Some(5000 + (i - k[0]) as i32 * 20)), ..Default::default() };
    let of = |kinds: &[KindArea]| join::coarse(cell(), &[(cell(), &map)], &own, &[], &[], kinds, |_| None);
    let was = of(&[]);
    let (hill, park) = ([[-300.0, -300.0], [300.0, 300.0]], [[-15.0, -10.0], [15.0, 10.0]]);
    for (area, [a, b], want, least, most) in [(kind(land::ROCK, boxed(hill[0], hill[1])), hill, Cover::Rock, 1300, 1500), (yard(surface::ASPHALT, boxed(park[0], park[1])), park, Cover::Paved, 1, 4)] {
        let is = of(&[area]);
        assert!(is.far.h.iter().zip(&was.far.h).all(|(a, b)| a.to_bits() == b.to_bits()));
        let mut n = 0;
        for (j, (v, w)) in is.cover.h.iter().zip(&was.cover.h).enumerate() {
            let p = [is.cover.x0 + 16.0 * (j % is.cover.nx) as f64 - m[0], is.cover.z0 + 16.0 * (j / is.cover.nx) as f64 - m[1]];
            if within(p, a, b, 0.0) {
                assert_eq!(*v, want as u8 as f32, "{p:?}");
                n += 1;
            } else {
                assert_eq!(v.to_bits(), w.to_bits(), "{p:?}");
            }
        }
        assert!((least..=most).contains(&n), "{n} nodes in it");
    }
}

/// A field of vines, as the map says one: its corners in turn, in the brick's frame [m].
fn vineyard(outline: &[P2]) -> Land {
    let mut l = Land { kind: land::ORCHARD, tags: Tags::default(), rings: vec![outline.iter().map(|p| p.map(|v| (v * 100.0).round() as i32)).collect()] };
    l.tags.set(key::GROWS, m7_osm_format::grows::VINES);
    l
}

/// Land the map calls an orchard is a vineyard where vines grow on it, near and from far, and as in an orchard no tree of the
/// lidar's stands there.
#[test]
fn a_vineyard_is_ground_of_its_own() {
    let m = middle(cell());
    let (vines, trees) = ([[-120.0, -60.0], [-20.0, 60.0]], [[20.0, -60.0], [120.0, 60.0]]);
    let mut orchard = vineyard(&boxed(trees[0], trees[1]));
    orchard.tags = Tags::default();
    let map = Brick { land: vec![vineyard(&boxed(vines[0], vines[1])), orchard], ..Default::default() };
    let mut g = ground(cell(), |_| Some(50.0), |_| 0.0, |_| None);
    let node = m.map(|v| (v / NODE) as i64);
    g.tops = [-35, 35].map(|i| Top { i: node[0] + i, k: node[1], dm: 90, low: false }).to_vec();
    let s = joined(&map, &g);
    let mut seen = [0; 2];
    for (p, c) in cells(&s, 140) {
        for (k, (b, want)) in [(vines, Cover::Vineyard), (trees, Cover::Orchard)].into_iter().enumerate() {
            if within(p, b[0], b[1], 4.0) {
                assert_eq!(c, want, "{p:?}");
                seen[k] += 1;
            }
        }
    }
    assert!(seen[0] > 400 && seen[0] == seen[1], "{seen:?}");
    assert!(s.trees.iter().all(|t| t.height < 9.0), "a tree of the lidar's");
    let k = m.map(|v| (v / 16.0).round() as i64);
    let own = Far { nodes: Nodes::of([k[0] - 20, k[1] - 20, k[0] + 20, k[1] + 20], |_, _| Some(5000)), ..Default::default() };
    let far = join::coarse(cell(), &[(cell(), &map)], &own, &[], &[], &[], |_| None);
    let of = |c: Cover| far.cover.h.iter().filter(|v| **v == c as u8 as f32).count();
    assert!(of(Cover::Vineyard) >= 35 && of(Cover::Vineyard).abs_diff(of(Cover::Orchard)) <= 14, "{} and {}", of(Cover::Vineyard), of(Cover::Orchard));
}

/// To a wheel vines grow on the ground of an orchard.
#[test]
fn a_vineyard_is_an_orchard_to_the_wheel() {
    use m7_physics::Moisture;
    use m7_scene::Surface;
    assert_eq!(Cover::Vineyard.mu(), Cover::Orchard.mu());
    for m in [Moisture::Dry, Moisture::Wet] {
        assert_eq!(Surface::Ground(Cover::Vineyard).soil_of(m), Surface::Ground(Cover::Orchard).soil_of(m));
    }
    assert_eq!(Cover::from_u8(Cover::Vineyard as u8), Cover::Vineyard);
}

/// The bays of vines: where their middles are from the brick's middle, and themselves.
fn bays(s: &Scene) -> Vec<(P2, Tree)> {
    trees_of(s).into_iter().filter(|t| t.1.row.is_some()).collect()
}

/// A bay's two ends, from the brick's middle: across the ground, and up.
fn ends(b: &(P2, Tree)) -> [[f64; 3]; 2] {
    let r = b.1.row.unwrap().map(f64::from);
    [-0.5, 0.5].map(|k| [0, 1, 2].map(|i| [b.0[0], b.1.p[1] as f64, b.0[1]][i] + k * BAYS[0][0] * r[i]))
}

/// How far each bay's middle is from the next in its row and from the nearest row beside it [m].
fn spacings(b: &[(P2, Tree)]) -> (f64, f64) {
    let r = b[0].1.row.unwrap().map(f64::from);
    let of = |p: P2| [p[0] * r[0] + p[1] * r[2], p[1] * r[0] - p[0] * r[2]];
    let all: Vec<P2> = b.iter().map(|b| of(b.0)).collect();
    let least = |along: usize| {
        let gaps = all.iter().flat_map(|p| all.iter().map(move |q| [(p[0] - q[0]).abs(), (p[1] - q[1]).abs()]));
        gaps.filter(|d| d[1 - along] < 0.05 && d[along] > 0.05).map(|d| d[along]).fold(f64::MAX, f64::min)
    };
    (least(0), least(1))
}

/// A made field from the brick's middle, `turn` degrees round, on ground that rises by `up` for a metre east and south.
fn field_of(half: P2, turn: f64, up: P2) -> (Vec<P2>, Scene) {
    let m = middle(cell());
    let (s, c) = turn.to_radians().sin_cos();
    let ring: Vec<P2> = [[-half[0], -half[1]], [half[0], -half[1]], half, [-half[0], half[1]]].map(|p: P2| [p[0] * c - p[1] * s, p[0] * s + p[1] * c]).to_vec();
    let at: Vec<P2> = ring.iter().map(|p| [m[0] + p[0], m[1] + p[1]]).collect();
    let g = ground(cell(), |p| Some(80.0 + up[0] * (p[0] - m[0]) + up[1] * (p[1] - m[1])), |_| 0.0, |_| None);
    (ring, joined(&Brick { land: vec![vineyard(&at)], ..Default::default() }, &g))
}

/// Vines stand in rows along the longest side of their field, bay on bay, and no tree of an orchard is among them.
#[test]
fn a_vineyard_has_bays_in_rows() {
    let (ring, s) = field_of([30.0, 20.0], 24.0, [0.0, 0.0]);
    let b = bays(&s);
    assert!((60..=96).contains(&b.len()), "{} bays on 2,400 m2", b.len());
    assert_eq!(kinds(&s)[4], 0);
    for (p, t) in &b {
        let r = t.row.unwrap();
        assert!((t.kind, t.height) == (10, BAYS[0][2] as f32) && r[1].abs() < 1e-6, "{t:?}");
        let turn = (r[2] as f64).atan2(r[0] as f64).to_degrees().rem_euclid(180.0);
        assert!((turn - 24.0).abs() <= 2.6 && (r[0].hypot(r[2]) - 1.0).abs() < 1e-5, "{turn}");
        assert!((t.p[1] - 80.0).abs() < 0.02);
        assert!(ends(&(*p, *t)).iter().all(|e| inside(&ring, [e[0], e[2]])), "{p:?} sticks out");
    }
    let (along, apart) = spacings(&b);
    assert!((along - 5.0).abs() < 0.01 && (apart - 5.0).abs() < 0.01, "{along} and {apart}");
}

/// Whether a place lies in a ring.
fn inside(ring: &[P2], p: P2) -> bool {
    let sides = (0..ring.len()).map(|i| (ring[i], ring[(i + 1) % ring.len()]));
    sides.filter(|(a, b)| (a[1] > p[1]) != (b[1] > p[1]) && p[0] < a[0] + (p[1] - a[1]) * (b[0] - a[0]) / (b[1] - a[1])).count() % 2 == 1
}

/// No bay stands where a road, a house or the field's end leaves it no room, along all of its length; a field too small for
/// one has none.
#[test]
fn a_bay_keeps_to_its_field() {
    let m = middle(cell());
    let at = |p: P2| [m[0] + p[0], m[1] + p[1]];
    let map = Brick {
        roads: vec![road(at([-200.0, 0.0]), 400)],
        houses: vec![Line { id: 1, kind: m7_osm_format::house::HOUSE, pts: ring(at([20.0, 30.0]), at([30.0, 40.0])), ..Default::default() }],
        land: vec![vineyard(&boxed([-80.0, -70.0], [80.0, 70.0]))],
        ..Default::default()
    };
    let b = bays(&joined(&map, &ground(cell(), |_| Some(20.0), |_| 0.0, |_| None)));
    assert!(b.len() > 500, "{}", b.len());
    for e in b.iter().flat_map(|b| ends(b).to_vec().into_iter().chain([[b.0[0], 0.0, b.0[1]]])) {
        assert!(e[2].abs() > 5.0, "{e:?} on the road, 3 m each way");
        assert!(!within([e[0], e[2]], [20.0, 30.0], [30.0, 40.0], -2.0), "{e:?} at the house");
    }
    for half in [[2.0, 30.0], [1.5, 1.5], [30.0, 1.0]] {
        let (ring, s) = field_of(half, 0.0, [0.1, 0.0]);
        assert!(bays(&s).iter().all(|b| ends(b).iter().all(|e| inside(&ring, [e[0], e[2]]))), "{half:?}");
    }
    assert!(bays(&field_of([1.5, 1.5], 0.0, [0.0, 0.0]).1).is_empty());
}

/// On a slope along its row a bay rises with the ground, and one begins where the one before it ends.
#[test]
fn bays_follow_a_slope() {
    let (_, s) = field_of([40.0, 20.0], 0.0, [0.2, 0.0]);
    let b = bays(&s);
    assert!(b.len() > 60, "{}", b.len());
    let mut met = 0;
    for one in &b {
        let r = one.1.row.unwrap();
        assert!((r[1] - 0.2 * r[0]).abs() < 0.01, "{r:?}");
        for other in b.iter().filter(|o| (o.0[1] - one.0[1]).abs() < 0.1 && ((o.0[0] - one.0[0]) - 5.0).abs() < 0.1) {
            let [e, w] = [ends(one), ends(other)].map(|mut e| { e.sort_by(|a, b| a[0].total_cmp(&b[0])); e });
            assert!((0..3).all(|k| (e[1][k] - w[0][k]).abs() < 0.05), "{e:?} and {w:?}");
            met += 1;
        }
    }
    assert!(met > 50, "{met}");
}

/// On level ground the pergolas are double; where a field rises as a whole they are single, in closer rows, with the arm, on the
/// right of the row's way, on the downhill side. Terraces are a slope.
#[test]
fn a_slope_has_single_pergolas() {
    let of = |up: P2| bays(&field_of([40.0, 25.0], 15.0, up).1);
    let kinds = |b: &[(P2, Tree)]| b.iter().map(|b| b.1.kind).collect::<std::collections::BTreeSet<_>>().into_iter().collect::<Vec<_>>();
    assert_eq!(kinds(&of([0.03, 0.0])), [10]);
    for up in [[0.08, 0.0], [-0.08, 0.0], [0.0, 0.08], [0.0, -0.08], [0.3, 0.3]] {
        let b = of(up);
        assert!(b.len() > 180 && kinds(&b) == [11], "{up:?}: {} bays, {:?}", b.len(), kinds(&b));
        for (_, t) in &b {
            let r = t.row.unwrap();
            assert_eq!(t.height, BAYS[1][2] as f32);
            let right = [-r[2] as f64, r[0] as f64];
            assert!(right[0] * up[0] + right[1] * up[1] < 0.0, "{up:?}: the arm points uphill, {r:?}");
        }
        let (along, apart) = spacings(&b);
        assert!((along - 5.0).abs() < 0.01 && (apart - 3.0).abs() < 0.01, "{along} and {apart}");
    }
    // (terraces 6 m wide, each level, 1.2 m one over the other: a slope of 20 %)
    let m = middle(cell());
    let g = ground(cell(), |p| Some(80.0 + 1.2 * ((p[1] - m[1]) / 6.0).floor()), |_| 0.0, |_| None);
    let b = bays(&joined(&Brick { land: vec![vineyard(&boxed([-40.0, -30.0], [40.0, 30.0]))], ..Default::default() }, &g));
    assert!(b.len() > 100 && kinds(&b) == [11], "{} bays, {:?}", b.len(), kinds(&b));
}

/// A field without ground under it has no vines.
#[test]
fn no_vines_without_ground() {
    let m = middle(cell());
    let g = ground(cell(), |p| ((p[0] - m[0]).abs() > 60.0).then_some(20.0), |_| 0.0, |_| None);
    let b = bays(&joined(&Brick { land: vec![vineyard(&boxed([-40.0, -30.0], [40.0, 30.0]))], ..Default::default() }, &g));
    assert!(b.iter().all(|b| b.1.p[1].is_finite()));
}

/// A vineyard over the line between two bricks is one: all its bays, each once, of one kind and in unbroken rows, also where each
/// brick's part has another longest side, or another slope, than the other's.
#[test]
fn a_vineyard_over_two_bricks_is_one() {
    let a = cell();
    let ([x, z], other) = east_side(a);
    let f = frame_of(a);
    // (how far it goes west, east, and to either side; how the ground rises to the south in the west and in the east)
    for (west, east, half, up) in [(63.0, 58.0, 20.0, [0.0, 0.0]), (63.0, 58.0, 20.0, [0.1, 0.1]), (70.0, 30.0, 30.0, [0.0, 0.0]), (70.0, 30.0, 30.0, [0.1, 0.1]), (63.0, 58.0, 25.0, [0.0, 0.09]), (63.0, 58.0, 25.0, [0.12, 0.02])] {
        let what = format!("{west} m and {east} m by {}, rising {up:?}", 2.0 * half);
        let map = Brick { land: vec![vineyard(&[[x - west, z - half], [x + east, z - half], [x + east, z + half], [x - west, z + half]])], ..Default::default() };
        let rise = move |p: P2| up[0] + (up[1] - up[0]) * ((p[0] - x) / 40.0 + 0.5).clamp(0.0, 1.0);
        let (two, _) = side_by_side([a, other], &map, |p: P2| Some(50.0 + rise(p) * (p[1] - z)));
        // (a brick draws what stands in its own cell)
        let own: Vec<&Tree> = two.iter().zip([a, other]).flat_map(|(s, c)| s.trees.iter().filter(move |t| f.cell(t.p[0] as f64, t.p[2] as f64, c.level) == c)).collect();
        assert!(own.iter().all(|t| t.row.is_some() && t.kind == own[0].kind), "{what}: two kinds");
        let single = own[0].kind == 11;
        if up[0] == up[1] {
            assert_eq!(single, up[0] > 0.0, "{what}");
        }
        let way = own[0].row.unwrap();
        assert!(own.iter().all(|t| t.row.unwrap()[0] * way[0] > 0.9), "{what}: a row turns");
        let mut rows: std::collections::BTreeMap<i64, Vec<f64>> = Default::default();
        for t in &own {
            rows.entry((t.p[2] as f64 - z).round() as i64).or_default().push(t.p[0] as f64 - x);
        }
        assert!(rows.len() as f64 >= 2.0 * half / BAYS[usize::from(single)][1] - 1.5, "{what}: {} rows", rows.len());
        for (k, mut r) in rows {
            r.sort_by(f64::total_cmp);
            assert!(r[0] < 7.5 - west && r[r.len() - 1] > east - 7.5, "{what}, row {k}: {r:?}");
            assert!(r.windows(2).all(|w| (w[1] - w[0] - 5.0).abs() < 0.01), "{what}, row {k}: {r:?}");
        }
        // The two have the same bays in the strip that both hold.
        for (s, o) in [(&two[0], &two[1]), (&two[1], &two[0])] {
            for t in s.trees.iter().filter(|t| (t.p[0] as f64 - x).abs() < 40.0) {
                assert!(o.trees.iter().any(|u| u.kind == t.kind && (0..3).all(|k| (u.p[k] - t.p[k]).abs() < 0.02)), "{what}: {t:?} in one alone");
            }
        }
    }
}

/// An area of ours has its own plants and no others, vines over an orchard of the map as trees over its vineyard; outside it the
/// map's stand.
#[test]
fn the_upper_area_has_the_plants() {
    let g = ground(cell(), |_| Some(50.0), |_| 0.0, |_| None);
    let (wide, small) = ([[-100.0, -60.0], [100.0, 60.0]], [[-40.0, -30.0], [40.0, 30.0]]);
    let field = |b: [P2; 2], vines: bool| {
        let mut l = vineyard(&boxed(b[0], b[1]));
        if !vines {
            l.tags = Tags::default();
        }
        l
    };
    for vines in [true, false] {
        let area = KindArea { grows: vines.then_some(m7_osm_format::grows::VINES), ..kind(land::ORCHARD, boxed(small[0], small[1])) };
        let s = laid(&Brick { land: vec![field(wide, !vines)], ..Default::default() }, &g, &[area]);
        let (mut inside, mut outside) = (0, 0);
        for (p, t) in trees_of(&s) {
            // (a row may end up to a cover's cell from the outline)
            if within(p, small[0], small[1], 4.0) {
                assert_eq!(t.row.is_some(), vines, "{p:?}");
                inside += 1;
            } else if !within(p, small[0], small[1], -4.0) {
                assert_eq!(t.row.is_some(), !vines, "{p:?}");
                outside += 1;
            }
        }
        assert!(inside > 90 && outside > 500, "{inside} in it, {outside} round it");
        assert_eq!(s.cover.at(middle(cell())[0], middle(cell())[1]), if vines { Cover::Vineyard } else { Cover::Orchard });
    }
}

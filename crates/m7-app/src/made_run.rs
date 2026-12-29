//! A made-up timed run on a made-up place, for the tests of the run on the roads: its streets, its
//! course's file, and the set of two folders it is driven on.
//!
//! In metres east and south of the brick's middle, all of it flat. The start box is on Via del Forno, which
//! goes east to Via della Salita, and that north to the main road (1). The main road runs east along
//! z = -600, turns back on a half circle of 400 m radius and runs west along z = 200. The finish street (4)
//! goes south from it at x = -1100, with the finish line across it at z = 350; before that, at x = -700, a
//! second way in goes south, then west, and comes to the line from its other side. A side street leaves the
//! main road in each of the two towns, and a lane lies by itself 150 m south of the main road.

use crate::made::{cell, ground, joined, middle, tags, through, P2};
use crate::scene::RoadScene;
use crate::challenges::Place;
use crate::race_route::Streets;
use crate::races::{Loaded, Races};
use m7_osm_format::{key, way, Brick, Road, Stretch};
use std::cell::Cell;
use std::path::{Path, PathBuf};
use std::sync::{Arc, OnceLock};

/// The start's name, and a place on the main road between two splits.
pub(crate) const START: &str = "Borgo Finto";
pub(crate) const HAMLET: &str = "Case Finte";
/// The two towns.
pub(crate) const TOWNS: [&str; 2] = [START, "Porto Finto"];
/// The splits: their names, their places on the main road and the way the run goes there (+1 east).
const SPLITS: [(&str, P2, f64); 6] = [
    ("Mulino", [-600.0, -600.0], 1.0),
    ("Ponticello", [300.0, -600.0], 1.0),
    ("Curvone", [1100.0, -600.0], 1.0),
    ("Fontana", [600.0, 200.0], -1.0),
    ("Cappella", [100.0, 200.0], -1.0),
    ("Vigna", [-300.0, 200.0], -1.0),
];

thread_local! {
    static OPEN: Cell<bool> = const { Cell::new(false) };
    static PUT: std::cell::RefCell<Option<Races>> = const { std::cell::RefCell::new(None) };
    /// How many times this thread's races changed (`challenge_list::file_moved`).
    pub(crate) static MOVES: Cell<u64> = const { Cell::new(0) };
}

/// `all` are the races there are, for this test's thread from now on.
pub(crate) fn put(all: Races) {
    PUT.set(Some(all));
}

/// The run's place in the table of timed places: a race of its own id, which no code names.
pub(crate) fn place() -> Place {
    Place::race("borgo-porto", "BORGO - PORTO")
}

/// The run alone as the races there are, in place of the game's own, for a test that has opened it
/// (`road`).
pub(crate) fn races() -> Option<Races> {
    static ALL: OnceLock<Races> = OnceLock::new();
    if let Some(all) = PUT.with_borrow(Clone::clone) {
        return Some(all);
    }
    OPEN.get().then(|| ALL.get_or_init(|| Arc::new(vec![Arc::new(Loaded::read("made up.json", text()).unwrap())])).clone())
}

/// The streets from the start to the main road, where they come to it, and the ways in's streets.
pub(crate) const CLIMB: [u64; 2] = [2, 3];
const JOIN: P2 = [-1200.0, -600.0];
pub(crate) const INS: [&[u64]; 2] = [&[4], &[5, 6, 4]];
pub(crate) fn join() -> P2 {
    let m = middle(cell());
    [m[0] + JOIN[0], m[1] + JOIN[1]]
}

/// The main road's number past the second way in.
const PAST_THE_FORK: u64 = 11;

/// The place's streets, for its route.
pub(crate) fn streets() -> Streets {
    let mut s = Streets::default();
    s.add(&map(), &(1..=PAST_THE_FORK).collect());
    s
}

/// All of them, as the race editor reads them.
pub(crate) fn every_street() -> Streets {
    let mut s = Streets::default();
    s.add_all(&map());
    s
}

/// The main road's points, each 20 m.
fn main_road() -> Vec<P2> {
    let mut p: Vec<P2> = (0..135).map(|i| [-1500.0 + 20.0 * i as f64, -600.0]).collect();
    p.extend((0..=63).map(|i| {
        let (s, c) = (std::f64::consts::PI * i as f64 / 63.0).sin_cos();
        [1200.0 + 400.0 * s, -200.0 - 400.0 * c]
    }));
    p.extend((1..=135).map(|i| [1200.0 - 20.0 * i as f64, 200.0]));
    p
}

/// A street from `a` to `b`, a point each 20 m.
fn street(a: P2, b: P2) -> Vec<P2> {
    let n = ((b[0] - a[0]).hypot(b[1] - a[1]) / 20.0).round();
    (0..=n as usize).map(|i| [0, 1].map(|k| a[k] + (b[k] - a[k]) * i as f64 / n)).collect()
}

/// The streets, each its number and its two ends (the main road, 1, is `main_road`).
const STREETS: [(u32, P2, P2); 8] = [
    (2, [-1300.0, -420.0], [-1200.0, -420.0]),
    (3, [-1200.0, -420.0], [-1200.0, -600.0]),
    (4, [-1100.0, 200.0], [-1100.0, 460.0]),
    (5, [-700.0, 200.0], [-700.0, 460.0]),
    (6, [-700.0, 460.0], [-1100.0, 460.0]),
    // (one in each town, and the lane)
    (7, [-1040.0, -600.0], [-1040.0, -760.0]),
    (8, [-900.0, 200.0], [-900.0, 40.0]),
    (9, [200.0, 350.0], [900.0, 350.0]),
];

fn map() -> Brick {
    let m = middle(cell());
    let of = |id: u32, kind: u8, width: i32, pts: Vec<P2>| -> Road {
        let mut r = through(id, &pts.iter().map(|p| [m[0] + p[0], m[1] + p[1]]).collect::<Vec<_>>());
        r.ways = vec![Stretch { from: 0, id: id as u64, kind, tags: tags(&[(key::WIDTH, width)]) }];
        r
    };
    let mut main = of(1, way::PRIMARY, 700, main_road());
    // (past the second way in the main road has another number, as a road's stretches have in the map)
    let from = main_road().iter().position(|p| *p == [-700.0, 200.0]).unwrap() as _;
    main.ways.push(Stretch { from, id: PAST_THE_FORK, ..main.ways[0].clone() });
    let mut roads = vec![main];
    roads.extend(STREETS.map(|(id, a, b)| of(id, way::RESIDENTIAL, 500, street(a, b))));
    let place = |n: &str, p: P2| m7_osm_format::Place { name: n.into(), kind: "village".into(), at: [m[0] + p[0], m[1] + p[1]].map(|v| (v * 100.0).round() as i32) };
    Brick { roads, places: vec![place(HAMLET, [0.0, -570.0])], ..Default::default() }
}

fn level() -> m7_open_format::Ground {
    ground(cell(), |_| Some(30.0), |_| 0.0, |_| None)
}

/// The place, joined, for the geometry of its roads (the main road is its road 0). From here on this test's
/// thread reads the made-up run's file, as the game reads a player's own copy.
pub(crate) fn road() -> Arc<RoadScene> {
    static ROAD: OnceLock<Arc<RoadScene>> = OnceLock::new();
    OPEN.set(true);
    ROAD.get_or_init(|| {
        let mut s = joined(&map(), &level());
        let t = m7_scene::join::set_down(&mut s);
        Arc::new(RoadScene::made(&(s, Arc::new(t))))
    })
    .clone()
}

/// The place as a set of two folders, written once a run.
pub(crate) fn set() -> &'static Path {
    static SET: OnceLock<PathBuf> = OnceLock::new();
    SET.get_or_init(|| crate::world_folders::set_of("run", map(), level()))
}

/// The run's file.
pub(crate) fn text() -> &'static str {
    static TEXT: OnceLock<String> = OnceLock::new();
    TEXT.get_or_init(|| crate::challenge_file::pretty(&course()))
}

fn course() -> serde_json::Value {
    use serde_json::json;
    let m = middle(cell());
    let g = m7_scene::geo::Georef::World(m7_open_format::frame_of(cell()));
    let ll = |p: P2| g.latlon([m[0] + p[0], m[1] + p[1]]);
    let line = |pts: &[P2]| pts.iter().map(|p| ll(*p)).collect::<Vec<_>>();
    // (`yaw`: a car's; 0 east, a quarter turn less south)
    let heading = |p: P2, yaw: f64| crate::challenge_file::yaw_bearing(&|x, z| g.latlon([x, z]), m[0] + p[0], m[1] + p[1], yaw);
    let split = |(name, p, way): (&str, P2, f64)| {
        let yaw = if way > 0.0 { 0.0 } else { std::f64::consts::PI };
        json!({"name": name, "cross": {"at": ll(p), "heading_deg": heading(p, yaw), "width_m": 18}})
    };
    let (box_at, clock, end) = ([-1295.0, -420.0], [-1280.0, -420.0], [-1100.0, 350.0]);
    let finish = json!({"name": TOWNS[1], "cross": {
        "at": ll(end), "heading_deg": heading(end, -std::f64::consts::FRAC_PI_2), "width_m": 10, "posts_m": [3.5, 3.5], "either_way": true
    }});
    json!({
        "id": "borgo-porto", "type": "race", "frame": "earth", "name": "BORGO - PORTO",
        "start": {
            "name": START,
            "box": {"at": ll(box_at), "heading_deg": heading(box_at, 0.0)},
            "clock": {"at": ll(clock), "heading_deg": heading(clock, 0.0), "width_m": 10, "posts_m": [3.5, 3.5]},
            "board": {"at": ll([-1292.0, -415.5])}
        },
        "steps": SPLITS.map(split).into_iter().chain([finish]).collect::<Vec<_>>(),
        "ways": [1, PAST_THE_FORK, 2, 3, 4],
        "ways_in": [{"name": "the old streets", "ways": [1, 4, 5, 6]}],
        "towns": [
            {"name": TOWNS[0], "from": "start", "to": ll([-700.0, -600.0]), "reach_m": 400.0},
            {"name": TOWNS[1], "from": ll([-700.0, 200.0]), "to": "finish", "reach_m": 400.0}
        ],
        "cones": line(&(0..12).map(|i| { let a = 0.2 + 0.2 * i as f64; [1200.0 + 406.0 * a.sin(), -200.0 - 406.0 * a.cos()] }).collect::<Vec<_>>())
    })
}

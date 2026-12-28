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
use m7_osm_format::{key, way, Brick, Place, Road, Stretch};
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

thread_local!(static OPEN: Cell<bool> = const { Cell::new(false) });

/// The run's file, in place of the game's own for a test that has opened it (`road`).
pub(crate) fn file() -> Option<(String, String)> {
    OPEN.get().then(|| ("made up.json".to_string(), text().to_string()))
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
    let mut roads = vec![of(1, way::PRIMARY, 700, main_road())];
    roads.extend(STREETS.map(|(id, a, b)| of(id, way::RESIDENTIAL, 500, street(a, b))));
    let place = |n: &str, p: P2| Place { name: n.into(), kind: "village".into(), at: [m[0] + p[0], m[1] + p[1]].map(|v| (v * 100.0).round() as i32) };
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
    let east = crate::challenge_file::yaw_bearing(&|x, z| g.latlon([x, z]), m[0], m[1], 0.0);
    // (a leg from corner to corner, each stretch of it a street)
    let leg = |name: &str, from: P2, streets: &[(u32, P2)]| {
        let (mut pts, mut st, mut at) = (vec![from], Vec::new(), from);
        for &(way, to) in streets {
            let l = (to[0] - at[0]).hypot(to[1] - at[1]);
            st.push(json!({"osm_way": way, "enter": ll(at), "leave": ll(to), "length_m": l}));
            pts.push(to);
            at = to;
        }
        json!({"name": name, "line": line(&pts), "streets": st})
    };
    let end = [-1100.0, 350.0];
    // (a line's first end is on the left of the way the run goes over it)
    let gate = |(name, p, way): (&str, P2, f64)| {
        json!({"name": name, "kind": "gate", "line": line(&[[p[0], p[1] - 9.0 * way], [p[0], p[1] + 9.0 * way]])})
    };
    json!({
        "id": "coast", "type": "race", "frame": "earth", "name": "BORGO - PORTO",
        "rules": {"start": "line", "off_route_m": 60.0, "one_way": true},
        "words": {"armed": "go when ready", "missed": ["SPLIT", "SPLITS"], "record": "COAST"},
        "start": {
            "name": START,
            "box": {"at": ll([-1295.0, -420.0]), "heading_deg": east, "size_m": [6.0, 6.0]},
            "line": line(&[[-1280.0, -425.0], [-1280.0, -415.0]]),
            "posts": line(&[[-1280.0, -423.5], [-1280.0, -416.5]]),
            "board": {"at": ll([-1292.0, -415.5]), "heading_deg": east}
        },
        "legs": [
            leg("the climb", [-1295.0, -420.0], &[(2, [-1200.0, -420.0]), (3, [-1200.0, -600.0])]),
            {"name": "the main road", "line": line(&main_road()), "osm_ways": [1]}
        ],
        "ways_in": [
            leg("the main road", [-1100.0, 200.0], &[(4, end)]),
            leg("the old streets", [-700.0, 200.0], &[(5, [-700.0, 460.0]), (6, [-1100.0, 460.0]), (4, end)])
        ],
        "checkpoints": SPLITS.map(gate),
        "finish": {
            "name": TOWNS[1],
            "line": line(&[[-1095.0, 350.0], [-1105.0, 350.0]]),
            "posts": line(&[[-1096.5, 350.0], [-1103.5, 350.0]]),
            "either_way": true
        },
        "towns": [
            {"name": TOWNS[0], "from": "start", "to": ll([-700.0, -600.0]), "reach_m": 400.0},
            {"name": TOWNS[1], "from": ll([-700.0, 200.0]), "to": "finish", "reach_m": 400.0}
        ],
        "cones": line(&(0..12).map(|i| { let a = 0.2 + 0.2 * i as f64; [1200.0 + 406.0 * a.sin(), -200.0 - 406.0 * a.cos()] }).collect::<Vec<_>>())
    })
}

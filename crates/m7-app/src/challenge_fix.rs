//! The coast run's file written from what is found by name in its scene pack: a test,
//! run on purpose (`cargo test --release -p m7-app -- --ignored write_coast_file`), not a
//! part of the game.
//!
//! The coast run's start, climb, splits, ways in, towns and finish are named here (places,
//! structures, side roads, map points, OpenStreetMap ways) and found in the scene
//! (`resolve`); `coast_file` writes every point as latitude and longitude into
//! `assets/challenges/coast.json`, which the game reads (`road_course::from_file`). The
//! file names, in `same_as`, the version the course had when it was found in code
//! (`version_of`), with the file's own version beside it: times saved under the earlier
//! version stay current while the file is as written.
//!
//! This is a one-time migration. A rebake from the same map data needs no rewrite: the
//! file's points are on the earth and its streets are named by their way numbers. Once the
//! same file has been read unedited on the next bake of that data (the bricks, in the
//! scene-format step that follows), this module and its tests are deleted.
//!
//! The splits were chosen for even spacing, about every 1.5 to 3 km, from the named
//! places along the road (the owner's list: the tonnara, the campsite, the tower,
//! Milianni, the Castelbuono junction, the level crossings by name, the holiday
//! village, the contrade, Rais Gerbi, the beaches); places that crowd one another were
//! dropped, and the choice is listed in `docs/manual.md`. The level crossings carry no
//! name in the data: each is called after the named place beside it. A split that ends
//! up past the finish (or too near it or the start), past the fork where the first way in
//! leaves the route, or in a town is left out and said so (`Found::dropped`).

use crate::road_course::*;
use m7_scene::format::{RoadKind, Scene};
use m7_scene::SceneTerrain;
use serde_json::{json, Value};

/// A course point found in the scene.
#[derive(Clone, Debug, PartialEq)]
pub struct Point {
    pub name: String,
    /// Station on the route [m] (the start's and the finish's: on their own streets,
    /// `Lead::roads`, `Fitted::finish_road`).
    pub s: f64,
    /// From the start along the course [m].
    pub m: f64,
    pub from: String,
}

/// The course by its stations on one scene file's roads: as found by name (`resolve`), or
/// as the file has it (`Fitted::of_file`), with the run as the game has it behind it.
#[derive(Clone, Debug, PartialEq)]
pub struct Fitted {
    /// The start line: `s` its station on the lead's first street.
    pub start: Point,
    pub lead: Lead,
    pub splits: Vec<Point>,
    /// The finish line: `s` its station on its street, `finish_road`.
    pub finish: Point,
    pub finish_road: usize,
    /// The ways in from the route to the finish, the course's own first (`way_in`).
    pub ins: Vec<InPath>,
    pub towns: Vec<(String, [f64; 2], f64)>,
    pub start_line: [[f64; 2]; 2],
    pub split_lines: Vec<[[f64; 2]; 2]>,
    pub finish_line: [[f64; 2]; 2],
    pub box_at: ([f64; 2], f64),
    pub board: Option<[f64; 2]>,
    pub posts: [[[f64; 2]; 2]; 2],
    pub hints: Vec<[f64; 2]>,
    /// +1 when the run goes the way the route's station grows, -1 when against it.
    pub dir: f64,
    pub version: String,
    /// The run as the game reads it from the file (`coast_file`) of this course.
    run: Option<Resolved>,
}

impl std::ops::Deref for Fitted {
    type Target = Resolved;
    fn deref(&self) -> &Resolved {
        self.run.as_ref().expect("the run read from its file")
    }
}

impl Fitted {
    /// From the start along the course to the route's station `s` [m].
    pub fn along(&self, s: f64) -> f64 {
        self.lead.len + (s - self.lead.join) * self.dir
    }

    /// The route's station `m` along the course [m] (from the lead's length on).
    pub fn station(&self, m: f64) -> f64 {
        self.lead.join + (m - self.lead.len) * self.dir
    }

    /// Where the first way in to the finish leaves the route, along the course [m]: no
    /// split past it.
    pub fn fork(&self) -> f64 {
        fork_of(&self.lead, self.dir, &self.ins)
    }

    /// The game's course (`from_file`) by its stations on the scene's roads.
    pub fn of_file(road: &crate::scene::RoadScene) -> Fitted {
        let (scene, t) = (&road.scene, road.terrain.as_ref());
        let run = from_file(road).expect("the course from its file");
        let (file, text) = crate::challenge_file::load(PLACE.key).unwrap();
        let g = m7_scene::world::georef(scene);
        let to = |lat: f64, lon: f64| g.latlon_to_local(lat, lon);
        let c = crate::challenge_file::read(&file, &text, Some(&to)).unwrap();
        // (Each street from the station of its entry to that of its leave: `length_m` on,
        // either way, whichever lies at the file's point.)
        let legs = |leg: &crate::challenge_file::Leg| -> Vec<(usize, f64, f64)> {
            leg.streets
                .iter()
                .map(|st| {
                    let road = roads_of(scene, &[st.way]).unwrap()[0];
                    let a = t.nearest_on(road, st.enter[0], st.enter[1]).unwrap().0;
                    let end = t.samples(road).last().unwrap().s;
                    let far = |s: f64| {
                        let p = t.road_point(road, s, 0.0).0;
                        (p[0] - st.leave[0]).hypot(p[1] - st.leave[1])
                    };
                    let ends = [a + st.length, a - st.length].map(|s| s.clamp(0.0, end));
                    (road, a, if far(ends[0]) <= far(ends[1]) { ends[0] } else { ends[1] })
                })
                .collect()
        };
        let on_route = |p: [f64; 2]| t.nearest_on(0, p[0], p[1]).unwrap().0;
        let climb = legs(&c.legs[0]);
        let line_s = crossing(t, climb[0].0, run.start_line).unwrap();
        let lead = Lead {
            roads: climb.iter().map(|l| l.0).collect(),
            dir: if climb[0].2 < line_s { -1.0 } else { 1.0 },
            path: run.climb.pts.clone(),
            at_line: run.at_line,
            line_s,
            legs: climb,
            len: run.climb_len,
            join: on_route(*run.climb.pts.last().unwrap()),
        };
        let ins: Vec<InPath> = c
            .ways_in
            .iter()
            .zip(&run.ins)
            .map(|(w, i)| {
                let legs = legs(w);
                InPath {
                    name: i.name.clone(),
                    roads: legs.iter().map(|l| l.0).collect(),
                    legs,
                    leave: on_route(i.path.pts[0]),
                    len: i.path.len(),
                    path: i.path.pts.clone(),
                }
            })
            .collect();
        let point = |p: &crate::road_course::Point, s: f64| Point {
            name: p.name.clone(),
            s,
            m: p.m,
            from: p.from.clone(),
        };
        let finish_road = *ins[0].roads.last().unwrap();
        Fitted {
            start: point(&run.start, line_s),
            splits: run
                .splits
                .iter()
                .zip(&run.split_lines)
                .map(|(p, l)| point(p, crossing(t, 0, *l).unwrap()))
                .collect(),
            finish: point(&run.finish, crossing(t, finish_road, run.finish_line).unwrap()),
            finish_road,
            dir: if ins[0].leave < lead.join { -1.0 } else { 1.0 },
            lead,
            ins,
            towns: run.towns.clone(),
            start_line: run.start_line,
            split_lines: run.split_lines.clone(),
            finish_line: run.finish_line,
            box_at: run.box_at,
            board: run.board,
            posts: run.posts,
            hints: run.hints.clone(),
            version: run.version.clone(),
            run: Some(run),
        }
    }
}

/// The streets from the start line to the route (`LeadStart::ways`), as found in the
/// scene: each street is driven from where the one before it left off to where it comes
/// nearest the next (on a one-way street only the way it runs), the last to where it
/// comes nearest the route.
#[derive(Clone, Debug, PartialEq)]
pub struct Lead {
    /// The scene roads, in order; the first is the line's.
    pub roads: Vec<usize>,
    /// The way the run crosses the line: +1 the first road's station growing.
    pub dir: f64,
    /// The path: from the start box's middle over the line along the streets' centre
    /// lines to the route's centre line at `join` (x, z), and the line's distance along it.
    pub path: Vec<[f64; 2]>,
    pub at_line: f64,
    /// The line's station on the first road (`LeadStart::line_at` taken to it).
    pub line_s: f64,
    /// Each street as driven: its road, and its stations where it is entered and left.
    pub legs: Vec<(usize, f64, f64)>,
    /// From the line to the route [m], and the route's station there.
    pub len: f64,
    pub join: f64,
}

/// The scene roads holding these OpenStreetMap ways, one each, in order.
pub(crate) fn roads_of(scene: &Scene, ids: &[u64]) -> Result<Vec<usize>, String> {
    ids.iter()
        .map(|id| {
            scene
                .roads
                .iter()
                .enumerate()
                .skip(1)
                .find(|(_, r)| r.osm.contains(id))
                .map(|(k, _)| k)
                .ok_or_else(|| format!("no street of OpenStreetMap way {id} in the scene"))
        })
        .collect()
}

/// A path's length [m].
pub(crate) fn path_length(pts: &[[f64; 2]]) -> f64 {
    pts.windows(2)
        .map(|w| (w[1][0] - w[0][0]).hypot(w[1][1] - w[0][1]))
        .sum()
}

/// A way from the route to the finish line, as found in the scene (`WayIn`'s streets
/// driven by `drive_streets`): from the route's centre line where its first street
/// leaves it to the line's middle.
#[derive(Clone, Debug, PartialEq)]
pub struct InPath {
    pub name: String,
    /// The scene roads, in order, and each as driven (`Lead::legs`).
    pub roads: Vec<usize>,
    pub legs: Vec<(usize, f64, f64)>,
    /// The route's station where the way leaves it, and the path from there to the
    /// line's middle (x, z) and its length [m].
    pub leave: f64,
    pub path: Vec<[f64; 2]>,
    pub len: f64,
}

/// The station where the line `l` crosses road `road`'s centre line; `Err` how far its
/// middle lies from it [m] when it does not cross it (its ends on one side, or the
/// crossing found not on the road: past its end, or between two of its strands).
fn crossing(t: &SceneTerrain, road: usize, l: [[f64; 2]; 2]) -> Result<f64, f64> {
    let at = |f: f64| {
        let p = [
            l[0][0] + f * (l[1][0] - l[0][0]),
            l[0][1] + f * (l[1][1] - l[0][1]),
        ];
        t.nearest_on(road, p[0], p[1]).map(|(s, d, _)| (s, d))
    };
    let off = || at(0.5).map_or(f64::INFINITY, |(_, d)| d.abs());
    let (Some((_, d0)), Some((_, d1))) = (at(0.0), at(1.0)) else {
        return Err(off());
    };
    if d0.signum() == d1.signum() {
        return Err(off());
    }
    let (mut lo, mut hi) = (0.0, 1.0);
    for _ in 0..40 {
        let m = 0.5 * (lo + hi);
        match at(m) {
            Some((_, d)) if d.signum() == d0.signum() => lo = m,
            _ => hi = m,
        }
    }
    match at(0.5 * (lo + hi)) {
        Some((s, d)) if d.abs() <= 1.0 => Ok(s),
        _ => Err(off()),
    }
}

/// How a course point is found in the scene.
#[derive(Clone, Copy, Debug)]
pub enum Find {
    /// A place of the scene (`Scene::places`) by its exact name: its station.
    Place(&'static str),
    /// A structure of the scene (`Scene::structures`) by its name: the route's point
    /// nearest its middle.
    Structure(&'static str),
    /// Where a side road of this name meets the route (its end nearest the route).
    SideRoad(&'static str),
    /// The scene's level crossing on the route nearest this map point (lat, lon), within
    /// `XING_NEAR`.
    LevelCrossing(f64, f64),
    /// A map feature's position (lat, lon): the route's point nearest it, within
    /// `MAP_NEAR`.
    Map(f64, f64),
}

/// A named point of the course: what is shown, how it is found, where the name comes
/// from.
#[derive(Clone, Copy, Debug)]
pub struct Mark {
    pub name: &'static str,
    pub find: Find,
    pub from: &'static str,
}

/// A start off the route: its box, its line across the street that leaves the box, the
/// streets driven from the line to the route, and the gates' posts. Plain data, all of
/// the start in one place (it moves into a challenge's own file as it is).
#[derive(Clone, Copy, Debug)]
pub struct LeadStart {
    /// The start's name (the readout, `--at`, the records) and where it comes from.
    pub name: &'static str,
    pub from: &'static str,
    /// The start box's middle, local (x, z) [m]; the box turned to face the line's middle,
    /// `BOX_SIDE` square.
    pub box_mid: [f64; 2],
    /// The start line: across the first of `ways` where its centre line comes nearest
    /// this point, local (x, z) [m] (so a piece joined at the street's start, which moves
    /// its stations, does not move the line).
    pub line_at: [f64; 2],
    /// The line reaches this far past the street's formation on either side [m].
    pub line_past: f64,
    /// The streets driven from the line to the route, in order: each a scene road found
    /// by one of its OpenStreetMap ways, the first the line's (`Lead`).
    pub ways: &'static [u64],
}

/// How far beyond the asphalt and its verge a gate post's middle stands [m]. (A choice:
/// on the pavement just behind the kerb's face, or just past the verge where there is no
/// pavement: the post's half side and 0.24 m clear of the asphalt's edge and its verge.)
pub const POST_OUT: f64 = 0.3;

/// The start: the restaurant on the Lampare beach, the climb up Via Cesare Battisti, the
/// service street and Via Turrisi to the SS113.
pub const RESTAURANT_START: LeadStart = LeadStart {
    name: "Lampare",
    from: "the restaurant on the beach \"Lampare\" (OpenStreetMap way 391590559): its forecourt",
    // (Measured on the bake of 21 December 2026: on the plain asphalt forecourt east of
    // the restaurant, about 14 m by 29 m, which no street's ribbon
    // covers; the 6 m square keeps 0.5 m or more off the loop's formation. The scene's
    // frame is its level-5 cell's, so a rebake keeps the point.)
    box_mid: [-68626.4, -36571.0],
    // (Measured likewise, at the loop's station 74 on that bake: where the loop, turned
    // inland off the forecourt, runs between two houses, the one between the loop's two
    // legs on its left and one on its right, so the line spans the way out of the
    // forecourt from wall to wall and no car gets round its ends
    // (`road_course_tests::the_line_spans_the_way_out_of_the_box`). The box's middle is
    // 15.1 m before it, its far side 12.1 m, as the Scrub Loop's box ends 12 m before its
    // line: a standing start rolling over the line a few metres after setting off. The
    // car's home, `--at lampare` and the scene's own start are the box's middle.)
    line_at: [-68625.6, -36556.1],
    // (A choice: the line reaches 2 m past the street's verges on either side, into the
    // houses' walls there.)
    line_past: 2.0,
    ways: &[
        // Via Cesare Battisti's one-way loop by the beach, driven the way it runs.
        221362638,
        // Via Cesare Battisti, up from the loop's head to the junction under the railway.
        391662091,
        // The service street west, to where Via Turrisi's upper piece leaves it.
        199397405,
        // Via Turrisi's upper piece, one-way the way it is climbed.
        1088506696,
        // Via Turrisi, one-way down to the SS113 (the street this scene's baker builds to
        // the road's edge).
        199397414,
    ],
};

/// A finish off the route: its line across a street in town, and the ways in to it from
/// the route. Plain data, all of the finish in one place (it moves into a challenge's own
/// file as it is, as `LeadStart`).
#[derive(Clone, Copy, Debug)]
pub struct TownFinish {
    /// The finish's name (the readout, the records) and where it comes from.
    pub name: &'static str,
    pub from: &'static str,
    /// The line: across the street of OpenStreetMap way `line_way` where its centre line
    /// comes nearest this point, local (x, z) [m]; it counts crossed either way.
    pub line_at: [f64; 2],
    pub line_way: u64,
    /// The line reaches this far past the street's formation on either side [m].
    pub line_past: f64,
    /// The ways in from the route, the course's own first: the run is measured along it
    /// and the route's hint cones point along it; the others are driven too, never off
    /// the course (`Resolved::locate`), and no cones close them.
    pub ways: &'static [WayIn],
}

/// A way from the route to the finish line: the streets driven, in order, each a scene
/// road found by one of its OpenStreetMap ways, the first leaving the route; from the
/// last, straight on to the line's middle.
#[derive(Clone, Copy, Debug)]
pub struct WayIn {
    pub name: &'static str,
    pub ways: &'static [u64],
}

/// The finish: Via Vittorio Emanuele in Cefalù, by the club on the shore; in by the main
/// road (Via Gibilmanna, Viale Mazzini, Piazza Garibaldi) or by Via Giovanni Meli and
/// the old town's streets.
pub const CEFALU_FINISH: TownFinish = TownFinish {
    name: "Cefalù",
    from: "the street \"Via Vittorio Emanuele\" in Cefalù (OpenStreetMap way 1419142552), by the club on the shore",
    // (Measured on the bake of 21 December 2026, the owner's pin: 45 m along the street
    // from Piazza Garibaldi's corner, the houses close on either side. The scene's
    // frame is its level-5 cell's, so a rebake keeps the point.)
    line_at: [-88864.1, -39856.9],
    line_way: 1419142552,
    // (A choice, as the start's: 2 m past the verges, into the houses' walls.)
    line_past: 2.0,
    ways: &[
        WayIn {
            name: "the main road",
            ways: &[
                // Off the SS113 by the one-way link to Via Gibilmanna, then down it.
                71745244, 955364337, 955364338, 526488164,
                // The one-way street to Viale Mazzini, and Viale Mazzini.
                526488118, 526488114, 1558320500, 1558320499,
                // Piazza A. Diaz and Piazza Garibaldi, one-way, the way they run.
                1421801118, 1421809447,
                // Via Vittorio Emanuele, one-way north, to the line.
                1419142552,
            ],
        },
        WayIn {
            name: "Via Giovanni Meli",
            ways: &[
                // Off the SS113 down Via Giovanni Meli, one-way at its mouth.
                71745197, 1329645148, 411090706,
                // Via Prof. Domenico Portera, Via Giudecca, Via Candeloro.
                246908949, 294867371, 71747859,
                // Via Veterani and Via Vittorio Emanuele, one-way, the way they run, to
                // the corner 17 m north of the line (then against the last street's way,
                // as the map draws it: one-way north).
                71747846, 24787811,
            ],
        },
    ],
};

/// Where a town's stretch of the course begins or ends (`Town`).
#[derive(Clone, Copy, Debug)]
pub enum Bound {
    /// The start (its box and everything before the line).
    Start,
    /// Where the first way in to the finish leaves the route (`Fitted::fork`).
    Fork,
    /// The finish line.
    Finish,
    /// This far along the course past the route's point nearest the scene's place of
    /// this name [m].
    PastPlace(&'static str, f64),
}

/// A town the run passes through: a stretch of the course where the driver may take any
/// of the town's streets. Anywhere within `reach` of the course's centre line (the
/// route, the climb, the ways in) between `from` and `to`, the car is not off the route;
/// no split stands in it, and no hint cones close a street that stays in it (a side road
/// with both ends in the town). Plain data, as the start and the finish.
#[derive(Clone, Copy, Debug)]
pub struct Town {
    pub name: &'static str,
    pub from: Bound,
    pub to: Bound,
    pub reach: f64,
}

/// The towns: Castel di Tusa from the start to where the route leaves the village,
/// Cefalù from the fork at Via Giovanni Meli to the finish.
pub const TOWNS: &[Town] = &[
    Town {
        name: "Castel di Tusa",
        from: Bound::Start,
        // (Measured on the bake of 21 December 2026: buildings within 200 m of the route,
        // counted per 100 m of it, fall from 10 to 20 a stretch to 2 or fewer 800 m west
        // of the route's point nearest the village's place, station 26543: its houses
        // end there.)
        to: Bound::PastPlace("Castel di Tusa", 800.0),
        reach: TOWN_REACH,
    },
    Town {
        name: "Cefalù",
        from: Bound::Fork,
        to: Bound::Finish,
        reach: TOWN_REACH,
    },
];

/// A town's streets lie within this of the course's centre line [m] (a choice: the
/// village's streets climb some 300 m inland of the SS113 at Castel di Tusa, and Cefalù's
/// old town lies between the two ways in, at most 300 m from either).
pub const TOWN_REACH: f64 = 400.0;

/// The splits, in the order they are met from the start (the order is checked when the
/// course is resolved).
pub const SPLITS: &[Mark] = &[
    Mark {
        name: "Camping Lo Scoglio",
        find: Find::Place("Camping Lo Scoglio"),
        from: "scene: the place \"Camping Lo Scoglio\" (digitised landmark)",
    },
    Mark {
        name: "Galleria Tonnara",
        find: Find::Structure("Galleria Tonnara"),
        from: "scene: the tunnel \"Galleria Tonnara\" on the motorway's slip road (OpenStreetMap way 60168013)",
    },
    Mark {
        name: "Milianni",
        find: Find::Place("Milianni"),
        from: "scene: the hamlet place \"Milianni\" (OpenStreetMap node 2700604323)",
    },
    Mark {
        name: "Ponte Pollina",
        find: Find::Structure("Ponte Pollina"),
        from: "scene: the bridge \"Ponte Pollina\" on the route",
    },
    Mark {
        name: "Spiaggia Rais Gerbi",
        find: Find::Map(38.0255688, 14.1526599),
        from: "map: the beach \"Spiaggia Rais Gerbi\" (OpenStreetMap way 217284335), its centre",
    },
    Mark {
        name: "Passaggio a livello Santa Maria",
        find: Find::LevelCrossing(38.0170396, 14.1270980),
        from: "scene: the level crossing on the route by the beach \"Spiaggia di Santa Maria\" (OpenStreetMap way 217284338)",
    },
    Mark {
        name: "Bivio Castelbuono",
        find: Find::SideRoad("Strada statale di Castelbuono"),
        from: "scene: where the side road \"Strada statale di Castelbuono\" meets the route (a level crossing is beside it)",
    },
    Mark {
        name: "Passaggio a livello Sant'Ambrogio",
        find: Find::LevelCrossing(38.0186529, 14.0867733),
        from: "scene: the level crossing on the route below the village \"Sant'Ambrogio\" (OpenStreetMap node 5660967114)",
    },
    Mark {
        name: "Fiume Carbone",
        find: Find::Map(38.0208954, 14.0587771),
        from: "map: the street \"Via Fiume Carbone\" (OpenStreetMap way 135903615), its end at the SS113",
    },
    Mark {
        name: "Contrada San Cosimo",
        find: Find::Place("Contrada San Cosimo"),
        from: "scene: the hamlet place \"Contrada San Cosimo\" (OpenStreetMap node 13041093535)",
    },
];

/// A map feature farther from the route than this is not on the course [m] (a choice:
/// the beaches here lie up to about 300 m below the road).
pub const MAP_NEAR: f64 = 700.0;
/// A level crossing farther than this from its named map feature is not the one [m] (a
/// choice: Sant'Ambrogio's crossing lies about 550 m below the village's map point).
pub const XING_NEAR: f64 = 800.0;
/// A side road's end farther than this from the route does not meet it [m] (a choice:
/// the mapped end of a junction lies on the route's centre line or within a lane or two
/// of it).
pub const MOUTH_NEAR: f64 = 30.0;
/// A split nearer than this to the start, the finish or the split before it is left out
/// [m] (a choice: a split every 1.5 to 3 km is the aim; this only guards a moved finish).
pub const MIN_GAP: f64 = 1000.0;
/// Each line reaches this far past the asphalt, its verge and pavement on either side
/// [m] (a choice: a car run wide onto the shoulder still crosses it; a parallel street is
/// farther out, and a run that misses a line has left the route).
pub const LINE_PAST: f64 = 8.0;
/// A gate's post is moved out by up to this in 0.5 m steps when its spot lies on another
/// road (a side road's mouth) [m] (a choice).
pub const POST_SEARCH: f64 = 6.0;
/// A gate post's face against a house: this far off the asphalt and off the wall [m] (a
/// choice).
pub const POST_GAP: f64 = 0.05;
/// Route hints: a side road's end within this of the route's formation edge meets the
/// route [m] (a choice: a junction's mapped end lies on the route's centre line or in its
/// mouth, a lane or two off).
pub const MOUTH_MEET: f64 = 12.0;
/// ... and within this height of the route there (else it passes over or under it) [m] (a
/// choice: a junction's mouth is graded to the road; an overpass clears it by 5 m).
pub const MOUTH_LEVEL: f64 = 3.0;
/// The row of cones across a side road stands where its centre line is this far beyond
/// the route's formation edge [m] (a choice: past the mouth's flare, clear of a car on
/// the route running wide onto the verge).
pub const MOUTH_IN: f64 = 4.0;
/// A side road that does not get that far from the route within this length of its end
/// runs beside the route (a lay-by, a frontage lane): no row [m] (a choice).
pub const MOUTH_WALK: f64 = 80.0;
/// Cone centres across a side road are at most this far apart [m] (a choice: 1.6 m less
/// a cone's 0.34 m base leaves a gap narrower than any car), the outer ones
/// `CONE_EDGE` inside the edges of its formation (asphalt, verges, pavements).
pub const CONE_GAP: f64 = 1.6;
pub const CONE_EDGE: f64 = 0.3;
/// A cone nearer than this to one already placed is left out (a side road mapped as two
/// ribbons over each other, a chain of short ones) [m] (a choice: half the gap).
pub const CONE_APART: f64 = 0.8;

/// A side road meeting the route on the course, and the row of cones across it (the
/// route hint shown while a run's clock is going).
#[derive(Clone, Debug, PartialEq)]
pub struct Mouth {
    /// The side road (index in the scene's roads) and its name.
    pub road: usize,
    pub name: String,
    /// Where it meets the route: from the start along the route [m].
    pub m: f64,
    /// The cones' spots (x, z).
    pub cones: Vec<[f64; 2]>,
}

/// Streets driven in order (`Lead`, `WayIn`): the first from its station `entry`, each
/// to where it comes nearest the next (on a one-way street only the way it runs), the
/// last to where `end` (the distance of a point to where the streets lead) is least.
/// Returns each street's road and its stations where it is entered and left, and the
/// path along their centre lines (x, z).
type Legs = (Vec<(usize, f64, f64)>, Vec<[f64; 2]>);
fn drive_streets(
    scene: &Scene,
    t: &SceneTerrain,
    roads: &[usize],
    mut entry: f64,
    end: &dyn Fn([f64; 2]) -> Option<f64>,
) -> Result<Legs, String> {
    let mut legs = Vec::new();
    let mut path: Vec<[f64; 2]> = Vec::new();
    for (k, &ri) in roads.iter().enumerate() {
        let road = &scene.roads[ri];
        let ss = &road.samples;
        let open = |q: &&m7_scene::format::RoadSample| !road.oneway || q.s >= entry - 0.5;
        // Where the street is left: nearest the next street, or the end for the last.
        let exit = if let Some(&next) = roads.get(k + 1) {
            let other = &scene.roads[next].samples;
            ss.iter()
                .filter(open)
                .map(|q| {
                    let d = other
                        .iter()
                        .map(|o| (o.p[0] - q.p[0]).hypot(o.p[1] - q.p[1]))
                        .fold(f64::MAX, f64::min);
                    (q.s, d)
                })
                .min_by(|a, b| a.1.total_cmp(&b.1))
        } else {
            ss.iter()
                .filter(open)
                .filter_map(|q| end(q.p).map(|d| (q.s, d)))
                .min_by(|a, b| a.1.total_cmp(&b.1))
        };
        let Some((exit, _)) = exit else {
            return Err(format!("{} leads nowhere", road.name));
        };
        legs.push((ri, entry, exit));
        let n = ((exit - entry).abs().ceil() as usize).max(1);
        for i in 0..=n {
            let (p, _, _) = t.road_point(ri, entry + (exit - entry) * i as f64 / n as f64, 0.0);
            path.push(p);
        }
        if let Some(&next) = roads.get(k + 1) {
            let p = *path.last().unwrap();
            entry = t
                .nearest_on(next, p[0], p[1])
                .map(|(s, _, _)| s)
                .ok_or("no next street")?;
        }
    }
    Ok((legs, path))
}

/// Where the first of the ways in leaves the route, along the course [m]
/// (`Fitted::fork`).
pub fn fork_of(lead: &Lead, dir: f64, ins: &[InPath]) -> f64 {
    ins.iter()
        .map(|w| lead.len + (w.leave - lead.join) * dir)
        .fold(f64::MAX, f64::min)
}

/// The course's first street passes within this of its line's middle [m], or the scene file
/// is another version's. (A choice: well over a street's width, well under a scene's size.)
const LINE_NEAR: f64 = 50.0;

/// The lead of a start in the scene (`Lead`).
pub fn lead(scene: &Scene, t: &SceneTerrain, ls: &LeadStart) -> Result<Lead, String> {
    let roads = roads_of(scene, ls.ways)?;
    let (line_s, _, _) = t
        .nearest_on(roads[0], ls.line_at[0], ls.line_at[1])
        .ok_or("the line's street has no centre line")?;
    // (a scene file from before the scenes lay in their bricks' metres holds its streets some
    // 80 km from the points written here)
    let (q, _, _) = t.road_point(roads[0], line_s, 0.0);
    let off = (q[0] - ls.line_at[0]).hypot(q[1] - ls.line_at[1]);
    if off > LINE_NEAR {
        return Err(format!("its street is {off:.0} m from the line: this scene file is not the one this version of the game was made for (scripts/fetch-scenes.sh fetches the one listed in packaging/scenes.txt; a packaged game brings its own)"));
    }
    let to_route = |p: [f64; 2]| t.nearest_on(0, p[0], p[1]).map(|(_, d, _)| d.abs());
    let (legs, streets) = drive_streets(scene, t, &roads, line_s, &to_route)?;
    let dir = if legs[0].2 < legs[0].1 { -1.0 } else { 1.0 };
    let mut path = vec![ls.box_mid];
    path.extend(streets);
    let end = *path.last().unwrap();
    let (join, _, _) = t
        .nearest_on(0, end[0], end[1])
        .ok_or("not near the route")?;
    let (q, _, _) = t.road_point(0, join, 0.0);
    path.push(q);
    // (The path's second point is the line's.)
    let at_line = path_length(&path[..2]);
    let len = path_length(&path) - at_line;
    Ok(Lead {
        roads,
        dir,
        path,
        at_line,
        line_s,
        legs,
        len,
        join,
    })
}

/// A way in to the finish (`TownFinish::ways`) in the scene.
pub fn way_in(
    scene: &Scene,
    t: &SceneTerrain,
    w: &WayIn,
    line: [f64; 2],
) -> Result<InPath, String> {
    let roads = roads_of(scene, w.ways)?;
    // The first street from where it comes nearest the route.
    let (entry, at) = scene.roads[roads[0]]
        .samples
        .iter()
        .filter_map(|q| {
            t.nearest_on(0, q.p[0], q.p[1])
                .map(|(s, d, _)| ((q.s, s), d.abs()))
        })
        .min_by(|a, b| a.1.total_cmp(&b.1))
        .map(|(e, _)| e)
        .ok_or("does not meet the route")?;
    let to_line = |p: [f64; 2]| Some((p[0] - line[0]).hypot(p[1] - line[1]));
    let (legs, streets) = drive_streets(scene, t, &roads, entry, &to_line)?;
    let (q, _, _) = t.road_point(0, at, 0.0);
    let mut path = vec![q];
    path.extend(streets);
    // (The last street's points within a metre of the line's middle, or just past it,
    // give way to the middle itself.)
    while path.len() > 1 && {
        let e = path[path.len() - 1];
        (e[0] - line[0]).hypot(e[1] - line[1]) < 1.0
    } {
        path.pop();
    }
    path.push(line);
    let len = path_length(&path);
    Ok(InPath {
        name: w.name.to_string(),
        roads,
        legs,
        leave: at,
        path,
        len,
    })
}

/// The course's version: the scene's name, each point's name and station to the metre,
/// the paths of the lead and of the ways in to the finish (to 0.1 m), the towns'
/// stretches and reaches (to the metre) and the route between the lead's join and where
/// the course's way in leaves it (its centre line and height to 0.1 m).
pub fn version_of(
    scene: &Scene,
    start: &Point,
    lead: &Lead,
    splits: &[Point],
    finish: &Point,
    ins: &[InPath],
    towns: &[(String, [f64; 2], f64)],
) -> String {
    let mut h = Fnv::default();
    h.str(&scene.name);
    for (n, m, reach) in towns {
        h.str(n);
        // (An open end as a large figure.)
        h.metres(m[0].max(-1e7), 1.0);
        h.metres(m[1].min(1e7), 1.0);
        h.metres(*reach, 1.0);
    }
    for p in std::iter::once(start).chain(splits).chain([finish]) {
        h.str(&p.name);
        h.metres(p.s, 1.0);
    }
    for q in lead.path.iter().chain(ins.iter().flat_map(|w| &w.path)) {
        h.metres(q[0], 0.1);
        h.metres(q[1], 0.1);
    }
    let turn = ins.first().map_or(lead.join, |w| w.leave);
    let (lo, hi) = (lead.join.min(turn), lead.join.max(turn));
    for smp in scene.roads[0]
        .samples
        .iter()
        .filter(|q| q.s >= lo && q.s <= hi)
    {
        h.metres(smp.p[0], 0.1);
        h.metres(smp.p[1], 0.1);
        h.metres(smp.y, 0.1);
    }
    h.hex()
}

/// Station on the route of a mark, if found: (station, how far off the route the thing
/// itself is [m]).
pub fn find(scene: &Scene, t: &SceneTerrain, f: Find) -> Result<f64, String> {
    let frame = m7_scene::world::georef(scene);
    let on_route = |p: [f64; 2]| t.nearest_on(0, p[0], p[1]).map(|(s, d, _)| (s, d.abs()));
    match f {
        Find::Place(name) => scene
            .places
            .iter()
            .find(|p| p.name == name)
            .map(|p| p.s)
            .ok_or_else(|| format!("no place \"{name}\" in the scene")),
        Find::Structure(name) => {
            let st = scene
                .structures
                .iter()
                .find(|st| st.name == name)
                .ok_or_else(|| format!("no structure \"{name}\" in the scene"))?;
            let mid = 0.5 * (st.s[0] + st.s[1]);
            if st.road == 0 {
                return Ok(mid);
            }
            let (p, _, _) = t.road_point(st.road as usize, mid, 0.0);
            match on_route(p) {
                Some((s, d)) if d <= MAP_NEAR => Ok(s),
                _ => Err(format!("\"{name}\" lies too far from the route")),
            }
        }
        Find::SideRoad(name) => scene
            .roads
            .iter()
            .filter(|r| r.kind != RoadKind::Main && r.name == name)
            .flat_map(|r| [r.samples.first(), r.samples.last()])
            .flatten()
            .filter_map(|smp| on_route(smp.p))
            .filter(|&(_, d)| d <= MOUTH_NEAR)
            .min_by(|a, b| a.1.total_cmp(&b.1))
            .map(|(s, _)| s)
            .ok_or_else(|| format!("no road \"{name}\" meets the route")),
        Find::LevelCrossing(lat, lon) => {
            let q = frame.latlon_to_local(lat, lon);
            t.crossings()
                .iter()
                .filter(|c| c.road == 0)
                .map(|c| (c, (c.centre[0] - q[0]).hypot(c.centre[1] - q[1])))
                .filter(|&(_, d)| d <= XING_NEAR)
                .min_by(|a, b| a.1.total_cmp(&b.1))
                .and_then(|(c, _)| on_route(c.centre))
                .map(|(s, _)| s)
                .ok_or_else(|| "no level crossing on the route near it".to_string())
        }
        Find::Map(lat, lon) => match on_route(frame.latlon_to_local(lat, lon)) {
            Some((s, d)) if d <= MAP_NEAR => Ok(s),
            Some((_, d)) => Err(format!("{d:.0} m from the route")),
            None => Err("not near the route".into()),
        },
    }
}

/// Finds the course in a scene. `Err` when the scene is not the course's, or its start or
/// finish cannot be found.
pub fn resolve(scene: &Scene, t: &SceneTerrain) -> Result<(Fitted, Found), String> {
    if scene.name != SCENE_KEY {
        return Err(format!(
            "the timed run is on {SCENE_KEY}, not {}",
            scene.name
        ));
    }
    let ls = &RESTAURANT_START;
    let lead = lead(scene, t, ls).map_err(|e| format!("start {}: {e}", ls.name))?;
    let s0 = lead.join;
    let tf = &CEFALU_FINISH;
    let at_finish = |e: String| format!("finish {}: {e}", tf.name);
    let finish_road = roads_of(scene, &[tf.line_way]).map_err(at_finish)?[0];
    let (line_s, _, _) = t
        .nearest_on(finish_road, tf.line_at[0], tf.line_at[1])
        .ok_or_else(|| at_finish("the line's street has no centre line".into()))?;
    let (line_mid, _, _) = t.road_point(finish_road, line_s, 0.0);
    let ins: Vec<InPath> = tf
        .ways
        .iter()
        .map(|w| way_in(scene, t, w, line_mid).map_err(|e| at_finish(format!("{}: {e}", w.name))))
        .collect::<Result<_, _>>()?;
    let s1 = ins[0].leave;
    let dir = if s1 < s0 { -1.0 } else { 1.0 };
    let point = |m: &Mark, s: f64| Point {
        name: m.name.to_string(),
        s,
        m: lead.len + (s - s0) * dir,
        from: m.from.to_string(),
    };
    let start = Point {
        name: ls.name.to_string(),
        s: lead.line_s,
        m: 0.0,
        from: ls.from.to_string(),
    };
    let finish = Point {
        name: tf.name.to_string(),
        s: line_s,
        m: lead.len + (s1 - s0) * dir + ins[0].len,
        from: tf.from.to_string(),
    };
    // (No split past where a way in leaves the route: a run by another way never
    // crosses it.)
    let fork = fork_of(&lead, dir, &ins);
    let towns: Vec<(String, [f64; 2], f64)> = TOWNS
        .iter()
        .map(|tw| {
            let at = |b: Bound| -> Result<f64, String> {
                Ok(match b {
                    Bound::Start => f64::NEG_INFINITY,
                    Bound::Fork => fork,
                    Bound::Finish => f64::INFINITY,
                    Bound::PastPlace(name, past) => {
                        lead.len + (find(scene, t, Find::Place(name))? - s0) * dir + past
                    }
                })
            };
            let town = |e: String| format!("town {}: {e}", tw.name);
            Ok((
                tw.name.to_string(),
                [at(tw.from).map_err(town)?, at(tw.to).map_err(town)?],
                tw.reach,
            ))
        })
        .collect::<Result<_, String>>()?;
    let mut splits: Vec<Point> = Vec::new();
    let mut dropped = Vec::new();
    for m in SPLITS {
        match find(scene, t, m.find) {
            Err(e) => dropped.push((m.name.to_string(), e)),
            Ok(s) => {
                let p = point(m, s);
                let before = splits.last().map_or(0.0, |q| q.m);
                if p.m < before + MIN_GAP {
                    dropped.push((
                        m.name.to_string(),
                        format!(
                            "{:.2} km from the start, too near the point before it",
                            p.m / 1000.0
                        ),
                    ));
                } else if p.m > finish.m - MIN_GAP {
                    dropped.push((
                        m.name.to_string(),
                        format!(
                            "{:.2} km from the start, past or too near the finish ({:.2} km)",
                            p.m / 1000.0,
                            finish.m / 1000.0
                        ),
                    ));
                } else if let Some((n, _, _)) =
                    towns.iter().find(|(_, r, _)| (r[0]..=r[1]).contains(&p.m))
                {
                    dropped.push((
                        m.name.to_string(),
                        format!("{:.2} km from the start, in {n}", p.m / 1000.0),
                    ));
                } else if p.m > fork {
                    dropped.push((
                        m.name.to_string(),
                        format!(
                            "{:.2} km from the start, past the fork to the finish ({:.2} km)",
                            p.m / 1000.0,
                            fork / 1000.0
                        ),
                    ));
                } else {
                    splits.push(p);
                }
            }
        }
    }
    let version = version_of(scene, &start, &lead, &splits, &finish, &ins, &towns);
    // (Hint cones on the route as far as the course's way in leaves it; none across the
    // streets the run drives, the lead's and every way in's.)
    let driven: Vec<usize> = lead
        .roads
        .iter()
        .chain(ins.iter().flat_map(|w| &w.roads))
        .copied()
        .collect();
    let (mut mouths, beside) = mouths(scene, t, s0, dir, (s1 - s0) * dir, &driven);
    for m in &mut mouths {
        m.m += lead.len;
    }
    let start_line = line(t, lead.roads[0], start.s, lead.dir, ls.line_past);
    let split_lines = splits
        .iter()
        .map(|p| line(t, 0, p.s, dir, LINE_PAST))
        .collect();
    // (The box faces the start line's middle.)
    let box_at = {
        let m = ls.box_mid;
        let q = sample_on(t, lead.roads[0], start.s).p;
        (m, (-(q[1] - m[1])).atan2(q[0] - m[0]))
    };
    let posts = [
        gate_ends(scene, t, lead.roads[0], start.s),
        gate_ends(scene, t, finish_road, finish.s),
    ];
    let mut r = Fitted {
        start,
        lead,
        splits,
        finish,
        finish_road,
        ins,
        towns,
        dir,
        version,
        start_line,
        split_lines,
        finish_line: [[0.0; 2]; 2],
        box_at,
        board: None,
        posts,
        hints: Vec::new(),
        run: None,
    };
    r.finish_line = finish_line(t, &r);
    r.board = board_spot(scene, t, &r);
    // (The run as its file has it: for the towns now, whole once the cones are known.)
    let read_back = |r: &Fitted| {
        let text = crate::challenge_file::pretty(&coast_file(scene, t, r));
        let g = m7_scene::world::georef(scene);
        place(&g, "found.json", &text, scene_id(scene)).map_err(|e| e.to_string())
    };
    r.run = Some(read_back(&r)?);
    // (A town's own streets stay open: no row across a side road with both ends in the
    // same town.)
    let town_street = |road: usize| {
        let ss = &scene.roads[road].samples;
        let (a, b) = (ss[0].p, ss[ss.len() - 1].p);
        r.town_at(a).is_some() && r.town_at(a) == r.town_at(b)
    };
    let open: Vec<usize> = mouths
        .iter()
        .map(|m| m.road)
        .filter(|&k| town_street(k))
        .collect();
    mouths.retain(|m| !open.contains(&m.road));
    r.hints = mouths.iter().flat_map(|m| m.cones.clone()).collect();
    r.run = Some(read_back(&r)?);
    Ok((
        r,
        Found {
            dropped,
            mouths,
            beside,
        },
    ))
}

/// What finding the course gives beside it: the splits left out (name and why), the side
/// roads meeting the route with their rows of cones (`mouths`), and how many ends near the
/// route got none because the road runs beside the route there.
#[derive(Clone, Debug)]
pub struct Found {
    pub dropped: Vec<(String, String)>,
    pub mouths: Vec<Mouth>,
    pub beside: usize,
}

/// The route's formation half width on the side `d` is on at station `s` [m] (asphalt,
/// verge, kerbed pavement).
fn edge(t: &SceneTerrain, s: f64, d: f64) -> f64 {
    let ss = t.samples(0);
    let smp = &ss[(s.round().max(0.0) as usize).min(ss.len() - 1)];
    let k = (d > 0.0) as usize;
    smp.hw[k] + smp.verge + smp.kerb[k]
}

/// The side roads that meet the route between the start (station `s0`, the run going
/// `dir`) and the finish (`len` along), found from the scene's roads: every end of
/// another road within `MOUTH_MEET` of the route's formation and `MOUTH_LEVEL` of its
/// height. Each gets a row of cones across it where it has left the route by `MOUTH_IN`
/// (a road that does not within `MOUTH_WALK` runs beside the route: counted, no row).
/// A cone within `CONE_APART` of one already placed is left out, and so are the roads
/// in `skip` (the lead's streets, driven by the run itself).
pub fn mouths(
    scene: &Scene,
    t: &SceneTerrain,
    s0: f64,
    dir: f64,
    len: f64,
    skip: &[usize],
) -> (Vec<Mouth>, usize) {
    let mut out: Vec<Mouth> = Vec::new();
    let mut beside = 0;
    for (ri, road) in scene.roads.iter().enumerate().skip(1) {
        if skip.contains(&ri) {
            continue;
        }
        let ss = &road.samples;
        if ss.len() < 2 {
            continue;
        }
        for from_end in [false, true] {
            let at = |k: usize| {
                if from_end {
                    &ss[ss.len() - 1 - k]
                } else {
                    &ss[k]
                }
            };
            let e = at(0);
            let Some((s, d, _)) = t.nearest_on(0, e.p[0], e.p[1]) else {
                continue;
            };
            let m = (s - s0) * dir;
            if !(0.0..=len).contains(&m)
                || d.abs() > edge(t, s, d) + MOUTH_MEET
                || (e.y - t.design_y(0, s, d.clamp(-edge(t, s, -1.0), edge(t, s, 1.0)))).abs()
                    > MOUTH_LEVEL
            {
                continue;
            }
            // Along the side road until it has left the route.
            let mut row = None;
            for k in 0..ss.len() {
                let q = at(k);
                if (q.s - e.s).abs() > MOUTH_WALK {
                    break;
                }
                let Some((sq, dq, _)) = t.nearest_on(0, q.p[0], q.p[1]) else {
                    break;
                };
                // (Nearest another stretch of the route: the side road has left this one.
                // The margin over `MOUTH_WALK` is for a side road at a slant, a choice.)
                if (sq - s).abs() > MOUTH_WALK + 20.0 {
                    break;
                }
                if dq.abs() >= edge(t, sq, dq) + MOUTH_IN {
                    row = Some(q);
                    break;
                }
            }
            let Some(q) = row else {
                beside += 1;
                continue;
            };
            // Across the side road's formation at that sample.
            // (Its verges and pavements too: a car could go round a row on them.)
            let (l, r) = (
                -(q.hw[0] + q.verge + q.kerb[0]) + CONE_EDGE,
                q.hw[1] + q.verge + q.kerb[1] - CONE_EDGE,
            );
            let n = (((r - l) / CONE_GAP).ceil().max(1.0)) as usize;
            let cones: Vec<[f64; 2]> = (0..=n)
                .map(|i| l + (r - l) * i as f64 / n as f64)
                .map(|w| [q.p[0] + q.n[0] * w, q.p[1] + q.n[1] * w])
                // (None on the route's own formation.)
                .filter(|c| {
                    t.nearest_on(0, c[0], c[1])
                        .is_none_or(|(sc, dc, _)| dc.abs() > edge(t, sc, dc))
                })
                // (None on a street the run drives: a row across a side road meeting
                // one of them stops at its edge.)
                .filter(|c| {
                    skip.iter().all(|&k| {
                        let len = t.samples(k).last().map_or(0.0, |q| q.s);
                        t.nearest_on(k, c[0], c[1]).is_none_or(|(sk, dk, _)| {
                            let q = sample_on(t, k, sk);
                            sk < 0.5
                                || sk > len - 0.5
                                || dk.abs() > q.hw[(dk > 0.0) as usize] + q.verge
                        })
                    })
                })
                .filter(|c| {
                    !out.iter()
                        .flat_map(|o| &o.cones)
                        .any(|o| (o[0] - c[0]).hypot(o[1] - c[1]) < CONE_APART)
                })
                .collect();
            if cones.is_empty() {
                continue;
            }
            out.push(Mouth {
                road: ri,
                name: road.name.clone(),
                m,
                cones,
            });
        }
    }
    out.sort_by(|a, b| a.m.total_cmp(&b.m));
    (out, beside)
}

/// The line across road `road` at station `s`, reaching `past` beyond its formation,
/// oriented for a one-way course run `dir` along the road (the side the run comes from
/// first, `courses::Course::one_way`).
pub fn line(t: &SceneTerrain, road: usize, s: f64, dir: f64, past: f64) -> [[f64; 2]; 2] {
    let smp = sample_on(t, road, s);
    let reach = |i: usize| smp.hw[i] + smp.verge + smp.kerb[i] + past;
    let (p, n) = (smp.p, smp.n);
    let a = [p[0] - n[0] * reach(0), p[1] - n[1] * reach(0)];
    let b = [p[0] + n[0] * reach(1), p[1] + n[1] * reach(1)];
    // A point just before the line (the way the run comes from).
    let (q, _, _) = t.road_point(road, s - dir * 2.0, 0.0);
    let side = (b[0] - a[0]) * (q[1] - a[1]) - (b[1] - a[1]) * (q[0] - a[0]);
    if side > 0.0 {
        [a, b]
    } else {
        [b, a]
    }
}

/// The finish line (`line`): across its street at the finish's station, oriented for a
/// run by the course's own way in.
pub fn finish_line(t: &SceneTerrain, r: &Fitted) -> [[f64; 2]; 2] {
    let leg = r.ins[0].legs.last().expect("a way in has a street");
    let dir = if leg.0 == r.finish_road && leg.2 < leg.1 {
        -1.0
    } else {
        1.0
    };
    line(t, r.finish_road, r.finish.s, dir, CEFALU_FINISH.line_past)
}

/// The START board's foot (x, z): level with the start box's far side, `BOARD_OUT` or more
/// beyond its side, the right-hand one for the run's way first; `None` when neither side
/// has a clear spot (off every road, `BOARD_CLEAR` from every building and wall).
pub fn board_spot(scene: &Scene, t: &SceneTerrain, r: &Fitted) -> Option<[f64; 2]> {
    let (m, yaw) = r.box_at;
    let (sn, cs) = yaw.sin_cos();
    // Forward and to the right of the run's way (x, z).
    let (f, right) = ([cs, -sn], [sn, cs]);
    let h = 0.5 * BOX_SIDE;
    let clear = |q: [f64; 2]| {
        t.owner_road(q[0], q[1]).is_none()
            && !scene
                .buildings
                .iter()
                .any(|b| near_line(&b.pts, true, q, BOARD_CLEAR))
            && !scene
                .walls
                .iter()
                .filter(|w| w.kind != m7_scene::format::wall::KERB)
                .any(|w| near_line(&w.pts, false, q, BOARD_CLEAR))
    };
    [1.0, -1.0].into_iter().find_map(|side| {
        let mut d = h + BOARD_OUT;
        while d <= h + BOARD_OUT + BOARD_SEARCH {
            let q = [
                m[0] + f[0] * h + right[0] * side * d,
                m[1] + f[1] * h + right[1] * side * d,
            ];
            if clear(q) {
                return Some(q);
            }
            d += 0.5;
        }
        None
    })
}

/// Where a gate's posts stand on road `road` at station `s`: lateral offsets from its
/// centre line [m], left (negative) and right. Each stands `POST_OUT` beyond the asphalt
/// and its verge; where a house stands nearer, against the house on the verge (its face
/// `POST_GAP` off the asphalt and off the wall); else moved out until it is off every
/// other road's formation and clear of the houses.
pub fn post_offsets(scene: &Scene, t: &SceneTerrain, road: usize, s: f64) -> [f64; 2] {
    let smp = sample_on(t, road, s);
    let mut out = [0.0; 2];
    for (k, sign) in [(0usize, -1.0), (1, 1.0)] {
        let at = |d: f64| {
            [
                smp.p[0] + smp.n[0] * sign * d,
                smp.p[1] + smp.n[1] * sign * d,
            ]
        };
        let off_roads = |d: f64| {
            let p = at(d);
            t.owner_road(p[0], p[1]).is_none_or(|o| o == road)
        };
        let off_houses = |d: f64| {
            let p = at(d);
            !scene
                .buildings
                .iter()
                .any(|b| near_line(&b.pts, true, p, POST_HALF + POST_GAP))
        };
        let base = smp.hw[k] + smp.verge + POST_OUT;
        let edge = smp.hw[k] + POST_HALF + POST_GAP;
        // (Out from the base, then in to the asphalt's edge, in steps of 5 cm.)
        let inward = (0..)
            .map(|i| base - 0.05 * i as f64)
            .take_while(|&d| d >= edge - 1e-9);
        let d = if off_houses(base) && off_roads(base) {
            base
        } else if let Some(d) = (!off_houses(base))
            .then(|| inward.into_iter().find(|&d| off_houses(d) && off_roads(d)))
            .flatten()
        {
            d
        } else {
            let mut d = base;
            while d < base + POST_SEARCH && !(off_roads(d) && off_houses(d)) {
                d += 0.5;
            }
            d
        };
        out[k] = sign * d;
    }
    out
}

/// A gate's posts' middles (x, z), left and right (`post_offsets`).
pub fn gate_ends(scene: &Scene, t: &SceneTerrain, road: usize, s: f64) -> [[f64; 2]; 2] {
    let smp = sample_on(t, road, s);
    post_offsets(scene, t, road, s).map(|d| [smp.p[0] + smp.n[0] * d, smp.p[1] + smp.n[1] * d])
}

/// Latitude and longitude [deg], 8 decimals (about a millimetre).
fn ll(g: &m7_scene::geo::Georef, p: [f64; 2]) -> Value {
    let q = g.latlon(p);
    let r = |x: f64| (x * 1e8).round() / 1e8;
    json!([r(q[0]), r(q[1])])
}

/// A car's yaw at `p` as a compass bearing [deg], through the georeference.
fn bearing(g: &m7_scene::geo::Georef, p: [f64; 2], yaw: f64) -> f64 {
    let a = g.latlon(p);
    let b = g.latlon([p[0] + yaw.cos(), p[1] - yaw.sin()]);
    let d = (b[1] - a[1]) * a[0].to_radians().cos();
    let deg = d.atan2(b[0] - a[0]).to_degrees().rem_euclid(360.0);
    (deg * 1e6).round() / 1e6
}

/// A line kept within `tol` of the points it stands for (Douglas and Peucker), its ends
/// always kept.
pub fn simplify(pts: &[[f64; 2]], tol: f64) -> Vec<[f64; 2]> {
    if pts.len() < 3 {
        return pts.to_vec();
    }
    let mut keep = vec![false; pts.len()];
    keep[0] = true;
    keep[pts.len() - 1] = true;
    let mut stack = vec![(0, pts.len() - 1)];
    while let Some((i, j)) = stack.pop() {
        let (a, b) = (pts[i], pts[j]);
        let (dx, dz) = (b[0] - a[0], b[1] - a[1]);
        let l2 = (dx * dx + dz * dz).max(1e-12);
        let (k, d) = (i + 1..j)
            .map(|k| {
                let p = pts[k];
                let f = (((p[0] - a[0]) * dx + (p[1] - a[1]) * dz) / l2).clamp(0.0, 1.0);
                (k, (a[0] + f * dx - p[0]).hypot(a[1] + f * dz - p[1]))
            })
            .fold((i, 0.0), |m, x| if x.1 > m.1 { x } else { m });
        if d > tol {
            keep[k] = true;
            stack.push((i, k));
            stack.push((k, j));
        }
    }
    pts.iter()
        .zip(keep)
        .filter(|(_, k)| *k)
        .map(|(p, _)| *p)
        .collect()
}

/// How far a written route may stray from the scene's centre line [m] (a choice: it is
/// what the run is measured along and judged off the route by, in metres; the lines and
/// posts are written as they are, not thinned).
const SIMPLIFY: f64 = 0.05;

/// Streets the map draws as several ways, one after the other, by the way they are entered on (a scene file has
/// one road for them, the bricks one for each way): Piazza Garibaldi goes on as Via Spinuzza.
const GOES_ON: [(u64, &[u64]); 1] = [(1421809447, &[24787775])];

/// The coast run's file from the course found in the scene.
pub fn coast_file(scene: &Scene, t: &SceneTerrain, r: &Fitted) -> Value {
    let g = m7_scene::world::georef(scene);
    let line = |pts: &[[f64; 2]]| -> Value {
        Value::Array(
            simplify(pts, SIMPLIFY)
                .into_iter()
                .map(|p| ll(&g, p))
                .collect(),
        )
    };
    let pair = |l: [[f64; 2]; 2]| json!([ll(&g, l[0]), ll(&g, l[1])]);
    // (Each street as driven: its way, the centre line's points where it is entered and left.)
    let streets = |legs: &[(usize, f64, f64)], ways: &[u64]| -> Value {
        legs.iter()
            .zip(ways)
            .map(|(&(road, a, b), w)| {
                let mut street = json!({
                    "osm_way": w,
                    "enter": ll(&g, t.road_point(road, a, 0.0).0),
                    "leave": ll(&g, t.road_point(road, b, 0.0).0),
                    "length_m": ((b - a).abs() * 1000.0).round() / 1000.0,
                });
                if let Some((_, on)) = GOES_ON.iter().find(|g| g.0 == *w) {
                    street["goes_on_as"] = json!(on);
                }
                street
            })
            .collect()
    };
    let (mid, yaw) = r.box_at;
    let heading = bearing(&g, mid, yaw);
    let t = |s: f64| -> [f64; 2] {
        let k = scene.roads[0]
            .samples
            .partition_point(|q| q.s < s)
            .min(scene.roads[0].samples.len() - 1);
        scene.roads[0].samples[k].p
    };
    let (lo, hi) = (r.lead.join, r.ins[0].leave);
    let route: Vec<[f64; 2]> = scene.roads[0]
        .samples
        .iter()
        .filter(|q| q.s >= lo.min(hi) && q.s <= lo.max(hi))
        .map(|q| q.p)
        .collect();
    let at_along = |m: f64| -> Value {
        if !m.is_finite() {
            return Value::String(if m < 0.0 { "start" } else { "finish" }.into());
        }
        // (A town's end on the route, from along the course.)
        ll(&g, t(r.lead.join + (m - r.lead.len) * r.dir))
    };
    let mut file = json!({
        "id": PLACE.key,
        "type": "race",
        "frame": "earth",
        "name": PLACE.label,
        "description": "From the restaurant on the Lampare beach at Castel di Tusa up to the SS113, west along the coast to Cefalù and through the town to its finish line.",
        "rules": { "start": "line", "one_way": true, "off_route_m": OFF_ROUTE },
        "words": { "record": PLACE.record_word, "missed": PLACE.missed, "armed": PLACE.armed },
        "start": {
            "name": r.start.name,
            "from": r.start.from,
            "box": { "at": ll(&g, mid), "heading_deg": heading, "size_m": [BOX_SIDE, BOX_SIDE] },
            "line": pair(r.start_line),
            "posts": pair(r.posts[0]),
            "board": r.board.map(|q| json!({ "at": ll(&g, q), "heading_deg": heading })),
        },
        "legs": [
            { "name": "the climb", "osm_ways": RESTAURANT_START.ways, "line": line(&r.lead.path),
              "streets": streets(&r.lead.legs, RESTAURANT_START.ways) },
            { "name": "the coast road", "osm_ways": scene.roads[0].osm, "line": line(&route) },
        ],
        "ways_in": r.ins.iter().zip(CEFALU_FINISH.ways).map(|(w, d)| json!({
            "name": w.name, "osm_ways": d.ways, "line": line(&w.path), "streets": streets(&w.legs, d.ways),
        })).collect::<Vec<_>>(),
        "checkpoints": r.splits.iter().zip(&r.split_lines).map(|(p, l)| json!({
            "name": p.name, "kind": "gate", "line": pair(*l), "visible": true, "from": p.from,
        })).collect::<Vec<_>>(),
        "finish": {
            "name": r.finish.name,
            "from": r.finish.from,
            "line": pair(r.finish_line),
            "posts": pair(r.posts[1]),
            "either_way": true,
        },
        "towns": r.towns.iter().map(|(n, m, reach)| json!({
            "name": n, "from": at_along(m[0]), "to": at_along(m[1]), "reach_m": reach,
        })).collect::<Vec<_>>(),
        "cones": r.hints.iter().map(|c| ll(&g, *c)).collect::<Vec<_>>(),
    });
    let own = crate::challenge_file::version_of(&file);
    file["same_as"] = json!([{ "version": r.version, "for": own }]);
    file
}

/// Rewrites `assets/challenges/coast.json` from the scene pack in `M7_SCENES`.
#[test]
#[ignore = "rewrites assets/challenges/coast.json: run on purpose"]
fn write_coast_file() {
    let road = crate::scene::road(crate::scene::SceneId::TusaCefalu).expect("the coast scene");
    let (r, found) = resolve(&road.scene, &road.terrain).expect("the course in the scene");
    for (n, why) in &found.dropped {
        println!("left out: {n}: {why}");
    }
    let file = coast_file(&road.scene, &road.terrain, &r);
    let path = concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../assets/challenges/coast.json"
    );
    std::fs::write(path, crate::challenge_file::pretty(&file)).expect("written");
    println!(
        "{path}: {} ({} points of route), version {} same as {}",
        r.describe().lines().next().unwrap_or_default(),
        file["legs"][1]["line"].as_array().map_or(0, Vec::len),
        crate::challenge_file::version_of(&file),
        r.version
    );
}

/// The coast start's flag where the game searched for it before the list placed it
/// (`challenge_list`): beside the START board (`world::flag_choices`), else beside the box
/// level with its far side, either hand, its cloth along the run's way or back; the first
/// spot whose pole stands off every road and `BOARD_CLEAR` from every building and wall
/// and whose cloth's sweep is `CLOTH_CLEAR` from them; failing that, the first whose pole
/// is clear; failing that, the first of all. Written into the list once (`write_list`).
pub fn flag_search(scene: &Scene, t: &SceneTerrain, r: &Fitted) -> ([f64; 2], f32) {
    use crate::course_view::{near_built, CLOTH_CLEAR};
    let (m, yaw) = r.box_at;
    let board_turn = yaw.cos().atan2(-yaw.sin()) as f32;
    let mut spots: Vec<([f64; 2], f32)> = r.board.map_or(Vec::new(), |q| {
        crate::world::flag_choices([m[0], m[1]], q, board_turn)
    });
    let (sn, cs) = yaw.sin_cos();
    let (f, right) = ([cs, -sn], [sn, cs]);
    let h = 0.5 * BOX_SIDE;
    for side in [1.0, -1.0] {
        let mut d = h + BOARD_OUT;
        while d <= h + BOARD_OUT + BOARD_SEARCH {
            let q = [
                m[0] + f[0] * h + right[0] * side * d,
                m[1] + f[1] * h + right[1] * side * d,
            ];
            spots.push((q, yaw as f32));
            spots.push((q, yaw as f32 + std::f32::consts::PI));
            d += 0.5;
        }
    }
    let clear =
        |q: [f64; 2]| t.owner_road(q[0], q[1]).is_none() && !near_built(scene, q, BOARD_CLEAR);
    let swept = |(q, fly): &([f64; 2], f32)| {
        crate::world::flag_sweep(*q, *fly)
            .iter()
            .all(|p| !near_built(scene, *p, CLOTH_CLEAR))
    };
    spots
        .iter()
        .find(|s| clear(s.0) && swept(s))
        .or_else(|| spots.iter().find(|s| clear(s.0)))
        .copied()
        .unwrap_or(spots[0])
}

/// Rewrites `assets/challenges/list.json`: the coast run's entry from its file (its box as
/// the file has it) and its flag where the game searched for it on the scene pack in
/// `M7_SCENES` (`flag_search`); the lot's two from their courses in code, each flag where
/// the lot puts it (`world::spawn_lot`).
#[test]
#[ignore = "rewrites assets/challenges/list.json: run on purpose"]
fn write_list() {
    let road = crate::scene::road(crate::scene::SceneId::TusaCefalu).expect("the coast scene");
    let (scene, t) = (&road.scene, road.terrain.as_ref());
    let r = Fitted::of_file(&road);
    let g = m7_scene::world::georef(scene);
    let coast: Value =
        serde_json::from_str(crate::challenge_file::built_in("coast").unwrap()).unwrap();
    let bx = &coast["start"]["box"];
    let (q, fly) = flag_search(scene, t, &r);
    let mut entries = vec![json!({
        "id": "coast",
        "name": coast["name"],
        "type": coast["type"],
        "ground": scene.name,
        "file": "coast.json",
        "length_m": r.length().round(),
        "description": coast["description"],
        "start": { "at": bx["at"], "heading_deg": bx["heading_deg"] },
        "flag": { "at": ll(&g, q), "heading_deg": bearing(&g, q, fly as f64) },
    })];
    let r6 = |x: f64| (x * 1e6).round() / 1e6;
    for ((place, ch), course) in crate::challenges::Place::lot().zip(crate::courses::courses(0)) {
        let sb = course.start_box;
        let mid = [0.5 * (sb[0] + sb[1]), 0.5 * (sb[2] + sb[3])];
        let (side, turn) = (ch.board)(sb);
        let (p, fly) = crate::world::flag_choices(mid, [side, sb[3]], turn)[0];
        let (kind, description) = match place {
            crate::challenges::Place::Circuit => ("lap", "Laps of the loop of dirt and gravel beside the lot, with its climb and its trial."),
            _ => ("test-drive", "Set tasks on the flat yard against the clock: slalom, gates, ring, eight, stops and parking."),
        };
        let mut entry = json!({
            "id": place.key(),
            "name": place.label(),
            "type": kind,
            "ground": "lot",
            "file": format!("{}.json", place.key()),
            "description": description,
            "start": { "at": [r6(mid[0]), r6(mid[1])], "yaw_deg": r6(course.home.1.to_degrees()) },
            "flag": { "at": [r6(p[0]), r6(p[1])], "yaw_deg": r6((fly as f64).to_degrees()) },
        });
        // The yard's tasks have no route: no length.
        if let Some((_, way)) = course.ways.first() {
            entry["length_m"] = json!(way.len.round());
        }
        entries.push(entry);
    }
    let list = json!({ "challenges": entries });
    let path = concat!(env!("CARGO_MANIFEST_DIR"), "/../../assets/challenges/list.json");
    std::fs::write(path, crate::challenge_file::pretty(&list)).expect("written");
    println!("{path}: coast flag at {q:?} turned {fly}");
}

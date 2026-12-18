//! The coast road's timed run on `tusa-cefalu`: from the Lampare (the fishing beach below
//! the castle at Castel di Tusa) west along the SS113 to Cefalù, with splits at named
//! places on the way (plain data, no Bevy; timed by `courses::Run`, kept by
//! `road_records`).
//!
//! Every point of the course is named and found in the scene when it loads, never
//! written down as coordinates of the road: a place of the scene by its name, a
//! structure of the scene by its name, the mouth of a side road by its name, a level
//! crossing of the scene near a named map feature, or a named map feature's position
//! (OpenStreetMap, as in `data/tusa-cefalu/`: the same map the scene was baked from),
//! each taken to the nearest point of the route (road 0) and so to its chainage. A rebake
//! that moves the road, the town place or a junction moves the point with it; the finish
//! is the scene's own "Cefalù" place, so more detail at the Cefalù end moves the finish
//! line with the scene. A split that ends up past the finish (or too near it or the
//! start) is left out and said so (`Resolved::dropped`).
//!
//! What the course is (its points' names and chainages and the route between start and
//! finish) gives its version (`Resolved::version`): records keep it, and times are
//! compared only within one version (`road_records`).
//!
//! The splits were chosen for even spacing, about every 1.5 to 3 km, from the named
//! places along the road (the owner's list: the tonnara, the campsite, the tower,
//! Milianni, the Castelbuono junction, the level crossings by name, the holiday
//! village, the contrade, Rais Gerbi, the beaches); places that crowd one another were
//! dropped, and the choice is listed in `docs/manual.md`. The level crossings carry no
//! name in the data: each is called after the named place beside it.

use m7_scene::format::{RoadKind, Scene};
use m7_scene::SceneTerrain;

/// The scene the course is on.
pub const SCENE_KEY: &str = "tusa-cefalu";

/// The coast road's run in the table of timed places (`challenges`): one way, on its
/// scene, its course built when the scene loads (`course`); no challenge of the lot.
/// (It has no cards: its finish is a line of its readout; the record word and what is
/// missed are a card's.)
pub const PLACE: crate::challenges::PlaceDef = crate::challenges::PlaceDef {
    place: crate::challenges::Place::Coast,
    key: "coast",
    label: "LAMPARE - CEFALÙ",
    record_word: "COAST",
    missed: ["SPLIT", "SPLITS"],
    armed: "go when ready",
    lot: None,
};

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

/// The start line: the Lampare beach's centre (map feature), taken to the road above it.
pub const START: Mark = Mark {
    name: "Lampare",
    find: Find::Map(38.0108672, 14.2511272),
    from: "map: the beach \"Lampare\" (OpenStreetMap way 391590559), its centre",
};

/// The finish line: the scene's town place.
pub const FINISH: Mark = Mark {
    name: "Cefalù",
    find: Find::Place("Cefalù"),
    from: "scene: the town place \"Cefalù\" (OpenStreetMap node 67256494)",
};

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
/// The restart key puts the car this far before the start line [m] (a choice: a
/// standing start, the car rolling over the line a few metres after setting off).
pub const HOME_BACK: f64 = 15.0;
/// The run goes on while the car is within this distance of the route's centre line [m]
/// (a choice: the road's width, its verges and a lay-by or a forecourt beside it);
/// farther for `course_run::OUT_S`, it ends.
pub const OFF_ROUTE: f64 = 60.0;
/// The HUD shows the run's panel before the start only this near the start line [m] (a
/// choice: covers the scene's own start, 0.2 km before the line, and the town above).
pub const SHOW_BEFORE: f64 = 1500.0;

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

/// A course point found in the scene.
#[derive(Clone, Debug, PartialEq)]
pub struct Point {
    pub name: String,
    /// Station on the route [m].
    pub s: f64,
    /// From the start along the route [m].
    pub m: f64,
    pub from: &'static str,
}

/// The course as found in one scene.
#[derive(Clone, Debug, PartialEq)]
pub struct Resolved {
    pub start: Point,
    pub splits: Vec<Point>,
    pub finish: Point,
    /// Splits left out: name and why.
    pub dropped: Vec<(String, String)>,
    /// The side roads meeting the route between the start and the finish, with their
    /// rows of cones (`mouths`), and how many ends near the route got none because the
    /// road runs beside the route there.
    pub mouths: Vec<Mouth>,
    pub beside: usize,
    /// +1 when the run goes the way the station grows, -1 when against it.
    pub dir: f64,
    /// The course's version: its points and the route between start and finish
    /// (`version_of`).
    pub version: String,
    /// The scene's identity (`scene_id`).
    pub scene: String,
}

impl Resolved {
    /// Start to finish along the route [m].
    pub fn length(&self) -> f64 {
        self.finish.m
    }

    /// From the start along the route to station `s` [m] (negative before the start).
    pub fn along(&self, s: f64) -> f64 {
        (s - self.start.s) * self.dir
    }

    /// One line per point, for the board and the record file's course notes.
    pub fn describe(&self) -> String {
        let mut out = format!(
            "{} to {}, {:.2} km, {} splits",
            self.start.name,
            self.finish.name,
            self.length() / 1000.0,
            self.splits.len()
        );
        for p in &self.splits {
            out += &format!("\n  {:5.2} km  {}", p.m / 1000.0, p.name);
        }
        out
    }
}

/// FNV-1a, 64 bits (a fingerprint, not a checksum against tampering).
#[derive(Clone, Copy)]
pub struct Fnv(u64);

impl Default for Fnv {
    fn default() -> Self {
        Fnv(0xcbf2_9ce4_8422_2325)
    }
}

impl Fnv {
    pub fn bytes(&mut self, b: &[u8]) {
        for &x in b {
            self.0 ^= x as u64;
            self.0 = self.0.wrapping_mul(0x100_0000_01b3);
        }
    }
    pub fn str(&mut self, s: &str) {
        self.bytes(s.as_bytes());
        self.bytes(&[0]);
    }
    /// A length rounded to `q` metres.
    pub fn metres(&mut self, v: f64, q: f64) {
        self.bytes(&((v / q).round() as i64).to_le_bytes());
    }
    pub fn hex(self) -> String {
        format!("{:08x}", (self.0 ^ (self.0 >> 32)) as u32)
    }
}

/// The scene's identity: its name and a fingerprint of what it holds (every road's
/// samples to the centimetre, the places, and how many buildings, walls, trees and
/// props). The same bake gives the same identity on every platform (the web build has
/// no file to hash: this is read from the scene itself).
pub fn scene_id(scene: &Scene) -> String {
    let mut h = Fnv::default();
    h.str(&scene.name);
    for r in &scene.roads {
        h.str(&r.name);
        for smp in &r.samples {
            h.metres(smp.p[0], 0.01);
            h.metres(smp.p[1], 0.01);
            h.metres(smp.y, 0.01);
        }
    }
    for p in &scene.places {
        h.str(&p.name);
        h.metres(p.s, 0.01);
    }
    for n in [
        scene.buildings.len(),
        scene.walls.len(),
        scene.trees.len(),
        scene.props.len(),
    ] {
        h.bytes(&(n as u64).to_le_bytes());
    }
    format!("{} {}", scene.name, h.hex())
}

/// The course's version: the scene's name, each point's name and station to the metre,
/// and the route between start and finish (its centre line and height to 0.1 m).
pub fn version_of(scene: &Scene, start: &Point, splits: &[Point], finish: &Point) -> String {
    let mut h = Fnv::default();
    h.str(&scene.name);
    for p in std::iter::once(start).chain(splits).chain([finish]) {
        h.str(&p.name);
        h.metres(p.s, 1.0);
    }
    let (lo, hi) = (start.s.min(finish.s), start.s.max(finish.s));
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
    let frame = m7_scene::geo::LocalFrame {
        origin: scene.origin_utm,
        zone: scene.zone,
    };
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
pub fn resolve(scene: &Scene, t: &SceneTerrain) -> Result<Resolved, String> {
    if scene.name != SCENE_KEY {
        return Err(format!(
            "the timed run is on {SCENE_KEY}, not {}",
            scene.name
        ));
    }
    let s0 = find(scene, t, START.find).map_err(|e| format!("start {}: {e}", START.name))?;
    let s1 = find(scene, t, FINISH.find).map_err(|e| format!("finish {}: {e}", FINISH.name))?;
    let dir = if s1 < s0 { -1.0 } else { 1.0 };
    let point = |m: &Mark, s: f64| Point {
        name: m.name.to_string(),
        s,
        m: (s - s0) * dir,
        from: m.from,
    };
    let start = point(&START, s0);
    let finish = point(&FINISH, s1);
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
                } else {
                    splits.push(p);
                }
            }
        }
    }
    let version = version_of(scene, &start, &splits, &finish);
    let (mouths, beside) = mouths(scene, t, s0, dir, finish.m);
    Ok(Resolved {
        start,
        splits,
        finish,
        dropped,
        mouths,
        beside,
        dir,
        version,
        scene: scene_id(scene),
    })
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
/// A cone within `CONE_APART` of one already placed is left out.
pub fn mouths(scene: &Scene, t: &SceneTerrain, s0: f64, dir: f64, len: f64) -> (Vec<Mouth>, usize) {
    let mut out: Vec<Mouth> = Vec::new();
    let mut beside = 0;
    for (ri, road) in scene.roads.iter().enumerate().skip(1) {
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

/// The line across the route at station `s`, oriented for a one-way course (the side
/// the run comes from first, `courses::Course::one_way`).
pub fn line(t: &SceneTerrain, s: f64, dir: f64) -> [[f64; 2]; 2] {
    let ss = t.samples(0);
    let k = (s.round().max(0.0) as usize).min(ss.len() - 1);
    let smp = &ss[k];
    let reach = |i: usize| smp.hw[i] + smp.verge + smp.kerb[i] + LINE_PAST;
    let (p, n) = (smp.p, smp.n);
    let a = [p[0] - n[0] * reach(0), p[1] - n[1] * reach(0)];
    let b = [p[0] + n[0] * reach(1), p[1] + n[1] * reach(1)];
    // A point just before the line (the way the run comes from).
    let (q, _, _) = t.road_point(0, s - dir * 2.0, 0.0);
    let side = (b[0] - a[0]) * (q[1] - a[1]) - (b[1] - a[1]) * (q[0] - a[0]);
    if side > 0.0 {
        [a, b]
    } else {
        [b, a]
    }
}

/// The run's course for the timer (`courses::Course`): the start line, a line per split
/// and the finish line, one way.
pub fn course(r: &Resolved, t: &SceneTerrain) -> crate::courses::Course {
    use crate::courses::{Course, Lie, Place, Start, Step};
    use crate::test_yard::Check;
    let mut steps = Vec::new();
    let mut stations = vec![r.start.name.clone()];
    for p in r.splits.iter().chain([&r.finish]) {
        stations.push(p.name.clone());
        let [a, b] = line(t, p.s, r.dir);
        steps.push(Step {
            check: Check::Gate { a, b },
            entry: None,
            near: None,
            alt: None,
            alt_near: None,
            station: stations.len() - 1,
        });
    }
    let (hp, yaw, _) = home(t, r);
    Course {
        place: Place::Coast,
        bounds: [f64::MIN, f64::MAX, f64::MIN, f64::MAX],
        start: Start::Line(line(t, r.start.s, r.dir)),
        steps,
        stations,
        laps: false,
        one_way: true,
        cones: Vec::new(),
        cone_offset: 0,
        home: (hp, yaw),
        // (No start box: the line starts the clock, `Course::one_way`; a box of no size
        // that holds no point.)
        start_box: [f64::NAN; 4],
        // (No R spots on the road: the reset key resets in place there.)
        spots: Vec::new(),
        obstacles: Vec::new(),
        ways: Vec::new(),
        lie: Lie::Level,
    }
}

/// `--at lampare` and the restart key: the car `HOME_BACK` before the start line, in the
/// right-hand lane of the route for the run's way, facing it: (x, z), yaw, the road's
/// level there (`Sim::teleport_level`).
pub fn home(t: &SceneTerrain, r: &Resolved) -> ([f64; 2], f64, f64) {
    let s = r.start.s - r.dir * HOME_BACK;
    let ss = t.samples(0);
    let smp = &ss[(s.round().max(0.0) as usize).min(ss.len() - 1)];
    let d = if r.dir > 0.0 {
        crate::scene::lane_offset(smp)
    } else {
        -m7_scene::bake::lane_offset_left(smp)
    };
    let (p, yaw, level) = t.road_point(0, s, d);
    let yaw = if r.dir < 0.0 {
        yaw + std::f64::consts::PI
    } else {
        yaw
    };
    (p, yaw, level)
}

/// The start names `--at` knows on this scene (the course's start).
pub fn start_names(scene_key: &str) -> Vec<String> {
    if scene_key == SCENE_KEY {
        vec![START.name.to_string()]
    } else {
        Vec::new()
    }
}

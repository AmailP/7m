//! The places the road tests drive, from the list kept by hand in `tests/qa-places.ron`: a stretch for each
//! combination of the map's attributes the roads have, places where things meet or end, and those where something
//! was wrong once. `M7_WORLD` is the folder of the bricks (two folders); skipped without it. `docs/developing.md`,
//! "The places to check".

use crate::place::Detail;
use crate::quality::Preset;
use crate::setts_world_tests::Drawn;
use crate::world_bricks::CHUNK_LEVEL;
use crate::brick_pictures::Pictures;
use crate::world_bricks::{tests::{drive_through, nearest_thing}, BRICK_LEVEL};
use m7_osm_format::{key, over, surface, Brick, Object};
use m7_scene::format::{flags, StructKind};
use m7_scene::s2cell::{latlon_of_xyz, xyz_of_latlon, Cell};
use m7_scene::terrain::Surface;
use m7_scene::SceneTerrain;
use std::collections::{BTreeMap, BTreeSet};
use std::path::PathBuf;
use std::sync::{Arc, Mutex};

const LIST: &str = include_str!("../tests/qa-places.ron");

/// A place of the list.
struct Place {
    /// Its own number, kept for good.
    id: usize,
    at: [f64; 2],
    /// Compass [degrees]; none: along the road there.
    heading: Option<f64>,
    metres: f64,
    /// What road of the map it is: kind, surface, over or under, one way or both, roundabout.
    road: Option<String>,
    said: String,
    /// Stone on the map all along the way: no asphalt under the car.
    stone: bool,
    open: bool,
}

/// How far a place without a length is driven, half of it before the place [m].
const ROUND_IT: f64 = 60.0;

fn places() -> Vec<Place> {
    let list: serde_json::Value = ron::from_str(LIST).expect("qa-places.ron");
    let all = ["combinations", "border", "faults"].into_iter().flat_map(|k| list[k].as_array().expect(k));
    let out: Vec<Place> = all
        .map(|p| {
            let text = |k: &str| p[k].as_str().map(String::from);
            Place {
                id: p["id"].as_u64().expect("its number") as usize,
                at: [0, 1].map(|k| p["at"][k].as_f64().expect("a latitude and a longitude")),
                heading: p["heading"].as_f64(),
                metres: p["metres"].as_f64().unwrap_or(ROUND_IT),
                road: text("road"),
                said: text("why").or(text("road")).expect("a word on it"),
                stone: p["stone"].as_bool().unwrap_or(false),
                open: p["open"].as_bool().unwrap_or(false),
            }
        })
        .collect();
    assert_eq!(out.iter().map(|p| p.id).collect::<BTreeSet<_>>().len(), out.len(), "a number twice in qa-places.ron");
    out
}

/// The folder of the bricks, if it is one of two folders.
fn folder() -> Option<PathBuf> {
    let at = PathBuf::from(std::env::var_os("M7_WORLD")?);
    let at = crate::world_fetch::version_root(&at);
    crate::world_folders::are_at(&at).then_some(at)
}

const KINDS: [&str; 20] = [
    "motorway", "trunk", "primary", "secondary", "tertiary", "motorway_link", "trunk_link", "primary_link", "secondary_link", "tertiary_link",
    "unclassified", "residential", "living_street", "service", "pedestrian", "track", "path", "footway", "steps", "cycleway",
];

/// What the map says of a stretch of road, in the list's words.
fn words(w: &m7_osm_format::Stretch) -> String {
    let t = &w.tags;
    let paved = match t.get(key::SURFACE) {
        Some(surface::SETT | surface::COBBLES | surface::SLABS | surface::PEBBLES) => "stone",
        Some(surface::GRAVEL | surface::COMPACTED | surface::UNPAVED | surface::DIRT | surface::SAND) => "gravel",
        _ => "asphalt",
    };
    let over = match t.get(key::OVER) {
        Some(over::BRIDGE) => "bridge",
        Some(over::TUNNEL) => "tunnel",
        Some(over::PASSAGE) => "passage",
        _ => "ground",
    };
    let one = if t.get(key::ONEWAY).is_some_and(|v| v != 0) { "one way" } else { "both ways" };
    let round = if t.get(key::ROUNDABOUT).is_some() { ", roundabout" } else { "" };
    format!("{}, {paved}, {over}, {one}{round}", KINDS[w.kind as usize])
}

/// Compass heading [degrees] of a step (x, z) at a place of a brick's frame.
fn compass(f: &m7_scene::s2frame::S2Frame, p: [f64; 2], d: [f64; 2]) -> f64 {
    let [a, b] = [0.0, 1.0].map(|k| latlon_of_xyz(f.xyz(p[0] + k * d[0], p[1] + k * d[1])));
    ((b[1] - a[1]) * a[0].to_radians().cos()).atan2(b[0] - a[0]).to_degrees().rem_euclid(360.0)
}

/// The angle between two headings [degrees].
fn between(a: f64, b: f64) -> f64 {
    ((a - b + 180.0).rem_euclid(360.0) - 180.0).abs()
}

/// How far the point `p` is from the line `a`-`b`.
fn off(p: [f64; 2], a: [f64; 2], b: [f64; 2]) -> f64 {
    let (d, q) = ([b[0] - a[0], b[1] - a[1]], [p[0] - a[0], p[1] - a[1]]);
    let u = ((q[0] * d[0] + q[1] * d[1]) / (d[0] * d[0] + d[1] * d[1]).max(1e-12)).clamp(0.0, 1.0);
    (q[0] - u * d[0]).hypot(q[1] - u * d[1])
}

/// The list has every combination the bricks' roads have, and each of its lines lies on such a road: by the map's
/// records alone. What is missing is printed as the line to add, at the longest stretch of its kind.
#[test]
fn the_list_has_every_combination_of_the_roads() {
    let Some(root) = folder() else {
        eprintln!("*** SKIPPED: no bricks of two folders in M7_WORLD ***");
        return;
    };
    let list = places();
    let files: Vec<_> = std::fs::read_dir(root.join(format!("{}/{BRICK_LEVEL}", m7_osm_format::FOLDER))).unwrap().map(|e| e.unwrap().path()).collect();
    // (by combination: the longest stretch, its line; and the list's lines that lie on theirs)
    let (longest, found) = (Mutex::new(BTreeMap::<String, (f64, String)>::new()), Mutex::new(BTreeSet::new()));
    let next = std::sync::atomic::AtomicUsize::new(0);
    std::thread::scope(|threads| {
        for _ in 0..6 {
            threads.spawn(|| {
                while let Some(file) = files.get(next.fetch_add(1, std::sync::atomic::Ordering::Relaxed)) {
                    let o = Object::from_bytes(&std::fs::read(file).unwrap()).unwrap();
                    let f = m7_osm_format::frame_of(o.cell);
                    let here: Vec<(&Place, [f64; 2])> = list.iter().filter(|p| p.road.is_some() && Cell::of_latlon(p.at[0], p.at[1], BRICK_LEVEL) == o.cell).map(|p| (p, f.local_of(xyz_of_latlon(p.at[0], p.at[1])))).collect();
                    for r in &Brick::read(&o).unwrap().roads {
                        let index = |from: u32| (from.saturating_sub(r.first) as usize + usize::from(r.cut[0])).min(r.pts.len() - 1);
                        for (i, w) in r.ways.iter().enumerate() {
                            let a = if i == 0 { 0 } else { index(w.from) };
                            let z = r.ways.get(i + 1).map_or(r.pts.len() - 1, |x| index(x.from));
                            if z <= a {
                                continue;
                            }
                            let pts: Vec<[f64; 2]> = r.pts[a..=z].iter().map(|p| p.map(|v| v as f64 / 100.0)).collect();
                            let what = words(w);
                            for (p, q) in &here {
                                if p.road.as_ref() == Some(&what) && pts.windows(2).any(|s| off(*q, s[0], s[1]) < 1.0) {
                                    found.lock().unwrap().insert(p.id);
                                }
                            }
                            let length: f64 = pts.windows(2).map(|s| (s[1][0] - s[0][0]).hypot(s[1][1] - s[0][1])).sum();
                            let mut longest = longest.lock().unwrap();
                            if longest.get(&what).is_none_or(|l| l.0 < length) {
                                let ll = latlon_of_xyz(f.xyz(pts[0][0], pts[0][1]));
                                let heading = compass(&f, pts[0], [pts[1][0] - pts[0][0], pts[1][1] - pts[0][1]]);
                                let line = format!("(at: ({:.6}, {:.6}), heading: {heading:.0}, metres: {:.0}, road: \"{what}\"),", ll[0], ll[1], length.min(200.0));
                                longest.insert(what, (length, line));
                            }
                        }
                    }
                }
            });
        }
    });
    let (longest, found) = (longest.into_inner().unwrap(), found.into_inner().unwrap());
    let listed: BTreeSet<&String> = list.iter().filter_map(|p| p.road.as_ref()).collect();
    let missing: Vec<&str> = longest.iter().filter(|(w, _)| !listed.contains(w)).map(|(_, l)| l.1.as_str()).collect();
    let lost: Vec<String> = list.iter().filter(|p| p.road.is_some() && !found.contains(&p.id)).map(|p| format!("place {}: {}", p.id, p.said)).collect();
    println!("{} bricks, {} combinations", files.len(), longest.len());
    assert!(missing.is_empty() && lost.is_empty(), "to add:\n{}\nnot on such a road:\n{}", missing.join("\n"), lost.join("\n"));
}

/// The road of the brick a place is on, the stations it is driven between, and whether both ways.
struct Way {
    road: usize,
    s: [f64; 2],
    both: bool,
}

/// How far before and past the place the car drives, where the road goes on: onto a bridge, out of a tunnel [m].
const LEAD: f64 = 15.0;

fn way(p: &Place, q: [f64; 2], f: &m7_scene::s2frame::S2Frame, t: &SceneTerrain, roads: &[m7_scene::Road]) -> Option<Way> {
    let on = |ri: usize| {
        let (s, _, _) = t.nearest_on(ri, q[0], q[1])?;
        let c = t.road_point(ri, s, 0.0).0;
        let off = (c[0] - q[0]).hypot(c[1] - q[1]);
        // (its heading a car's length on: the first metres of a road may turn in a junction)
        let turned = |dir: f64| [1.0, 5.0].map(|m| {
            let [a, b] = [s, s + dir * m].map(|s| t.road_point(ri, s, 0.0).0);
            let d = [b[0] - a[0], b[1] - a[1]];
            if d[0].hypot(d[1]) < 0.5 { 180.0 } else { p.heading.map_or(0.0, |h| between(h, compass(f, a, d))) }
        }).into_iter().fold(180.0, f64::min);
        let dir = if turned(1.0) <= turned(-1.0) { 1.0 } else { -1.0 };
        (off < 6.0 && turned(dir) < 40.0).then_some((off, ri, s, dir))
    };
    let (_, road, s, dir) = (0..roads.len()).filter_map(on).min_by(|a, b| a.0.total_cmp(&b.0))?;
    let r = &roads[road];
    let open: Vec<f64> = r.samples.iter().filter(|q| q.flags & flags::CLOSED == 0).map(|q| q.s).collect();
    // (all four wheels on the road at its ends)
    let keep = |s: f64| s.clamp((open[0] + 3.0).min(open[open.len() - 1]), (open[open.len() - 1] - 3.0).max(open[0]));
    let (a, z) = if p.heading.is_some() { (s - dir * LEAD, s + dir * (p.metres + LEAD)) } else { (s - 0.5 * p.metres, s + 0.5 * p.metres) };
    let s = [keep(a), keep(z)];
    // (a one-way road is driven its own way)
    Some(Way { road, s: if r.oneway && s[1] < s[0] { [s[1], s[0]] } else { s }, both: !r.oneway })
}

/// The free width across a road at a station, between what stands at the height of a car's sides [m]: from the middle
/// of the paving to either side, 4 m at most.
fn room(t: &SceneTerrain, layout: &crate::layout::Layout, road: usize, s: f64) -> f64 {
    use crate::layout::Shape;
    let q = &t.samples(road)[t.samples(road).partition_point(|q| q.s < s).min(t.samples(road).len() - 1)];
    let mid = 0.5 * (q.hw[1] - q.hw[0]);
    let c = t.road_point(road, s, mid).0;
    let y = t.design_y(road, s, mid);
    let near: Vec<_> = layout
        .obstacles
        .iter()
        .filter_map(|o| match o.shape {
            Shape::Segment { a, b, r, y: h } if h[0] < y + 1.0 && h[1] > y + 0.3 && off(c, a, b) < 4.0 + r => Some((a, b, r)),
            _ => None,
        })
        .collect();
    let side = |to: f64| {
        (0..80).map(|k| 0.05 * k as f64).find(|d| {
            let p = t.road_point(road, s, mid + to * d).0;
            near.iter().any(|(a, b, r)| off(p, *a, *b) < *r)
        }).unwrap_or(4.0)
    };
    side(-1.0) + side(1.0)
}

/// What is wrong on a stretch: what the car meets, a step under its wheels, another surface than the map's, and
/// paving drawn elsewhere than it is felt.
fn wrong(p: &Place, w: &Way, b: &Pictures, road: &crate::scene::RoadScene, layout: &crate::layout::Layout) -> Vec<String> {
    let (t, r) = (&road.terrain, &road.scene.roads[w.road]);
    let mut out = Vec::new();
    // (where on the road, how wide and steep it is there, and what stands nearest)
    let there = |s: f64| {
        let (q, d) = (t.road_point(w.road, s, 0.0).0, r.samples[r.samples.partition_point(|q| q.s < s).min(r.samples.len() - 1)]);
        let ll = latlon_of_xyz(b.frame.xyz(q[0], q[1]));
        let grade = 10.0 * (t.design_y(w.road, s + 5.0, 0.0) - t.design_y(w.road, s - 5.0, 0.0));
        format!("at {:.6}, {:.6} (paving {:.1} m, {grade:.0} %, nearest: {})", ll[0], ll[1], d.hw[0] + d.hw[1], nearest_thing(layout, q))
    };
    let sample = |s: f64| r.samples[r.samples.partition_point(|q| q.s < s).min(r.samples.len() - 1)];
    // (the narrowest place on the way: an alley the car does not fit is said as that, and not driven; in a narrow one
    // it goes slowly and in the middle, as a driver would)
    let (lo, hi) = (w.s[0].min(w.s[1]), w.s[0].max(w.s[1]));
    let least = (0..=((hi - lo) / 0.5) as usize).map(|k| lo + 0.5 * k as f64).map(|s| (room(t, layout, w.road, s), s)).min_by(|a, b| a.0.total_cmp(&b.0)).unwrap();
    if least.0 < CAR_WIDTH {
        out.push(format!("too narrow for the car: {:.2} m between the walls {}", least.0, there(least.1)));
    }
    // (nor fast on gravel)
    let narrow = least.0 < NARROW;
    let loose = sample(0.5 * (lo + hi)).surf == m7_scene::format::surf::GRAVEL;
    let kmh = if narrow { 12.0 } else if loose { 20.0 } else { 50.0 };
    for (from, to) in [(w.s[0], w.s[1]), (w.s[1], w.s[0])].into_iter().take(if least.0 < CAR_WIDTH { 0 } else { 1 + usize::from(w.both) }) {
        match drive_through(t, layout, w.road, from, to, kmh, narrow) {
            Ok((f, _, _)) if f == 0.0 => {}
            Ok((f, s, _)) => out.push(format!("touched something, {:.1} kN, {}", f / 1e3, there(s))),
            Err((s, e)) => out.push(format!("{e} of {from:.0} to {to:.0}, {}", there(s))),
        }
    }
    // (the car's two tracks on its lane; a wheel's height there, on the road's own level)
    let place = |s: f64, d: f64| {
        let q = t.road_point(w.road, s, d).0;
        [q[0], t.level_height_bare(q[0], q[1], t.design_y(w.road, s, d) + 0.3), q[1]]
    };
    let lane = |s: f64| { let q = sample(s); if narrow { 0.5 * (q.hw[1] - q.hw[0]) } else { crate::scene::lane_offset(&q).max(0.0) } };
    let mut worst = (0.0f64, 0.0);
    for d in [-0.6, 0.6] {
        // (its lane as wide as in the middle of the stretch: a lane that moves over is not a step)
        let lane = lane(0.5 * (lo + hi));
        let y: Vec<f64> = (0..((hi - lo) / 0.05) as usize).map(|k| place(lo + 0.05 * k as f64, lane + d)[1]).collect();
        for (k, v) in y.windows(3).enumerate() {
            let bend = (v[2] - 2.0 * v[1] + v[0]).abs();
            if bend > worst.0 {
                worst = (bend, 0.05 * k as f64);
            }
        }
    }
    if worst.0 > STEP {
        out.push(format!("a step of {:.0} mm {}", 1000.0 * worst.0, there(lo + worst.1)));
    }
    // (asked every metre under the car's middle and its two tracks, in each lane it drives)
    if p.stone {
        let asphalt: Vec<String> = (0..=(hi - lo) as usize)
            .filter_map(|k| {
                let s = lo + k as f64;
                let ways: &[f64] = if w.both && !narrow { &[1.0, -1.0] } else { &[1.0] };
                let under = ways.iter().flat_map(|way| [-0.6, 0.0, 0.6].map(|d| place(s, way * lane(s) + d)));
                let q = under.into_iter().find(|q| t.surface_near_model(q[0], q[2], q[1] + 0.3).0 == Surface::Asphalt)?;
                let ll = latlon_of_xyz(b.frame.xyz(q[0], q[2]));
                Some(format!("{:.6}, {:.6}", ll[0], ll[1]))
            })
            .collect();
        if !asphalt.is_empty() {
            out.push(format!("asphalt on a way of stone, at {}", asphalt.join("; ")));
        }
    }
    let (mut asked, mut other, mut undrawn) = (0, 0, Vec::new());
    let mut drawn: BTreeMap<Cell, Drawn> = BTreeMap::new();
    for k in 0..((hi - lo) / 2.0) as usize {
        let s = lo + 2.0 * k as f64;
        let q = place(s, 0.0);
        let c = b.frame.cell(q[0], q[2], CHUNK_LEVEL);
        if !b.brick_cells().contains(&c.parent(BRICK_LEVEL).id()) {
            continue;
        }
        asked += 1;
        let own = match sample(s).surf {
            m7_scene::format::surf::STONE => "stone",
            m7_scene::format::surf::GRAVEL => "gravel",
            _ => "asphalt",
        };
        let felt = match t.surface_near_model(q[0], q[2], q[1] + 0.3).0 {
            Surface::Asphalt => "asphalt",
            Surface::Stone => "stone",
            // (a line on the road's own paving)
            Surface::Paint => own,
            _ => "other",
        };
        // (gravel is felt as the ground it is, or as a road without paving)
        other += usize::from(p.road.as_ref().is_some_and(|r| r.split(", ").nth(1) != Some(own)) || own != "gravel" && felt != own);
        let mut seen = |c: Cell, m: f64| {
            let near = drawn.entry(c).or_insert_with(|| {
                let (_, _, at, cut) = crate::world_view::cut_read(b, c, crate::world_bake::build_origin(&b.frame, c), (Preset::Low, 0));
                let mut seen = Drawn::default();
                cut.unwrap().iter().filter(|m| m.0.detail == Detail::Near).for_each(|m| seen.add_plain(&m.2, at));
                seen
            });
            near.at(q[0], q[2], q[1], m)
        };
        // (a piece is drawn with the thing it belongs to, which may be filed in the chunk beside)
        let round = || c.neighbours().into_iter().flatten().filter(|c| b.brick_cells().contains(&c.parent(BRICK_LEVEL).id()));
        if seen(c, DRAWN).is_empty() && round().all(|c| seen(c, DRAWN).is_empty()) {
            let near: Vec<String> = seen(c, 5.0).iter().map(|h| format!("{:.2}", h.1[1] - q[1])).collect();
            undrawn.push(format!("{}, drawn there {near:?}", there(s)));
        }
    }
    if 2 * other > asked {
        out.push(format!("another surface than the map's at {other} of {asked} places"));
    }
    if !undrawn.is_empty() {
        out.push(format!("nothing drawn where the wheels stand, {}", undrawn.join("; ")));
    }
    if let Some(what) = p.road.as_ref().and_then(|r| r.split(", ").nth(2)) {
        let has = |k: StructKind| road.scene.structures.iter().any(|g| g.road as usize == w.road && g.kind == k && g.s[0] < hi && g.s[1] > lo);
        // (a short bridge over a stream may be a culvert)
        if what == "tunnel" && !has(StructKind::Tunnel) || what == "bridge" && !has(StructKind::Bridge) && !has(StructKind::Culvert) {
            out.push(format!("no {what}"));
        }
    }
    out
}

/// The most a wheel's way bends up or down within 0.1 m, a point every 5 cm [m]: the bound of the level crossings
/// (`m7-scene`, `tests/ground.rs`), 1 cm.
const STEP: f64 = 0.01;
/// La Scheggia is 1.6 m wide over her wheels and wings (her contact outline, `model_outline`); under this she cannot pass [m].
const CAR_WIDTH: f64 = 1.6;
/// Between walls closer than this the car goes slowly [m] (our own choice: a car's width and a metre on either side).
const NARROW: f64 = 3.6;
/// How far the drawn paving may lie from the felt [m] (the tunnels' floors have 5 cm).
const DRAWN: f64 = 0.05;

/// Every place of the list is driven, both ways where the road is: the car touches nothing, keeps its lane and
/// arrives; no step under its wheels; the paving is the map's, and drawn where it is felt; no asphalt on a way marked
/// `stone`. A place marked `open` is reported and does not fail. $M7_PLACE: the number of one place, to drive it alone.
#[test]
fn the_places_to_check_are_driven() {
    let Some(root) = folder() else {
        eprintln!("*** SKIPPED: no bricks of two folders in M7_WORLD ***");
        return;
    };
    let one: Option<usize> = std::env::var("M7_PLACE").ok().map(|l| l.parse().expect("M7_PLACE: a number in qa-places.ron"));
    let list: Vec<Place> = places().into_iter().filter(|p| one.is_none_or(|l| l == p.id)).collect();
    assert!(!list.is_empty(), "no place of that number");
    let mut by: BTreeMap<Cell, Vec<&Place>> = BTreeMap::new();
    list.iter().for_each(|p| by.entry(Cell::of_latlon(p.at[0], p.at[1], BRICK_LEVEL)).or_default().push(p));
    let (known, fails) = (Mutex::new(BTreeMap::new()), Mutex::new(BTreeMap::new()));
    let by: Vec<_> = by.into_iter().collect();
    let turn = std::sync::atomic::AtomicUsize::new(0);
    // (three bricks at a time, each with bricks read for it alone and let go after: it holds a gigabyte or two)
    let one_brick = || while let Some((brick, places)) = by.get(turn.fetch_add(1, std::sync::atomic::Ordering::Relaxed)) {
        let regions = Pictures::regions_uncached(&root).unwrap();
        let t0 = std::time::Instant::now();
        let b = regions.iter().find(|b| b.brick_cells().contains(&brick.id())).unwrap_or_else(|| panic!("no brick {}", brick.token()));
        let full = b.full(*brick).unwrap();
        let road = crate::scene::RoadScene { scene: full.scene.clone(), terrain: Arc::new(SceneTerrain::new(&full.scene)), parked: Vec::new() };
        let layout = crate::layout::Layout::road_scene(&road);
        let read = t0.elapsed().as_secs_f64();
        let next = std::sync::atomic::AtomicUsize::new(0);
        std::thread::scope(|threads| {
            for _ in 0..4 {
                threads.spawn(|| {
                    while let Some(p) = places.get(next.fetch_add(1, std::sync::atomic::Ordering::Relaxed)) {
                        let q = b.frame.local_of(xyz_of_latlon(p.at[0], p.at[1]));
                        let said = match way(p, q, &b.frame, &road.terrain, &road.scene.roads) {
                            Some(w) => wrong(p, &w, b, &road, &layout),
                            None => vec!["no road there".into()],
                        };
                        if !said.is_empty() {
                            let heading = p.heading.map_or(String::new(), |h| format!(", heading {h:.0}"));
                            let line = format!("place {}: {:.6}, {:.6}{heading} ({}): {}", p.id, p.at[0], p.at[1], p.said, said.join("; "));
                            if p.open { &known } else { &fails }.lock().unwrap().insert(p.id, line);
                        } else if p.open {
                            println!("place {} is marked open, and nothing is wrong there by these checks", p.id);
                        }
                    }
                });
            }
        });
        println!("{}: {} places, {read:.1} s to read, {:.1} s in all", brick.token(), places.len(), t0.elapsed().as_secs_f64());
    };
    std::thread::scope(|threads| (0..3).for_each(|_| drop(threads.spawn(one_brick))));
    let text = |m: Mutex<BTreeMap<usize, String>>| m.into_inner().unwrap().into_values().collect::<Vec<_>>();
    let (known, fails) = (text(known), text(fails));
    println!("{} places in {} bricks; known and open:\n{}", list.len(), by.len(), known.join("\n"));
    assert!(fails.is_empty(), "{} places fail:\n{}", fails.len(), fails.join("\n"));
}

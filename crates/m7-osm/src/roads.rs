//! The public roads: which ways are, and which go on as one road. The ways' own points and
//! what the map says of them go into the bricks as they are; how wide a road is, how it bends
//! and where it meets another is the game's to work out.
//!
//! One rule for the whole map, by what a way is, never by where it lies: every public road
//! and street is driven ([`group_of`]), a street of the old towns closed to cars too.

use crate::land::cm;
use crate::line::{self, dist, P2};
use crate::map::{Feature, Point};
use crate::says::{self, Texts};
use m7_osm_format::{step, way, Line, Road, Stretch};
use std::collections::{BTreeMap, BTreeSet, HashMap};

/// What the map calls a way for traffic or feet; None: it is none, or an area.
pub fn kind_of(w: &Feature) -> Option<u8> {
    w.way().filter(|_| w.tag("area").is_none())?;
    Some(match w.tag("highway")? {
        "motorway" => way::MOTORWAY,
        "trunk" => way::TRUNK,
        "primary" => way::PRIMARY,
        "secondary" => way::SECONDARY,
        "tertiary" => way::TERTIARY,
        "motorway_link" => way::MOTORWAY_LINK,
        "trunk_link" => way::TRUNK_LINK,
        "primary_link" => way::PRIMARY_LINK,
        "secondary_link" => way::SECONDARY_LINK,
        "tertiary_link" => way::TERTIARY_LINK,
        "unclassified" | "road" => way::UNCLASSIFIED,
        "residential" => way::RESIDENTIAL,
        "living_street" => way::LIVING_STREET,
        "service" => way::SERVICE,
        "pedestrian" => way::PEDESTRIAN,
        "track" => way::TRACK,
        "path" | "bridleway" => way::PATH,
        "footway" => way::FOOTWAY,
        "steps" => way::STEPS,
        "cycleway" => way::CYCLEWAY,
        _ => return None,
    })
}

/// The group of a way that is driven: only ways of one group go on as one road. None: not a
/// road, or not a public one.
pub fn group_of(w: &Feature) -> Option<u8> {
    let kind = kind_of(w)?;
    let group = match kind {
        way::MOTORWAY => 0,
        way::TRUNK | way::PRIMARY => 1,
        way::SECONDARY | way::TERTIARY => 2,
        way::MOTORWAY_LINK..=way::TERTIARY_LINK => 3,
        way::SERVICE if w.is("service", &["driveway", "emergency_access"]) => return None,
        // (a pedestrian street of an old town: narrow, closed to cars today, and what there is to
        // drive there)
        way::UNCLASSIFIED..=way::PEDESTRIAN => 4,
        _ => return None,
    };
    // What is open on foot is public, though cars are kept out. (A passage through a house: no
    // opening is drawn in the house.)
    let on_foot = w.is("foot", &["yes", "designated", "permissive"]) || kind == way::PEDESTRIAN;
    let private = w.is("access", &["private"]) || w.is("motor_vehicle", &["private"]) || w.is("access", &["no"]) && !on_foot;
    let path = kind == way::SERVICE && w.is("motor_vehicle", &["no"]);
    (!private && !path && !w.is("tunnel", &["building_passage"])).then_some(group)
}

/// 1: one way along its points, -1: against them, 0: both ways (a motorway and a roundabout
/// are one way without a word).
fn oneway_of(w: &Feature) -> i32 {
    let by_kind = w.is("highway", &["motorway"]) || w.is("junction", &["roundabout", "circular"]);
    says::oneway(w).unwrap_or(by_kind as i32)
}

/// One-way streets whose only way in is a passage through a house, which is not driven: left
/// out with it, for their one way in would be against their direction.
fn shut_in(ways: &[Feature]) -> BTreeSet<u64> {
    let mut at: HashMap<Point, Vec<usize>> = HashMap::new();
    for (n, w) in ways.iter().enumerate().filter(|w| w.1.has("highway") && w.1.way().is_some()) {
        for p in w.exact().iter().collect::<BTreeSet<_>>() {
            at.entry(*p).or_default().push(n);
        }
    }
    let mut out = BTreeSet::new();
    loop {
        let was = out.len();
        for w in ways.iter().filter(|w| group_of(w).is_some()) {
            let into = match oneway_of(w) {
                1 => w.exact()[0],
                -1 => w.exact()[w.exact().len() - 1],
                _ => continue,
            };
            let others = || at[&into].iter().map(|n| &ways[*n]).filter(|o| o.id() != w.id());
            let passage = |o: &Feature| o.is("tunnel", &["building_passage"]) || out.contains(&o.id());
            if others().any(passage) && !others().any(|o| group_of(o).is_some() && !passage(o)) {
                out.insert(w.id());
            }
        }
        if out.len() == was {
            return out;
        }
    }
}

/// A piece of a way between two points where ways meet.
struct Edge {
    way: usize,
    ends: [Point; 2],
    pts: Vec<P2>,
}

/// A road before it is cut to bricks.
pub struct Whole {
    /// All of it, from its first point.
    pub road: Road,
    /// How far along the road each point lies [mm].
    pub at: Vec<u32>,
    pub bbox: [f64; 4],
}

/// The public roads of these features, and every other way for traffic or feet as it is.
pub fn roads(ways: &[Feature], x: &mut Texts) -> (Vec<Whole>, Vec<(Line, Vec<P2>)>) {
    let shut = shut_in(ways);
    let driven: Vec<(usize, u8)> = ways.iter().enumerate().filter(|w| !shut.contains(&w.1.id())).filter_map(|(n, w)| Some((n, group_of(w)?))).collect();
    let group: HashMap<usize, u8> = driven.iter().copied().collect();
    // Ways cut where they meet.
    let mut met: HashMap<Point, u32> = HashMap::new();
    for (n, _) in &driven {
        let e = ways[*n].exact();
        for (i, p) in e.iter().enumerate() {
            *met.entry(*p).or_default() += if i == 0 || i + 1 == e.len() { 2 } else { 1 };
        }
    }
    let mut edges: Vec<Edge> = Vec::new();
    for (n, _) in &driven {
        let (e, l) = (ways[*n].exact(), &ways[*n].lines[0]);
        let mut from = 0;
        for i in 1..e.len() {
            if i + 1 == e.len() || met[&e[i]] >= 2 {
                if line::length(&l[from..=i]) > 0.01 {
                    edges.push(Edge { way: *n, ends: [e[from], e[i]], pts: l[from..=i].to_vec() });
                }
                from = i;
            }
        }
    }
    let mut at: BTreeMap<Point, Vec<usize>> = BTreeMap::new();
    for (k, e) in edges.iter().enumerate() {
        at.entry(e.ends[0]).or_default().push(k);
        at.entry(e.ends[1]).or_default().push(k);
    }
    // Edges in a row are one road: where only two meet, where a way goes on, or where the
    // name does and the line runs on within 30 degrees.
    let way = |k: usize| &ways[edges[k].way];
    let goes_on = |k: usize, end: usize| -> Option<(usize, usize)> {
        let p = edges[k].ends[end];
        let here = &at[&p];
        let leaving = |k: usize, end: usize| {
            let l = &edges[k].pts;
            let (a, b) = if end == 0 { (l[0], l[1]) } else { (l[l.len() - 1], l[l.len() - 2]) };
            let d = dist(a, b);
            [(b[0] - a[0]) / d, (b[1] - a[1]) / d]
        };
        let mine = leaving(k, end);
        // (the traffic arrives by one of the two and leaves by the other)
        let flow = |k: usize, end: usize| oneway_of(way(k)) * if end == 1 { 1 } else { -1 };
        let mut best: Option<(u8, f64, usize, usize)> = None;
        for &o in here {
            for other in 0..2 {
                if (o, other) == (k, end) || o == k || edges[o].ends[other] != p {
                    continue;
                }
                if group[&edges[o].way] != group[&edges[k].way] || flow(k, end) != -flow(o, other) {
                    continue;
                }
                let d = leaving(o, other);
                let on = -(mine[0] * d[0] + mine[1] * d[1]);
                let name = way(k).tag("name").is_some() && way(k).tag("name") == way(o).tag("name");
                let rank = match () {
                    _ if edges[o].way == edges[k].way => 3,
                    _ if here.len() == 2 => 2,
                    _ if on > 0.866 && name => 1,
                    _ => continue,
                };
                if best.is_none_or(|b| (rank, on) > (b.0, b.1)) {
                    best = Some((rank, on, o, other));
                }
            }
        }
        best.map(|b| (b.2, b.3))
    };
    let mut used = vec![false; edges.len()];
    let mut chains: Vec<Vec<(usize, bool)>> = Vec::new();
    for k in 0..edges.len() {
        if std::mem::replace(&mut used[k], true) {
            continue;
        }
        // (edge, whether it is walked from its first end)
        let mut chain = std::collections::VecDeque::from([(k, true)]);
        for front in [false, true] {
            loop {
                let (e, forward) = if front { chain[0] } else { chain[chain.len() - 1] };
                let end = usize::from(forward != front);
                // (both must choose each other, so the order of the edges has no say)
                let Some((o, other)) = goes_on(e, end).filter(|(o, other)| !used[*o] && goes_on(*o, *other) == Some((e, end))) else { break };
                used[o] = true;
                if front {
                    chain.push_front((o, other == 1));
                } else {
                    chain.push_back((o, other == 0));
                }
            }
        }
        let mut chain: Vec<(usize, bool)> = chain.into();
        // One way: along the traffic. Both ways: from the end the map numbers lower.
        let (e, f) = chain[0];
        let last = chain[chain.len() - 1];
        let ends = [edges[e].ends[usize::from(!f)], edges[last.0].ends[usize::from(last.1)]];
        let back = match oneway_of(way(e)) {
            0 => ends[1] < ends[0],
            w => (w == 1) != f,
        };
        if back {
            chain.reverse();
            chain.iter_mut().for_each(|c| c.1 = !c.1);
        }
        chains.push(chain);
    }
    let whole = |c: &Vec<(usize, bool)>| {
        let mut pts: Vec<P2> = Vec::new();
        let mut cms: Vec<[i32; 2]> = Vec::new();
        let mut road = Road::default();
        let mut id = Vec::new();
        for (e, f) in c {
            let mut p = edges[*e].pts.clone();
            if !f {
                p.reverse();
            }
            let w = way(*e);
            let tags = says::road(w, x);
            let tags = if *f { tags } else { tags.turned() };
            // (a way cut where another meets it is one stretch; one that ends in a loop on itself
            // may be walked along its points on the one part and against them on the other)
            let last = road.ways.last();
            if last.is_none_or(|s| s.id != w.id()) {
                id.extend(w.id().to_le_bytes());
            }
            if last.is_none_or(|s| s.id != w.id() || s.tags != tags) {
                let from = cms.len().saturating_sub(1) as u32;
                // (a way that is one point in whole centimetres has no stretch)
                road.ways.pop_if(|s| s.from == from);
                road.ways.push(Stretch { from, id: w.id(), kind: kind_of(w).unwrap(), tags });
            }
            for q in &p[usize::from(!pts.is_empty())..] {
                // (points of the map a centimetre apart are one)
                if cms.last() != Some(&cm(q)) {
                    pts.push(*q);
                    cms.push(cm(q));
                }
            }
        }
        let ends = [(c[0], false), (c[c.len() - 1], true)].map(|((e, f), last)| edges[e].ends[usize::from(f == last)]);
        ends.iter().for_each(|p| id.extend([p.lat.to_le_bytes(), p.lon.to_le_bytes()].concat()));
        let id = m7_cells::object::fnv1a(&id);
        let mut at = vec![0];
        cms.windows(2).for_each(|w| at.push(at[at.len() - 1] + step(w[0], w[1])));
        road.key = (id ^ id >> 32) as u32;
        road.count = cms.len() as u32;
        road.length = at[at.len() - 1];
        road.pts = cms;
        Whole { road, at, bbox: line::box_of(&pts) }
    };
    let roads: Vec<Whole> = chains.iter().map(whole).filter(|w| w.road.pts.len() >= 2).collect();
    let driven: BTreeSet<u64> = driven.iter().map(|(n, _)| ways[*n].id()).collect();
    let others = ways.iter().filter(|w| !driven.contains(&w.id())).filter_map(|w| Some((w, kind_of(w)?)));
    let paths = others.map(|(w, kind)| (Line { id: w.id(), kind, tags: says::road(w, x), ..Default::default() }, w.lines[0].clone())).collect();
    (roads, paths)
}

/// The heading of the road through each point of the map that one runs through [degrees from
/// north, clockwise], along the way's own points; a public road's before any other's.
pub fn headings(ways: &[Feature]) -> HashMap<Point, f64> {
    let mut out = HashMap::new();
    for public in [true, false] {
        for w in ways.iter().filter(|w| kind_of(w).is_some() && group_of(w).is_some() == public) {
            let (e, l) = (w.exact(), &w.lines[0]);
            for (i, p) in e.iter().enumerate() {
                let (a, b) = (l[i.saturating_sub(1)], l[(i + 1).min(l.len() - 1)]);
                out.entry(*p).or_insert((b[0] - a[0]).atan2(a[1] - b[1]).to_degrees());
            }
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::map::{elements_of, Map};
    use m7_cells::geo::FRAME_LEVEL;
    use m7_cells::s2cell::Cell;
    use m7_osm_format::{frame_of, key, over, side, surface, Tags};

    type Way<'a> = (u64, &'a [(&'a str, &'a str)], &'a [P2]);

    /// The roads and paths of ways by their number, tags and points, metres from a spot in the
    /// town brick, and the texts.
    fn driven(ways: &[Way]) -> (Vec<Road>, Vec<Line>, Vec<String>) {
        let c = Cell::from_token("13173bc").unwrap();
        let f = frame_of(c);
        let b = f.bbox(c);
        let mid = [0.5 * (b[0] + b[1]), 0.5 * (b[2] + b[3])];
        let e: Vec<serde_json::Value> = ways
            .iter()
            .map(|(id, tags, pts)| {
                let at = |p: &P2| {
                    let [lat, lon] = m7_cells::s2cell::latlon_of_xyz(f.xyz(mid[0] + p[0], mid[1] + p[1]));
                    serde_json::json!({"lat": (lat * 1e7).round() / 1e7, "lon": (lon * 1e7).round() / 1e7})
                };
                let t: serde_json::Map<String, serde_json::Value> = tags.iter().map(|(k, v)| (k.to_string(), serde_json::json!(v))).collect();
                serde_json::json!({"type": "way", "id": id, "tags": t, "geometry": pts.iter().map(at).collect::<Vec<_>>()})
            })
            .collect();
        let map = Map::of(elements_of(&serde_json::json!({ "elements": e })).unwrap());
        let mut x = Texts::default();
        let (r, p) = roads(&map.near(c.parent(FRAME_LEVEL), &f), &mut x);
        (r.into_iter().map(|w| w.road).collect(), p.into_iter().map(|p| p.0).collect(), x.all)
    }

    const LANE: &[(&str, &str)] = &[("highway", "residential"), ("name", "Via Lunga")];
    const SIDE: &[(&str, &str)] = &[("highway", "residential")];
    const EAST: &[P2] = &[[0.0, 0.0], [80.0, 0.0]];

    fn tags_of(t: &[(&str, &str)]) -> Tags {
        driven(&[(1, t, EAST)]).0[0].ways[0].tags.clone()
    }

    #[test]
    fn a_way_that_ends_in_a_loop_has_its_sides_right_all_round() {
        // Out to the east, round and back to where the round begins. The walk is on the left as
        // the way is drawn; no step of it is another's, or another's backwards.
        // The round ends in line with the way in, so it is walked against its points.
        let tags = [("highway", "residential"), ("sidewalk", "left")];
        let left = says_of(&tags);
        for flip in [1.0, -1.0] {
            let way = [[0.0, 0.0], [80.0, 0.0], [90.0, 50.0], [150.0, 40.0], [140.0, 0.0], [80.0, 0.0]].map(|p| [flip * p[0], p[1]]);
            let (roads, _, _) = driven(&[(1, &tags, &way)]);
            let mut seen = [0, 0];
            for r in &roads {
                for (k, w) in r.pts.windows(2).enumerate() {
                    let along = way.windows(2).any(|v| (0..2).all(|i| ((v[1][i] - v[0][i]) * 100.0 - (w[1][i] - w[0][i]) as f64).abs() < 5.0));
                    let s = r.ways.iter().rev().find(|s| s.from as usize <= k).unwrap();
                    assert_eq!(s.tags, if along { left.clone() } else { left.turned() }, "flip {flip}, step {k}");
                    seen[along as usize] += 1;
                }
            }
            assert!(seen[0] + seen[1] == 5 && seen[0] > 0 && seen[1] > 0, "{seen:?}");
        }
    }

    /// What a way with these tags says, along its own points.
    fn says_of(t: &[(&str, &str)]) -> Tags {
        let v = serde_json::json!({"type": "way", "id": 1, "tags": t.iter().map(|(k, v)| (k.to_string(), serde_json::json!(v))).collect::<serde_json::Map<_, _>>(), "geometry": [{"lat": 38.0, "lon": 14.0}, {"lat": 38.0, "lon": 14.001}]});
        let map = Map::of(elements_of(&serde_json::json!({ "elements": [v] })).unwrap());
        let c = Cell::of_latlon(38.0, 14.0, FRAME_LEVEL);
        says::road(&map.near(c, &frame_of(c))[0], &mut Texts::default())
    }

    #[test]
    fn a_street_goes_on_through_its_pieces_and_past_a_side_street() {
        let (r, _, _) = driven(&[(1, LANE, &[[0.0, 0.0], [50.0, 0.0]]), (2, LANE, &[[50.0, 0.0], [120.0, 5.0]]), (3, SIDE, &[[50.0, 0.0], [50.0, 40.0]])]);
        assert_eq!(r.len(), 2);
        let long = r.iter().find(|r| r.ways.len() == 2).unwrap();
        assert_eq!((long.count, long.ways[1].from), (3, 1));
        assert!((long.length as i32 - 120_180).abs() < 20, "{}", long.length);
        // The two meet in the point they share.
        assert!(r.iter().find(|r| r.ways.len() == 1).unwrap().pts.contains(&long.pts[1]));
    }

    #[test]
    fn a_road_has_the_words_of_the_map_and_no_guess() {
        assert_eq!(tags_of(SIDE), Tags::default());
        let t = tags_of(&[("highway", "primary"), ("width", "4.2 m"), ("surface", "ground"), ("maxspeed", "50"), ("sidewalk:left", "yes"), ("sidewalk:right", "separate"), ("lanes", "many"), ("incline", "12%"), ("access", "destination")]);
        let want = [(key::WIDTH, 420), (key::SURFACE, surface::DIRT), (key::WALK, side::LEFT | side::APART_RIGHT), (key::INCLINE, 120), (key::SPEED, 50)];
        assert_eq!(t.iter().collect::<Vec<_>>(), want);
    }

    #[test]
    fn a_way_walked_against_its_points_is_turned() {
        // (one way against its points: the road runs with its traffic)
        let (r, _, x) = driven(&[(1, &[("highway", "residential"), ("oneway", "-1"), ("incline", "up"), ("sidewalk", "left"), ("turn:lanes:backward", "left|through")], EAST)]);
        let t = &r[0].ways[0].tags;
        assert!(r[0].pts[0][0] > r[0].pts[1][0]);
        assert_eq!([key::ONEWAY, key::INCLINE, key::WALK].map(|k| t.get(k)), [Some(1), Some(-10_000), Some(side::RIGHT)]);
        assert_eq!(t.get(key::TURNS).map(|n| x[n as usize].as_str()), Some("left|through"));
    }

    #[test]
    fn what_is_private_or_goes_through_a_house_is_a_path() {
        for t in [&[("highway", "residential"), ("access", "private")][..], &[("highway", "service"), ("service", "driveway")], &[("highway", "residential"), ("tunnel", "building_passage")], &[("highway", "footway"), ("name", "x")]] {
            let (r, p, _) = driven(&[(1, t, EAST)]);
            assert!(r.is_empty() && p.len() == 1, "{t:?}");
        }
        let (r, p, _) = driven(&[(1, &[("highway", "pedestrian"), ("area", "yes")], EAST)]);
        assert!(r.is_empty() && p.is_empty(), "a square is no way");
        // A street closed to cars and open on foot is driven, however the map says it.
        for t in [&[("highway", "pedestrian")][..], &[("highway", "residential"), ("motor_vehicle", "no")], &[("highway", "residential"), ("access", "no"), ("foot", "yes")]] {
            assert_eq!(driven(&[(1, t, EAST)]).0.len(), 1, "{t:?}");
        }
    }

    #[test]
    fn a_bridge_is_a_stretch_of_its_road() {
        let over_it: &[(&str, &str)] = &[("highway", "residential"), ("name", "Via Lunga"), ("bridge", "yes")];
        let (r, _, _) = driven(&[(1, LANE, &[[0.0, 0.0], [50.0, 0.0]]), (2, over_it, &[[50.0, 0.0], [80.0, 0.0]]), (3, LANE, &[[80.0, 0.0], [130.0, 0.0]])]);
        assert_eq!(r.len(), 1);
        assert_eq!(r[0].ways.iter().map(|w| (w.from, w.tags.get(key::OVER))).collect::<Vec<_>>(), [(0, None), (1, Some(over::BRIDGE)), (2, None)]);
    }
}

//! What the map shows beside the roads: houses, barriers, land, water, railways, what stands at a
//! point, and places.

use crate::line::{self, P2};
use crate::map::{Feature, Shape};
use crate::says::{self, Texts};
use m7_osm_format::{barrier, house, key, land, line as lines, thing, Line, Place, Thing, Water};

/// The smallest building kept [m2]: a sentry box is not.
const HOUSE: f64 = 3.0;
/// The smallest water with a surface of its own [m2]; a smaller one is wet ground.
const WATER: f64 = 200.0;

pub fn cm(p: &P2) -> [i32; 2] {
    p.map(|v| (v * 100.0).round() as i32)
}

pub fn points(l: &[P2]) -> Vec<[i32; 2]> {
    l.iter().map(cm).collect()
}

/// A shape with its box in the frame, so that a brick finds it.
pub struct Placed<T> {
    pub bbox: [f64; 4],
    pub of: T,
}

/// An area before it is cut to bricks [m].
pub struct Rings<T> {
    pub rings: Vec<Vec<P2>>,
    pub area: f64,
    pub of: T,
}

/// A building's outline, counter-clockwise seen from above.
pub fn house_of(w: &Feature) -> Option<Line> {
    let b = w.tag("building").filter(|b| *b != "no")?;
    let mut ring = w.rings()?.into_iter().max_by(|a, b| line::area(a).abs().total_cmp(&line::area(b).abs()))?;
    ring.dedup_by(|a, b| line::dist(*a, *b) < 0.02);
    let area = line::area(&ring);
    if area < 0.0 {
        ring.reverse();
    }
    if area.abs() < HOUSE || ring.len() < 3 {
        return None;
    }
    let kind = match b {
        // (a ruin is one whatever it was: a church, a castle; `ruins=yes` beside a kind is a derelict building that stands)
        "ruins" => house::RUIN,
        _ if w.is("historic", &["ruins"]) => house::RUIN,
        "roof" | "carport" => house::SHELTER,
        // (a tower is often a building of no kind with `man_made=tower`, or part of a church; its type says which)
        _ if w.is("tower:type", &["bell_tower"]) => house::PLAIN_TOWER,
        _ if w.is("tower:type", &["defensive"]) => house::STRONGHOLD,
        "castle" | "tower" | "fort" => house::STRONGHOLD,
        _ if w.is("historic", &["castle", "tower", "fort"]) => house::STRONGHOLD,
        _ if w.is("historic", &["city_gate"]) => house::PLAIN_TOWER,
        "church" | "cathedral" | "chapel" => house::CHURCH,
        "train_station" => house::STATION,
        "industrial" | "warehouse" | "commercial" | "retail" | "transportation" | "supermarket" | "hangar" => house::HALL,
        "greenhouse" => house::GREENHOUSE,
        "shed" | "hut" | "farm_auxiliary" => house::SHED,
        "garage" | "garages" => house::GARAGE,
        "hotel" => house::HOTEL,
        "apartments" => house::APARTMENTS,
        _ => house::HOUSE,
    };
    let mut tags = says::house(w);
    let old = !matches!(kind, house::RUIN | house::STRONGHOLD | house::PLAIN_TOWER) && w.tag("historic").is_some_and(|v| v != "no");
    tags.say(key::HISTORIC, old.then_some(1));
    Some(Line { id: w.id(), kind, tags, pts: points(&ring), ..Default::default() })
}

pub fn barrier_of(w: &Feature) -> Option<(Line, Vec<P2>)> {
    let kind = match w.tag("barrier")? {
        "wall" => barrier::WALL,
        "retaining_wall" => barrier::RETAINING,
        "city_wall" => barrier::TOWN_WALL,
        "guard_rail" | "jersey_barrier" => barrier::GUARD_RAIL,
        "fence" | "handrail" => barrier::FENCE,
        "hedge" => barrier::HEDGE,
        "gate" | "lift_gate" | "swing_gate" => barrier::GATE,
        "chain" | "rope" => barrier::CHAIN,
        _ => return None,
    };
    Some((Line { id: w.id(), kind, tags: says::barrier(w), ..Default::default() }, w.way()?.to_vec()))
}

/// Water that stands: not a river's surface, which falls along its way.
pub fn water_of(w: &Feature, x: &mut Texts) -> Option<Rings<Water>> {
    let is = w.is("natural", &["water"]) && !w.is("water", &["river", "stream", "canal", "ditch"]) || w.is("landuse", &["reservoir"]);
    if !is || w.is("intermittent", &["yes"]) {
        return None;
    }
    let rings = w.rings()?;
    let area = area_of(&rings);
    (area >= WATER).then(|| Rings { rings, area, of: Water { id: w.id(), tags: says::name(w, x), rings: Vec::new() } })
}

/// The area inside an odd number of rings, near enough to sort by.
fn area_of(rings: &[Vec<P2>]) -> f64 {
    rings.iter().map(|r| line::area(r).abs()).fold(0.0, f64::max)
}

/// A piece of land: its kind and what the map says of it.
pub fn land_of(w: &Feature) -> Option<Rings<(u8, m7_osm_format::Tags)>> {
    let kind = match (w.tag("landuse").unwrap_or(""), w.tag("natural").unwrap_or("")) {
        ("orchard" | "vineyard" | "plant_nursery", _) => land::ORCHARD,
        ("grass" | "meadow" | "farmland" | "recreation_ground" | "village_green", _) | (_, "grassland" | "fell") => land::GRASS,
        ("forest", _) | (_, "wood") => land::TREES,
        (_, "scrub" | "heath") => land::SCRUB,
        (_, "beach" | "sand") => land::SAND,
        (_, "bare_rock" | "rock") => land::ROCK,
        (_, "scree" | "shingle") | ("quarry", _) => land::GRAVEL,
        (_, "wetland" | "water" | "mud") | ("reservoir" | "basin", _) => land::WETLAND,
        ("residential" | "commercial" | "retail" | "industrial", _) => land::TOWN,
        ("cemetery", _) => land::CEMETERY,
        _ if w.is("amenity", &["grave_yard"]) => land::CEMETERY,
        _ if w.is("leisure", &["pitch"]) => land::PITCH,
        _ if w.is("leisure", &["swimming_pool"]) => land::POOL,
        _ if w.has("building") || w.is("parking", &["underground", "multi-storey"]) => return None,
        _ if w.is("amenity", &["parking"]) => land::PARKING,
        _ if w.is("highway", &["pedestrian"]) && w.has("area") || w.is("place", &["square"]) => land::SQUARE,
        _ => return None,
    };
    let rings = w.rings()?;
    let tags = if matches!(kind, land::PARKING | land::SQUARE) { says::square(w) } else { says::growing(w) };
    Some(Rings { area: area_of(&rings), rings, of: (kind, tags) })
}

/// Any other line.
pub fn line_of(w: &Feature) -> Option<(Line, Vec<P2>)> {
    let mut pts = w.way()?.to_vec();
    let kind = match () {
        _ if w.is("natural", &["coastline"]) => lines::COAST,
        _ if w.is("natural", &["cliff"]) => lines::CLIFF,
        _ if w.is("natural", &["tree_row"]) => lines::TREE_ROW,
        _ if w.is("railway", &["rail", "narrow_gauge", "funicular", "light_rail"]) => lines::RAILWAY,
        _ if w.is("railway", &["platform"]) => lines::PLATFORM,
        _ if w.is("waterway", &["stream", "river", "canal", "ditch", "drain"]) => lines::STREAM,
        _ if w.is("waterway", &["weir"]) => lines::WEIR,
        _ if w.is("waterway", &["dam"]) => lines::DAM,
        _ if w.is("man_made", &["pier"]) => lines::PIER,
        _ if w.is("man_made", &["breakwater"]) => lines::BREAKWATER,
        _ => return None,
    };
    let mut tags = says::line(w);
    if kind == lines::TREE_ROW {
        tags.say(key::LEAF, says::growing(w).get(key::LEAF));
    }
    if kind == lines::COAST {
        tags = Default::default();
    }
    pts.dedup_by(|a, b| line::dist(*a, *b) < 0.005);
    (pts.len() >= 2).then(|| (Line { id: w.id(), kind, tags, ..Default::default() }, pts))
}

/// What stands at a point, or an outline as small as one (a mast, a tank). `along`: the heading
/// of the road through a point of the map.
pub fn thing_of(n: &Feature, along: impl Fn(&Feature) -> Option<f64>, x: &mut Texts) -> Option<Thing> {
    let built = match n.tag("man_made") {
        Some("tower" | "chimney" | "observatory") => Some(thing::TOWER),
        Some("mast") => Some(thing::MAST),
        Some("storage_tank" | "silo" | "gasometer") => Some(thing::TANK),
        Some("crane") => Some(thing::CRANE),
        _ => None,
    };
    if let (Some(kind), true) = (built, !n.has("building")) {
        let b = line::box_of(n.lines.iter().flatten());
        let mut tags = says::thing(n, None, x);
        // (as wide as its outline)
        if n.shape() != Shape::Node {
            tags.set(key::WIDTH, (50.0 * (b[1] - b[0] + b[3] - b[2])).round() as i32);
        }
        return Some(Thing { kind, tags, at: cm(&[0.5 * (b[0] + b[1]), 0.5 * (b[2] + b[3])]) });
    }
    (n.shape() == Shape::Node).then_some(())?;
    let kind = match (n.tag("highway").unwrap_or(""), n.tag("barrier").unwrap_or("")) {
        ("street_lamp" | "street_lamp;traffic_mirror", _) => thing::LAMP,
        ("milestone", _) => thing::MILESTONE,
        ("stop", _) => thing::STOP,
        ("give_way", _) => thing::GIVE_WAY,
        ("crossing", _) => thing::CROSSING,
        ("traffic_signals", _) => thing::SIGNALS,
        ("bus_stop", _) => thing::BUS_STOP,
        ("traffic_mirror", _) => thing::MIRROR,
        (_, "gate" | "lift_gate" | "swing_gate") => thing::GATE,
        (_, "bollard") => thing::BOLLARD,
        _ if n.is("traffic_sign", &["city_limit"]) => thing::TOWN_SIGN,
        _ if n.is("traffic_sign", &["maxspeed"]) => thing::SPEED_SIGN,
        _ if says::thing(n, None, x).get(key::CALMING).is_some() => thing::CALMING,
        _ if n.is("natural", &["tree"]) => thing::TREE,
        _ => return None,
    };
    Some(Thing { kind, tags: says::thing(n, along(n), x), at: cm(&n.lines[0][0]) })
}

/// What the map calls a place that has a name on the ground.
pub const PLACES: [&str; 6] = ["city", "town", "village", "suburb", "hamlet", "isolated_dwelling"];

pub fn place_of(n: &Feature) -> Option<Place> {
    let kind = n.tag("place").filter(|k| PLACES.contains(k))?;
    let b = line::box_of(n.lines.iter().flatten());
    n.tag("name").map(|name| Place { name: name.into(), kind: kind.into(), at: cm(&[0.5 * (b[0] + b[1]), 0.5 * (b[2] + b[3])]) })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::map::{elements_of, Map};
    use m7_cells::geo::FRAME_LEVEL;
    use m7_cells::s2cell::Cell;
    use m7_osm_format::frame_of;

    /// A house 20 m by 20 m in the town brick, with these tags beside.
    fn house_with(tags: &[(&str, &str)]) -> Line {
        let c = Cell::from_token("13173bc").unwrap();
        let f = frame_of(c);
        let b = f.bbox(c);
        let at = |p: [f64; 2]| {
            let [lat, lon] = m7_cells::s2cell::latlon_of_xyz(f.xyz(0.5 * (b[0] + b[1]) + p[0], 0.5 * (b[2] + b[3]) + p[1]));
            serde_json::json!({"lat": (lat * 1e7).round() / 1e7, "lon": (lon * 1e7).round() / 1e7})
        };
        let t: serde_json::Map<String, serde_json::Value> = tags.iter().map(|(k, v)| (k.to_string(), serde_json::json!(v))).collect();
        let ring = [[0.0, 0.0], [20.0, 0.0], [20.0, 20.0], [0.0, 20.0], [0.0, 0.0]].map(at);
        let e = serde_json::json!({"type": "way", "id": 1, "tags": t, "geometry": ring});
        let map = Map::of(elements_of(&serde_json::json!({ "elements": [e] })).unwrap());
        map.near(c.parent(FRAME_LEVEL), &f).iter().find_map(house_of).unwrap()
    }

    #[test]
    fn a_house_the_map_calls_historic_says_so_once() {
        let says = |tags: &[(&str, &str)]| {
            let h = house_with(tags);
            (h.kind, h.tags.get(key::HISTORIC))
        };
        assert_eq!(says(&[("building", "yes")]), (house::HOUSE, None));
        assert_eq!(says(&[("building", "yes"), ("historic", "building")]), (house::HOUSE, Some(1)));
        assert_eq!(says(&[("building", "yes"), ("historic", "no")]), (house::HOUSE, None));
        assert_eq!(says(&[("building", "yes"), ("historic", "castle")]), (house::STRONGHOLD, None));
        assert_eq!(says(&[("building", "ruins"), ("historic", "ruins")]), (house::RUIN, None));
    }

    #[test]
    fn a_castle_a_fort_and_a_tower_are_strongholds() {
        let kind = |tags: &[(&str, &str)]| house_with(tags).kind;
        for (k, v) in [("building", "castle"), ("building", "tower"), ("building", "fort"), ("historic", "castle"), ("historic", "tower"), ("historic", "fort")] {
            assert_eq!(kind(&[("building", "yes"), (k, v)]), house::STRONGHOLD, "{k}={v}");
        }
        assert_eq!(kind(&[("building", "tower"), ("tower:type", "defensive")]), house::STRONGHOLD);
    }

    #[test]
    fn a_ruin_is_a_ruin_whatever_it_was() {
        let kind = |tags: &[(&str, &str)]| house_with(tags).kind;
        for b in ["yes", "church", "bunker", "castle", "tower", "ruins"] {
            assert_eq!(kind(&[("building", b), ("historic", "ruins")]), house::RUIN, "{b}");
        }
        assert_eq!(kind(&[("building", "ruins"), ("historic", "castle")]), house::RUIN);
        assert_eq!(kind(&[("building", "church")]), house::CHURCH);
    }

    #[test]
    fn a_towns_gate_has_no_battlements() {
        assert_eq!(house_with(&[("building", "yes"), ("historic", "city_gate")]).kind, house::PLAIN_TOWER);
    }

    #[test]
    fn a_bell_tower_has_no_battlements() {
        assert_eq!(house_with(&[("building", "tower"), ("tower:type", "bell_tower")]).kind, house::PLAIN_TOWER);
    }

    /// The map often has a tower as a building of no kind, with what it is beside it.
    #[test]
    fn a_tower_is_told_by_its_type() {
        let kind = |tags: &[(&str, &str)]| house_with(tags).kind;
        let tower = |t: &str| kind(&[("building", "yes"), ("man_made", "tower"), ("tower:type", t)]);
        assert_eq!(tower("bell_tower"), house::PLAIN_TOWER);
        assert_eq!(tower("defensive"), house::STRONGHOLD);
        assert_eq!((tower("communication"), tower("firefighter_training")), (house::HOUSE, house::HOUSE));
        assert_eq!(kind(&[("building", "yes"), ("man_made", "tower")]), house::HOUSE);
        assert_eq!(kind(&[("building", "ruins"), ("man_made", "tower"), ("tower:type", "defensive")]), house::RUIN);
    }

    #[test]
    fn a_derelict_building_stands_as_its_kind() {
        let kind = |tags: &[(&str, &str)]| house_with(tags).kind;
        assert_eq!(kind(&[("building", "industrial"), ("ruins", "yes")]), house::HALL);
        assert_eq!(kind(&[("building", "yes"), ("ruins", "yes")]), house::HOUSE);
        assert_eq!(kind(&[("building", "industrial"), ("ruins", "no")]), house::HALL);
    }
}

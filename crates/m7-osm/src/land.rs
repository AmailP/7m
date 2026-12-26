//! What the map shows beside the roads: houses, walls, land, water, railways, places.

use crate::line::{self, P2};
use crate::map::{Feature, Shape};
use crate::roads::class_of;
use m7_osm_format::{house, land, line as lines, over, roof, thing, wall, House, Place, Thing, Wall, Water};

/// The smallest building drawn [m2]: a sentry box is not.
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

/// An area or a line before it is cut to bricks [m].
pub struct Rings<T> {
    pub rings: Vec<Vec<P2>>,
    pub area: f64,
    pub of: T,
}

/// One more than a colour as red, green and blue in one number; 0: none said, or a word this
/// baker does not know.
fn colour(v: Option<&str>) -> u32 {
    let Some(v) = v else { return 0 };
    if let Some(hex) = v.strip_prefix('#') {
        let wide: String = if hex.len() == 3 { hex.chars().flat_map(|c| [c, c]).collect() } else { hex.into() };
        return u32::from_str_radix(&wide, 16).ok().filter(|_| wide.len() == 6).map_or(0, |v| v + 1);
    }
    // (the web's colours of these names)
    let rgb = match v {
        "white" => 0xffffff,
        "grey" | "gray" => 0x808080,
        "lightgrey" | "lightgray" => 0xd3d3d3,
        "silver" => 0xc0c0c0,
        "black" => 0x000000,
        "red" => 0xff0000,
        "brown" => 0xa52a2a,
        "beige" => 0xf5f5dc,
        "yellow" => 0xffff00,
        "lightyellow" => 0xffffe0,
        "orange" => 0xffa500,
        "green" => 0x008000,
        "blue" => 0x0000ff,
        _ => return 0,
    };
    rgb + 1
}

/// A building's outline and what the map says of its look.
pub fn house_of(w: &Feature) -> Option<(Vec<P2>, House)> {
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
        "roof" | "carport" => house::SHELTER,
        "ruins" => house::RUIN,
        "castle" | "tower" | "fort" => house::STRONGHOLD,
        _ if w.is("historic", &["castle", "tower", "fort", "ruins", "city_gate"]) => house::STRONGHOLD,
        "church" | "cathedral" | "chapel" => house::CHURCH,
        "train_station" => house::STATION,
        "industrial" | "warehouse" | "commercial" | "retail" | "transportation" | "supermarket" | "hangar" => house::HALL,
        "greenhouse" => house::GREENHOUSE,
        _ => house::HOUSE,
    };
    let roof = match w.tag("roof:shape") {
        Some("flat") => roof::FLAT,
        Some("gabled" | "skillion" | "saltbox" | "gambrel" | "round") => roof::GABLE,
        Some("hipped" | "pyramidal" | "half-hipped" | "side_hipped" | "mansard" | "dome") => roof::HIP,
        _ => roof::UNSAID,
    };
    let of = House {
        id: w.id(),
        kind,
        roof,
        storeys: w.number("building:levels").filter(|l| (1.0..60.0).contains(l)).map_or(0, |l| l.round() as u8),
        height: w.number("height").filter(|h| (1.0..200.0).contains(h)).map_or(0, |h| (h * 10.0).round() as u16),
        wall_colour: colour(w.tag("building:colour")),
        roof_colour: colour(w.tag("roof:colour")),
        pts: points(&ring),
    };
    Some((ring, of))
}

pub fn wall_of(w: &Feature) -> Option<Wall> {
    let kind = match w.tag("barrier")? {
        "wall" => wall::FREE,
        "retaining_wall" => wall::RETAINING,
        "city_wall" => wall::TOWN,
        _ => return None,
    };
    let mut pts = points(w.way()?);
    pts.dedup();
    let height = w.number("height").filter(|h| *h > 0.2 && *h < 15.0).map_or(0, |h| (h * 10.0).round() as u16);
    (pts.len() >= 2).then_some(Wall { id: w.id(), kind, height, pts })
}

/// Water that stands: not a river's surface, which falls along its way.
pub fn water_of(w: &Feature) -> Option<Rings<Water>> {
    let is = w.is("natural", &["water"]) && !w.is("water", &["river", "stream", "canal", "ditch"]) || w.is("landuse", &["reservoir"]);
    if !is || w.is("intermittent", &["yes"]) {
        return None;
    }
    let rings = w.rings()?;
    let area = area_of(&rings);
    (area >= WATER).then(|| Rings { rings, area, of: Water { id: w.id(), name: w.text("name"), rings: Vec::new() } })
}

/// The area inside an odd number of rings, near enough to sort by.
fn area_of(rings: &[Vec<P2>]) -> f64 {
    rings.iter().map(|r| line::area(r).abs()).fold(0.0, f64::max)
}

pub fn land_of(w: &Feature) -> Option<Rings<u8>> {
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
        _ if w.is("amenity", &["parking"]) || w.is("highway", &["pedestrian"]) && w.has("area") || w.is("place", &["square"]) => land::PAVED,
        _ => return None,
    };
    let rings = w.rings()?;
    Some(Rings { area: area_of(&rings), rings, of: kind })
}

/// A square or a car park that may be paved in one with the roads that run into it.
pub fn square_of(w: &Feature) -> Option<(Vec<P2>, u8)> {
    let is = w.is("highway", &["pedestrian"]) && w.has("area") || w.is("amenity", &["parking"]) && !w.is("parking", &["underground", "multi-storey"]) || w.is("place", &["square"]);
    if !is || w.has("building") || w.is("access", &["private", "no"]) {
        return None;
    }
    let ring = w.rings().filter(|r| r.len() == 1)?.pop()?;
    let parking = w.is("amenity", &["parking"]);
    let surface = match w.tag("surface") {
        Some("asphalt" | "concrete" | "paved") => m7_osm_format::surface::ASPHALT,
        Some("gravel" | "fine_gravel" | "compacted" | "unpaved" | "dirt" | "ground" | "grass" | "sand") => return None,
        None if parking => m7_osm_format::surface::ASPHALT,
        _ => m7_osm_format::surface::STONE,
    };
    Some((ring, surface))
}

/// A line drawn, not driven: its kind, how it lies, its points [m].
pub fn line_of(w: &Feature) -> Option<(u8, u8, Vec<P2>)> {
    let pts = w.way()?.to_vec();
    let kind = match () {
        _ if w.is("natural", &["coastline"]) => lines::COAST,
        _ if w.is("railway", &["rail", "narrow_gauge", "funicular", "light_rail"]) => lines::RAILWAY,
        _ if w.is("waterway", &["stream", "river", "canal"]) => lines::STREAM,
        _ if w.tag("area").is_some() || class_of(w).is_some() => return None,
        _ if w.is("highway", &["track", "service", "unclassified", "residential", "living_street", "road"]) => lines::TRACK,
        _ => return None,
    };
    let how = if w.has("tunnel") { over::TUNNEL } else if w.has("bridge") { over::BRIDGE } else { over::GROUND };
    Some((kind, how, pts))
}

pub fn thing_of(n: &Feature) -> Option<Thing> {
    (n.shape() == Shape::Node).then_some(())?;
    let (kind, value) = match n.tag("highway")? {
        "street_lamp" => (thing::LAMP, 0),
        "milestone" => (thing::MILESTONE, n.number("distance").or(n.number("pk")).map_or(0, |v| v.round() as i32)),
        "stop" => (thing::STOP, 0),
        "give_way" => (thing::GIVE_WAY, 0),
        _ => return None,
    };
    Some(Thing { kind, at: cm(&n.lines[0][0]), looks: [0, 0], value })
}

pub fn place_of(n: &Feature) -> Option<Place> {
    let kind = n.tag("place").filter(|k| ["city", "town", "village", "suburb", "hamlet", "isolated_dwelling"].contains(k))?;
    let b = line::box_of(n.lines.iter().flatten());
    n.tag("name").map(|name| Place { name: name.into(), kind: kind.into(), at: cm(&[0.5 * (b[0] + b[1]), 0.5 * (b[2] + b[3])]) })
}

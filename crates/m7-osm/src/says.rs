//! What the map says of an element, in the format's keys ([`m7_osm_format::Tags`]): its words
//! read, never filled in. A word that is not known, or a figure that cannot be, says nothing.

use crate::map::Feature;
use m7_osm_format::*;
use std::collections::HashMap;

/// Every text said, each once.
#[derive(Default)]
pub struct Texts {
    pub all: Vec<String>,
    at: HashMap<String, i32>,
}

impl Texts {
    fn number(&mut self, t: &str) -> Option<i32> {
        if t.is_empty() {
            return None;
        }
        Some(*self.at.entry(t.into()).or_insert_with(|| {
            self.all.push(t.into());
            self.all.len() as i32 - 1
        }))
    }
}

/// The value beside the word.
fn word(w: &Feature, k: &str, of: &[(&str, i32)]) -> Option<i32> {
    let t = w.tag(k)?;
    of.iter().find(|o| o.0 == t).map(|o| o.1)
}

/// 1 for yes, 0 for no, and nothing for anything else.
fn whether(w: &Feature, k: &str) -> Option<i32> {
    word(w, k, &[("yes", 1), ("no", 0), ("24/7", 1), ("designated", 1)])
}

/// A figure within what it can be, in units of 1 / `per`.
fn figure(w: &Feature, k: &str, within: std::ops::RangeInclusive<f64>, per: f64) -> Option<i32> {
    w.number(k).filter(|v| within.contains(v)).map(|v| (v * per).round() as i32)
}

pub fn name(w: &Feature, x: &mut Texts) -> Tags {
    let mut t = Tags::default();
    t.say(key::NAME, w.tag("name").and_then(|n| x.number(n)));
    t
}

/// How it lies ([`over`]): a road, a railway or a stream.
pub fn over_of(w: &Feature) -> Option<i32> {
    match () {
        _ if w.is("tunnel", &["building_passage"]) => Some(over::PASSAGE),
        _ if w.has("tunnel") => Some(over::TUNNEL),
        _ if w.has("bridge") => Some(over::BRIDGE),
        _ => None,
    }
}

/// 1: one way along its points, -1: against them, 0: both ways; None: not said.
pub fn oneway(w: &Feature) -> Option<i32> {
    word(w, "oneway", &[("yes", 1), ("true", 1), ("1", 1), ("-1", -1), ("reverse", -1), ("no", 0), ("false", 0), ("0", 0)])
}

pub fn surface(w: &Feature) -> Option<i32> {
    use m7_osm_format::surface::*;
    let of = [
        ("asphalt", ASPHALT), ("chipseal", ASPHALT), ("concrete", CONCRETE), ("concrete:plates", CONCRETE), ("concrete:lanes", CONCRETE), ("paved", PAVED), ("sett", SETT), ("cobblestone", COBBLES),
        ("unhewn_cobblestone", COBBLES), ("paving_stones", SLABS), ("pebblestone", PEBBLES), ("gravel", GRAVEL), ("fine_gravel", GRAVEL), ("compacted", COMPACTED), ("unpaved", UNPAVED), ("dirt", DIRT),
        ("ground", DIRT), ("earth", DIRT), ("mud", DIRT), ("grass", GRASS), ("grass_paver", GRASS), ("sand", SAND), ("rock", ROCK), ("rocky", ROCK), ("stone", ROCK), ("wood", WOOD), ("metal", METAL),
    ];
    word(w, "surface", &of)
}

fn closed(w: &Feature) -> Option<i32> {
    let private = w.is("access", &["private"]) || w.is("motor_vehicle", &["private"]);
    let no_cars = w.is("access", &["no"]) || w.is("motor_vehicle", &["no"]) || w.is("motorcar", &["no"]);
    if private { Some(closed::PRIVATE) } else { no_cars.then_some(closed::TO_CARS) }
}

/// The sides a thing runs on: `k` itself, or with `:left`, `:right`, `:both`. `yes`: the words
/// for there.
fn sides(w: &Feature, k: &str, yes: &[&str]) -> Option<i32> {
    let both = side::LEFT | side::RIGHT;
    let one = |t: &str, on: i32| match t {
        "no" | "none" => Some(0),
        "separate" => Some(on << 2),
        t if yes.contains(&t) => Some(on),
        _ => None,
    };
    let mut out = match w.tag(k) {
        Some("left") => Some(side::LEFT),
        Some("right") => Some(side::RIGHT),
        Some("both") => Some(both),
        Some(t) => one(t, both),
        None => None,
    };
    for (end, on) in [("both", both), ("left", side::LEFT), ("right", side::RIGHT)] {
        if let Some(v) = w.tag(&format!("{k}:{end}")).and_then(|t| one(t, on)) {
            out = Some(out.unwrap_or(0) | v);
        }
    }
    out
}

/// A slope's sign [per mille].
fn incline(w: &Feature) -> Option<i32> {
    match w.tag("incline")? {
        "up" => Some(10_000),
        "down" => Some(-10_000),
        t if t.ends_with('%') => figure(w, "incline", -100.0..=100.0, 10.0),
        _ => None,
    }
}

fn no_overtaking(w: &Feature) -> Option<i32> {
    let no = |k: &str| w.is(k, &["no"]);
    let v = if no("overtaking") { 3 } else { no("overtaking:forward") as i32 | (no("overtaking:backward") as i32) << 1 };
    (v > 0).then_some(v)
}

fn calming(w: &Feature) -> Option<i32> {
    use m7_osm_format::calming::*;
    word(w, "traffic_calming", &[("table", TABLE), ("hump", HUMP), ("bump", HUMP), ("cushion", HUMP), ("choker", NARROW), ("chicane", NARROW), ("island", NARROW)])
}

/// Of a road, a track or a path.
pub fn road(w: &Feature, x: &mut Texts) -> Tags {
    let mut t = name(w, x);
    t.say(key::REF, w.tag("ref").and_then(|n| x.number(n)));
    t.say(key::OVER_NAME, w.tag("tunnel:name").or(w.tag("bridge:name")).and_then(|n| x.number(n)));
    t.say(key::TURNS, w.tag("turn:lanes").or(w.tag("turn:lanes:forward")).and_then(|n| x.number(n)));
    t.say(key::TURNS_BACK, w.tag("turn:lanes:backward").and_then(|n| x.number(n)));
    t.say(key::LANES, figure(w, "lanes", 1.0..=8.0, 1.0));
    t.say(key::WIDTH, figure(w, "width", 0.3..=40.0, 100.0));
    t.say(key::ONEWAY, oneway(w));
    t.say(key::ROUNDABOUT, w.is("junction", &["roundabout", "circular"]).then_some(1));
    t.say(key::OVER, over_of(w));
    t.say(key::LAYER, figure(w, "layer", -5.0..=5.0, 1.0));
    t.say(key::SURFACE, surface(w));
    let smooth = [("excellent", 1), ("good", 2), ("intermediate", 3), ("bad", 4), ("very_bad", 5), ("horrible", 6), ("very_horrible", 7), ("impassable", 8)];
    t.say(key::SMOOTHNESS, word(w, "smoothness", &smooth));
    t.say(key::CALMING, calming(w));
    t.say(key::PAINTED, whether(w, "lane_markings"));
    t.say(key::NO_OVERTAKING, no_overtaking(w));
    t.say(key::WALK, sides(w, "sidewalk", &["yes"]));
    t.say(key::CYCLE, sides(w, "cycleway", &["lane", "track", "shared_lane", "opposite_lane"]));
    t.say(key::SHOULDER, sides(w, "shoulder", &["yes"]));
    t.say(key::INCLINE, incline(w));
    t.say(key::SPEED, figure(w, "maxspeed", 5.0..=130.0, 1.0));
    t.say(key::CLEARANCE, figure(w, "maxheight", 1.0..=10.0, 100.0));
    t.say(key::CLOSED, closed(w));
    t.say(key::GRADE, word(w, "tracktype", &[("grade1", 1), ("grade2", 2), ("grade3", 3), ("grade4", 4), ("grade5", 5)]));
    t.say(key::LIT, whether(w, "lit"));
    t
}

/// A colour as red, green and blue in one number.
fn colour(w: &Feature, k: &str) -> Option<i32> {
    let v = w.tag(k)?;
    if let Some(hex) = v.strip_prefix('#') {
        let wide: String = if hex.len() == 3 { hex.chars().flat_map(|c| [c, c]).collect() } else { hex.into() };
        return i32::from_str_radix(&wide, 16).ok().filter(|v| wide.len() == 6 && *v >= 0);
    }
    // (the web's colours of these names)
    let names = [
        ("white", 0xffffff), ("grey", 0x808080), ("gray", 0x808080), ("lightgrey", 0xd3d3d3), ("lightgray", 0xd3d3d3), ("silver", 0xc0c0c0), ("black", 0x000000), ("red", 0xff0000), ("brown", 0xa52a2a),
        ("beige", 0xf5f5dc), ("yellow", 0xffff00), ("lightyellow", 0xffffe0), ("orange", 0xffa500), ("green", 0x008000), ("blue", 0x0000ff),
    ];
    word(w, k, &names)
}

fn made(w: &Feature, k: &str) -> Option<i32> {
    use m7_osm_format::made::*;
    let of = [
        ("stone", STONE), ("cyclopian_retaining_wall", STONE), ("castle_wall", STONE), ("dry_stone", DRY_STONE), ("brick", BRICK), ("cement_block", CONCRETE), ("concrete", CONCRETE), ("plaster", PLASTER), ("wood", WOOD),
        ("metal", METAL), ("steel", METAL), ("glass", GLASS), ("tiles", TILES), ("roof_tiles", TILES), ("slate", TILES),
    ];
    word(w, k, &of)
}

pub fn house(w: &Feature) -> Tags {
    let mut t = Tags::default();
    t.say(key::HEIGHT, figure(w, "height", 1.0..=200.0, 100.0));
    t.say(key::STOREYS, figure(w, "building:levels", 1.0..=60.0, 1.0));
    t.say(key::ROOF_STOREYS, figure(w, "roof:levels", 0.0..=9.0, 1.0));
    use m7_osm_format::roof::*;
    let roofs = [
        ("flat", FLAT), ("gabled", GABLE), ("skillion", GABLE), ("saltbox", GABLE), ("gambrel", GABLE), ("round", GABLE), ("hipped", HIP), ("pyramidal", HIP), ("half-hipped", HIP), ("side_hipped", HIP), ("mansard", HIP),
        ("dome", HIP),
    ];
    t.say(key::ROOF, word(w, "roof:shape", &roofs));
    t.say(key::RIDGE, word(w, "roof:orientation", &[("along", 1), ("across", 2)]));
    t.say(key::WALL_COLOUR, colour(w, "building:colour"));
    t.say(key::ROOF_COLOUR, colour(w, "roof:colour"));
    t.say(key::MADE, made(w, "building:material"));
    t.say(key::ROOF_MADE, made(w, "roof:material"));
    t.say(key::IN_ROWS, w.is(crate::edits::IN_ROWS, &["yes"]).then_some(1));
    t
}

pub fn barrier(w: &Feature) -> Tags {
    use m7_osm_format::fence::*;
    let mut t = Tags::default();
    t.say(key::HEIGHT, figure(w, "height", 0.2..=15.0, 100.0));
    t.say(key::MADE, made(w, "material").or(made(w, "wall")));
    t.say(key::FENCE, word(w, "fence_type", &[("railing", RAILING), ("bars", RAILING), ("metal", RAILING), ("chain_link", NETTING), ("wire", NETTING), ("wood", POLES), ("pole", POLES), ("split_rail", POLES)]));
    t.say(key::CLOSED, closed(w));
    t
}

/// What a piece of land grows. (Of two the first: the map names the more common one first.)
pub fn growing(w: &Feature) -> Tags {
    use m7_osm_format::grows::*;
    let mut t = Tags::default();
    let of = [
        ("grape", VINES), ("wine", VINES), ("olive", OLIVES), ("olive_trees", OLIVES), ("chestnut", CHESTNUTS), ("chestnut_trees", CHESTNUTS), ("lemon", LEMONS), ("lemon_trees", LEMONS), ("orange", LEMONS), ("orange_trees", LEMONS),
        ("plum", FRUIT), ("plum_trees", FRUIT), ("apple", FRUIT), ("apple_trees", FRUIT), ("pear_trees", FRUIT), ("kiwi_plants", FRUIT),
    ];
    let first = |k: &str| w.tag(k).and_then(|v| v.split(';').next()).and_then(|v| of.iter().find(|o| o.0 == v.trim())).map(|o| o.1);
    t.say(key::GROWS, first("trees").or(first("crop")).or(first("produce")));
    t.say(key::LEAF, word(w, "leaf_type", &[("broadleaved", leaf::BROAD), ("needleleaved", leaf::NEEDLE), ("mixed", leaf::MIXED)]));
    t
}

pub fn square(w: &Feature) -> Tags {
    let mut t = Tags::default();
    t.say(key::SURFACE, surface(w));
    t.say(key::CLOSED, closed(w));
    t
}

/// Of a railway, a stream, a pier.
pub fn line(w: &Feature) -> Tags {
    let mut t = Tags::default();
    t.say(key::OVER, over_of(w));
    t.say(key::LAYER, figure(w, "layer", -5.0..=5.0, 1.0));
    t.say(key::DRY, whether(w, "intermittent"));
    t.say(key::WIRED, word(w, "electrified", &[("contact_line", 1), ("no", 0)]));
    t.say(key::HEIGHT, figure(w, "height", 0.2..=200.0, 100.0));
    t
}

/// Of what stands at a point. `along`: the heading of the road it is mapped on [degrees], where
/// it is on one.
pub fn thing(n: &Feature, along: Option<f64>, x: &mut Texts) -> Tags {
    let mut t = Tags::default();
    if n.is("traffic_sign", &["city_limit"]) {
        t = name(n, x);
    }
    let turn = |d: f64| (d.round() as i32).rem_euclid(360);
    let wind = ["N", "NNE", "NE", "ENE", "E", "ESE", "SE", "SSE", "S", "SSW", "SW", "WSW", "W", "WNW", "NW", "NNW"];
    for k in ["direction", "traffic_signals:direction"] {
        match (n.tag(k), along) {
            (Some("forward"), Some(d)) => t.set(key::TRAFFIC, turn(d)),
            (Some("backward"), Some(d)) => t.set(key::TRAFFIC, turn(d + 180.0)),
            (Some(v), _) if k == "direction" => match wind.iter().position(|w| *w == v) {
                Some(w) => t.set(key::FACES, turn(w as f64 * 22.5)),
                None => t.say(key::FACES, v.parse().ok().map(turn)),
            },
            _ => {}
        }
    }
    let word_of = |k: &str, v: &[&str]| n.tag(k).is_some_and(|t| t.split(';').any(|t| v.contains(&t)));
    if n.is("highway", &["crossing"]) {
        let no = word_of("crossing", &["unmarked", "no", "informal"]) || n.is("crossing:markings", &["no"]);
        let yes = word_of("crossing", &["marked", "zebra", "uncontrolled"]) || n.has("crossing:markings");
        t.say(key::PAINTED, if no { Some(0) } else { yes.then_some(1) });
        t.say(key::REFUGE, whether(n, "crossing:island").filter(|v| *v == 1));
    }
    t.say(key::SHELTER, whether(n, "shelter"));
    t.say(key::BENCH, whether(n, "bench"));
    if n.is("highway", &["milestone"]) {
        t.say(key::KM, n.number("distance").or(n.number("pk")).map(|v| v.round() as i32));
    }
    let mount = [("straight_mast", mount::MAST), ("pole", mount::MAST), ("bent_mast", mount::BENT_MAST), ("wall", mount::WALL), ("wall_mounted", mount::WALL), ("suspended", mount::WIRE)];
    t.say(key::MOUNT, word(n, "lamp_mount", &mount).or(word(n, "support", &mount)));
    let lamps = [("LED", lamp::LED), ("led", lamp::LED), ("sodium", lamp::SODIUM), ("high_pressure_sodium", lamp::SODIUM), ("low_pressure_sodium", lamp::SODIUM), ("fluorescent", lamp::WHITE), ("mercury", lamp::WHITE)];
    t.say(key::LAMP, word(n, "light:method", &lamps).or(word(n, "lamp_type", &lamps)));
    t.say(key::SPEED, figure(n, "maxspeed", 5.0..=130.0, 1.0));
    t.say(key::CALMING, calming(n));
    t.say(key::CLOSED, closed(n));
    t.say(key::HEIGHT, figure(n, "height", 0.2..=200.0, 100.0));
    t.say(key::LEAF, growing(n).get(key::LEAF));
    t
}

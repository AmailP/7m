//! A race on the roads as its file gives it (`assets/challenges/<id>.json`, or the player's own in
//! the `challenges` folder): a start box, a line that starts the clock, the lines to cross in order,
//! the last of them the finish, and the cones. Each line is a point and the way it is crossed.
//!
//! The file holds no line of a road. It names the streets driven by their numbers in the map
//! (`ways`), and the game finds the route from line to line along them in the map's bricks
//! (`race_route`). So nothing of the map is in the file but those numbers.
//!
//! Every point is a latitude and a longitude [deg], every heading a compass bearing [deg]. The file
//! is checked whole when it is read; what does not read is refused with the file's name, the line
//! and the field, and so is what this game does not know: a cost, a score, a block of another kind.
//!
//! The race's version, under which its times are kept, is made of what is driven and how it is
//! counted: the box, the lines, the cones, the costs. Its words, its streets' numbers (the map
//! renumbers a street it splits), its towns, its flag and its board are not in it.

use crate::data_file::{self, join, key, FileError, Seg};
use serde_json::{json, Value};

/// A gate's width where the file does not say [m]: about 14 m to each side of the point (a choice:
/// both carriageways of a divided main road and its verges).
pub const GATE_WIDTH: f64 = 28.0;
/// The widest line [m], and its posts half of it to each side (a choice: a road of any width with its verges).
const WIDEST: f64 = 60.0;

/// The `type` of a race's file.
const TYPE: &str = "race";

/// A latitude and longitude [deg].
pub type LatLon = [f64; 2];

/// A point and a compass bearing [deg].
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Spot {
    pub at: LatLon,
    pub deg: f64,
}

/// A line to cross: its middle, the way it is crossed, how long it is [m], whether it counts
/// crossed the other way too, and how far its gate's posts stand to its left and right [m] (none
/// given: beside the road, where it is drawn).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Cross {
    pub spot: Spot,
    pub width: f64,
    pub either_way: bool,
    pub posts: Option<[f64; 2]>,
}

/// A step of the race: a named line.
#[derive(Clone, Debug, PartialEq)]
pub struct Step {
    pub name: String,
    pub cross: Cross,
}

/// Another way in: the streets that also lead from the last split to the finish.
#[derive(Clone, Debug, PartialEq)]
pub struct WayIn {
    pub name: String,
    pub ways: Vec<u64>,
}

/// A town the race passes through, where any of its streets will do within `reach` [m] of the
/// route; `from` and `to` along it (none: the start, the finish).
#[derive(Clone, Debug, PartialEq)]
pub struct Town {
    pub name: String,
    pub from: Option<LatLon>,
    pub to: Option<LatLon>,
    pub reach: f64,
}

/// A race as its file gives it.
#[derive(Clone, Debug, PartialEq)]
pub struct Race {
    /// The key of its results; never renamed.
    pub id: String,
    pub name: String,
    pub description: String,
    /// Where it lies, in the few words the drawer's list shows.
    pub ground: String,
    /// Its length as the list says it [m].
    pub length: Option<f64>,
    /// The start's name, and its box: 6 m by 6 m (`road_course::BOX_SIDE`), facing the clock's line.
    pub start: String,
    pub box_at: Spot,
    pub clock: Cross,
    pub flag: Option<Spot>,
    pub board: Option<LatLon>,
    /// The splits and, last, the finish.
    pub steps: Vec<Step>,
    pub ways: Vec<u64>,
    pub ways_in: Vec<WayIn>,
    pub towns: Vec<Town>,
    pub cones: Vec<LatLon>,
    /// The name its times are kept under in the records' file, where that is not its id.
    pub saved_as: Option<String>,
    /// Earlier versions that are this race, each with the fingerprint of the file it was found the same for.
    pub same_as: Vec<(String, String)>,
    /// Its version, or the earlier one the file says is the same race.
    pub version: String,
}

impl Race {
    /// The name its times are kept under.
    pub fn runs_key(&self) -> &str {
        self.saved_as.as_deref().unwrap_or(&self.id)
    }

    /// Its lines, in the order they are crossed: the clock's, the steps'.
    pub fn lines(&self) -> impl Iterator<Item = &Cross> {
        std::iter::once(&self.clock).chain(self.steps.iter().map(|s| &s.cross))
    }

    /// The field of line `k` of `lines`, for an error at it.
    pub fn field_of(k: usize) -> String {
        match k {
            0 => "start.clock".into(),
            k => format!("steps[{}].cross", k - 1),
        }
    }

    /// Where the flag stands: the file's, else ahead of the box to its right, clear of a car in it,
    /// its cloth to the left of the way out.
    pub fn flag_spot(&self) -> Spot {
        const AHEAD: f64 = 3.6;
        const RIGHT: f64 = 5.0;
        self.flag.unwrap_or_else(|| {
            let (s, c) = self.box_at.deg.to_radians().sin_cos();
            let [north, east] = [AHEAD * c - RIGHT * s, AHEAD * s + RIGHT * c];
            let [lat, lon] = self.box_at.at;
            // (metres of a degree on a round earth: a centimetre over 6 m)
            let deg = 180.0 / (std::f64::consts::PI * 6_371_000.0);
            let at = [lat + north * deg, lon + east * deg / lat.to_radians().cos()];
            Spot { at, deg: (self.box_at.deg - 90.0).rem_euclid(360.0) }
        })
    }
}

/// Whether `id` names one of the other files of the `challenges` folder: the lot's challenges, the list.
pub fn taken(id: &str) -> bool {
    id == "list" || crate::challenges::Place::LOT.iter().any(|p| p.key() == id)
}

/// Whether a challenge's file is a race's of this form (else `challenge_file` reads it).
pub fn is_race(root: &Value) -> bool {
    root["type"].as_str() == Some(TYPE)
}

/// Reads a race's file.
pub fn read(file: &str, text: &str) -> Result<Race, FileError> {
    let race = read_draft(file, text)?;
    if race.id == crate::race_draft::ID {
        let at = data_file::Reader { file, text };
        return Err(at.at("id", format!("\"{}\" is a race's while it is made", race.id)));
    }
    Ok(race)
}

/// Reads a race as `read`, one that is being made too (`race_draft`).
pub fn read_draft(file: &str, text: &str) -> Result<Race, FileError> {
    let root = data_file::parse(file, text)?;
    let r = Reader(data_file::Reader { file, text });
    r.every_name_once(&root, &[])?;
    r.race(&root)
}

/// The race `r` as its file: what `read` makes the same race of. It has what `Race` has and no more, so
/// of the map the numbers of its streets alone, and no line of a road.
pub fn written(r: &Race) -> Value {
    let spot = |s: &Spot| json!({"at": s.at, "heading_deg": s.deg});
    let cross = |c: &Cross| {
        let mut v = spot(&c.spot);
        if c.width != GATE_WIDTH {
            v["width_m"] = json!(c.width);
        }
        if c.either_way {
            v["either_way"] = json!(true);
        }
        if let Some(p) = c.posts {
            v["posts_m"] = json!(p);
        }
        v
    };
    let mut v = json!({
        "id": r.id, "type": TYPE, "frame": "earth", "name": r.name, "ground": r.ground,
        "start": {"name": r.start, "box": spot(&r.box_at), "clock": cross(&r.clock)},
        "steps": r.steps.iter().map(|s| json!({"name": s.name, "cross": cross(&s.cross)})).collect::<Vec<_>>(),
        "costs": {"cone_s": 0, "missed_s": 0, "never_came": "no result", "reset_s": crate::courses::ROAD_RESET_S},
        "score": "time", "ways": r.ways, "cones": r.cones,
    });
    let side = crate::road_course::BOX_SIDE;
    v["start"]["box"]["size_m"] = json!([side, side]);
    if let Some(f) = &r.flag {
        v["start"]["flag"] = spot(f);
    }
    if let Some(b) = r.board {
        v["start"]["board"] = json!({"at": b});
    }
    if !r.description.is_empty() {
        v["description"] = json!(r.description);
    }
    if let Some(l) = r.length {
        v["length_m"] = json!(l);
    }
    if !r.ways_in.is_empty() {
        v["ways_in"] = r.ways_in.iter().map(|w| json!({"name": w.name, "ways": w.ways})).collect();
    }
    if !r.towns.is_empty() {
        let end = |p: &Option<LatLon>, none: &str| p.map_or(json!(none), |p| json!(p));
        let town = |t: &Town| json!({"name": t.name, "from": end(&t.from, "start"), "to": end(&t.to, "finish"), "reach_m": t.reach});
        v["towns"] = r.towns.iter().map(town).collect();
    }
    if let Some(k) = &r.saved_as {
        v["saved_as"] = json!(k);
    }
    if !r.same_as.is_empty() {
        v["same_as"] = r.same_as.iter().map(|(v, of)| json!({"version": v, "for": of})).collect();
    }
    v
}

struct Reader<'a>(data_file::Reader<'a>);

impl<'a> std::ops::Deref for Reader<'a> {
    type Target = data_file::Reader<'a>;
    fn deref(&self) -> &Self::Target {
        &self.0
    }
}

impl Reader<'_> {
    /// Refuses a field of `v` that is none of `known`: this game would drive another race.
    fn only(&self, v: &Value, path: &[Seg], known: &[&str]) -> Result<(), FileError> {
        let fields = self.entries(v, path)?;
        match fields.iter().find(|(k, _)| !known.contains(k)) {
            Some((k, _)) => Err(self.err(&join(path, key(k)), format!("this game knows no \"{k}\" here ({})", known.join(", ")))),
            None => Ok(()),
        }
    }

    fn text_or(&self, v: &Value, path: &[Seg], k: &str) -> Result<String, FileError> {
        match self.opt(v, k) {
            Some(_) => self.str(v, path, k).map(str::to_string),
            None => Ok(String::new()),
        }
    }

    fn point(&self, v: &Value, path: &[Seg]) -> Result<LatLon, FileError> {
        let a = self.arr(v, path)?;
        let [lat, lon] = &a[..] else {
            return Err(self.err(path, format!("should be a latitude and a longitude, has {} numbers", a.len())));
        };
        let p = [self.num(lat, &join(path, Seg::Idx(0)))?, self.num(lon, &join(path, Seg::Idx(1)))?];
        // (no heading at a pole)
        if p[0].abs() > 89.0 || p[1].abs() > 180.0 {
            return Err(self.err(path, format!("{p:?} is not a latitude and longitude")));
        }
        Ok(p)
    }

    /// `at` and `heading_deg` of the object `v`.
    fn spot(&self, v: &Value, path: &[Seg]) -> Result<Spot, FileError> {
        Ok(Spot {
            at: self.point(self.get(v, path, "at")?, &join(path, key("at")))?,
            deg: self.num(self.get(v, path, "heading_deg")?, &join(path, key("heading_deg")))?,
        })
    }

    /// A width across a road, `most` at the most [m].
    fn across(&self, v: &Value, path: &[Seg], most: f64) -> Result<f64, FileError> {
        match self.positive(v, path)? {
            x if x > most => Err(self.err(path, format!("{x} m: at most {most} m"))),
            x => Ok(x),
        }
    }

    fn cross(&self, v: &Value, path: &[Seg]) -> Result<Cross, FileError> {
        self.only(v, path, &["at", "heading_deg", "width_m", "either_way", "posts_m"])?;
        let width = match self.opt(v, "width_m") {
            Some(w) => self.across(w, &join(path, key("width_m")), WIDEST)?,
            None => GATE_WIDTH,
        };
        let posts = match self.opt(v, "posts_m") {
            None => None,
            Some(p) => {
                let at = join(path, key("posts_m"));
                let a = self.arr(p, &at)?;
                let [l, r] = &a[..] else {
                    return Err(self.err(&at, "should be 2 numbers, to the left and to the right".into()));
                };
                let half = 0.5 * WIDEST;
                Some([self.across(l, &join(&at, Seg::Idx(0)), half)?, self.across(r, &join(&at, Seg::Idx(1)), half)?])
            }
        };
        Ok(Cross { spot: self.spot(v, path)?, width, either_way: self.bool_or(v, path, "either_way", false)?, posts })
    }

    /// The numbers of streets in the map at `path`, at least one.
    fn ways(&self, v: &Value, path: &[Seg]) -> Result<Vec<u64>, FileError> {
        let a = self.arr(v, path)?;
        if a.is_empty() {
            return Err(self.err(path, "names no street".into()));
        }
        let one = |(i, x): (usize, &Value)| x.as_u64().ok_or_else(|| self.err(&join(path, Seg::Idx(i)), "should be a street's number in the map".into()));
        a.iter().enumerate().map(one).collect()
    }

    /// The costs and the score: those a race has in this game, or none said.
    fn counted(&self, root: &Value) -> Result<(), FileError> {
        let score = self.opt(root, "score");
        if score.is_some_and(|s| s.as_str() != Some("time")) {
            return Err(self.err(&[key("score")], "a race's score is its \"time\" in this game".into()));
        }
        let Some(costs) = self.opt(root, "costs") else { return Ok(()) };
        let p = [key("costs")];
        self.only(costs, &p, &["cone_s", "missed_s", "never_came", "reset_s"])?;
        for (k, is) in [("cone_s", 0.0), ("missed_s", 0.0), ("reset_s", crate::courses::ROAD_RESET_S)] {
            let Some(x) = self.opt(costs, k) else { continue };
            let at = join(&p, key(k));
            if self.num(x, &at)? != is {
                return Err(self.err(&at, format!("is {is} s in a race in this game")));
            }
        }
        match self.opt(costs, "never_came") {
            Some(x) if x.as_str() != Some("no result") => Err(self.err(&join(&p, key("never_came")), "is \"no result\" in a race in this game".into())),
            _ => Ok(()),
        }
    }

    fn town(&self, v: &Value, p: &[Seg]) -> Result<Town, FileError> {
        self.only(v, p, &["name", "from", "to", "reach_m"])?;
        let end = |k: &str| match self.get(v, p, k)? {
            Value::String(s) if s == "start" || s == "finish" => Ok(None),
            x => self.point(x, &join(p, key(k))).map(Some),
        };
        Ok(Town {
            name: self.str(v, p, "name")?.to_string(),
            from: end("from")?,
            to: end("to")?,
            reach: self.positive(self.get(v, p, "reach_m")?, &join(p, key("reach_m")))?,
        })
    }

    fn race(&self, root: &Value) -> Result<Race, FileError> {
        let top: &[Seg] = &[];
        self.only(
            root,
            top,
            &[
                "id", "type", "name", "description", "ground", "length_m", "frame", "start", "steps", "costs", "score", "ways", "ways_in",
                "towns", "cones", "saved_as", "same_as",
            ],
        )?;
        if self.str(root, top, "type")? != TYPE {
            return Err(self.err(&[key("type")], format!("should be \"{TYPE}\"")));
        }
        if self.str(root, top, "frame")? != "earth" {
            return Err(self.err(&[key("frame")], "a race lies on the \"earth\"".into()));
        }
        self.counted(root)?;
        let id = self.str(root, top, "id")?.to_string();
        // (it is a file's name, a word of the command line and a key of the saved times)
        if id.is_empty() || !id.chars().all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-') {
            return Err(self.err(&[key("id")], "should be of small letters, digits and \"-\"".into()));
        }
        if taken(&id) {
            return Err(self.err(&[key("id")], format!("\"{id}\" is the name of a file of the game's that is no race")));
        }

        let sp = [key("start")];
        let start = self.get(root, top, "start")?;
        self.only(start, &sp, &["name", "box", "clock", "flag", "board"])?;
        let bp = join(&sp, key("box"));
        let bx = self.get(start, &sp, "box")?;
        self.only(bx, &bp, &["at", "heading_deg", "size_m"])?;
        let side = crate::road_course::BOX_SIDE;
        if self.opt(bx, "size_m").is_some_and(|s| *s != serde_json::json!([side, side]) && *s != serde_json::json!([side as i64, side as i64])) {
            return Err(self.err(&join(&bp, key("size_m")), format!("a start box is {side} m by {side} m")));
        }
        let clock = self.cross(self.get(start, &sp, "clock")?, &join(&sp, key("clock")))?;
        if clock.either_way {
            return Err(self.err(&join(&join(&sp, key("clock")), key("either_way")), "the clock starts one way".into()));
        }

        let steps = self.list(root, "steps", |v, p| {
            // (the other blocks of the design are for challenges of other kinds)
            self.only(v, p, &["name", "cross"])?;
            Ok(Step { name: self.str(v, p, "name")?.to_string(), cross: self.cross(self.get(v, p, "cross")?, &join(p, key("cross")))? })
        })?;
        if steps.is_empty() {
            return Err(self.err(top, "field \"steps\" is missing or empty: its last is the finish".into()));
        }
        // (a split's time is kept by its name)
        let name = |k: usize| steps[k].name.as_str();
        if let Some(k) = (1..steps.len()).find(|&k| (0..k).any(|j| name(j) == name(k))) {
            return Err(self.err(&[key("steps"), Seg::Idx(k), key("name")], format!("a line before it is \"{}\" too", name(k))));
        }
        let mut race = Race {
            name: self.str(root, top, "name")?.to_string(),
            description: self.text_or(root, top, "description")?,
            ground: match self.text_or(root, top, "ground")? {
                g if g == "lot" => return Err(self.err(&[key("ground")], "a race on the earth is not on the \"lot\"".into())),
                g if g.is_empty() => "on the road".into(),
                g => g,
            },
            length: match self.opt(root, "length_m") {
                Some(x) => Some(self.positive(x, &[key("length_m")])?),
                None => None,
            },
            start: match self.text_or(start, &sp, "name")? {
                n if n.is_empty() => "START".into(),
                n => n,
            },
            box_at: self.spot(bx, &bp)?,
            clock,
            flag: match self.opt(start, "flag") {
                Some(f) => Some(self.spot(f, &join(&sp, key("flag")))?),
                None => None,
            },
            board: match self.opt(start, "board") {
                Some(b) => {
                    let p = join(&sp, key("board"));
                    Some(self.point(self.get(b, &p, "at")?, &join(&p, key("at")))?)
                }
                None => None,
            },
            steps,
            ways: self.ways(self.get(root, top, "ways")?, &[key("ways")])?,
            ways_in: self.list(root, "ways_in", |v, p| {
                self.only(v, p, &["name", "ways"])?;
                Ok(WayIn { name: self.str(v, p, "name")?.to_string(), ways: self.ways(self.get(v, p, "ways")?, &join(p, key("ways")))? })
            })?,
            towns: self.list(root, "towns", |v, p| self.town(v, p))?,
            cones: self.list(root, "cones", |v, p| self.point(v, p))?,
            saved_as: match self.opt(root, "saved_as") {
                Some(_) => Some(self.str(root, top, "saved_as")?.to_string()),
                None => None,
            },
            same_as: Vec::new(),
            version: String::new(),
            id,
        };
        // (An earlier version counts while the file is as it was when it was found the same: `for`.)
        let same = self.list(root, "same_as", |v, p| Ok((self.str(v, p, "version")?.to_string(), self.str(v, p, "for")?.to_string())))?;
        race.same_as = same;
        race.version = race.version_now();
        Ok(race)
    }
}

impl Race {
    /// The version its times are kept under as it is now.
    pub fn version_now(&self) -> String {
        let own = self.fingerprint();
        self.same_as.iter().find(|s| s.1 == own).map_or(own.clone(), |s| s.0.clone())
    }

    /// What is driven and how it is counted, in figures: the same race gives the same however its
    /// file writes them.
    pub fn fingerprint(&self) -> String {
        let mut h = crate::road_course::Fnv::default();
        let mut say = |v: &[f64]| v.iter().for_each(|x| h.str(&format!("{x}")));
        let spot = |s: &Spot| [s.at[0], s.at[1], s.deg];
        say(&spot(&self.box_at));
        for c in self.lines() {
            say(&spot(&c.spot));
            say(&[c.width, f64::from(u8::from(c.either_way))]);
        }
        self.cones.iter().for_each(|c| say(c));
        say(&[crate::courses::ROAD_RESET_S]);
        h.hex()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A race written is read as the same race, whatever of a race its file has.
    #[test]
    fn a_race_written_is_the_race() {
        let mut all: Vec<String> = crate::challenge_file::BUILT_IN.iter().map(|b| b.1.to_string()).collect();
        all.push(crate::made_run::text().into());
        all.push(RACE.into());
        let races = all.iter().filter(|t| is_race(&serde_json::from_str(t).unwrap()));
        let mut n = 0;
        for text in races {
            let race = read("a.json", text).unwrap();
            let again = read("b.json", &crate::challenge_file::pretty(&written(&race))).unwrap();
            assert_eq!(again, race);
            n += 1;
        }
        assert!(n >= 4, "{n}");
    }

    const RACE: &str = r#"{
  "id": "a-to-b", "type": "race", "frame": "earth", "name": "A - B",
  "start": {
    "box": {"at": [38.0, 14.0], "heading_deg": 90.0, "size_m": [6, 6]},
    "clock": {"at": [38.0, 14.0001], "heading_deg": 90.0}
  },
  "steps": [
    {"name": "Half", "cross": {"at": [38.0, 14.005], "heading_deg": 90.0}},
    {"name": "B", "cross": {"at": [38.0, 14.01], "heading_deg": 90.0, "either_way": true, "width_m": 9}}
  ],
  "costs": {"cone_s": 0, "missed_s": 0, "never_came": "no result", "reset_s": 10},
  "score": "time",
  "ways": [1, 2],
  "cones": [[38.0, 14.002]]
}"#;

    #[test]
    fn a_race_reads_with_what_it_leaves_out() {
        let r = read("race.json", RACE).unwrap();
        assert_eq!((r.id.as_str(), r.runs_key(), r.start.as_str()), ("a-to-b", "a-to-b", "START"));
        assert_eq!((r.steps.len(), r.lines().count()), (2, 3));
        assert_eq!((r.clock.width, r.steps[1].cross.width), (GATE_WIDTH, 9.0));
        assert!(r.steps[1].cross.either_way && !r.steps[0].cross.either_way);
        // (the flag: 3.6 m ahead, here east, and 5 m to the right, south)
        let f = r.flag_spot();
        let m = [(f.at[0] - 38.0) * 111_195.0, (f.at[1] - 14.0) * 111_195.0 * 38f64.to_radians().cos()];
        assert!((m[0] + 5.0).abs() < 0.01 && (m[1] - 3.6).abs() < 0.01 && f.deg == 0.0, "{m:?} {f:?}");
    }

    /// What is driven is the version; what is said of it, and how a figure is written, is not.
    #[test]
    fn the_version_is_what_is_driven() {
        let v = |text: &str| read("race.json", text).unwrap().version;
        let own = v(RACE);
        for (from, to) in [("A - B", "B - C"), ("\"Half\"", "\"Middle\""), ("[1, 2]", "[1, 2, 3]"), ("\"width_m\": 9", "\"width_m\": 9.0"), ("\"score\": \"time\",", "")] {
            assert!(RACE.contains(from), "{from}");
            assert_eq!(v(&RACE.replacen(from, to, 1)), own, "{from} to {to}");
        }
        for (from, to) in [("14.005", "14.0051"), ("14.002", "14.0021"), (", \"either_way\": true", ""), ("\"width_m\": 9", "\"width_m\": 8")] {
            assert_ne!(v(&RACE.replacen(from, to, 1)), own, "{from} to {to}");
        }
        let same = |f: &str| RACE.replacen("\"ways\"", &format!("\"same_as\": [{{\"version\": \"0badc0de\", \"for\": \"{f}\"}}], \"ways\""), 1);
        assert_eq!(v(&same(&own)), "0badc0de");
        assert_eq!(v(&same("11111111")), own, "said of another file");
    }

    /// What does not read, or is not known here, is refused at its line and field.
    #[test]
    fn a_broken_race_names_line_and_field() {
        for (from, to, field) in [
            ("[38.0, 14.005]", "[38.0]", "steps[0].cross.at"),
            ("[38.0, 14.005]", "[138.0, 14.005]", "steps[0].cross.at"),
            ("{\"name\": \"Half\", \"cross\"", "{\"name\": \"Half\", \"drift\"", "steps[0].drift"),
            ("\"reset_s\": 10", "\"reset_s\": 5", "costs.reset_s"),
            ("\"score\": \"time\"", "\"score\": \"points\"", "score"),
            ("\"score\"", "\"laps\": 3, \"score\"", "laps"),
            ("[1, 2]", "[]", "ways"),
            ("[1, 2]", "[1, \"two\"]", "ways[1]"),
            ("[6, 6]", "[5, 6]", "start.box.size_m"),
            ("\"id\": \"a-to-b\"", "\"id\": \"../b\"", "id"),
            ("\"earth\"", "\"lot\"", "frame"),
            ("\"id\": \"a-to-b\"", "\"id\": \"yard\"", "id"),
            ("\"id\": \"a-to-b\"", "\"id\": \"list\"", "id"),
            ("\"width_m\": 9", "\"width_m\": 900", "steps[1].cross.width_m"),
            ("\"width_m\": 9", "\"posts_m\": [1e9, 1]", "steps[1].cross.posts_m[0]"),
        ] {
            assert!(RACE.contains(from), "{from}");
            let text = RACE.replacen(from, to, 1);
            let e = read("race.json", &text).expect_err(field);
            assert_eq!(e.field, field, "{e}");
            let at = 1 + text[..text.find(to).unwrap()].matches('\n').count();
            assert_eq!(e.line, at, "{e}");
        }
    }
}

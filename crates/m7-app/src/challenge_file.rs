//! A challenge read from its own file (`assets/challenges/<id>.json`, the design note
//! `docs/superpowers/specs/2026-12-21-challenge-files-design.md`): its type and rules, its
//! start box and start line, the route it follows, its checkpoints, its finish, its towns
//! and its cones, in one shape for every type (lap, race, drift, test-drive).
//!
//! A file on the earth (`"frame": "earth"`) gives every point as latitude and longitude
//! [deg] and is put into a scene's metres by the scene's georeference (`m7_scene::geo::
//! Georef`), so the same file serves any set of bricks; a file on the lot
//! (`"frame": "lot"`) gives the lot's own metres (x, z). Headings are compass bearings on
//! the earth (degrees clockwise from north) and yaws on the lot (degrees, as a car's).
//!
//! The file is checked whole when it is read: a field missing, of the wrong kind or out of
//! range is refused with the file's name, the line and the field (`FileError`), and the
//! challenge is not offered; the game goes on without it. Nothing here searches a scene.
//!
//! The course's version is a fingerprint of the file's course (everything but its words,
//! description and `same_as`), so a pack and the bricks of the same place share one
//! version; `same_as` names earlier versions that drive the same course.

use crate::courses::{Course, Lie, Place, Start, Step};
use crate::data_file::{self, join, key, FileError, Seg};
use crate::test_yard::Check;
use serde_json::Value;

/// What a challenge is (the list's and the file's `type`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    /// Laps of a loop, the last step its line (the Scrub Loop).
    Lap,
    /// One way from a start to a finish (the coast road).
    Race,
    /// Points for sliding inside zones (stage 5 scores it).
    Drift,
    /// Set tasks against the clock (the Test Yard).
    TestDrive,
}

impl Kind {
    /// The `type` field of `v` (a challenge's file or the list's entry at `path`).
    pub fn read(r: &data_file::Reader, v: &Value, path: &[Seg]) -> Result<Kind, FileError> {
        Ok(match r.str(v, path, "type")? {
            "lap" => Kind::Lap,
            "race" => Kind::Race,
            "drift" => Kind::Drift,
            "test-drive" => Kind::TestDrive,
            other => {
                return Err(r.err(
                    &join(path, key("type")),
                    format!("\"{other}\" is not a type (lap, race, drift, test-drive)"),
                ))
            }
        })
    }

    /// Its name in the drawer's list of challenges.
    pub fn word(self) -> &'static str {
        match self {
            Kind::Lap => "laps",
            Kind::Race => "race",
            Kind::Drift => "drift",
            Kind::TestDrive => "test drive",
        }
    }
}

/// Where a file's points are.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Frame {
    Earth,
    Lot,
}

/// A stretch of the route: its streets by their OpenStreetMap ways (what a scene's roads
/// keep, `m7_scene::format::Road::osm`) and its centre line (x, z) [m].
#[derive(Clone, Debug, PartialEq)]
pub struct Leg {
    pub name: String,
    pub osm_ways: Vec<u64>,
    pub line: Vec<[f64; 2]>,
    /// The streets as driven, in order: each by its OpenStreetMap way, and the points of
    /// its centre line where it is entered and left (none: the leg is one street, `osm_ways`).
    pub streets: Vec<Street>,
}

/// A street of a leg as driven: its OpenStreetMap way, the points of its centre line where
/// it is entered and left, and how far it is driven [m] (which tells the leave apart from
/// the entry on a street that comes round to its start).
#[derive(Clone, Debug, PartialEq)]
pub struct Street {
    pub way: u64,
    /// The ways it goes on as, in order (a street the map draws as several; none: it is one way).
    pub goes_on_as: Vec<u64>,
    pub enter: [f64; 2],
    pub leave: [f64; 2],
    pub length: f64,
}

/// A line with its gate: the line a → b and the posts' middles, if it has a gate.
#[derive(Clone, Debug, PartialEq)]
pub struct Gate {
    pub name: String,
    /// Where it comes from (the place it is named after).
    pub from: String,
    pub line: [[f64; 2]; 2],
    pub posts: Option<[[f64; 2]; 2]>,
}

/// A checkpoint: its name, its check (`test_yard::Check`), whether it is drawn, and where
/// its name comes from.
#[derive(Clone, Debug, PartialEq)]
pub struct Checkpoint {
    pub name: String,
    pub check: Check,
    pub visible: bool,
    pub from: String,
    /// The line that moves the run on to it, past any before (`courses::Step::entry`):
    /// a Test Yard challenge's entry on its first check.
    pub entry: Option<[[f64; 2]; 2]>,
    /// Crossing it counts as coming to the station (`courses::Step::near`).
    pub near: Option<[[f64; 2]; 2]>,
    /// A second line for the check where another way passes it by, and its own `near`
    /// (`courses::Step::alt`, `alt_near`: the Scrub Loop's Trial).
    pub alt: Option<[[f64; 2]; 2]>,
    pub alt_near: Option<[[f64; 2]; 2]>,
}

/// A way the R key puts the car back on (`courses::Spot`): its line's key; its points in
/// the way of travel, only for a way the ground does not have (the Test Yard's corners; a
/// way the ground has is the ground's, `courses::PlaceGround`, and points given for it must
/// be its own to a millimetre); a point every `every` metres between them where given; and
/// whether its spots' steps are counted from the first way's point nearest its own first
/// (`tag_from_first`: the Trial beside the lap) or from the start.
#[derive(Clone, Debug, PartialEq)]
pub struct RWay {
    pub key: String,
    pub pts: Vec<[f64; 2]>,
    pub every: Option<f64>,
    pub tag_from_first: bool,
}

/// A town the route passes through: any of its streets will do within `reach` of the
/// route, from `from` to `to` (`None`: the start, the finish).
#[derive(Clone, Debug, PartialEq)]
pub struct Town {
    pub name: String,
    pub from: Option<[f64; 2]>,
    pub to: Option<[f64; 2]>,
    pub reach: f64,
}

/// The words on the readout and the cards (`challenges::PlaceDef`'s).
#[derive(Clone, Debug, PartialEq)]
pub struct Words {
    pub record: String,
    pub missed: [String; 2],
    pub armed: String,
}

/// A challenge as its file gives it, in a scene's metres.
#[derive(Clone, Debug, PartialEq)]
pub struct Challenge {
    pub id: String,
    pub name: String,
    pub kind: Kind,
    pub frame: Frame,
    pub description: String,
    pub words: Words,
    /// Rules: laps or one finish, the clock from the line or from leaving the box, lines
    /// counted one way only, how far off the route a run may stray [m].
    pub laps: bool,
    pub start_by_line: bool,
    pub one_way: bool,
    pub off_route: Option<f64>,
    /// The start box: its middle (x, z), its turn (a car's yaw) and its sides [m].
    pub box_at: [f64; 2],
    pub box_yaw: f64,
    pub box_size: [f64; 2],
    /// The start line and its gate, and the START board's foot and turn (yaw).
    pub start: Gate,
    pub board: Option<([f64; 2], f64)>,
    pub legs: Vec<Leg>,
    pub ways_in: Vec<Leg>,
    pub checkpoints: Vec<Checkpoint>,
    /// The finish (a lap's is its start line) and whether it counts crossed either way.
    pub finish: Option<Gate>,
    pub finish_either_way: bool,
    pub towns: Vec<Town>,
    pub cones: Vec<[f64; 2]>,
    /// The ground's bounds (x0, x1, z0, z1) [m], none on a road.
    pub bounds: Option<[f64; 4]>,
    /// Where the restart key puts the car (x, z, yaw), if not the box's middle facing
    /// along it.
    pub home: Option<([f64; 2], f64)>,
    /// The named start points (`--at`), the challenge's key first.
    pub starts: Vec<(String, [f64; 2], f64)>,
    /// The R key's ways, how their ground is judged (`courses::Lie`), and what R keeps
    /// clear of besides the cones, the gate's posts and the ground's solids (centre and
    /// radius).
    pub r_ways: Vec<RWay>,
    pub lie: Lie,
    pub keep_clear: Vec<([f64; 2], f64)>,
    pub version: String,
    pub same_as: Vec<String>,
}

/// The georeference a file on the earth is read with: latitude, longitude [deg] to (x, z).
pub type ToLocal<'a> = &'a dyn Fn(f64, f64) -> [f64; 2];

/// A compass bearing `deg` at (lat, lon) as a car's yaw in the scene's metres [rad]
/// (`[cos, -sin]` forward in x, z). Forward is found through the georeference itself, a
/// metre or so ahead: the scene's own turn of north is taken with it.
pub fn bearing_yaw(f: ToLocal, lat: f64, lon: f64, deg: f64) -> f64 {
    let b = deg.to_radians();
    let step = 1e-5;
    let p0 = f(lat, lon);
    let p1 = f(
        lat + step * b.cos(),
        lon + step * b.sin() / lat.to_radians().cos(),
    );
    (-(p1[1] - p0[1])).atan2(p1[0] - p0[0])
}

/// The compass bearing of the yaw `yaw` at (x, z) of the scene's metres [deg, from 0 up to 360]:
/// [`bearing_yaw`] the other way, `to_latlon` giving a point's latitude and longitude.
pub fn yaw_bearing(to_latlon: &dyn Fn(f64, f64) -> [f64; 2], x: f64, z: f64, yaw: f64) -> f64 {
    let (a, b) = (to_latlon(x, z), to_latlon(x + yaw.cos(), z - yaw.sin()));
    let deg = ((b[1] - a[1]) * a[0].to_radians().cos()).atan2(b[0] - a[0]).to_degrees().rem_euclid(360.0);
    if deg < 360.0 { deg } else { 0.0 }
}

/// Reads a challenge's file. `to_local` puts a file on the earth into the scene's metres
/// (`None`: no scene with a georeference, which refuses a file on the earth).
pub fn read(file: &str, text: &str, to_local: Option<ToLocal>) -> Result<Challenge, FileError> {
    let root = data_file::parse(file, text)?;
    let r = Reader {
        d: data_file::Reader { file, text },
        frame: Frame::Lot,
        to_local,
    };
    let frame = match r.str(&root, &[], "frame")? {
        "earth" => Frame::Earth,
        "lot" => Frame::Lot,
        other => {
            return Err(r.err(
                &[key("frame")],
                format!("\"{other}\" is neither \"earth\" nor \"lot\""),
            ))
        }
    };
    if frame == Frame::Earth && to_local.is_none() {
        return Err(r.err(
            &[key("frame")],
            "a file on the earth needs a scene on the earth".into(),
        ));
    }
    let r = Reader { frame, ..r };
    r.challenge(&root)
}

/// Where a file's points are read in: its frame and, on the earth, the scene's
/// georeference.
struct Reader<'a> {
    d: data_file::Reader<'a>,
    frame: Frame,
    to_local: Option<ToLocal<'a>>,
}

impl<'a> std::ops::Deref for Reader<'a> {
    type Target = data_file::Reader<'a>;
    fn deref(&self) -> &Self::Target {
        &self.d
    }
}

impl Reader<'_> {
    /// A point: (lat, lon) on the earth, put into the scene's metres; (x, z) on the lot.
    fn point(&self, v: &Value, path: &[Seg]) -> Result<[f64; 2], FileError> {
        let a = self.arr(v, path)?;
        if a.len() != 2 {
            return Err(self.err(
                path,
                format!("should be a point of 2 numbers, has {}", a.len()),
            ));
        }
        let x = self.num(&a[0], &join(path, Seg::Idx(0)))?;
        let y = self.num(&a[1], &join(path, Seg::Idx(1)))?;
        match (self.frame, self.to_local) {
            (Frame::Earth, Some(f)) => {
                if !(-90.0..=90.0).contains(&x) || !(-180.0..=180.0).contains(&y) {
                    return Err(
                        self.err(path, format!("[{x}, {y}] is not a latitude and longitude"))
                    );
                }
                Ok(f(x, y))
            }
            _ => Ok([x, y]),
        }
    }

    fn points(&self, v: &Value, path: &[Seg], least: usize) -> Result<Vec<[f64; 2]>, FileError> {
        let a = self.arr(v, path)?;
        if a.len() < least {
            return Err(self.err(
                path,
                format!("should have at least {least} points, has {}", a.len()),
            ));
        }
        a.iter()
            .enumerate()
            .map(|(i, q)| self.point(q, &join(path, Seg::Idx(i))))
            .collect()
    }

    fn pair(&self, v: &Value, path: &[Seg]) -> Result<[[f64; 2]; 2], FileError> {
        let a = self.arr(v, path)?;
        if a.len() != 2 {
            return Err(self.err(path, format!("should be 2 points, has {}", a.len())));
        }
        Ok([
            self.point(&a[0], &join(path, Seg::Idx(0)))?,
            self.point(&a[1], &join(path, Seg::Idx(1)))?,
        ])
    }

    /// A heading at `at`: a compass bearing on the earth, a yaw on the lot [deg], as a
    /// car's yaw [rad] (`[cos, -sin]` forward in x, z).
    fn heading(&self, v: &Value, path: &[Seg], at: &Value) -> Result<f64, FileError> {
        let deg = self.num(v, path)?;
        match (self.frame, self.to_local) {
            (Frame::Earth, Some(f)) => {
                let a = self.arr(at, &[])?;
                let (lat, lon) = (a[0].as_f64().unwrap_or(0.0), a[1].as_f64().unwrap_or(0.0));
                Ok(bearing_yaw(f, lat, lon, deg))
            }
            _ => Ok(deg.to_radians()),
        }
    }

    /// The way numbers of a list that may be left out.
    fn ways(&self, v: &Value, path: &[Seg], name: &'static str) -> Result<Vec<u64>, FileError> {
        let Some(w) = self.opt(v, name) else { return Ok(Vec::new()) };
        let path = join(path, key(name));
        let one = |(i, x): (usize, &Value)| x.as_u64().ok_or_else(|| self.err(&join(&path, Seg::Idx(i)), "should be a way's number".into()));
        self.arr(w, &path)?.iter().enumerate().map(one).collect()
    }

    /// A turn at `at` in the object `v`: its `yaw_rad` (on the lot: a figure written to the
    /// bit), else the frame's heading key (`heading_deg`, `yaw_deg`).
    fn turn(&self, v: &Value, path: &[Seg], at: &Value) -> Result<f64, FileError> {
        if self.frame == Frame::Lot {
            if let Some(x) = self.opt(v, "yaw_rad") {
                return self.num(x, &join(path, key("yaw_rad")));
            }
        }
        let k = match self.frame {
            Frame::Earth => "heading_deg",
            Frame::Lot => "yaw_deg",
        };
        self.heading(self.get(v, path, k)?, &join(path, key(k)), at)
    }

    /// An optional line `k` of `v`.
    fn opt_pair(
        &self,
        v: &Value,
        path: &[Seg],
        k: &str,
    ) -> Result<Option<[[f64; 2]; 2]>, FileError> {
        match self.opt(v, k) {
            None => Ok(None),
            Some(l) => self.pair(l, &join(path, key(k))).map(Some),
        }
    }

    fn leg(&self, v: &Value, path: &[Seg]) -> Result<Leg, FileError> {
        let osm_ways = self.ways(v, path, "osm_ways")?;
        let streets = match self.opt(v, "streets") {
            None => Vec::new(),
            Some(a) => {
                let sp = join(path, key("streets"));
                self.arr(a, &sp)?
                    .iter()
                    .enumerate()
                    .map(|(i, x)| {
                        let p = join(&sp, Seg::Idx(i));
                        let way = self.get(x, &p, "osm_way")?.as_u64().ok_or_else(|| {
                            self.err(&join(&p, key("osm_way")), "should be a way's number".into())
                        })?;
                        Ok(Street {
                            way,
                            goes_on_as: self.ways(x, &p, "goes_on_as")?,
                            enter: self
                                .point(self.get(x, &p, "enter")?, &join(&p, key("enter")))?,
                            leave: self
                                .point(self.get(x, &p, "leave")?, &join(&p, key("leave")))?,
                            length: self
                                .num(self.get(x, &p, "length_m")?, &join(&p, key("length_m")))?,
                        })
                    })
                    .collect::<Result<_, FileError>>()?
            }
        };
        Ok(Leg {
            name: self.str(v, path, "name")?.to_string(),
            streets,
            osm_ways,
            line: self.points(self.get(v, path, "line")?, &join(path, key("line")), 2)?,
        })
    }

    fn gate(&self, v: &Value, path: &[Seg], name: &str) -> Result<Gate, FileError> {
        let posts = match self.opt(v, "posts") {
            None => None,
            Some(p) => Some(self.pair(p, &join(path, key("posts")))?),
        };
        Ok(Gate {
            name: match self.opt(v, "name") {
                Some(_) => self.str(v, path, "name")?.to_string(),
                None => name.to_string(),
            },
            from: match self.opt(v, "from") {
                Some(_) => self.str(v, path, "from")?.to_string(),
                None => String::new(),
            },
            line: self.pair(self.get(v, path, "line")?, &join(path, key("line")))?,
            posts,
        })
    }

    /// A checkpoint's check: `kind` and its figures (`test_yard::Check`'s).
    fn check(&self, v: &Value, path: &[Seg]) -> Result<Check, FileError> {
        let f = |k: &str| -> Result<&Value, FileError> { self.get(v, path, k) };
        let at = |k: &str| join(path, key(k));
        let kind = match self.opt(v, "kind") {
            None => "gate",
            Some(_) => self.str(v, path, "kind")?,
        };
        Ok(match kind {
            "gate" => {
                let [a, b] = self.pair(f("line")?, &at("line"))?;
                Check::Gate { a, b }
            }
            "round" => Check::Round {
                c: self.point(f("at")?, &at("at"))?,
                r: self.positive(f("r_m")?, &at("r_m"))?,
            },
            "eight" => Check::Eight {
                c: self.pair(f("at")?, &at("at"))?,
                r: self.positive(f("r_m")?, &at("r_m"))?,
            },
            // The box's two sides (`far_side`, `near_side`); a checkpoint's `near` is
            // the line that judges a shortcut.
            "stop_box" => Check::StopBox {
                far: self.pair(f("far_side")?, &at("far_side"))?,
                near: self.pair(f("near_side")?, &at("near_side"))?,
            },
            "stop_line" => {
                let [a, b] = self.pair(f("line")?, &at("line"))?;
                Check::StopLine {
                    a,
                    b,
                    depth: self.positive(f("depth_m")?, &at("depth_m"))?,
                }
            }
            "park" => {
                let half = self.arr(f("half_m")?, &at("half_m"))?;
                let out = self.arr(f("out")?, &at("out"))?;
                let two = |a: &Vec<Value>, p: &[Seg]| -> Result<[f64; 2], FileError> {
                    if a.len() != 2 {
                        return Err(self.err(p, "should be 2 numbers".into()));
                    }
                    Ok([self.num(&a[0], p)?, self.num(&a[1], p)?])
                };
                Check::Park {
                    c: self.point(f("at")?, &at("at"))?,
                    half: two(half, &at("half_m"))?,
                    out: two(out, &at("out"))?,
                }
            }
            other => {
                return Err(self.err(
                    &at("kind"),
                    format!("\"{other}\" is not a checkpoint kind (gate, round, eight, stop_box, stop_line, park)"),
                ))
            }
        })
    }

    fn challenge(&self, root: &Value) -> Result<Challenge, FileError> {
        let top: &[Seg] = &[];
        let kind = Kind::read(&self.d, root, top)?;
        let rules = self.get(root, top, "rules")?;
        let rp = [key("rules")];
        let start_by_line = match self.str(rules, &rp, "start")? {
            "line" => true,
            "box" => false,
            other => {
                return Err(self.err(
                    &join(&rp, key("start")),
                    format!("\"{other}\" is neither \"line\" nor \"box\""),
                ))
            }
        };
        let off_route = match self.opt(rules, "off_route_m") {
            None => None,
            Some(x) => Some(self.positive(x, &join(&rp, key("off_route_m")))?),
        };
        let words = self.get(root, top, "words")?;
        let wp = [key("words")];
        let missed = self.get(words, &wp, "missed")?;
        let mp = join(&wp, key("missed"));
        let missed = self.arr(missed, &mp)?;
        if let Some(k) = missed.iter().position(|x| !x.is_string()) {
            return Err(self.err(&join(&mp, Seg::Idx(k)), "should be text".into()));
        }
        if missed.len() != 2 {
            return Err(self.err(&mp, "should be 2 words, one and more".into()));
        }
        let start = self.get(root, top, "start")?;
        let sp = [key("start")];
        let bx = self.get(start, &sp, "box")?;
        let bp = join(&sp, key("box"));
        let at = self.get(bx, &bp, "at")?;
        let box_at = self.point(at, &join(&bp, key("at")))?;
        let box_yaw = self.turn(bx, &bp, at)?;
        let size = self.arr(self.get(bx, &bp, "size_m")?, &join(&bp, key("size_m")))?;
        let zp = join(&bp, key("size_m"));
        if size.len() != 2 {
            return Err(self.err(&zp, "should be 2 numbers, along and across".into()));
        }
        let box_size = [
            self.positive(&size[0], &join(&zp, Seg::Idx(0)))?,
            self.positive(&size[1], &join(&zp, Seg::Idx(1)))?,
        ];
        let board = match self.opt(start, "board") {
            None => None,
            Some(b) => {
                let p = join(&sp, key("board"));
                let at = self.get(b, &p, "at")?;
                Some((self.point(at, &join(&p, key("at")))?, self.turn(b, &p, at)?))
            }
        };
        let laps = kind == Kind::Lap;
        let finish = match self.opt(root, "finish") {
            None if laps || kind == Kind::TestDrive => None,
            None => {
                return Err(self.err(
                    top,
                    "field \"finish\" is missing (only a lap ends at its start, a test drive at its last check)".into(),
                ))
            }
            Some(f) => Some(self.gate(f, &[key("finish")], "FINISH")?),
        };
        let bounds = match self.opt(root, "bounds") {
            None => None,
            Some(b) => {
                let p = [key("bounds")];
                let a = self.arr(b, &p)?;
                if a.len() != 4 {
                    return Err(self.err(&p, "should be 4 numbers: x0, x1, z0, z1".into()));
                }
                let n: Vec<f64> = a
                    .iter()
                    .enumerate()
                    .map(|(i, x)| self.num(x, &join(&p, Seg::Idx(i))))
                    .collect::<Result<_, _>>()?;
                Some([n[0], n[1], n[2], n[3]])
            }
        };
        let towns = self.list(root, "towns", |v, p| {
            let end = |k: &str| -> Result<Option<[f64; 2]>, FileError> {
                match self.get(v, p, k)? {
                    Value::String(s) if s == "start" || s == "finish" => Ok(None),
                    x => self.point(x, &join(p, key(k))).map(Some),
                }
            };
            Ok(Town {
                name: self.str(v, p, "name")?.to_string(),
                from: end("from")?,
                to: end("to")?,
                reach: self.positive(self.get(v, p, "reach_m")?, &join(p, key("reach_m")))?,
            })
        })?;
        let c = Challenge {
            id: self.str(root, top, "id")?.to_string(),
            name: self.str(root, top, "name")?.to_string(),
            kind,
            frame: self.frame,
            description: match self.opt(root, "description") {
                Some(_) => self.str(root, top, "description")?.to_string(),
                None => String::new(),
            },
            words: Words {
                record: self.str(words, &wp, "record")?.to_string(),
                missed: [missed[0].to_string(), missed[1].to_string()],
                armed: self.str(words, &wp, "armed")?.to_string(),
            },
            laps,
            start_by_line,
            one_way: self.bool_or(rules, &rp, "one_way", false)?,
            off_route,
            box_at,
            box_yaw,
            box_size,
            start: self.gate(start, &sp, "START")?,
            board,
            legs: self.list(root, "legs", |v, p| self.leg(v, p))?,
            ways_in: self.list(root, "ways_in", |v, p| self.leg(v, p))?,
            checkpoints: self.list(root, "checkpoints", |v, p| {
                Ok(Checkpoint {
                    name: self.str(v, p, "name")?.to_string(),
                    check: self.check(v, p)?,
                    visible: self.bool_or(v, p, "visible", true)?,
                    from: match self.opt(v, "from") {
                        Some(_) => self.str(v, p, "from")?.to_string(),
                        None => String::new(),
                    },
                    entry: self.opt_pair(v, p, "entry")?,
                    near: self.opt_pair(v, p, "near")?,
                    alt: self.opt_pair(v, p, "alt")?,
                    alt_near: self.opt_pair(v, p, "alt_near")?,
                })
            })?,
            finish_either_way: match self.opt(root, "finish") {
                Some(f) => self.bool_or(f, &[key("finish")], "either_way", false)?,
                None => false,
            },
            finish,
            towns,
            cones: match self.opt(root, "cones") {
                None => Vec::new(),
                Some(c) => self.points(c, &[key("cones")], 0)?,
            },
            bounds,
            home: match self.opt(root, "home") {
                None => None,
                Some(h) => {
                    let p = [key("home")];
                    let at = self.get(h, &p, "at")?;
                    Some((self.point(at, &join(&p, key("at")))?, self.turn(h, &p, at)?))
                }
            },
            starts: self.list(root, "starts", |v, p| {
                let at = self.get(v, p, "at")?;
                Ok((
                    self.str(v, p, "name")?.to_string(),
                    self.point(at, &join(p, key("at")))?,
                    self.turn(v, p, at)?,
                ))
            })?,
            r_ways: self.list(root, "r_ways", |v, p| {
                Ok(RWay {
                    key: self.str(v, p, "key")?.to_string(),
                    pts: match self.opt(v, "points") {
                        None => Vec::new(),
                        Some(x) => self.points(x, &join(p, key("points")), 2)?,
                    },
                    every: match self.opt(v, "every_m") {
                        None => None,
                        Some(x) => Some(self.positive(x, &join(p, key("every_m")))?),
                    },
                    tag_from_first: self.bool_or(v, p, "tag_from_first", false)?,
                })
            })?,
            lie: match self.opt(root, "lie") {
                None => Lie::Level,
                Some(_) => match self.str(root, top, "lie")? {
                    "level" => Lie::Level,
                    "rolling" => Lie::Rolling,
                    other => {
                        return Err(self.err(
                            &[key("lie")],
                            format!("\"{other}\" is neither \"level\" nor \"rolling\""),
                        ))
                    }
                },
            },
            keep_clear: self.list(root, "keep_clear", |v, p| {
                let at = self.get(v, p, "at")?;
                Ok((
                    self.point(at, &join(p, key("at")))?,
                    self.positive(self.get(v, p, "r_m")?, &join(p, key("r_m")))?,
                ))
            })?,
            version: version_of(root),
            // (An earlier version counts while the file is as it was when it was found the
            // same: its `for`.)
            same_as: {
                let own = version_of(root);
                self.list(root, "same_as", |v, p| {
                    Ok((
                        self.str(v, p, "version")?.to_string(),
                        self.str(v, p, "for")? == own,
                    ))
                })?
                .into_iter()
                .filter(|(_, now)| *now)
                .map(|(v, _)| v)
                .collect()
            },
        };
        if kind == Kind::Race && c.legs.is_empty() {
            return Err(self.err(
                top,
                "a race needs its route: field \"legs\" is missing or empty".into(),
            ));
        }
        Ok(c)
    }
}

/// The course's version: a fingerprint of the file without its name, words, description
/// and `same_as` (`serde_json` writes an object's keys in order, so the same course gives
/// the same text; a number written another way, `6` for `6.0`, is another text, and so
/// another version).
pub fn version_of(root: &Value) -> String {
    let mut v = root.clone();
    if let Some(o) = v.as_object_mut() {
        for k in ["words", "description", "same_as", "name"] {
            o.remove(k);
        }
    }
    let mut h = crate::road_course::Fnv::default();
    h.str(&v.to_string());
    h.hex()
}

/// The user's copy of a challenge's file: read before the game's own (`load`), edited by
/// hand.
pub fn user_file(id: &str) -> std::path::PathBuf {
    crate::paths::dirs()
        .data
        .join("challenges")
        .join(format!("{id}.json"))
}

/// The game's own copy of a challenge's file, built in.
pub fn built_in(id: &str) -> Option<&'static str> {
    match id {
        "coast" => Some(include_str!("../../../assets/challenges/coast.json")),
        "list" => Some(include_str!("../../../assets/challenges/list.json")),
        "circuit" => Some(include_str!("../../../assets/challenges/circuit.json")),
        "yard" => Some(include_str!("../../../assets/challenges/yard.json")),
        _ => None,
    }
}

/// A challenge's file: the user's copy if there is one, else the game's own; its name (as
/// errors give it) and its text.
pub fn load(id: &str) -> Option<(String, String)> {
    #[cfg(test)]
    if let Some(made) = crate::made_run::file().filter(|_| id == crate::road_course::PLACE.key) {
        return Some(made);
    }
    let user = user_file(id);
    if let Ok(text) = crate::store::read_to_string(&user) {
        return Some((user.display().to_string(), text));
    }
    built_in(id).map(|t| (format!("{id}.json (built in)"), t.to_string()))
}

/// A challenge of the lot, read from its file (`load`: the user's copy, else the game's
/// own) once, and again after `reload_lot`. A user's copy that does not read is said in the
/// log and the game's own is used: the lot's challenges are always there.
pub fn lot(place: Place) -> std::sync::Arc<Challenge> {
    let mut held = LOT.lock().unwrap_or_else(|e| e.into_inner());
    if let Some((_, c)) = held.iter().find(|(p, _)| *p == place) {
        return c.clone();
    }
    let id = place.key();
    let own = || lot_own(place);
    let c = match load(id).map(|(name, text)| read_on_ground(place, &name, &text)) {
        Some(Ok(c)) => c,
        Some(Err(e)) => {
            bevy::log::warn!("{e}: the game's own {id}.json is used");
            own()
        }
        None => own(),
    };
    let c = std::sync::Arc::new(c);
    held.push((place, c.clone()));
    c
}

/// `--watch-challenges`: the lot challenge `place` read again from its file (the user's
/// copy, else the game's own) and taken in, if it reads and keeps its cones where the lot
/// has them (the cones are the lot's props, placed once a launch). The error says why not;
/// what was there stays.
#[cfg_attr(target_arch = "wasm32", allow(dead_code))]
pub fn reload_lot(place: Place) -> Result<(), String> {
    let id = place.key();
    let (name, text) = load(id).ok_or_else(|| format!("{id}.json: not found"))?;
    let c = read_on_ground(place, &name, &text)?;
    if c.cones != lot(place).cones {
        return Err(format!(
            "{name}: its cones moved, taken in at the next launch"
        ));
    }
    let mut held = LOT.lock().unwrap_or_else(|e| e.into_inner());
    held.retain(|(p, _)| *p != place);
    held.push((place, std::sync::Arc::new(c)));
    Ok(())
}

/// A lot challenge's file read and checked against its ground: its R ways
/// (`Challenge::ways_on`), its gate's posts where the ground has them standing, and its
/// START board, which a lot challenge needs, on the start box's far edge.
fn read_on_ground(place: Place, name: &str, text: &str) -> Result<Challenge, String> {
    let c = read(name, text, None).map_err(|e| e.to_string())?;
    let ground = crate::courses::place_ground(place);
    c.ways_on(&ground).map_err(|e| format!("{name}: {e}"))?;
    if c.start.posts != ground.posts {
        return Err(format!(
            "{name}: start.posts should be where the ground's posts stand, {:?}",
            ground.posts
        ));
    }
    let far = c.box_at[1] + 0.5 * c.box_size[1];
    match c.board {
        None => return Err(format!("{name}: start.board is missing")),
        Some((at, _)) if (at[1] - far).abs() > 1e-3 => {
            return Err(format!(
                "{name}: start.board should stand on the start box's far edge, z {far}"
            ))
        }
        Some(_) => {}
    }
    Ok(c)
}

/// The game's own file of the lot challenge `place`, read (not the user's copy): what
/// `lot` falls back on, and what the tests check.
pub fn lot_own(place: Place) -> Challenge {
    let id = place.key();
    let text = built_in(id).expect("a lot challenge's file is built in");
    read_on_ground(place, &format!("{id}.json (built in)"), text)
        .unwrap_or_else(|e| panic!("the game's own {id}.json: {e}"))
}

static LOT: std::sync::Mutex<Vec<(Place, std::sync::Arc<Challenge>)>> =
    std::sync::Mutex::new(Vec::new());

/// The fields in the order a file is written in.
#[cfg(test)]
const ORDER: &[&str] = &[
    "challenges",
    "id",
    "type",
    "frame",
    "name",
    "description",
    "ground",
    "file",
    "rules",
    "words",
    "bounds",
    "start",
    "legs",
    "ways_in",
    "checkpoints",
    "finish",
    "towns",
    "cones",
    "home",
    "starts",
    "r_ways",
    "lie",
    "keep_clear",
    "same_as",
    "kind",
    "from",
    "box",
    "at",
    "heading_deg",
    "yaw_deg",
    "yaw_rad",
    "size_m",
    "r_m",
    "line",
    "entry",
    "near",
    "alt",
    "alt_near",
    "posts",
    "board",
    "flag",
    "osm_ways",
    "streets",
    "osm_way",
    "enter",
    "leave",
    "length_m",
    "goes_on_as",
    "visible",
    "either_way",
    "to",
    "reach_m",
    "key",
    "points",
    "every_m",
    "tag_from_first",
];

/// A file's text as the game's own are laid out: indented, a point or a short list of numbers on one line,
/// a list of points one point to a line.
#[cfg(test)]
pub fn pretty(v: &Value) -> String {
    fn flat(v: &Value) -> bool {
        v.as_array()
            .is_some_and(|a| a.iter().all(|x| !x.is_array() && !x.is_object()))
    }
    fn put(v: &Value, ind: usize, out: &mut String) {
        let pad = |n: usize| "  ".repeat(n);
        match v {
            Value::Object(o) if !o.is_empty() => {
                out.push_str("{\n");
                // (In the order a reader looks for them; any other after, by name.)
                let mut keys: Vec<(&String, &Value)> = o.iter().collect();
                keys.sort_by_key(|(k, _)| ORDER.iter().position(|o| o == k).unwrap_or(ORDER.len()));
                for (i, (k, x)) in keys.into_iter().enumerate() {
                    out.push_str(&format!("{}{}: ", pad(ind + 1), Value::String(k.clone())));
                    put(x, ind + 1, out);
                    out.push_str(if i + 1 < o.len() { ",\n" } else { "\n" });
                }
                out.push_str(&format!("{}}}", pad(ind)));
            }
            Value::Array(a) if !a.is_empty() && !flat(v) => {
                out.push_str("[\n");
                for (i, x) in a.iter().enumerate() {
                    out.push_str(&pad(ind + 1));
                    put(x, ind + 1, out);
                    out.push_str(if i + 1 < a.len() { ",\n" } else { "\n" });
                }
                out.push_str(&format!("{}]", pad(ind)));
            }
            Value::Array(a) => {
                let items: Vec<String> = a.iter().map(Value::to_string).collect();
                out.push_str(&format!("[{}]", items.join(", ")));
            }
            x => out.push_str(&x.to_string()),
        }
    }
    let mut out = String::new();
    put(v, 0, &mut out);
    out.push('\n');
    out
}

impl Challenge {
    /// The run's course for the timer (`courses::Course`): the start (its line or its box),
    /// a step per checkpoint, and the finish (a lap's: its start line again, unless the
    /// file names its own; a test drive without one ends at its last check); `place` is its
    /// row in the table of timed places, `ways` the ground's ways the spots lie on
    /// (`Course::ways`: the ground's, not the file's). Checkpoints in a row of one name are
    /// one station (a Test Yard challenge and its checks), and those named as the start
    /// are the start's. (The coast run's course is built on the scene's roads,
    /// `road_course::from_file`.)
    pub fn course(
        &self,
        place: Place,
        cone_offset: usize,
        ground: &crate::courses::PlaceGround,
    ) -> Course {
        let mut steps = Vec::new();
        let mut stations = vec![self.start.name.clone()];
        for cp in &self.checkpoints {
            if stations.last() != Some(&cp.name) {
                stations.push(cp.name.clone());
            }
            steps.push(Step {
                check: cp.check.clone(),
                entry: cp.entry,
                near: cp.near,
                alt: cp.alt,
                alt_near: cp.alt_near,
                station: stations.len() - 1,
            });
        }
        let end = match (&self.finish, self.laps) {
            (Some(f), _) => Some(f),
            (None, true) => Some(&self.start),
            (None, false) => None,
        };
        if let Some(end) = end {
            stations.push(end.name.clone());
            let [a, b] = end.line;
            steps.push(Step {
                check: Check::Gate { a, b },
                entry: None,
                near: None,
                alt: self.finish_either_way.then_some([b, a]),
                alt_near: None,
                station: stations.len() - 1,
            });
        }
        let [w, d] = [0.5 * self.box_size[0], 0.5 * self.box_size[1]];
        let m = self.box_at;
        let start_box = [m[0] - w, m[0] + w, m[1] - d, m[1] + d];
        // The R key's spots: along each way, each tagged with the first step whose line is
        // still ahead of it (`courses::tag_route`).
        let mut spots = Vec::new();
        let mut first: Vec<usize> = Vec::new();
        let mut first_pts: Vec<[f64; 2]> = Vec::new();
        let lines = self.ways_on(ground).unwrap_or_else(|e| {
            bevy::log::warn!("{}: {e}; the R key has no spots here", self.id);
            Vec::new()
        });
        for (k, (w, pts)) in self.r_ways.iter().zip(lines).enumerate() {
            let pts = match w.every {
                None => pts,
                Some(e) => crate::courses::every(&pts, e),
            };
            let from = if w.tag_from_first && k > 0 {
                first[crate::courses::nearest(&first_pts, pts[0])]
            } else {
                0
            };
            let tags = crate::courses::tag_route(&steps, &pts, from, self.laps);
            spots.extend(crate::courses::spots_of(&pts, &tags, k));
            if k == 0 {
                first = tags;
                first_pts = pts;
            }
        }
        Course {
            place,
            bounds: self
                .bounds
                .unwrap_or([f64::MIN, f64::MAX, f64::MIN, f64::MAX]),
            start: if self.start_by_line {
                Start::Line(self.start.line)
            } else {
                Start::Box(start_box)
            },
            steps,
            stations,
            laps: self.laps,
            one_way: self.one_way,
            cones: self.cones.clone(),
            cone_offset,
            home: self.home.unwrap_or((m, self.box_yaw)),
            start_box,
            box_yaw: self.box_yaw,
            spots,
            // What R keeps clear of: the start gate's posts, what stands on the ground,
            // and the file's own.
            obstacles: (self.start.posts.iter().flatten())
                .map(|&p| (p, crate::circuit::POST_R))
                .chain(ground.solids.iter().copied())
                .chain(self.keep_clear.iter().copied())
                .collect(),
            ways: ground.ways.clone(),
            lie: self.lie,
        }
    }

    /// The points of each of the R key's ways on `ground`: the ground's own line for a key
    /// it has (the file's points, if given, must be those to a millimetre), else the file's.
    pub fn ways_on(
        &self,
        ground: &crate::courses::PlaceGround,
    ) -> Result<Vec<Vec<[f64; 2]>>, String> {
        let near = |p: &[f64; 2], q: &[f64; 2]| (p[0] - q[0]).hypot(p[1] - q[1]) <= 1e-3;
        self.r_ways
            .iter()
            .map(|w| match ground.lines.iter().find(|(k, _)| *k == w.key) {
                Some((_, own)) => {
                    let same =
                        w.pts.len() == own.len() && w.pts.iter().zip(own).all(|(p, q)| near(p, q));
                    if w.pts.is_empty() || same {
                        Ok(own.clone())
                    } else {
                        Err(format!(
                            "the R key's way \"{}\" is the ground's: the file's points \
                             for it are not the ground's",
                            w.key
                        ))
                    }
                }
                None if w.pts.len() >= 2 => Ok(w.pts.clone()),
                None => Err(format!(
                    "the R key's way \"{}\" is not the ground's and has no points",
                    w.key
                )),
            })
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A small loop on the lot: a box start, two gates and a round, three cones.
    const LAP: &str = include_str!("../tests/data/challenge-lap.json");

    fn lap() -> Challenge {
        read("lap.json", LAP, None).expect("the lap file reads")
    }

    #[test]
    fn a_lap_reads_and_builds_its_course() {
        let c = lap();
        assert_eq!(c.kind, Kind::Lap);
        assert_eq!(c.frame, Frame::Lot);
        assert!(c.laps && c.finish.is_none());
        let course = c.course(Place::Circuit, 7, &Default::default());
        // (The start box, a step per checkpoint, the lap's line last: the start line.)
        assert!(matches!(course.start, Start::Box(_)));
        assert_eq!(course.steps.len(), c.checkpoints.len() + 1);
        assert_eq!(course.stations.first().map(String::as_str), Some("START"));
        let Check::Gate { a, b } = course.steps.last().unwrap().check else {
            panic!("a lap ends at a gate")
        };
        assert_eq!([a, b], c.start.line);
        assert!(matches!(course.steps[1].check, Check::Round { r, .. } if r == 6.0));
        assert_eq!(course.cones.len(), 3);
        assert_eq!(course.cone_offset, 7);
        assert!(course.laps && !course.one_way);
        assert_eq!(course.home, (c.box_at, c.box_yaw));
        let [x0, x1, z0, z1] = course.start_box;
        assert_eq!([x1 - x0, z1 - z0], c.box_size);
        assert_eq!(course.bounds, c.bounds.unwrap());
    }

    #[test]
    fn a_race_on_the_earth_needs_a_georeference_and_uses_it() {
        let race = r#"{
  "id": "t", "name": "T", "type": "race", "frame": "earth",
  "rules": { "start": "line", "one_way": true },
  "words": { "record": "T", "missed": ["SPLIT", "SPLITS"], "armed": "go" },
  "start": { "box": { "at": [38.0, 14.0], "heading_deg": 90.0, "size_m": [6, 6] },
             "line": [[38.0, 14.0001], [38.0001, 14.0001]] },
  "legs": [ { "name": "road", "osm_ways": [1, 2], "line": [[38.0, 14.0], [38.0, 14.01]] } ],
  "finish": { "name": "End", "line": [[38.0, 14.01], [38.0001, 14.01]], "either_way": true }
}"#;
        let e = read("t.json", race, None).unwrap_err();
        assert_eq!((e.line, e.field.as_str()), (2, "frame"), "{e}");
        // (A flat georeference: a degree is 100 km east and north, z south.)
        let flat = |lat: f64, lon: f64| [(lon - 14.0) * 1e5, -(lat - 38.0) * 1e5];
        let c = read("t.json", race, Some(&flat)).expect("reads with a georeference");
        assert_eq!(c.legs[0].osm_ways, vec![1, 2]);
        assert!((c.legs[0].line[1][0] - 1000.0).abs() < 1e-6);
        // (Heading east is a yaw of 0: forward +x.)
        assert!(c.box_yaw.abs() < 1e-6, "{}", c.box_yaw);
        let course = c.course(Place::Coast, 0, &Default::default());
        assert!(matches!(course.start, Start::Line(_)));
        assert!(course.one_way && !course.laps);
        assert!(course.steps.last().unwrap().alt.is_some());
    }

    /// A broken file is refused with its name, the line and the field.
    #[test]
    fn a_broken_file_names_file_line_and_field() {
        // (What is changed, to what, the field named, and the text on the line named: the
        // changed value's, or the object's that misses a field.)
        let cases = [
            (
                "\"type\": \"lap\"",
                "\"type\": \"loop\"",
                "type",
                "\"type\"",
            ),
            (
                "\"r_m\": 6.0",
                "\"r_m\": -6.0",
                "checkpoints[1].r_m",
                "THE ROUND",
            ),
            (
                "\"size_m\": [6, 6]",
                "\"size_m\": [6]",
                "start.box.size_m",
                "\"size_m\"",
            ),
            ("\"armed\": \"go", "\"armd\": \"go", "words", "\"words\""),
            (
                "[-12.0, 3.0], [-12.0, 9.0]",
                "[-12.0, 3.0], [-12.0]",
                "checkpoints[0].line[1]",
                "WEST GATE",
            ),
        ];
        for (from, to, field, on) in cases {
            assert!(LAP.contains(from), "{from}");
            let text = LAP.replacen(from, to, 1);
            let e = read("lap.json", &text, None).unwrap_err();
            assert_eq!(e.field, field, "{e}");
            assert!(
                e.to_string()
                    .starts_with(&format!("lap.json:{}: {field}: ", e.line)),
                "{e}"
            );
            let want = 1 + text[..text.find(on).unwrap()].matches('\n').count();
            assert_eq!(e.line, want, "{e}");
        }
        let e = read("lap.json", "{ \"id\": ", None).unwrap_err();
        assert!(e.what.starts_with("not JSON"), "{e}");
    }

    /// The version follows the course, not its words; `same_as` is read.
    #[test]
    fn the_version_is_the_course() {
        let v = lap().version;
        let words = LAP.replacen("\"go when ready\"", "\"off you go\"", 1);
        assert_eq!(read("lap.json", &words, None).unwrap().version, v);
        let moved = LAP.replacen("[-12.0, 3.0]", "[-12.5, 3.0]", 1);
        assert_ne!(read("lap.json", &moved, None).unwrap().version, v);
        // (An earlier version counts only while the file is the one it was found the same
        // for.)
        assert!(lap().same_as.is_empty());
        let now = LAP.replacen("\"for\": \"0\"", &format!("\"for\": \"{v}\""), 1);
        assert_eq!(
            read("lap.json", &now, None).unwrap().same_as,
            vec!["0badc0de".to_string()]
        );
    }

    /// An R way the ground has comes from the ground: named alone, or with its own points
    /// to a millimetre; other points are refused, and a way the ground lacks needs points.
    #[test]
    fn an_r_way_of_the_ground_is_the_ground_s() {
        let ground = crate::courses::PlaceGround {
            ways: Vec::new(),
            lines: vec![("A", vec![[0.0, 0.0], [1.0, 0.0], [2.0, 0.0]])],
            solids: Vec::new(),
            posts: None,
        };
        let mut c = lap();
        let way = |key: &str, pts: Vec<[f64; 2]>| RWay {
            key: key.into(),
            pts,
            every: None,
            tag_from_first: false,
        };
        c.r_ways = vec![way("A", Vec::new())];
        assert_eq!(c.ways_on(&ground).unwrap()[0], ground.lines[0].1);
        c.r_ways = vec![way("A", vec![[0.0, 0.0005], [1.0, 0.0], [2.0, 0.0]])];
        assert_eq!(
            c.ways_on(&ground).unwrap()[0],
            ground.lines[0].1,
            "the ground's wins"
        );
        c.r_ways = vec![way("A", vec![[0.0, 0.01], [1.0, 0.0], [2.0, 0.0]])];
        assert!(c.ways_on(&ground).is_err(), "a centimetre off is refused");
        c.r_ways = vec![way("B", Vec::new())];
        assert!(
            c.ways_on(&ground).is_err(),
            "no points and not the ground's"
        );
        c.r_ways = vec![way("B", vec![[5.0, 5.0], [6.0, 5.0]])];
        assert_eq!(c.ways_on(&ground).unwrap()[0], vec![[5.0, 5.0], [6.0, 5.0]]);
    }

    /// The game's own lot files read, are as `pretty` writes them, and agree with the ground
    /// they are drawn on (`circuit::Circuit`'s stations and posts, `test_yard::TestYard`'s
    /// challenges, cones and box, from which the ground's paint is made).
    #[test]
    fn the_lot_files_agree_with_their_ground() {
        for id in ["circuit", "yard"] {
            let text = built_in(id).unwrap();
            let v: Value = serde_json::from_str(text).unwrap();
            assert_eq!(pretty(&v), text, "{id}.json as `pretty` writes it");
        }
        let c = crate::circuit::Circuit::shared();
        let loop_ = lot_own(Place::Circuit);
        let st = &c.stations;
        assert_eq!(loop_.start.line, [st[0].a, st[0].b]);
        assert_eq!(loop_.start.posts, Some(c.posts));
        let lines: Vec<Check> = st[1..]
            .iter()
            .map(|s| Check::Gate { a: s.a, b: s.b })
            .collect();
        let file: Vec<Check> = loop_.checkpoints.iter().map(|k| k.check.clone()).collect();
        assert_eq!(file, lines, "the loop's stations");
        // (the lines that judge a shortcut: a station's own made longer, and the Trial's)
        for (k, s) in loop_.checkpoints.iter().zip(&st[1..]) {
            let long = |[a, b]: [[f64; 2]; 2], by: [f64; 2]| {
                let l = (b[0] - a[0]).hypot(b[1] - a[1]);
                let u = [(b[0] - a[0]) / l, (b[1] - a[1]) / l];
                [[a[0] - u[0] * by[0], a[1] - u[1] * by[0]], [b[0] + u[0] * by[1], b[1] + u[1] * by[1]]]
            };
            assert_eq!(k.near, Some(long([s.a, s.b], s.reach)), "{}", s.key);
            assert_eq!(k.alt, s.alt, "{}", s.key);
            assert_eq!(k.alt_near, s.alt.map(|l| long(l, s.alt_reach)), "{}", s.key);
        }
        let y = crate::test_yard::TestYard::shared();
        let yard = lot_own(Place::Yard);
        let checks: Vec<Check> = y.challenges.iter().flat_map(|c| c.checks.clone()).collect();
        let file: Vec<Check> = yard.checkpoints.iter().map(|k| k.check.clone()).collect();
        assert_eq!(file, checks, "the yard's checks");
        assert_eq!(yard.cones, y.cones);
        let course = yard.course(Place::Yard, 0, &Default::default());
        assert_eq!(course.start_box, y.start_box);
    }

    /// A copy of a lot file with no START board, its board off the box's far edge, or its
    /// gate's posts moved is refused (and the game's own file used), not taken in.
    #[test]
    fn a_lot_copy_off_its_ground_is_refused() {
        let text = built_in("circuit").unwrap();
        assert!(read_on_ground(Place::Circuit, "own", text).is_ok());
        let edit = |f: &dyn Fn(&mut Value)| {
            let mut v: Value = serde_json::from_str(text).unwrap();
            f(&mut v);
            read_on_ground(Place::Circuit, "copy", &pretty(&v)).unwrap_err()
        };
        let e = edit(&|v| {
            v["start"].as_object_mut().unwrap().remove("board");
        });
        assert!(e.contains("start.board is missing"), "{e}");
        let e = edit(&|v| v["start"]["board"]["at"][1] = serde_json::json!(0.0));
        assert!(e.contains("far edge"), "{e}");
        let e = edit(&|v| v["start"]["posts"][0][0] = serde_json::json!(0.0));
        assert!(e.contains("posts"), "{e}");
    }

    /// What `pretty` writes reads back the same.
    #[test]
    fn pretty_reads_back() {
        let v: Value = serde_json::from_str(LAP).unwrap();
        let text = pretty(&v);
        assert_eq!(serde_json::from_str::<Value>(&text).unwrap(), v);
        assert!(
            text.contains("[-12.0,3.0]") || text.contains("[-12.0, 3.0]"),
            "{text}"
        );
    }
}

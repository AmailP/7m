//! What the cars' lamps are like, as data. Each car's own model file says it (`says`): places
//! without faces on its lamps (`LIGHTS`), which point where the lamp points, and whose custom
//! properties say its light: for a headlamp the name of a beam and its strength, for the others
//! strength, colour and cone. A beam is a file of `assets/beams/`, candela by angle (`beam`);
//! `--models DIR` brings its own in `DIR/beams`. `assets/lamps.json`, built into the game, has
//! what is the game's, one for all cars (the eye, the lit glass as drawn, the stalk), and under
//! `car` what a car is taken to say where its file says nothing: the same names, the same fields.
//! `models/shared/game.py` writes a car's; `docs/developing.md` ("The cars' lamps") says what each
//! field means and what it rests on.
//!
//! `M7_LAMPS=FILE` reads another file in place of `assets/lamps.json`, to try figures without a
//! build. A file with a mistake is refused with its line and field and the built-in one is used;
//! a car's is refused with its node and field.
//!
//! The strengths are real lamps', and the night's one exposure (`dusk.rs`) does the rest. `eye`
//! alone is no lamp's figure: how many times stronger the high beam is drawn at night.

use crate::data_file::{self, join, key, FileError, Reader, Seg};
use crate::lamp_supply::{Crank, Supply};
use bevy::prelude::LinearRgba;
use serde_json::Value;
use std::collections::BTreeMap;
use std::sync::OnceLock;

/// The nodes that are lamps' places, on the car's left (the game sets the right one opposite) or
/// in its middle, and the material of the body's glass each stands at. `light_head_2` is a second
/// pair of them.
pub const LIGHTS: [(&str, &str); 4] = [
    ("light_head", "lamp"),
    ("light_rear", "red"),
    ("light_turn_front", "amber"),
    ("light_turn_rear", "amber"),
];

/// The kind of lamp whose place a node is, by its name.
pub fn light(name: &str) -> Option<usize> {
    let base = crate::model_contract::without_count(name);
    LIGHTS.iter().position(|(n, _)| *n == base)
}

/// A cone of light.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Cone {
    /// Its peak [cd].
    pub cd: f32,
    /// [m]
    pub reach: f32,
    /// Its half angles [rad], full inside the first, nothing outside the second.
    pub angles: [f32; 2],
    /// How far its axis dips and how far it turns outwards [rad].
    pub dip: f32,
    pub splay: f32,
    /// Whether it casts shadows, on a quality level that has any.
    pub shadows: bool,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Beam {
    pub colour: LinearRgba,
    pub cones: Vec<Cone>,
}

/// The widest a headlamp's light goes from its axis [deg]: `lamp_beam.wesl` has it dark there.
pub const WIDEST: f32 = 50.0;

/// A table of light by angle.
#[derive(Debug, PartialEq)]
pub struct Table {
    /// Its angles [deg], left and down below 0, from where the lamp points.
    pub across: Vec<f32>,
    pub up: Vec<f32>,
    /// Its strongest [cd].
    pub peak: f32,
    /// The logarithm of each figure's share of the peak, row by row from the lowest.
    pub shares: Vec<f32>,
}

#[cfg(test)]
impl Table {
    /// What the lamp gives at an angle [cd], as `lamp_beam.wesl` has it (without its fade far off
    /// the axis).
    pub fn cd(&self, across: f32, up: f32) -> f32 {
        let step = |all: &[f32], x: f32| {
            let i = all.partition_point(|a| *a <= x).clamp(1, all.len() - 1) - 1;
            (i, ((x - all[i]) / (all[i + 1] - all[i])).clamp(0.0, 1.0))
        };
        let ((i, a), (j, b)) = (step(&self.across, across), step(&self.up, up));
        let row = |j: usize| {
            let k = j * self.across.len() + i;
            self.shares[k] + (self.shares[k + 1] - self.shares[k]) * a
        };
        self.peak * (row(j) + (row(j + 1) - row(j)) * b).exp()
    }
}

/// A headlamp's light, from a file of `assets/beams/`.
#[derive(Debug, PartialEq)]
pub struct HeadBeam {
    pub colour: LinearRgba,
    pub low: Table,
    pub high: Table,
}

/// The beams built into the game, by name.
const BEAMS: [(&str, &str); 4] = [
    (
        "halogen-1985",
        include_str!("../../../assets/beams/halogen-1985.json"),
    ),
    (
        "halogen-2000",
        include_str!("../../../assets/beams/halogen-2000.json"),
    ),
    (
        "tungsten-1960",
        include_str!("../../../assets/beams/tungsten-1960.json"),
    ),
    (
        "tungsten-1985",
        include_str!("../../../assets/beams/tungsten-1985.json"),
    ),
];

/// The run's beams, by name; one that cannot be read, with what is wrong with it.
fn beams() -> &'static BTreeMap<String, Result<HeadBeam, String>> {
    static ALL: OnceLock<BTreeMap<String, Result<HeadBeam, String>>> = OnceLock::new();
    ALL.get_or_init(|| {
        let built_in = BEAMS.map(|(n, t)| (n.to_string(), Ok(t.to_string())));
        let texts: BTreeMap<_, _> = built_in.into_iter().chain(added()).collect();
        let read = |n: &str, t: String| head_beam(&format!("{n}.json"), &t);
        (texts.into_iter())
            .map(|(n, t)| {
                let beam = t.and_then(|t| read(&n, t).map_err(|e| e.to_string()));
                (n, beam)
            })
            .collect()
    })
}

/// The beams of the run's own folder of models (`DIR/beams/NAME.json`), over the game's.
#[cfg(not(any(target_arch = "wasm32", test)))]
fn added() -> Vec<(String, Result<String, String>)> {
    let args: Vec<_> = std::env::args().collect();
    let Some(dir) = crate::models::source(&args) else {
        return Vec::new();
    };
    let files = std::fs::read_dir(std::path::Path::new(&dir).join("beams"));
    let paths = files.into_iter().flatten().flatten().map(|e| e.path());
    paths
        .filter(|p| p.extension().is_some_and(|x| x == "json"))
        .map(|p| {
            let name = p.file_stem().unwrap_or_default().to_string_lossy();
            let text = std::fs::read_to_string(&p).map_err(|e| e.to_string());
            (name.into_owned(), text)
        })
        .collect()
}

#[cfg(any(target_arch = "wasm32", test))]
fn added() -> Vec<(String, Result<String, String>)> {
    Vec::new()
}

/// The beam of this name; if there is none, what to say.
pub fn beam(name: &str) -> Result<&'static HeadBeam, String> {
    match beams().get(name) {
        Some(Ok(b)) => Ok(b),
        Some(Err(e)) => Err(format!("a beam that can be read ({e})")),
        None => {
            let all: Vec<_> = beams().keys().map(String::as_str).collect();
            Err(format!(
                "one of the beams {}, is \"{name}\"",
                all.join(", ")
            ))
        }
    }
}

/// A beam's file.
fn head_beam(file: &str, text: &str) -> Result<HeadBeam, FileError> {
    let v = data_file::parse(file, text)?;
    let r = Reader { file, text };
    let path = Vec::new();
    let all = At { r: &r, v: &v, path };
    Ok(HeadBeam {
        colour: all.colour("colour", 1.0)?,
        low: all.table("low")?,
        high: all.table("high")?,
    })
}

/// One of a headlamp's two beams.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Head {
    pub colour: LinearRgba,
    pub table: &'static Table,
    /// How many times stronger than its table the lamp is.
    pub strength: f32,
}

/// A car's turn signals' rhythm.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Flash {
    /// Flashes a second.
    pub hz: f32,
    /// The lit share of each, at its start.
    pub lit: f32,
}

/// What a lamp's place says.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Says {
    pub low: Option<Head>,
    pub high: Option<Head>,
    pub tail: Option<Beam>,
    pub stop: Option<Beam>,
    pub turn: Option<Beam>,
    pub flash: Option<Flash>,
    pub supply: Option<Supply>,
}

/// The lit faces' colours, as drawn.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Glows {
    pub head: LinearRgba,
    pub tail: LinearRgba,
    pub stop: LinearRgba,
    pub turn: LinearRgba,
}

/// What is the same for every car.
#[derive(Clone, Debug, PartialEq)]
pub struct Lamps {
    /// How many times stronger than it is the high beam is drawn at night.
    pub eye: f32,
    /// How far the game follows the low and the high beam [m].
    pub reach: [f32; 2],
    pub glow: Glows,
    /// The brake pedal's travel that lights the stop lamps, as a share.
    pub brake: f32,
    /// The stalk's cam, on the steering wheel's own angle [deg]: turned `set` into the bend it
    /// is set, and back within `free` it lets the stalk go.
    pub set: f32,
    pub free: f32,
    /// What a car is taken to say (`LIGHTS`).
    car: Value,
}

const FILE: &str = "assets/lamps.json";
const TEXT: &str = include_str!("../../../assets/lamps.json");

/// The lamps' figures that are the game's.
pub fn lamps() -> &'static Lamps {
    static LAMPS: OnceLock<Lamps> = OnceLock::new();
    LAMPS.get_or_init(|| {
        if let Some(f) = std::env::var_os("M7_LAMPS").filter(|_| !cfg!(test)) {
            let name = f.to_string_lossy().into_owned();
            let text = std::fs::read_to_string(&f).map_err(|e| format!("{name}: {e}"));
            match text.and_then(|t| read(&name, &t).map_err(|e| e.to_string())) {
                Ok(l) => return l,
                Err(e) => bevy::log::error!("lamps: {e}; the built-in figures are used"),
            }
        }
        read(FILE, TEXT).unwrap_or_else(|e| panic!("{e}"))
    })
}

/// What the lamp's place `name`, of kind `kind`, says by its custom properties: the beams it
/// names, each field it leaves out as the game has it; one that names no beam has the game's.
pub fn says(name: &str, kind: usize, extras: Option<&Value>) -> Result<Says, String> {
    let game = &lamps().car[LIGHTS[kind].0];
    let refused = |field: &str, what: &str| Err(format!("node \"{name}\": `{field}` {what}"));
    let mut all = game.clone();
    let said: Vec<(&String, &Value)> = (extras.and_then(Value::as_object).into_iter().flatten())
        .filter(|(k, _)| k.starts_with("m7_"))
        .collect();
    let beam = |k: &str| k != FLASH && k != SUPPLY;
    if said.iter().any(|(k, _)| beam(k)) {
        let of = all.as_object_mut().expect("read");
        of.retain(|k, _| !beam(k) || said.iter().any(|(s, _)| *s == k));
    }
    for (k, v) in said {
        let Some(to) = all.get_mut(k) else {
            let has: Vec<_> =
                (game.as_object().into_iter().flatten().map(|e| e.0.as_str())).collect();
            return refused(k, &format!("is nothing it can say ({})", has.join(", ")));
        };
        if let Err((field, what)) = lay_over(to, v, k) {
            return refused(&field, &what);
        }
    }
    let r = Reader { file: "", text: "" };
    let (v, path) = (&all, Vec::new());
    match (At { r: &r, v, path }).says() {
        Ok(s) => Ok(s),
        Err(e) => refused(&e.field, &e.what),
    }
}

/// `v` over `to`, field by field; a field that `to` has not is refused with its path.
fn lay_over(to: &mut Value, v: &Value, path: &str) -> Result<(), (String, String)> {
    match (to.as_object_mut(), v.as_object()) {
        (Some(to), Some(v)) => v.iter().try_for_each(|(k, v)| {
            let path = format!("{path}.{k}");
            match to.get_mut(k) {
                Some(to) => lay_over(to, v, &path),
                None => Err((path, "is no field of it".into())),
            }
        }),
        (Some(_), None) => Err((path.into(), "should be an object".into())),
        (None, _) => {
            *to = v.clone();
            Ok(())
        }
    }
}

const FLASH: &str = "m7_flash";
/// What feeds the car's lamps; `null` in the game's file, for lamps that are always the same.
const SUPPLY: &str = "m7_supply";

/// An object of the file and its path.
struct At<'r, 'v> {
    r: &'r Reader<'r>,
    v: &'v Value,
    path: Vec<Seg>,
}

impl<'v> At<'_, 'v> {
    fn part(&self, k: &str) -> Result<At<'_, 'v>, FileError> {
        Ok(At {
            r: self.r,
            v: self.r.get(self.v, &self.path, k)?,
            path: join(&self.path, key(k)),
        })
    }

    fn may<T>(
        &self,
        k: &str,
        read: impl Fn(&At<'_, 'v>) -> Result<T, FileError>,
    ) -> Result<Option<T>, FileError> {
        match self.v.get(k) {
            Some(_) => read(&self.part(k)?).map(Some),
            None => Ok(None),
        }
    }

    fn wrong<T>(&self, k: &str, what: &str) -> Result<T, FileError> {
        let path = join(&self.path, key(k));
        Err(self.r.err(&path, format!("should be {what}")))
    }

    /// The number `k`, from `lo` to `hi`.
    fn num(&self, k: &str, lo: f32, hi: f32) -> Result<f32, FileError> {
        let p = self.part(k)?;
        let x = self.r.num(p.v, &p.path)? as f32;
        if (lo..=hi).contains(&x) {
            return Ok(x);
        }
        self.wrong(k, &format!("from {lo} to {hi}, is {x}"))
    }

    fn row(&self, k: &str) -> Result<Vec<f32>, FileError> {
        let p = self.part(k)?;
        let a = self.r.arr(p.v, &p.path)?;
        (a.iter().enumerate())
            .map(|(i, x)| self.r.num(x, &join(&p.path, Seg::Idx(i))).map(|x| x as f32))
            .collect()
    }

    fn nums<const N: usize>(&self, k: &str) -> Result<[f32; N], FileError> {
        (self.row(k)?.try_into()).or_else(|_| self.wrong(k, &format!("{N} numbers")))
    }

    /// The table `k` of a beam's file, on the file's angles.
    fn table(&self, k: &str) -> Result<Table, FileError> {
        let angles = |k: &str| {
            let a = self.row(k)?;
            let within = a.iter().all(|a| a.abs() <= 90.0);
            if (2..=64).contains(&a.len()) && within && a.is_sorted_by(|a, b| a < b) {
                return Ok(a);
            }
            self.wrong(
                k,
                "2 to 64 angles from -90 to 90, each larger than the last",
            )
        };
        let (across, up) = (angles("across")?, angles("up")?);
        let rows = self.part(k)?;
        let list = self.r.arr(rows.v, &rows.path)?;
        let mut figures = Vec::new();
        for (i, v) in list.iter().enumerate() {
            let row = self.r.arr(v, &join(&rows.path, Seg::Idx(i)))?;
            figures.extend(row.iter().filter_map(|x| x.as_f64()).map(|x| x as f32));
            if row.len() != across.len() || figures.len() != (i + 1) * across.len() {
                let what = format!("{} numbers in row {i}, one for each angle", across.len());
                return self.wrong(k, &what);
            }
        }
        let peak = figures.iter().copied().fold(0.0, f32::max);
        // (`cd`: the most the rules allow.)
        let good = |x: &f32| (0.01..=225_000.0).contains(x);
        if list.len() != up.len() || !figures.iter().all(good) {
            let what = format!("{} rows of 0.01 to 225000 cd", up.len());
            return self.wrong(k, &what);
        }
        Ok(Table {
            across,
            up,
            peak,
            shares: figures.iter().map(|x| (x / peak).ln()).collect(),
        })
    }

    /// A headlamp's beam, by name.
    fn head(&self, which: fn(&HeadBeam) -> &Table) -> Result<Head, FileError> {
        let name = self.r.str(self.v, &self.path, "beam")?;
        let b = match beam(name) {
            Ok(b) => b,
            Err(e) => return self.wrong("beam", &e),
        };
        Ok(Head {
            colour: b.colour,
            table: which(b),
            strength: self.num("strength", 0.01, 10.0)?,
        })
    }

    /// Two numbers from `lo` to `hi`, the first smaller by `apart` at least.
    fn span(&self, k: &str, lo: f32, hi: f32, apart: f32) -> Result<[f32; 2], FileError> {
        match self.nums(k)? {
            [a, b] if lo <= a && a + apart <= b && b <= hi => Ok([a, b]),
            _ => self.wrong(
                k,
                &format!("two numbers from {lo} to {hi}, the first smaller by {apart} or more"),
            ),
        }
    }

    fn colour(&self, k: &str, most: f32) -> Result<LinearRgba, FileError> {
        match self.nums(k)? {
            [r, g, b] if [r, g, b].iter().all(|c| (0.0..=most).contains(c)) && r + g + b > 0.0 => {
                Ok(LinearRgba::rgb(r, g, b))
            }
            _ => self.wrong(k, &format!("red, green and blue from 0 to {most}")),
        }
    }

    /// The peak [cd]. (The rules allow a car's high beam 225,000 cd for all its lamps: more in one
    /// is a mistake.)
    fn cd(&self) -> Result<f32, FileError> {
        self.num("cd", 0.01, 225_000.0)
    }

    /// Where a cone goes, but for its angles.
    fn aimed(&self, cd: f32, angles: [f32; 2], shadows: bool) -> Result<Cone, FileError> {
        Ok(Cone {
            cd,
            reach: self.num("reach", 0.1, 2000.0)?,
            angles: angles.map(f32::to_radians),
            dip: self.num("dip", -45.0, 90.0)?.to_radians(),
            splay: self.num("splay", -90.0, 90.0)?.to_radians(),
            shadows,
        })
    }

    fn beam(&self) -> Result<Beam, FileError> {
        let cd = self.cd()?;
        let all = self.part("cones")?;
        let list = self.r.arr(all.v, &all.path)?;
        if list.is_empty() {
            return self.wrong("cones", "a list with a cone");
        }
        let cone = |(i, v)| {
            let path = join(&all.path, Seg::Idx(i));
            let c = At { r: self.r, v, path };
            // (Nearly equal angles are how the shader knows a headlamp's beam: `lamps.rs`.)
            let angles = c.span("angles", 0.0, 89.0, 1.0)?;
            let shadows = c.r.bool_or(c.v, &c.path, "shadows", false)?;
            c.aimed(cd * c.num("share", 1e-6, 1.0)?, angles, shadows)
        };
        Ok(Beam {
            colour: self.colour("colour", 1.0)?,
            cones: (list.iter().enumerate())
                .map(cone)
                .collect::<Result<_, _>>()?,
        })
    }

    fn says(&self) -> Result<Says, FileError> {
        Ok(Says {
            low: self.may("m7_low", |p| p.head(|b| &b.low))?,
            high: self.may("m7_high", |p| p.head(|b| &b.high))?,
            tail: self.may("m7_tail", |p| p.beam())?,
            stop: self.may("m7_stop", |p| p.beam())?,
            turn: self.may("m7_turn", |p| p.beam())?,
            flash: self.may(FLASH, |f| {
                Ok(Flash {
                    // (The rules' range.)
                    hz: f.num("per_minute", 60.0, 120.0)? / 60.0,
                    lit: f.num("lit", 0.1, 0.9)?,
                })
            })?,
            supply: match self.v.get(SUPPLY) {
                None | Some(Value::Null) => None,
                Some(_) => Some(self.part(SUPPLY)?.supply()?),
            },
        })
    }

    /// Every figure is the car's to say.
    fn supply(&self) -> Result<Supply, FileError> {
        self.only(&[
            "starts", "dies", "reaches", "inner", "field", "amps", "volts", "load", "rest", "ohms",
            "sag", "lift", "shared", "wire", "coil", "henry", "dwell", "uneven", "kelvin", "crank",
        ])?;
        let starts = self.num("starts", 100.0, 10_000.0)?;
        // (Cars of 12 V: the beams are for them.)
        let volts = self.num("volts", 12.0, 16.0)?;
        Ok(Supply {
            starts,
            dies: self.num("dies", 0.0, starts - 10.0)?,
            reaches: self.num("reaches", 11.0, volts)?,
            inner: self.num("inner", 0.01, 2.0)?,
            field: self.num("field", 0.001, 1.0)?,
            amps: self.num("amps", 0.0, 300.0)?,
            volts,
            load: self.num("load", 0.0, 100.0)?,
            rest: self.num("rest", 10.0, volts.min(13.7) - 0.2)?,
            ohms: self.num("ohms", 0.0, 1.0)?,
            sag: self.num("sag", 0.0, 3.0)?,
            lift: self.num("lift", 0.0, 3.0)?,
            shared: self.num("shared", 0.0, 1.0)?,
            wire: self.num("wire", 0.0, 3.0)?,
            coil: self.num("coil", 0.5, 20.0)?,
            henry: self.num("henry", 0.0001, 0.1)?,
            dwell: self.num("dwell", 0.0, 0.95)?,
            uneven: self.num("uneven", 0.0, 0.5)?,
            kelvin: self.num("kelvin", 2000.0, 3600.0)?,
            crank: self.may("crank", |c| c.crank())?,
        })
    }

    fn crank(&self) -> Result<Crank, FileError> {
        self.only(&[
            "swept", "squeeze", "stroke", "rod", "piston", "belt", "look",
        ])?;
        let stroke = self.num("stroke", 0.03, 0.3)?;
        Ok(Crank {
            // (In the file in litres.)
            swept: self.num("swept", 0.03, 3.0)? * 1e-3,
            squeeze: self.num("squeeze", 4.0, 25.0)?,
            stroke,
            rod: self.num("rod", 0.8 * stroke, 6.0 * stroke)?,
            piston: self.num("piston", 0.0, 10.0)?,
            belt: self.num("belt", 0.0, 1.0)?,
            look: match self.v.get("look") {
                Some(_) => self.num("look", 1.0, 20.0)?,
                None => 1.0,
            },
        })
    }

    /// No other words than these.
    fn only(&self, words: &[&str]) -> Result<(), FileError> {
        let other = |k: &&String| !words.contains(&k.as_str());
        match (self.v.as_object()).and_then(|o| o.keys().find(other)) {
            Some(k) => self.wrong(k, &format!("one of {}", words.join(", "))),
            None => Ok(()),
        }
    }
}

fn read(file: &str, text: &str) -> Result<Lamps, FileError> {
    let v = data_file::parse(file, text)?;
    let r = Reader { file, text };
    let all = At {
        r: &r,
        v: &v,
        path: Vec::new(),
    };
    let (glow, stalk, car) = (all.part("glow")?, all.part("stalk")?, all.part("car")?);
    let reach = all.part("reach")?;
    for (name, _) in LIGHTS {
        car.part(name)?.says()?;
    }
    let set = stalk.num("set", 1.0, 360.0)?;
    Ok(Lamps {
        eye: all.part("eye")?.num("high", 1.0, 1000.0)?,
        reach: [
            reach.num("low", 1.0, 2000.0)?,
            reach.num("high", 1.0, 2000.0)?,
        ],
        glow: Glows {
            head: glow.colour("head", 100.0)?,
            tail: glow.colour("tail", 100.0)?,
            stop: glow.colour("stop", 100.0)?,
            turn: glow.colour("turn", 100.0)?,
        },
        brake: all.num("brake", 0.0, 1.0)?,
        set,
        free: stalk.num("free", 0.0, set)?,
        car: car.v.clone(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    /// The built-in file is whole, and a car that says nothing has every lamp.
    #[test]
    fn the_games_lamps_are_read() {
        read(FILE, TEXT).unwrap();
        let of = |k: usize| says(LIGHTS[k].0, k, None).unwrap();
        let head = of(0);
        let (low, high) = (head.low.unwrap(), head.high.unwrap());
        assert!(high.table.peak > low.table.peak);
        let (tail, stop) = (of(1).tail.unwrap(), of(1).stop.unwrap());
        assert!(stop.cones[0].cd > tail.cones[0].cd);
        assert!(of(2).turn.is_some() && of(2).flash.is_some() && of(3).turn.is_some());
    }

    #[test]
    fn a_mistake_is_named_with_its_line_and_field() {
        for (from, to, field) in [
            (
                "\"reach\": 12",
                "\"reach\": -12",
                "car.light_rear.m7_tail.cones[0].reach",
            ),
            (
                "[17.2, 74.5]",
                "[74.5, 17.2]",
                "car.light_rear.m7_tail.cones[0].angles",
            ),
            (
                "\"halogen-2000\"",
                "\"no-such\"",
                "car.light_head.m7_low.beam",
            ),
            ("\"high\": 1200", "\"high\": 0", "reach.high"),
            ("[4, 1.1, 0.03]", "[4, 1.1]", "glow.turn"),
            ("\"free\": 15", "\"free\": 50", "stalk.free"),
            ("\"brake\": 0.02", "\"brake\": -1", "brake"),
        ] {
            assert!(TEXT.contains(from), "{from}");
            let e = read("mine.json", &TEXT.replacen(from, to, 1)).unwrap_err();
            assert_eq!(e.field, field, "{e}");
            assert!(e.line > 1, "{e}");
        }
    }

    /// A car says some fields, the rest is the game's; a wrong one is refused with the node's
    /// name and the field's.
    #[test]
    fn a_car_says_its_own_beams() {
        let game = says("light_head", 0, None).unwrap();
        let said = |v: Value| says("light_head_2", 0, Some(&v));
        let own = said(json!({ "m7_low": { "beam": "tungsten-1960" }, "m7_high": {} }));
        let own = own.unwrap();
        assert_eq!(own.high, game.high);
        let (low, was) = (own.low.unwrap(), game.low.unwrap());
        assert!(low.table == &beam("tungsten-1960").unwrap().low && low.table != was.table);
        assert_eq!(low.strength, was.strength);
        // (One beam named: the lamp has that one.)
        let only = said(json!({ "m7_high": { "strength": 0.5 } })).unwrap();
        assert!(only.low.is_none() && only.high.unwrap().strength == 0.5);
        // (What is not the game's is not read.)
        assert_eq!(said(json!({ "made_by": "me" })), Ok(game));
        for (v, field) in [
            (json!({ "m7_low": { "strength": -5 } }), "m7_low.strength"),
            (json!({ "m7_low": { "beam": 5 } }), "m7_low.beam"),
            (json!({ "m7_low": { "beam": "no-such" } }), "m7_low.beam"),
            (json!({ "m7_low": { "cd": 5 } }), "m7_low.cd"),
            (json!({ "m7_low": 22740 }), "m7_low"),
            (json!({ "m7_tail": {} }), "m7_tail"),
        ] {
            let e = said(v).unwrap_err();
            assert!(
                e.contains("light_head_2") && e.contains(&format!("`{field}`")),
                "{e}"
            );
        }
        let e = said(json!({ "m7_low": { "beam": "no-such" } })).unwrap_err();
        assert!(
            e.contains("\"no-such\"") && e.contains("halogen-2000"),
            "{e}"
        );
        let e = says(
            LIGHTS[2].0,
            2,
            Some(&json!({ FLASH: { "per_minute": 300 } })),
        );
        assert!(e.unwrap_err().contains("m7_flash.per_minute"));
    }

    /// Every file of the beams' folder is built in and read; one with a mistake is refused.
    #[test]
    fn every_beam_is_read() {
        let dir = concat!(env!("CARGO_MANIFEST_DIR"), "/../../assets/beams");
        let mut names: Vec<_> = (std::fs::read_dir(dir).unwrap())
            .map(|e| e.unwrap().file_name().into_string().unwrap())
            .collect();
        names.sort();
        assert_eq!(names, BEAMS.map(|(n, _)| format!("{n}.json")));
        for (name, text) in BEAMS {
            let b = beam(name).unwrap();
            for t in [&b.low, &b.high] {
                assert_eq!(t.shares.len(), t.across.len() * t.up.len(), "{name}");
                assert!(t.shares.iter().all(|s| *s <= 0.0) && t.shares.contains(&0.0));
            }
            for (from, to, field) in [
                ("\"across\": [-42", "\"across\": [42", "across"),
                ("\"up\": [-30, ", "\"up\": [", "low"),
                ("\"colour\": [1", "\"colour\": [7", "colour"),
            ] {
                assert!(text.contains(from), "{from}");
                let e = head_beam(name, &text.replacen(from, to, 1)).unwrap_err();
                assert_eq!(e.field, field, "{e}");
            }
        }
    }

    /// Under the last measured height, 5 degrees down, every beam goes on falling, all across.
    #[test]
    fn a_beam_falls_towards_the_car() {
        for (name, _) in BEAMS {
            let b = beam(name).unwrap();
            for (t, h) in [&b.low, &b.high]
                .iter()
                .flat_map(|t| [-20.0, 0.0, 20.0].map(|h| (t, h)))
            {
                assert!(t.cd(h, -14.0) < 0.6 * t.cd(h, -5.0), "{name} {h}");
            }
        }
    }

    /// The derived tungsten beams give what the rules ask of such a lamp [cd], but for what their
    /// halogen beams miss too: the test point on the soft edge of the cut-off (75 R) and, for the
    /// 1980s' lamp, the main beam's peak.
    #[test]
    fn the_tungsten_beams_meet_the_limits_their_halogen_beams_do() {
        for (name, peak) in [("tungsten-1960", 27_000.0), ("tungsten-1985", 25_000.0)] {
            let b = beam(name).unwrap();
            for (h, v, least) in [
                (1.72, -0.86, 5100.0),
                (-9.0, -1.72, 1250.0),
                (9.0, -1.72, 1250.0),
            ] {
                assert!(
                    b.low.cd(h, v) >= least,
                    "{name} {h} {v}: {}",
                    b.low.cd(h, v)
                );
            }
            assert!(b.low.cd(-3.43, 0.57) <= 350.0);
            assert!(b.high.peak >= peak);
            for (h, least) in [(2.5, 13_500.0), (5.0, 3400.0)] {
                assert!(
                    b.high.cd(h, 0.0) >= least && b.high.cd(-h, 0.0) >= least,
                    "{name} {h}"
                );
            }
        }
    }
}

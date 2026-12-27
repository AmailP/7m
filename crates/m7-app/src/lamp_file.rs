//! What the cars' lamps are like, as data: `assets/lamps.json`, built into the game: beams,
//! colours, the turn signals' rhythm. Where the lamps stand is each car's model file's
//! (`lamps::CarLamps`).
//!
//! `M7_LAMPS=FILE` reads another file in its place, to try figures without a build. A file
//! with a mistake is refused with its line and field and the built-in one is used.
//!
//! The headlamps' strengths are real ones, by the kind of bulb each car has (`bulbs`, `cars`), and
//! the night's one exposure (`dusk.rs`) does the rest. `eye` alone is no lamp's figure: how many
//! times stronger a beam is drawn at night, 1 where it is not given. What a figure rests on
//! stands beside it in the file (`basis`, `why`; not read).
//!
//! The dipped beam's cut-off 1 in 100 under the horizon is the usual aim, its rise of 15 degrees
//! to the right the European pattern; from a lamp 0.64 m up it meets a level road 64 m ahead. Its
//! widths, the main beam's shares and angles, and the glows are by eye. A cone's `share` is of the
//! lamp's peak (the dipped shape's own peak is 1.15, hence 0.87). The headlamps' colour is that of
//! 3200 K seen by a camera balanced for 4300 K (assumed). Signals flash 90 a minute (ECE Regulation
//! 48: 60 to 120); lit half the time, and the stalk's cam, are estimates.

use crate::cars::CarKind;
use crate::data_file::{self, join, key, FileError, Reader, Seg};
use bevy::prelude::LinearRgba;
use serde_json::Value;
use std::sync::OnceLock;

/// A cone of light of a headlamp.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Cone {
    /// Its peak, as a share of the lamp's.
    pub share: f32,
    /// [m]
    pub reach: f32,
    /// Its half angles [rad], full inside the first, nothing outside the second. The two equal
    /// mark the dipped beam for the shader.
    pub angles: [f32; 2],
    /// How far its axis dips and how far it turns outwards [rad].
    pub dip: f32,
    pub splay: f32,
    /// Whether it casts shadows, on a quality level that has any.
    pub shadows: bool,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Beam {
    /// How many times stronger than it is it is drawn at night.
    pub eye: f32,
    pub cones: Vec<Cone>,
}

/// A headlamp's peaks by its bulb [cd].
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Bulb {
    pub low: f32,
    pub high: f32,
}

/// The red lamps' light on the road, both together.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Rear {
    /// [cd]
    pub tail: f32,
    pub stop: f32,
    pub reach: f32,
    pub angles: [f32; 2],
    pub dip: f32,
    /// The brake pedal's travel that lights the stop lamps, as a share.
    pub brake: f32,
}

/// The lit faces' colours, as drawn.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Glows {
    pub head: LinearRgba,
    pub tail: LinearRgba,
    pub stop: LinearRgba,
    pub turn: LinearRgba,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Signal {
    /// Flashes a second.
    pub hz: f32,
    /// The lit share of each, at its start.
    pub lit: f32,
    /// The stalk's cam, on the steering wheel's own angle [deg]: turned `set` into the bend it
    /// is set, and back within `free` it lets the stalk go.
    pub set: f32,
    pub free: f32,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Lamps {
    /// Each car's bulbs, in `CarKind::ALL`'s order.
    bulbs: Vec<Bulb>,
    pub low: Beam,
    /// The dipped beam's shape: the constants `dipped_beam.wesl` reads.
    pub shape: String,
    pub high: Beam,
    pub rear: Rear,
    pub head_colour: LinearRgba,
    pub rear_colour: LinearRgba,
    pub glow: Glows,
    pub signal: Signal,
}

impl Lamps {
    pub fn bulb(&self, kind: CarKind) -> Bulb {
        let i = CarKind::ALL.iter().position(|k| *k == kind);
        self.bulbs[i.expect("every kind is in ALL")]
    }
}

const FILE: &str = "assets/lamps.json";
const TEXT: &str = include_str!("../../../assets/lamps.json");

/// The lamps' figures.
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

    fn num(&self, k: &str) -> Result<f32, FileError> {
        let p = self.part(k)?;
        Ok(self.r.num(p.v, &p.path)? as f32)
    }

    fn above(&self, k: &str) -> Result<f32, FileError> {
        let p = self.part(k)?;
        Ok(self.r.positive(p.v, &p.path)? as f32)
    }

    fn rad(&self, k: &str) -> Result<f32, FileError> {
        self.num(k).map(f32::to_radians)
    }

    fn nums<const N: usize>(&self, k: &str) -> Result<[f32; N], FileError> {
        let p = self.part(k)?;
        let a = self.r.arr(p.v, &p.path)?;
        let n = (a.iter().enumerate())
            .map(|(i, x)| self.r.num(x, &join(&p.path, Seg::Idx(i))).map(|x| x as f32))
            .collect::<Result<Vec<_>, _>>()?;
        n.try_into()
            .map_err(|_| self.r.err(&p.path, format!("should be {N} numbers")))
    }

    /// Two half angles, the first no wider than the second [deg].
    fn angles(&self) -> Result<[f32; 2], FileError> {
        let [a, b] = self.nums("angles")?;
        if 0.0 <= a && a <= b && 0.0 < b && b < 90.0 {
            return Ok([a.to_radians(), b.to_radians()]);
        }
        let p = self.part("angles")?.path;
        Err(self.r.err(
            &p,
            "should be two half angles, 0 to 90 degrees, the inner first".into(),
        ))
    }

    fn colour(&self, k: &str) -> Result<LinearRgba, FileError> {
        let [r, g, b] = self.nums(k)?;
        Ok(LinearRgba::rgb(r, g, b))
    }

    fn beam(&self) -> Result<Beam, FileError> {
        let all = self.part("cones")?;
        let list = self.r.arr(all.v, &all.path)?;
        if list.is_empty() {
            return Err(self.r.err(&all.path, "should have a cone".into()));
        }
        let cone = |(i, v)| {
            let path = join(&all.path, Seg::Idx(i));
            let c = At { r: self.r, v, path };
            Ok(Cone {
                share: c.above("share")?,
                reach: c.above("reach")?,
                angles: c.angles()?,
                dip: c.rad("dip")?,
                splay: c.rad("splay")?,
                shadows: c.r.bool_or(c.v, &c.path, "shadows", false)?,
            })
        };
        Ok(Beam {
            eye: self
                .r
                .opt(self.v, "eye")
                .map_or(Ok(1.0), |_| self.above("eye"))?,
            cones: list
                .iter()
                .enumerate()
                .map(cone)
                .collect::<Result<_, _>>()?,
        })
    }

    /// The shape's figures as the shader's constants.
    fn shape(&self) -> Result<String, FileError> {
        let (bright, spread) = (self.part("bright")?, self.part("spread")?);
        let [e0, e1] = self.nums("edge")?;
        let [s0, s1] = self.nums("sides")?;
        let ([h, v], [hw, vw]) = (bright.nums("at")?, bright.nums("width")?);
        let figures = [
            ("RISE", self.rad("rise")?.tan()),
            ("RISE_TO", self.num("rise_to")?),
            ("EDGE_0", e0),
            ("EDGE_1", e1),
            ("BRIGHT_H", h),
            ("BRIGHT_V", v),
            ("BRIGHT_WH", hw),
            ("BRIGHT_WV", vw),
            ("SPREAD", spread.num("share")?),
            ("SPREAD_W", spread.above("width")?),
            ("SPREAD_FALL", spread.above("fall")?),
            ("SIDE_0", s0),
            ("SIDE_1", s1),
        ];
        Ok(figures
            .iter()
            .map(|(n, x)| format!("const BEAM_{n}: f32 = {x:?};\n"))
            .collect())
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
    let (low, rear, light) = (all.part("low")?, all.part("rear")?, all.part("light")?);
    let (glow, signal) = (all.part("glow")?, all.part("signal")?);
    let (bulbs, cars) = (all.part("bulbs")?, all.part("cars")?);
    let bulb = |k: &CarKind| {
        let name = r.str(cars.v, &cars.path, k.key())?;
        let b = bulbs.part(name)?;
        Ok(Bulb {
            low: b.above("low")?,
            high: b.above("high")?,
        })
    };
    Ok(Lamps {
        bulbs: CarKind::ALL.iter().map(bulb).collect::<Result<_, _>>()?,
        low: low.beam()?,
        shape: low.part("shape")?.shape()?,
        high: all.part("high")?.beam()?,
        rear: Rear {
            tail: rear.above("tail")?,
            stop: rear.above("stop")?,
            reach: rear.above("reach")?,
            angles: rear.angles()?,
            dip: rear.rad("dip")?,
            brake: rear.num("brake")?,
        },
        head_colour: light.colour("head")?,
        rear_colour: light.colour("rear")?,
        glow: Glows {
            head: glow.colour("head")?,
            tail: glow.colour("tail")?,
            stop: glow.colour("stop")?,
            turn: glow.colour("turn")?,
        },
        signal: Signal {
            hz: signal.above("per_minute")? / 60.0,
            lit: signal.above("lit")?,
            set: signal.above("set")?,
            free: signal.above("free")?,
        },
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The built-in file is whole; the dipped beam alone carries the shader's mark; the
    /// signals are within the rules' 60 to 120 a minute.
    #[test]
    fn the_games_lamps_are_read() {
        let l = read(FILE, TEXT).unwrap();
        assert!(l.low.cones.iter().all(|c| c.angles[0] == c.angles[1]));
        assert!(l.high.cones.iter().all(|c| c.angles[0] < c.angles[1]));
        // Real strengths: nothing but the high beam's `eye` is laid on them.
        assert_eq!(l.low.eye, 1.0);
        let (old, new) = (l.bulb(CarKind::Piera), l.bulb(CarKind::Paciosa));
        assert!(old.low < new.low && old.high < new.high);
        assert!(!l.low.cones.is_empty() && !l.high.cones.is_empty());
        assert!((1.0..=2.0).contains(&l.signal.hz) && l.signal.free < l.signal.set);
        assert!(l.rear.stop > l.rear.tail);
        // The shader and the file name the same constants.
        let code = include_str!("dipped_beam.wesl");
        for line in l.shape.lines() {
            let name = line.split([' ', ':']).nth(1).unwrap();
            assert!(code.contains(name), "{name}");
        }
        for word in code.split(|c: char| !(c.is_alphanumeric() || c == '_')) {
            let known = l.shape.contains(&format!("const {word}:"));
            assert!(!word.starts_with("BEAM_") || known, "{word}");
        }
    }

    #[test]
    fn a_mistake_is_named_with_its_line_and_field() {
        for (from, to, field) in [
            ("\"reach\": 800", "\"reach\": -800", "high.cones[1].reach"),
            ("[4, 34]", "[34, 4]", "high.cones[2].angles"),
            ("\"rise\": 15, ", "", "low.shape"),
            ("\"bus\": \"tungsten\"", "\"bus\": \"gas\"", "bulbs"),
            ("[4, 1.1, 0.03]", "[4, 1.1]", "glow.turn"),
        ] {
            assert!(TEXT.contains(from), "{from}");
            let e = read("mine.json", &TEXT.replacen(from, to, 1)).unwrap_err();
            assert_eq!(e.field, field, "{e}");
            assert!(e.line > 1, "{e}");
        }
    }
}

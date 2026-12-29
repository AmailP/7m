//! The quality levels as data: `assets/quality.json`, built into the game. There is one
//! rendering pipeline; a level is one set of its settings (picture, shadows and lights, how
//! far each kind of thing is drawn) and has no code of its own. `quality::Preset` names the
//! levels and answers from here.
//!
//! `M7_QUALITY=FILE` reads another file in its place, to try settings without a build. A
//! file with a mistake is refused with its line and field (`data_file`) and the built-in
//! one is used.

use crate::data_file::{self, join, key, FileError, Reader, Seg};
use serde_json::Value;
use std::sync::OnceLock;

/// The sun's shadows.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Shadow {
    pub cascades: usize,
    /// The side of each cascade's map [px].
    pub size: usize,
    /// Where the first cascade ends [m].
    pub first: f32,
    /// How far from the camera shadows are drawn by the sun [m].
    pub distance: f32,
    /// How far by the moon, once it has the sun's place [m].
    pub by_moon: f32,
    pub casts: Casters,
}

impl Shadow {
    /// How far from the camera shadows are drawn now [m].
    pub fn reach(&self, dusk: crate::dusk::Dusk) -> f32 {
        if dusk.moon() { self.by_moon } else { self.distance }
    }
}

/// Whether a kind of thing casts the sun's shadow.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Cast {
    Never,
    /// While it is within so many metres of the camera.
    Within(f32),
    Always,
}

/// What casts the sun's shadow. What only lies on the ground (paving, paint, minor roads,
/// verges, water, the walls' masonry) and lamps never do (`stream::chunk_casts`).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Casters {
    pub ground: Cast,
    pub roads: Cast,
    /// Bridges, rails, barriers, the railway.
    pub structures: Cast,
    /// Buildings and walls.
    pub buildings: Cast,
    pub trees: Cast,
    pub props: Cast,
    pub parked: Cast,
}

/// How far from the camera each kind of thing is drawn [m]; `None`: to any distance.
#[derive(Clone, Debug, PartialEq)]
pub struct Reach {
    /// The scene is loaded within the first [m] of a car and dropped beyond the second.
    pub loaded: (f64, f64),
    pub trees: f32,
    pub props: f32,
    pub parked: f32,
    pub verges: f32,
    pub masonry: f32,
    /// Buildings and walls.
    pub buildings: f32,
    /// The minor roads' strips.
    pub minor_roads: Option<f32>,
}

/// One quality level's settings.
#[derive(Clone, Debug, PartialEq)]
pub struct Level {
    /// The most pixels the 3D views are drawn at together; `None`: the window's own.
    pub pixels: Option<u64>,
    /// Samples a pixel (1, 2 or 4).
    pub samples: u32,
    /// The setts' pattern: its size [texels for one 4.8 m period] and its samples along the
    /// steepest direction.
    pub setts: (usize, u16),
    pub smoke: usize,
    pub skid_marks: usize,
    /// The painted sky in place of the real one.
    pub painted_sky: bool,
    /// The sun's shadows under the real sky and [1] under the painted one.
    pub shadows: [Option<Shadow>; 2],
    pub reach: Reach,
    /// The scene is drawn in its near detail within this distance of the car a view follows
    /// [m], in its mid one beyond; `None`: near everywhere.
    pub near: Option<f32>,
    /// The practice lot, the start flags and boards in their lighter meshes.
    pub light_lot: bool,
}

/// The levels' names in the file, in `quality::Preset`'s order.
const NAMES: [&str; 3] = ["low", "medium", "high"];
const FILE: &str = "assets/quality.json";
const TEXT: &str = include_str!("../../../assets/quality.json");

/// The settings of the level numbered `i` (`quality::Preset`).
pub fn level(i: usize) -> &'static Level {
    static LEVELS: OnceLock<[Level; 3]> = OnceLock::new();
    &LEVELS.get_or_init(|| {
        if let Some(f) = std::env::var_os("M7_QUALITY").filter(|_| !cfg!(test)) {
            let name = f.to_string_lossy().into_owned();
            match std::fs::read_to_string(&f).map_err(|e| format!("{name}: {e}")).and_then(|t| read(&name, &t).map_err(|e| e.to_string())) {
                Ok(l) => return l,
                Err(e) => bevy::log::error!("quality: {e}; the built-in levels are used"),
            }
        }
        read(FILE, TEXT).unwrap_or_else(|e| panic!("{e}"))
    })[i]
}

/// The levels of a file's text.
fn read(file: &str, text: &str) -> Result<[Level; 3], FileError> {
    let v = data_file::parse(file, text)?;
    let r = Reader { file, text };
    let l = NAMES.iter().map(|n| read_level(&r, r.get(&v, &[], n)?, &[key(n)])).collect::<Result<Vec<_>, _>>()?;
    Ok(l.try_into().expect("a level for each name"))
}

/// The object `k` of `v`, with its path.
fn part<'v>(r: &Reader, v: &'v Value, path: &[Seg], k: &str) -> Result<(&'v Value, Vec<Seg>), FileError> {
    Ok((r.get(v, path, k)?, join(path, key(k))))
}

/// A number above 0.
fn above(r: &Reader, v: &Value, path: &[Seg], k: &str) -> Result<f64, FileError> {
    let (x, p) = part(r, v, path, k)?;
    r.positive(x, &p)
}

/// A number above 0, or null for no limit.
fn limit(r: &Reader, v: &Value, path: &[Seg], k: &str) -> Result<Option<f32>, FileError> {
    match r.get(v, path, k)? {
        Value::Null => Ok(None),
        _ => above(r, v, path, k).map(|x| Some(x as f32)),
    }
}

/// A whole number from 1, one of `of` if any are given.
fn count(r: &Reader, v: &Value, path: &[Seg], k: &str, of: &[usize]) -> Result<usize, FileError> {
    let (x, p) = part(r, v, path, k)?;
    let n = x.as_u64().filter(|n| *n > 0).ok_or_else(|| r.err(&p, "should be a whole number above 0".into()))? as usize;
    if of.is_empty() || of.contains(&n) {
        Ok(n)
    } else {
        Err(r.err(&p, format!("should be one of {of:?}, is {n}")))
    }
}

/// Always (`true`), never (`false`) or within so many metres.
fn cast(r: &Reader, v: &Value, path: &[Seg], k: &str) -> Result<Cast, FileError> {
    match r.get(v, path, k)? {
        Value::Bool(true) => Ok(Cast::Always),
        Value::Bool(false) => Ok(Cast::Never),
        Value::Number(_) => above(r, v, path, k).map(|x| Cast::Within(x as f32)),
        _ => Err(r.err(&join(path, key(k)), "should be true, false or a distance".into())),
    }
}

fn read_shadow(r: &Reader, v: &Value, path: &[Seg], k: &str) -> Result<Option<Shadow>, FileError> {
    let (s, p) = part(r, v, path, k)?;
    if s.is_null() {
        return Ok(None);
    }
    let (c, cp) = part(r, s, &p, "casts")?;
    let casts = |k: &str| cast(r, c, &cp, k);
    let out = Shadow {
        cascades: count(r, s, &p, "cascades", &[1, 2, 3, 4])?,
        size: count(r, s, &p, "size", &[512, 1024, 2048, 4096, 8192])?,
        first: above(r, s, &p, "first")? as f32,
        distance: above(r, s, &p, "reach")? as f32,
        by_moon: above(r, s, &p, "moon_reach")? as f32,
        casts: Casters {
            ground: casts("ground")?,
            roads: casts("roads")?,
            structures: casts("structures")?,
            buildings: casts("buildings")?,
            trees: casts("trees")?,
            props: casts("props")?,
            parked: casts("parked")?,
        },
    };
    for (field, far) in [("reach", out.distance), ("moon_reach", out.by_moon)] {
        if out.first >= far {
            return Err(r.err(&join(&p, key("first")), format!("should be below {field}, {far} m")));
        }
    }
    Ok(Some(out))
}

fn read_level(r: &Reader, v: &Value, path: &[Seg]) -> Result<Level, FileError> {
    let (pic, pp) = part(r, v, path, "picture")?;
    let (setts, sp) = part(r, pic, &pp, "setts")?;
    let (light, lp) = part(r, v, path, "light")?;
    let (shadows, shp) = part(r, light, &lp, "shadows")?;
    let (reach, rp) = part(r, v, path, "reach")?;
    let (px, pxp) = part(r, pic, &pp, "pixels")?;
    let pixels = match px {
        Value::Null => None,
        _ => match r.arr(px, &pxp)?.as_slice() {
            [w, h] => Some((r.positive(w, &pxp)? * r.positive(h, &pxp)?) as u64),
            _ => return Err(r.err(&pxp, "should be [width, height] or null".into())),
        },
    };
    let far = |v: &Value, p: &[Seg], k: &str| above(r, v, p, k).map(|x| x as f32);
    let loaded = (above(r, reach, &rp, "loaded")?, above(r, reach, &rp, "dropped")?);
    if loaded.1 <= loaded.0 {
        return Err(r.err(&join(&rp, key("dropped")), format!("should be over loaded, {} m", loaded.0)));
    }
    Ok(Level {
        pixels,
        samples: count(r, pic, &pp, "samples", &[1, 2, 4])? as u32,
        setts: (count(r, setts, &sp, "size", &[256, 512, 1024, 2048])?, count(r, setts, &sp, "samples", &[1, 2, 4, 8, 16])? as u16),
        smoke: count(r, pic, &pp, "smoke", &[])?,
        skid_marks: count(r, pic, &pp, "skid_marks", &[])?,
        painted_sky: match r.str(light, &lp, "sky")? {
            "painted" => true,
            "real" => false,
            other => return Err(r.err(&join(&lp, key("sky")), format!("\"{other}\" is not a sky (painted, real)"))),
        },
        shadows: [read_shadow(r, shadows, &shp, "real")?, read_shadow(r, shadows, &shp, "painted")?],
        near: limit(r, reach, &rp, "near")?,
        light_lot: match r.str(v, path, "lot")? {
            "mid" => true,
            "near" => false,
            other => return Err(r.err(&join(path, key("lot")), format!("\"{other}\" is not a detail (near, mid)"))),
        },
        reach: Reach {
            loaded,
            trees: far(reach, &rp, "trees")?,
            props: far(reach, &rp, "props")?,
            parked: far(reach, &rp, "parked")?,
            verges: far(reach, &rp, "verges")?,
            masonry: far(reach, &rp, "masonry")?,
            buildings: far(reach, &rp, "buildings")?,
            minor_roads: limit(r, reach, &rp, "minor_roads")?,
        },
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Shadows and lights are settings: any level takes any of them.
    #[test]
    fn a_level_takes_the_shadows_and_lights_its_file_gives() {
        let on = r#""real": { "cascades": 1, "size": 512, "first": 10, "reach": 40, "moon_reach": 20, "casts": { "ground": false, "roads": false, "structures": true, "buildings": 60, "trees": 30, "props": false, "parked": true } }"#;
        let text = TEXT.replacen(r#""real": null"#, on, 1).replacen(r#""sky": "painted""#, r#""sky": "real""#, 1);
        let l = read("try.json", &text).unwrap();
        let s = l[0].shadows[0].unwrap();
        assert_eq!((s.cascades, s.size, s.first, s.distance, s.by_moon), (1, 512, 10.0, 40.0, 20.0));
        assert_eq!((s.casts.trees, s.casts.props, s.casts.parked), (Cast::Within(30.0), Cast::Never, Cast::Always));
        assert!(l[0].shadows[1].is_none() && !l[0].painted_sky);
        assert_eq!(&l[1..], &read(FILE, TEXT).unwrap()[1..]);
    }

    /// A mistake is named with its line and field.
    #[test]
    fn a_wrong_setting_is_refused_by_name() {
        for (from, to, field) in [
            (r#""samples": 1, "setts""#, r#""samples": 3, "setts""#, "low.picture.samples"),
            (r#""first": 18"#, r#""first": 180"#, "medium.light.shadows.real.first"),
            (r#""moon_reach": 100"#, r#""moon_reach": 10"#, "medium.light.shadows.real.first"),
            (r#""sky": "real""#, r#""sky": "green""#, "medium.light.sky"),
            (r#""dropped": 550"#, r#""dropped": 350"#, "low.reach.dropped"),
            (r#""trees": 650"#, r#""trees": -1"#, "high.reach.trees"),
        ] {
            assert!(TEXT.contains(from), "{from}");
            let e = read("try.json", &TEXT.replacen(from, to, 1)).unwrap_err();
            assert_eq!(e.field, field);
            assert!(e.line > 1, "{e}");
        }
        let e = read("try.json", &TEXT.replacen(r#""roads": true"#, r#""road": true"#, 1)).unwrap_err();
        assert!(e.to_string().contains("roads"), "{e}");
    }
}

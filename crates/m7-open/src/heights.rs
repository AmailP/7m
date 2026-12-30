//! A file of heights, as metres above the sea at places on the earth ([`Tile`]): what the file
//! says of itself, with what the description of its source says where the file is silent. Where the
//! two disagree, or neither says it, the bake stops and names the file and what is missing.

use crate::geo::latlon_to_utm;
use crate::lidar::Files;
use crate::system::System;
use crate::tiff::{self, Head};
use m7_inputs::{Entry, Source};

/// The keys of a source's description this reads, for `m7_inputs::Takes`.
pub const KEYS: [&str; 7] = ["system", "heights", "heights_system", "scale", "offset", "nodata", "band"];
/// Between these lies every height of dry land [m]: the shore of the lowest lake is at about -430
/// and the highest top at 8,849 (rounded away from both). A number outside is none, whatever it is for.
const LAND: [f64; 2] = [-500.0, 9000.0];

/// Whether this can be a height of land [m].
pub fn is_land(h: f64) -> bool {
    h >= LAND[0] && h <= LAND[1]
}

/// A foot, and the older one of the United States' surveys [m]: both exact by definition.
const FOOT: f64 = 0.3048;
const US_FOOT: f64 = 1200.0 / 3937.0;

/// A file of heights whose numbers are not read yet.
pub struct Tile<'a> {
    pub path: &'a str,
    pub cols: usize,
    pub rows: usize,
    /// [`Head::place`].
    pub place: [f64; 6],
    pub system: System,
    band: usize,
    single: bool,
    /// The number that stands for no height; None where every pixel has one.
    nodata: Option<f64>,
    /// Metres are the number times this and plus that.
    scale: [f64; 2],
}

/// The UTM zone of a longitude [deg].
pub fn zone_of(lon: f64) -> u32 {
    ((lon + 180.0) / 6.0).floor() as u32 + 1
}

/// What a file and its source's description say of one thing: either, or both the same.
fn settled<T: PartialEq + std::fmt::Debug>(what: &str, file: Option<T>, described: Option<T>) -> Result<Option<T>, String> {
    match (file, described) {
        (Some(f), Some(d)) if f != d => Err(format!("{what}: the file says {f:?}, its source's description {d:?}")),
        (f, d) => Ok(f.or(d)),
    }
}

/// A unit of height by the names files give it [m].
fn unit(name: &str) -> Option<f64> {
    match name.to_ascii_lowercase().as_str() {
        "m" | "metre" | "metres" | "meter" | "meters" => Some(1.0),
        "ft" | "foot" | "feet" | "international foot" => Some(FOOT),
        "us-ft" | "ftus" | "us feet" | "us survey foot" => Some(US_FOOT),
        _ => None,
    }
}

/// The unit the file gives its heights: by name with its band, or by the register's number (4099).
fn unit_of(h: &Head, band: usize) -> Result<Option<f64>, String> {
    let name = h.says(band, "unittype").filter(|u| !u.is_empty());
    let name = name.map(|u| unit(u).ok_or(format!("heights in '{u}', a unit this baker does not know"))).transpose()?;
    let key = h.keys.get(&4099).filter(|k| **k != 0);
    let key = key.map(|k| match k {
        9001 => Ok(1.0),
        9002 => Ok(FOOT),
        9003 => Ok(US_FOOT),
        _ => Err(format!("heights in unit EPSG:{k}, which this baker does not know")),
    });
    match (name, key.transpose()?) {
        (Some(a), Some(b)) if a != b => Err("the file gives its heights two units".into()),
        (a, b) => Ok(a.or(b)),
    }
}

/// Whether the file counts its heights from the sea (true) or from the ellipsoid, by the register's
/// number (4096). Known here are the two geoids of the whole earth, in metres, and, as heights over
/// an ellipsoid, the numbers that GeoTIFF gives to ellipsoids and those of coordinates (degrees with
/// such a height, which writers put here too). The register has many more, some in feet and some
/// counted downwards: such a number stops the bake unless the description names it too
/// (`heights_system`), and then has the word on what it means.
fn from_sea(h: &Head, described: Option<u32>) -> Result<Option<bool>, String> {
    let file = h.keys.get(&4096).filter(|k| **k != 0).map(|k| *k as u32);
    match settled("the heights' EPSG code", file, described)? {
        Some(3855 | 5773) => Ok(Some(true)),
        Some(5001..=5033) => Ok(Some(false)),
        Some(k) if System::is_one(k) => Ok(Some(false)),
        Some(k) if described != Some(k) => Err(format!("heights of EPSG:{k}, which this baker does not know: they may be in feet or count downwards. Look it up and have the description say it (heights_system = {k}, heights = ...)")),
        _ => Ok(None),
    }
}

impl<'a> Tile<'a> {
    pub fn of(files: &Files<'a>, e: &'a Entry) -> Result<Tile<'a>, String> {
        let s = &files.inputs.sources()[e.source];
        tiff::head(&files.bytes(e)?).and_then(|h| Tile::with(&e.path, &h, s)).map_err(|x| format!("{}: {x}", e.path))
    }

    fn with(path: &'a str, h: &Head, s: &Source) -> Result<Tile<'a>, String> {
        let missing = |what: &str, key: &str| format!("neither the file nor the description of '{}' says {what} ({key} = ...)", s.name);
        let number = |key: &str| s.says(key).map(|v| v.parse::<f64>().ok().filter(|v| v.is_finite()).ok_or(format!("'{}': {key} = {v}: no number", s.name))).transpose();
        let whole = |key: &str| s.says(key).map(|v| v.parse::<u32>().map_err(|_| format!("'{}': {key} = {v}: no whole number", s.name))).transpose();

        let place = h.place.ok_or("the file does not say where its pixels lie")?;
        // (3072 a map's number, 2048 that of the degrees a map is made on or the file is in; 1024
        // which of the two it is; 32767 is "none of the register's")
        let code = |k: u16| match h.keys.get(&k).copied().unwrap_or(0) {
            0 => Ok(None),
            32767 => Err("coordinates of the file's own making, none of the register's: have it brought to one of those"),
            c => Ok(Some(c as u32)),
        };
        let file = match h.keys.get(&1024) {
            Some(1) => {
                // (the degrees its map is made on are to be such as this baker takes, too)
                h.keys.get(&2048).filter(|c| ![0, 32767].contains(*c)).map(|c| System::of(*c as u32)).transpose()?;
                code(3072)?
            }
            Some(2) => code(2048)?,
            None => code(3072)?.or(code(2048)?),
            Some(k) => return Err(format!("coordinates of model {k}, neither a map nor degrees")),
        };
        let system = settled("the coordinates' EPSG code", file, whole("system")?)?.ok_or_else(|| missing("which coordinates it is in", "system"))?;
        let system = System::of(system)?;
        // (3076 a map's unit, 2054 the degrees')
        let (length, angle) = (h.keys.get(&3076).unwrap_or(&9001), h.keys.get(&2054).unwrap_or(&9102));
        if matches!(system, System::Map(_)) && *length != 9001 || matches!(system, System::Degrees) && *angle != 9102 {
            return Err("its places are not in metres or in degrees".into());
        }

        let only = (h.bands == 1).then_some(1);
        let band = match whole("band")? {
            Some(b) => b as usize,
            None => only.ok_or_else(|| missing(&format!("which of its {} bands has the heights", h.bands), "band"))?,
        };
        if !(1..=h.bands).contains(&band) {
            return Err(format!("no band {band}, it has {}", h.bands));
        }
        let of_band = |role: &str| h.says(band, role).map(|v| v.parse::<f64>().map_err(|_| format!("{role} '{v}' is no number"))).transpose();
        // (a file that gives neither has its numbers as they are, as GDAL reads it)
        let scale = settled("scale", of_band("scale")?, number("scale")?)?.unwrap_or(1.0);
        let offset = settled("offset", of_band("offset")?, number("offset")?)?.unwrap_or(0.0);
        let none = if s.says("nodata") == Some("none") { Some(None) } else { number("nodata")?.map(Some) };
        let nodata = settled("no-data value", h.nodata.map(Some), none)?.ok_or_else(|| missing("which number stands for no height, or that every pixel has one", "nodata"))?;

        let said = s.says("heights").map(|v| {
            let of = v.split_once(" above the ").and_then(|(u, from)| Some((unit(u)?, match from { "sea" => true, "ellipsoid" => false, _ => return None })));
            of.ok_or(format!("'{}': heights = {v}: neither metres nor feet above the sea or the ellipsoid", s.name))
        });
        let said = said.transpose()?;
        let unit = settled("the heights' unit in metres", unit_of(h, band)?, said.map(|s| s.0))?.ok_or_else(|| missing("what its heights are measured in", "heights"))?;
        if !settled("heights from the sea", from_sea(h, whole("heights_system")?)?, said.map(|s| s.1))?.ok_or_else(|| missing("what its heights are measured from", "heights"))? {
            return Err("heights over the ellipsoid: this baker has no geoid to bring them to the sea's".into());
        }
        let t = Tile { path, cols: h.width, rows: h.height, place, system, band, single: h.single, nodata, scale: [scale * unit, offset * unit] };
        if !t.outline().iter().flatten().all(|v| v.is_finite()) {
            return Err("it lies nowhere on the earth in the coordinates it is said to be in".into());
        }
        Ok(t)
    }

    /// Where a place on its pixels, (0, 0) the middle of the first, lies in its coordinates.
    pub fn at(&self, col: f64, row: f64) -> [f64; 2] {
        let p = &self.place;
        [p[0] + p[1] * col + p[2] * row, p[3] + p[4] * col + p[5] * row]
    }

    /// The same as a latitude and longitude.
    pub fn latlon(&self, col: f64, row: f64) -> [f64; 2] {
        let p = self.at(col, row);
        self.system.latlon(p[0], p[1])
    }

    /// Its outline, every tenth of a side, as latitudes and longitudes.
    pub fn outline(&self) -> Vec<[f64; 2]> {
        let (w, h) = (self.cols as f64, self.rows as f64);
        let on = |n: usize, of: f64| of * n as f64 / 10.0 - 0.5;
        (0..=10).flat_map(|n| [[on(n, w), -0.5], [on(n, w), h - 0.5], [-0.5, on(n, h)], [w - 0.5, on(n, h)]]).map(|p| self.latlon(p[0], p[1])).collect()
    }

    /// A pixel's size at its middle [m]: along a row, and down a column.
    pub fn pixel(&self) -> [f64; 2] {
        let (c, r) = (self.cols as f64 / 2.0, self.rows as f64 / 2.0);
        let zone = zone_of(self.latlon(c, r)[1]);
        let at = |c: f64, r: f64| {
            let ll = self.latlon(c, r);
            latlon_to_utm(ll[0], ll[1], zone)
        };
        let far = |a: [f64; 2], b: [f64; 2]| (a[0] - b[0]).hypot(a[1] - b[1]);
        [far(at(c - 0.5, r), at(c + 0.5, r)), far(at(c, r - 0.5), at(c, r + 0.5))]
    }

    /// Its heights [m above the sea], row by row; NaN where it has none.
    pub fn heights(&self, files: &Files, e: &Entry) -> Result<Vec<f64>, String> {
        let named = |x: String| format!("{}: {x}", self.path);
        let mut all = tiff::band(&files.bytes(e)?, self.band).map_err(named)?;
        // (a file of 32-bit numbers may write its no-data value with more digits than they have)
        let none = |v: f64| v.is_nan() || self.nodata.is_some_and(|n| v == n || self.single && v == n as f32 as f64);
        for (n, v) in all.iter_mut().enumerate() {
            if none(*v) {
                if self.nodata.is_none() {
                    return Err(named(format!("no height at column {}, row {}, and it is said that every pixel has one", n % self.cols, n / self.cols)));
                }
                *v = f64::NAN;
                continue;
            }
            let h = *v * self.scale[0] + self.scale[1];
            if !(LAND[0]..=LAND[1]).contains(&h) {
                let says = self.nodata.map_or("it is said that every pixel has one".to_string(), |n| format!("the number that stands for none is {n}"));
                return Err(named(format!("{h} m at column {}, row {} is no height on land, and {says}", n % self.cols, n / self.cols)));
            }
            *v = h;
        }
        Ok(all)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::geo::{Tangent, FRAME_LEVEL};
    use crate::lidar::Dem;
    use crate::outside::{described_as, file, tagged, File, OWN, SEA};
    use crate::Sources;
    use m7_cells::s2cell::Cell;

    /// The hill of `tests/data/make.py`.
    fn hill(ll: [f64; 2]) -> f64 {
        let (e, n) = ((ll[1] - 11.5) * 77_500.0, (ll[0] - 46.0) * 111_150.0);
        300.0 + (-(e * e + n * n) / 3200.0).exp() + 0.004 * e
    }

    /// The input folder of one such file, its source described so.
    fn sources(name: &str, says: &[(&str, &str)]) -> Sources {
        let all: Vec<File> = vec![("hill/ground/a.tif".into(), file(name), OWN)];
        described_as(&all, &OWN.described(&[("ground", "hill/ground")], says))
    }

    fn frame() -> Tangent {
        Tangent::of_cell(Cell::of_latlon(46.0, 11.5, FRAME_LEVEL))
    }

    /// The ground of a file on a frame's nodes.
    fn ground(name: &str, says: &[(&str, &str)]) -> Result<Dem, String> {
        let s = sources(name, says);
        let r = s.regions()?.remove(0);
        Ok(r.read(&frame())?.dtm)
    }

    /// The nodes that lie `far` from the hill's middle at the most, as [x, z, height].
    fn nodes(d: &Dem, far: f64) -> Vec<[f64; 3]> {
        let c = frame().latlon_to_local(46.0, 11.5);
        let all = (0..d.h.len()).map(|n| [d.x0 + 2.0 * (n % d.nx) as f64, d.z0 + 2.0 * (n / d.nx) as f64, d.h[n]]);
        all.filter(|p| (p[0] - c[0]).abs().max((p[1] - c[1]).abs()) <= far).collect()
    }

    #[test]
    fn however_its_numbers_are_stored_the_ground_is_the_same() {
        let plain = ground("plain", &[SEA]).unwrap();
        let mine = nodes(&plain, 22.0);
        assert!(mine.len() > 400 && mine.iter().all(|p| p[2].is_finite()));
        // (the corner no number stands for is a hole: 5 pixels by 4)
        assert!(plain.h.iter().filter(|h| h.is_nan()).count() >= 2 && plain.h.iter().all(|h| h.is_nan() || (299.0..302.0).contains(h)));
        for (name, says, step) in [
            ("f64-deflate-p3-tiles", &[SEA][..], 0.0),
            ("f32-lzw-p2", &[SEA][..], 0.0),
            ("f32-packbits", &[SEA][..], 0.0),
            ("f32-zstd-p3-tiles", &[SEA][..], 0.0),
            ("f32-zstd-p3-big-end", &[SEA][..], 0.0),
            ("i16-zstd-p2", &[SEA][..], 0.01),
            ("i16-zstd-p2-big-end", &[SEA][..], 0.01),
            ("u16-lzw-tiles", &[SEA][..], 0.01),
            ("i32-deflate-p2-bigtiff", &[SEA][..], 0.01),
            ("u32-big-end-bigtiff", &[SEA][..], 0.001),
            ("bands-together", &[SEA, ("band", "2")], 0.0),
            ("bands-apart", &[SEA, ("band", "2")], 0.0),
            ("middles", &[SEA][..], 0.0),
        ] {
            let d = ground(name, says).unwrap_or_else(|e| panic!("{name}: {e}"));
            assert_eq!((d.x0, d.z0, d.nx, d.nz), (plain.x0, plain.z0, plain.nx, plain.nz), "{name}");
            for (a, b) in d.h.iter().zip(&plain.h) {
                // (32-bit numbers hold these heights to 0.00002)
                assert!(a.is_nan() && b.is_nan() || (a - b).abs() <= step / 2.0 + 2e-5, "{name}: {a} for {b}");
            }
        }
    }

    #[test]
    fn wherever_its_file_places_it_the_hill_is_there() {
        for (name, says) in [
            ("plain", &[SEA][..]),
            ("turned", &[SEA][..]),
            ("equal-area", &[SEA][..]),
            ("conformal", &[SEA][..]),
            ("mercator-far-off", &[SEA][..]),
            ("degrees-wgs84", &[SEA][..]),
            ("degrees-etrs89", &[SEA][..]),
            ("half-metres-f64", &[SEA][..]),
            ("feet", &[("heights", "feet above the sea")]),
        ] {
            let d = ground(name, says).unwrap_or_else(|e| panic!("{name}: {e}"));
            let mine = nodes(&d, 18.0);
            assert!(mine.len() >= 300, "{name}: {}", mine.len());
            for p in mine {
                let there = hill(frame().local_to_latlon(p[0], p[1]));
                assert!((p[2] - there).abs() < 0.01, "{name}: {} for {there} at {p:?}", p[2]);
            }
        }
    }

    #[test]
    fn what_neither_the_file_nor_its_source_says_stops_the_bake_and_is_named() {
        let fault = |name: &str, says: &[(&str, &str)]| {
            let e = ground(name, says).err().unwrap_or_else(|| panic!("{name}, {says:?}: baked"));
            assert!(e.contains("hill/ground/a.tif: "), "{e}");
            e
        };
        assert!(fault("plain", &[]).contains("what its heights are measured in (heights = ...)"));
        assert!(fault("feet", &[]).contains("what its heights are measured from (heights = ...)"));
        assert!(fault("no-system", &[SEA][..]).contains("which coordinates it is in (system = ...)"));
        assert!(fault("bands-apart", &[SEA][..]).contains("which of its 3 bands has the heights (band = ...)"));
        assert!(fault("no-nodata", &[SEA][..]).contains("which number stands for no height, or that every pixel has one (nodata = ...)"));
        // Said by the description, it bakes to the same ground.
        let plain = nodes(&ground("plain", &[SEA]).unwrap(), 22.0);
        assert_eq!(nodes(&ground("no-system", &[SEA, ("system", "25832")]).unwrap(), 22.0), plain);
        assert_eq!(nodes(&ground("no-nodata", &[SEA, ("nodata", "-9999")]).unwrap(), 22.0), plain);
    }

    #[test]
    fn what_the_file_and_its_source_say_must_agree() {
        for (name, says, fault) in [
            ("feet", &[SEA][..], "the heights' unit in metres: the file says 0.3048, its source's description 1.0"),
            ("plain", &[SEA, ("system", "25833")], "the coordinates' EPSG code: the file says 25832, its source's description 25833"),
            ("plain", &[SEA, ("nodata", "0")], "no-data value: the file says Some(-9999.0)"),
            ("i16-zstd-p2", &[SEA, ("scale", "0.1")], "scale: the file says 0.01"),
            ("plain", &[("heights", "metres above the ellipsoid")], "no geoid"),
            ("plain", &[("heights", "yards above the sea")], "neither metres nor feet"),
            ("plain", &[SEA, ("band", "2")], "no band 2"),
            ("plain", &[SEA, ("scale", "small")], "no number"),
            ("plain", &[SEA, ("nodata", "none")], "no-data value"),
            ("no-nodata", &[SEA, ("nodata", "none")], "-9999 m at column 0, row 0 is no height on land"),
            ("ellipsoid", &[SEA], "heights from the sea: the file says false"),
            ("own-map", &[SEA, ("system", "25832")], "coordinates of the file's own making"),
            ("old-datum", &[SEA][..], "EPSG:3003: its datum"),
            ("wide", &[SEA][..], "pixels of 4.00 m by 4.00 m"),
            ("no-system", &[SEA, ("system", "4326")], "nowhere on the earth"),
        ] {
            let e = ground(name, says).err().unwrap_or_else(|| panic!("{name}, {says:?}: baked"));
            assert!(e.contains(fault), "{name}, {says:?}: {e}");
        }
    }

    #[test]
    fn a_pixel_without_a_height_is_one_the_file_may_have() {
        let heights = |b: Vec<u8>, none: &str| {
            let all: Vec<File> = vec![("hill/ground/a.tif".into(), b, OWN)];
            let s = described_as(&all, &OWN.described(&[("ground", "hill/ground")], &[SEA, ("nodata", none)]));
            let f = Files { inputs: &s.0, entries: s.0.entries().iter().collect() };
            Tile::of(&f, f.entries[0]).and_then(|t| t.heights(&f, f.entries[0]))
        };
        // Its only block left out.
        let zero = |tag: u16| (tag, 4, 1, vec![0; 4]);
        let empty = tagged(&[zero(273), zero(279), (42113, 0, 0, Vec::new())]);
        assert!(heights(empty.clone(), "-9999").unwrap().iter().all(|h| h.is_nan()));
        assert!(heights(empty, "none").unwrap_err().contains("no height at column 0, row 0, and it is said that every pixel has one"));
        // The value for none with more digits than 32 bits hold: all six pixels are 0.1.
        let mut b = tagged(&[(42113, 2, 4, b"0.1\0".to_vec())]);
        b[8..32].copy_from_slice(&[0.1f32; 6].map(f32::to_le_bytes).concat());
        assert!(heights(b, "0.1").unwrap().iter().all(|h| h.is_nan()));
    }

    #[test]
    fn what_a_file_says_of_its_heights_is_taken() {
        let h = |keys: &[(u16, u16)]| {
            let mut h = tiff::head(&file("plain")).unwrap();
            h.keys.extend(keys.iter().copied());
            h
        };
        let s = sources("plain", &[SEA]);
        let own = &s.0.sources()[0];
        let with = |keys: &[(u16, u16)]| Tile::with("a", &h(keys), own).map(|t| t.scale[0]);
        assert_eq!(with(&[(4096, 3855), (4099, 9001)]), Ok(1.0));
        for k in [5030, 4979, 4937, 4959] {
            assert!(with(&[(4096, k)]).unwrap_err().contains("heights from the sea: the file says false"), "{k}");
        }
        // The map's own degrees on an old datum.
        assert!(with(&[(2048, 4265)]).unwrap_err().contains("EPSG:4265: its datum"));
        assert!(with(&[(4099, 9003)]).unwrap_err().contains("the heights' unit"));
        assert!(with(&[(4099, 9095)]).unwrap_err().contains("EPSG:9095"));
        for (k, what) in [(6360, "feet"), (5715, "downwards"), (9989, "does not know"), (32767, "EPSG:32767")] {
            assert!(with(&[(4096, k)]).unwrap_err().contains(what), "{k}");
        }
        assert!(with(&[(2054, 9105)]).is_ok(), "(a map's degrees are not its own)");
        assert!(with(&[(1024, 2), (2048, 4326), (2054, 9105)]).unwrap_err().contains("not in metres or in degrees"));
        assert!(with(&[(3076, 9002)]).unwrap_err().contains("not in metres"));
        assert!(with(&[(1024, 3)]).unwrap_err().contains("neither a map nor degrees"));
        // A number the description names too.
        let feet = sources("plain", &[("heights", "us feet above the sea"), ("heights_system", "6360")]);
        assert_eq!(Tile::with("a", &h(&[(4096, 6360)]), &feet.0.sources()[0]).map(|t| t.scale[0]), Ok(US_FOOT));
        assert!(Tile::with("a", &h(&[(4096, 5703)]), &feet.0.sources()[0]).err().unwrap().contains("the heights' EPSG code: the file says 5703"));
        // Nothing described, all of it in the file.
        let bare = sources("plain", &[]);
        assert_eq!(Tile::with("a", &h(&[(4096, 5773), (4099, 9002)]), &bare.0.sources()[0]).map(|t| t.scale[0]), Ok(FOOT));
    }

    #[test]
    #[ignore = "reads the CC Baker's whole input folder, which git does not have (M7_FOR_OPEN)"]
    fn every_file_of_the_input_folder_has_its_place_and_its_heights() {
        let s = {
            let lists = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../packaging/inputs");
            Sources::open(std::path::Path::new(&std::env::var("M7_FOR_OPEN").expect("M7_FOR_OPEN: the folder")), &lists.join("open.txt"), &lists.join("open-sources.ron"), &lists.join("open-rules.ron")).unwrap()
        };
        let all = s.0.entries();
        let files = Files { inputs: &s.0, entries: all.iter().collect() };
        let made = crate::nodes::each(all.len(), |n| {
            let t = Tile::of(&files, &all[n])?;
            let h = t.heights(&files, &all[n])?;
            Ok::<_, String>((t.outline()[0], h.iter().filter(|h| h.is_nan()).count(), h.iter().copied().fold(f64::MAX, f64::min), h.iter().copied().fold(f64::MIN, f64::max)))
        });
        let mut by: std::collections::BTreeMap<(usize, &str), (usize, usize, f64, f64)> = Default::default();
        for (e, m) in all.iter().zip(made) {
            let (ll, holes, lo, hi) = m.unwrap();
            assert!(ll[0].is_finite());
            let b = by.entry((e.source, &e.role)).or_insert((0, 0, f64::MAX, f64::MIN));
            *b = (b.0 + 1, b.1 + holes, b.2.min(lo), b.3.max(hi));
        }
        for ((n, role), b) in by {
            println!("{} {role}: {} files, {} pixels without a height, {} to {} m", s.0.sources()[n].name, b.0, b.1, b.2, b.3);
        }
    }
}

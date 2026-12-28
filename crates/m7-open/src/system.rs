//! The coordinates a file's places are given in, by their number in the EPSG register: degrees,
//! or metres on a map (transverse Mercator with every UTM zone, Lambert's conformal and
//! equal-area ones), as latitudes and longitudes.
//!
//! The register is the `crs-definitions` crate's, the maps' formulas are `proj4rs`'s: a number of
//! the register needs no code here.
//!
//! **A SIMPLIFICATION**, as the bricks' own: WGS84, ETRS89 and every system the register gives with
//! no shift from WGS84 are one and the same. (ETRS89 and WGS84 part by less than a metre, as the
//! plates move; some of the others, such as those of North America and Australia, by one or two: from
//! general knowledge, not computed.) Any other system is refused.

use proj4rs::{transform::transform, Proj};

/// The maps whose formulas are used.
const MAPS: [&str; 4] = ["utm", "tmerc", "lcc", "laea"];

pub enum System {
    /// x is the longitude and y the latitude [deg].
    Degrees,
    /// x is east and y north [m]; the map, and degrees on its ellipsoid.
    Map(Box<[Proj; 2]>),
}

fn definition(epsg: u32) -> Option<crs_definitions::Def> {
    u16::try_from(epsg).ok().and_then(crs_definitions::from_code)
}

impl System {
    /// Whether this number of the register is one of coordinates, read here or not.
    pub fn is_one(epsg: u32) -> bool {
        definition(epsg).is_some()
    }

    pub fn of(epsg: u32) -> Result<System, String> {
        let known = definition(epsg).ok_or(format!("EPSG:{epsg}: no coordinates this baker's register knows"))?;
        let says: Vec<(&str, &str)> = known.proj4.split_whitespace().map(|w| w.trim_start_matches('+')).map(|w| w.split_once('=').unwrap_or((w, ""))).collect();
        let say = |k: &str| says.iter().find(|s| s.0 == k).map(|s| s.1);
        let unshifted = say("datum") == Some("WGS84") || say("towgs84").is_some_and(|t| t.split(',').all(|v| v.parse() == Ok(0.0)));
        if !unshifted || say("nadgrids").is_some() || say("pm").is_some() {
            return Err(format!("EPSG:{epsg}: its datum is neither WGS84 nor ETRS89, and the shift is not known well enough: have the file brought to one of them"));
        }
        // (some were withdrawn because they are wrong)
        if known.wkt.contains("(deprecated)") {
            return Err(format!("EPSG:{epsg}: withdrawn from the register: have the file name the one that replaced it"));
        }
        if known.wkt.contains("COMPD_CS") {
            return Err(format!("EPSG:{epsg}: a number for places and heights at once: have the file say each by its own"));
        }
        // (degrees with such a height as their third number)
        if known.wkt.contains("CS[ellipsoidal,3]") {
            return Err(format!("EPSG:{epsg}: heights over the ellipsoid: this baker has no geoid to bring them to the sea's"));
        }
        let map = say("proj").unwrap_or("");
        if map == "longlat" {
            return Ok(System::Degrees);
        }
        if !MAPS.contains(&map) || say("units") != Some("m") || say("axis").is_some() {
            return Err(format!("EPSG:{epsg}: '{}' is no map this baker reads (transverse Mercator, Lambert's conformal or equal-area, in metres)", known.proj4));
        }
        let shape: Vec<String> = says.iter().filter(|s| ["datum", "ellps", "towgs84"].contains(&s.0)).map(|s| format!("+{}={}", s.0, s.1)).collect();
        let proj = |t: &str| Proj::from_proj_string(t).map_err(|e| format!("EPSG:{epsg}: {e}"));
        Ok(System::Map(Box::new([proj(known.proj4)?, proj(&format!("+proj=longlat {}", shape.join(" ")))?])))
    }

    /// The latitude and longitude [deg] of a place; not finite where there is none.
    pub fn latlon(&self, x: f64, y: f64) -> [f64; 2] {
        let ll = match self {
            System::Degrees => [y, x],
            System::Map(m) => {
                let mut p = (x, y, 0.0);
                match transform(&m[0], &m[1], &mut p) {
                    Ok(()) => [p.1.to_degrees(), p.0.to_degrees()],
                    Err(_) => return [f64::NAN; 2],
                }
            }
        };
        if ll[0].abs() <= 90.0 && ll[1].abs() <= 180.0 { ll } else { [f64::NAN; 2] }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::geo::{latlon_to_utm, utm_to_latlon};

    #[test]
    fn a_map_gives_the_places_another_program_gives() {
        // (what GDAL 3.13's gdaltransform, with PROJ behind it, gives for the latitude and longitude)
        for (epsg, ll, x, y) in [
            (32633, [38.0, 14.2], 429761.579562564, 4206116.92474902),
            (25832, [45.9, 10.9], 647385.39663324, 5084692.13792846),
            (7791, [45.9, 10.9], 647385.39663324, 5084692.13792846),
            (3035, [45.9, 10.9], 4390931.46613937, 2532331.00599649),
            (2154, [46.5, 3.0], 700000.0, 6600000.0),
            (3812, [50.8, 4.4], 652203.089084067, 665505.845525014),
            (32733, [-30.0, 16.0], 596450.152566991, 6680793.77724329),
        ] {
            let got = System::of(epsg).unwrap().latlon(x, y);
            assert!((0..2).all(|k| (got[k] - ll[k]).abs() < 1e-9), "EPSG:{epsg}: {got:?}");
        }
        assert_eq!(System::of(4326).unwrap().latlon(14.2, 38.0), [38.0, 14.2]);
        assert_eq!(System::of(4258).unwrap().latlon(14.2, 38.0), [38.0, 14.2]);
        assert!(System::of(4326).unwrap().latlon(500_000.0, 4_200_000.0)[0].is_nan(), "metres are no degrees");
    }

    #[test]
    fn a_utm_zone_is_the_bricks_own() {
        for zone in 1..=60u32 {
            let s = System::of(32600 + zone).unwrap();
            let lon = zone as f64 * 6.0 - 183.0 + 2.7;
            let u = latlon_to_utm(44.3, lon, zone);
            let (a, b) = (s.latlon(u[0], u[1]), utm_to_latlon(u[0], u[1], zone));
            // (0.2 mm: the ellipsoids of WGS84 and ETRS89 differ in the last digits of their flattening)
            assert!((0..2).all(|k| (a[k] - b[k]).abs() < 2e-9), "zone {zone}: {a:?} {b:?}");
        }
    }

    #[test]
    fn what_cannot_be_placed_well_is_refused() {
        for (epsg, says) in [(3003, "datum"), (4265, "datum"), (23033, "datum"), (27700, "datum"), (4979, "ellipsoid"), (4937, "ellipsoid"), (3857, ""), (7423, "places and heights at once"), (5388, "withdrawn"), (32767, "register"), (900_913, "register"), (4978, "")] {
            assert!(System::of(epsg).err().unwrap().contains(says), "EPSG:{epsg}: {}", System::of(epsg).err().unwrap());
        }
    }
}

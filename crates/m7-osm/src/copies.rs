//! Whether a point given as ours is the map's: the check that keeps the map out of our own
//! set (`ours/`), where a shape is drawn on a photo or on the lidar or it is not there.

use crate::{Element, Features, Point};
use std::collections::HashMap;

/// Metres in 1e-7 degree of latitude (a sphere of 6,371 km: a third of a per cent off at
/// most, for distances of centimetres).
const UNIT_M: f64 = 6_371_000.0 * std::f64::consts::PI / 180.0 / crate::UNIT;

/// Of `ours` (latitude, longitude), each that lies within `reach` metres of a point of the
/// map: its place in the list, the nearest point's element and how far it is. A coordinate
/// written to a decimetre lies within 0.07 m of the one it was copied from. A copy that was
/// moved, or rounded further than `reach`, is not found.
pub fn copies<'a>(ours: &[[f64; 2]], map: &'a Features, reach: f64) -> Vec<(usize, &'a Element, f64)> {
    let side = reach / UNIT_M;
    // (squares of one reach of latitude and as many units of longitude, so of less ground)
    let square = |p: [f64; 2]| p.map(|v| (v / side).floor() as i64);
    let mut at: HashMap<[i64; 2], Vec<(Point, &Element)>> = HashMap::new();
    for e in &map.elements {
        for &p in e.lines.iter().flat_map(|l| &l.pts) {
            at.entry(square([p.lat as f64, p.lon as f64])).or_default().push((p, e));
        }
    }
    let mut out = Vec::new();
    for (n, o) in ours.iter().enumerate() {
        let o = o.map(|v| v * crate::UNIT);
        let east = (o[0] / crate::UNIT).to_radians().cos();
        let [a, b] = square(o);
        let wide = (1.0 / east).ceil() as i64;
        let best = (a - 1..=a + 1)
            .flat_map(|a| (b - wide..=b + wide).map(move |b| [a, b]))
            .filter_map(|s| at.get(&s))
            .flatten()
            .map(|(p, e)| (((p.lat as f64 - o[0]) * UNIT_M).hypot((p.lon as f64 - o[1]) * UNIT_M * east), *e))
            .min_by(|x, y| x.0.total_cmp(&y.0).then(x.1.key().cmp(&y.1.key())));
        out.extend(best.filter(|(d, _)| *d <= reach).map(|(d, e)| (n, e, d)));
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Line, Shape};

    #[test]
    fn a_copied_point_is_found_and_a_drawn_one_is_not() {
        let way = |id, pts: &[(i32, i32)]| Element { water: false, shape: Shape::Way, id, tags: Vec::new(), lines: vec![Line { role: String::new(), pts: pts.iter().map(|p| Point { lat: p.0, lon: p.1 }).collect() }] };
        let map = Features::of(vec![way(1, &[(380_391_234, 140_227_891), (380_392_000, 140_228_000)]), way(2, &[(380_391_244, 140_227_891)])]);
        // 1e-7 degree is 1.1 cm north and 0.88 cm east here.
        let ours = [
            [38.0391234, 14.0227891],  // the map's own
            [38.0391238, 14.0227897],  // the same, written to a decimetre
            [38.0391234, 14.0227902],  // 0.096 m east
            [38.0391234, 14.0227903],  // 0.105 m east
            [38.0391241, 14.0227891],  // between the two ways, nearer the second
            [38.0450000, 14.0300000],
        ];
        let got: Vec<(usize, u64)> = copies(&ours, &map, 0.1).iter().map(|c| (c.0, c.1.id)).collect();
        assert_eq!(got, [(0, 1), (1, 1), (2, 1), (4, 2)]);
        assert!(copies(&ours, &map, 0.1)[0].2 < 1e-6);
    }
}

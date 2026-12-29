//! The houses of an open technical map, as outlines.
//!
//! A file is text: its first line is [`m7_inputs::OUTLINES`] and the zone, then a line to a house: its code in the
//! source, a tab, and its corners in turn, `east north,east north,...` [m]. Which codes are houses is what the source's
//! description says ([`CODES`]); any other shape is passed over.

use crate::{Models, Region, Sources};
use m7_cells::object::LEVEL;
use m7_cells::outline::holds;
use m7_cells::s2cell::{xyz_of_latlon, Cell};
use m7_cells::s2frame::S2Frame;
use m7_open_format::{House, NODE};

/// The description's word for the codes of a source's houses, blanks between them.
pub const CODES: &str = "codes_of_houses";
/// The least middle height of what stands in an outline [m] (chosen: under a door's height). Lower, and nothing stood
/// there when the heights were measured.
const GONE: f64 = 1.0;

/// Less than this is no house but a slip of the drawing [m²] (chosen).
const SLIP: f64 = 1.0;

/// A house of a file: its source by its place among the inputs', and its corners on the unit sphere.
pub struct Drawn {
    source: usize,
    corners: Vec<[f64; 3]>,
}

/// The houses of these regions.
pub fn read(sources: &Sources, regions: &[&Region]) -> Result<Vec<Drawn>, String> {
    let mut out = Vec::new();
    for e in sources.0.entries().iter().filter(|e| e.role == "outlines" && regions.iter().any(|r| r.name == e.region())) {
        let bad = |n: usize, what: &str| format!("{}: line {}: {what}", e.path, n + 1);
        let codes = sources.0.sources()[e.source].says(CODES).ok_or(bad(0, "its source's description does not say which codes are houses"))?;
        let text = String::from_utf8(sources.0.bytes(&e.path)?).map_err(|_| bad(0, "no text"))?;
        let mut lines = text.lines().enumerate();
        let first = lines.next().and_then(|l| l.1.strip_prefix(m7_inputs::OUTLINES));
        let zone: u32 = first.and_then(|z| z.parse().ok()).filter(|z| (1..=60).contains(z)).ok_or(bad(0, "no UTM zone"))?;
        for (n, l) in lines {
            let (code, corners) = l.split_once('\t').ok_or(bad(n, "no code and corners"))?;
            if !codes.split_whitespace().any(|c| c == code) {
                continue;
            }
            let corner = |c: &str| {
                let (east, north) = c.split_once(' ')?;
                let [e, n] = [east, north].map(|v| v.parse::<f64>().ok().filter(|v| (0.0..1e7).contains(v)));
                let [lat, lon] = m7_cells::geo::utm_to_latlon(e?, n?, zone);
                Some(xyz_of_latlon(lat, lon))
            };
            let corners = corners.split(',').map(corner).collect::<Option<Vec<_>>>().ok_or(bad(n, "a corner that is no place"))?;
            out.push(Drawn { source: e.source, corners });
        }
    }
    Ok(out)
}

/// An outline in whole centimetres, counter-clockwise seen from above (z to the south), its last corner not its first;
/// empty below [`SLIP`].
fn whole(corners: impl Iterator<Item = [f64; 2]>) -> Vec<[i32; 2]> {
    let mut r: Vec<[i32; 2]> = corners.map(|p| p.map(|v| (v * 100.0).round() as i32)).collect();
    r.dedup();
    if r.len() > 1 && r.first() == r.last() {
        r.pop();
    }
    let twice: i64 = (0..r.len()).map(|i| (r[i], r[(i + 1) % r.len()])).map(|(a, b)| a[0] as i64 * b[1] as i64 - b[0] as i64 * a[1] as i64).sum();
    if (twice.abs() as f64) < 2.0 * SLIP * 1e4 {
        r.clear();
    }
    if twice > 0 {
        r.reverse();
    }
    r
}

/// The houses of brick `c`, sorted, with the bits of their sources, and how many outlines have nothing standing in them.
pub fn of_brick(all: &[Drawn], f: &S2Frame, c: Cell, m: &Models) -> (Vec<House>, u32, usize) {
    let (mut out, mut of, mut gone) = (Vec::new(), 0, 0);
    for d in all {
        // (a frame is good for its own side of the earth alone)
        if d.corners.iter().any(|p| (0..3).map(|k| p[k] * f.p0[k]).sum::<f64>() < 0.9) {
            continue;
        }
        let outline = whole(d.corners.iter().map(|p| f.local_of(*p)));
        if outline.len() < 3 {
            continue;
        }
        let side = |d: usize| outline.iter().fold([i32::MAX, i32::MIN], |b, p| [b[0].min(p[d]), b[1].max(p[d])]);
        let (x, z) = (side(0), side(1));
        let middle = [x, z].map(|b| (b[0] + (b[1] - b[0]) / 2) as f64 / 100.0);
        if f.cell(middle[0], middle[1], LEVEL) != c {
            continue;
        }
        let node = |v: f64| (v / NODE).round() as i64;
        let up = |i: i64, k: i64| m.at(i, k).map(|a| m.dsm.h[a] - m.dtm.h[a]).filter(|h| h.is_finite());
        let cm = |i: i64| (i * NODE as i64 * 100) as i32;
        let [i, k] = [x, z].map(|b| b.map(|v| node(v as f64 / 100.0)));
        let mut ups: Vec<f64> = (k[0]..=k[1]).flat_map(|k| (i[0]..=i[1]).map(move |i| (i, k))).filter(|(i, k)| holds(&outline, [cm(*i), cm(*k)])).filter_map(|(i, k)| up(i, k)).collect();
        if ups.is_empty() {
            ups.extend(up(node(middle[0]), node(middle[1])));
        }
        ups.sort_by(f64::total_cmp);
        let up = ups.get(ups.len() / 2).copied();
        if up.is_some_and(|h| h < GONE) {
            gone += 1;
            continue;
        }
        out.push(House { up: up.map_or(0, |h| (h * 10.0).round() as u32), outline });
        of |= crate::bit(d.source);
    }
    out.sort_by(|a, b| a.outline.cmp(&b.outline));
    out.dedup();
    (out, of, gone)
}

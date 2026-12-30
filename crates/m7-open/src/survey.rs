//! Ground where no lidar was flown: a surveyed map's heights (contours, spot heights, roads and
//! walls with a height at each corner), and the coarse model moved onto them.
//!
//! - **Which code of the map is what** is said in the source's description ([`KEYS`]), which field of its
//!   tables has the codes too; how the ground is made of them, by the rules ([`rules::Survey`]).
//! - **A slip of the map's is left out**: a height far from the ground that the contours alone make, and
//!   one beside a bridge, which is the deck's.
//! - **Between the heights** the coarse model keeps its shape: what is spread is how far it is moved,
//!   as a sheet held at the heights ([`sheet`]). Away from them the move fades, and then no ground is made.
//! - **Maps that meet make one ground together**, whichever comes first on the list.
//! - **Measured ground is never touched.** The made one is a layer of its own ([`Made`]), for the nodes
//!   without a measured height, and meets it at its edge.
//! - **The sea has no ground here either**: none is made where the coarse model lies at 0 all round.

use crate::coarse::Coarse;
use crate::geo::Tangent;
use crate::lidar::{hull, Dem, Files};
use crate::nodes::each;
use crate::rules;
use crate::shapes;
use crate::system::System;
use m7_open_format::{NODE, POSTS};
use std::collections::BTreeSet;

/// The keys of a source's description this reads, for `m7_inputs::Takes`, beside `system`, `heights`
/// and `nodata`: the field of its tables that has the codes, then the codes (blanks between) of its contours,
/// spot heights, roads, paths and walls, streams, houses and bridges. Of houses and bridges only the place is read.
pub const KEYS: [&str; 7] = ["codes_in", "contours", "spots", "built", "streams", "houses", "bridges"];

/// What a shape of the map is to its ground.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Is {
    Contour,
    Spot,
    Built,
    Stream,
    House,
    Bridge,
}
const EACH: [Is; 6] = [Is::Contour, Is::Spot, Is::Built, Is::Stream, Is::House, Is::Bridge];

/// A line of the map, or a point: latitude, longitude [deg] and height [m] (NaN: none) of its corners.
struct Line {
    is: Is,
    pts: Vec<[f64; 3]>,
}

/// What a surveyed map has of a region.
pub struct Survey {
    lines: Vec<Line>,
    /// The codes of its description that no shape of its files has, each with its key.
    pub unused: Vec<(String, &'static str)>,
}

impl Survey {
    /// The map in these files, each `.shp` with the `.dbf` of its name, and of each file the box its heights lie in.
    pub fn of<'a>(files: &Files<'a>) -> Result<(Survey, Vec<(&'a str, [f64; 4])>), String> {
        let s = &files.inputs.sources()[files.entries[0].source];
        let need = |key: &str| s.says(key).ok_or(format!("'{}': a surveyed map, and its description does not say {key}", s.name));
        if need("heights")? != "metres above the sea" {
            return Err(format!("'{}': heights in '{}': of a surveyed map this baker reads metres above the sea", s.name, need("heights")?));
        }
        if let Some(key) = ["heights_system", "scale", "offset", "band"].iter().find(|k| s.says(k).is_some()) {
            return Err(format!("'{}': {key}: a surveyed map's heights are taken as they are, in metres above the sea", s.name));
        }
        let system = need("system")?;
        let system = System::of(system.parse().map_err(|_| format!("'{}': system = {system}: no whole number", s.name))?)?;
        let none = need("nodata")?;
        let none = if none == "none" { None } else { Some(none.parse::<f64>().map_err(|_| format!("'{}': nodata = {none}: no number", s.name))?) };
        let field = need(KEYS[0])?;
        let mut codes: Vec<(&str, Is)> = Vec::new();
        for (key, is) in KEYS[1..].iter().zip(EACH) {
            for code in s.says(key).unwrap_or("").split_whitespace() {
                if codes.iter().any(|c| c.0 == code) {
                    return Err(format!("'{}': code {code} is said to be two things", s.name));
                }
                codes.push((code, is));
            }
        }
        if !codes.iter().any(|c| c.1 == Is::Contour) {
            return Err(format!("'{}': a surveyed map, and its description does not say which codes are contours: its other heights are held to them", s.name));
        }
        let (mut lines, mut boxes, mut seen) = (Vec::new(), Vec::new(), BTreeSet::new());
        for e in files.entries.iter().copied() {
            let Some(stem) = e.path.strip_suffix(".shp") else {
                let whole = e.path.strip_suffix(".dbf").is_some_and(|p| files.entries.iter().any(|f| f.path.strip_suffix(".shp") == Some(p)));
                if whole {
                    continue;
                }
                return Err(format!("{}: neither shapes (.shp) nor the table (.dbf) of some beside it", e.path));
            };
            let table = files.entries.iter().find(|f| f.path.strip_suffix(".dbf") == Some(stem)).ok_or(format!("{}: no table ({stem}.dbf) says what its shapes are", e.path))?;
            let of = shapes::column(&files.bytes(table)?, field).map_err(|x| format!("{}: {x}", table.path))?;
            let all = shapes::shapes(&files.bytes(e)?).map_err(|x| format!("{}: {x}", e.path))?;
            if all.len() != of.len() {
                return Err(format!("{}: {} shapes, {} rows in their table", e.path, all.len(), of.len()));
            }
            let first = lines.len();
            for (parts, code) in all.into_iter().zip(of) {
                let Some(&(code, is)) = codes.iter().find(|c| c.0 == code) else { continue };
                seen.insert(code);
                for part in parts {
                    // (of a house and a bridge only the place is read)
                    let height = |z: f64| is.has_height() && Some(z) != none && !z.is_nan();
                    if let Some(p) = part.iter().find(|p| height(p[2]) && !crate::heights::is_land(p[2])) {
                        return Err(format!("{}: a height of {} m, which no land has: its unit is another, or it stands for none (nodata)", e.path, p[2]));
                    }
                    let place = |[x, y, z]: [f64; 3]| {
                        let ll = system.latlon(x, y);
                        [ll[0], ll[1], if height(z) { z } else { f64::NAN }]
                    };
                    let pts: Vec<[f64; 3]> = part.into_iter().map(place).collect();
                    if pts.iter().any(|p| p[0].is_nan()) {
                        return Err(format!("{}: a corner that lies nowhere in the coordinates its description gives", e.path));
                    }
                    lines.push(Line { is, pts });
                }
            }
            let b = hull(places(&lines[first..]));
            if b[0] <= b[2] {
                boxes.push((e.path.as_str(), b));
            }
        }
        if !lines.iter().any(|l| l.is == Is::Contour && l.pts.iter().any(|p| p[2].is_finite())) {
            return Err(format!("'{}': no contour with a height in its files", s.name));
        }
        let key = |is: Is| KEYS[1 + EACH.iter().position(|e| *e == is).unwrap()];
        let unused = codes.iter().filter(|c| !seen.contains(c.0)).map(|c| (c.0.to_string(), key(c.1))).collect();
        Ok((Survey { lines, unused }, boxes))
    }

    /// Where it has heights: latitudes and longitudes [deg].
    pub fn places(&self) -> Vec<[f64; 2]> {
        places(&self.lines).collect()
    }
}

/// Where these lines have heights: latitudes and longitudes [deg].
fn places(lines: &[Line]) -> impl Iterator<Item = [f64; 2]> + '_ {
    lines.iter().filter(|l| l.is.has_height()).flat_map(|l| l.pts.iter().filter(|p| p[2].is_finite())).map(|p| [p[0], p[1]])
}

impl Made {
    /// The height it has at a place in the measured grid, `nx` nodes wide, and what that is from.
    pub fn at(&self, a: usize, nx: usize) -> Option<(f64, u32)> {
        let (i, k) = ((a % nx).checked_sub(self.i)?, (a / nx).checked_sub(self.k)?);
        let n = (i < self.dem.nx && k < self.dem.nz).then(|| k * self.dem.nx + i)?;
        Some((self.dem.h[n], self.whose[n])).filter(|h| !h.0.is_nan())
    }
}

impl Is {
    fn has_height(self) -> bool {
        !matches!(self, Is::House | Is::Bridge)
    }
}

/// The made ground on the nodes of a piece of a frame, and what each height is from (as `Models::whose`).
pub struct Made {
    pub dem: Dem,
    pub whose: Vec<u32>,
    /// Where the piece's node (0, 0) lies in the measured grid.
    pub i: usize,
    pub k: usize,
}

/// A piece of a grid.
struct Piece {
    nx: usize,
    nz: usize,
}

/// A place in a piece's grid [nodes], and a height.
type At = [f64; 3];

impl Piece {
    /// The node nearest to a place, if it is in the piece.
    fn node(&self, p: &At) -> Option<usize> {
        let (i, k) = ((p[0] + 0.5).floor(), (p[1] + 0.5).floor());
        (i >= 0.0 && k >= 0.0 && i < self.nx as f64 && k < self.nz as f64).then(|| k as usize * self.nx + i as usize)
    }

    /// The value between the nodes; NaN outside, and beside a node without one.
    fn between(&self, v: &[f64], p: &At) -> f64 {
        if !(p[0] >= 0.0 && p[1] >= 0.0 && p[0] < (self.nx - 1) as f64 && p[1] < (self.nz - 1) as f64) {
            return f64::NAN;
        }
        let (i, k) = (p[0] as usize, p[1] as usize);
        let (a, b, n) = (p[0] - i as f64, p[1] - k as f64, k * self.nx + i);
        (v[n] * (1.0 - a) + v[n + 1] * a) * (1.0 - b) + (v[n + self.nx] * (1.0 - a) + v[n + self.nx + 1] * a) * b
    }

    /// How far each node is from the nearest of these [m].
    fn far(&self, from: impl Iterator<Item = usize>) -> Vec<f32> {
        let near = self.nearest(from);
        near.iter().enumerate().map(|(n, &m)| if m == NOWHERE { f32::INFINITY } else { self.apart(n, m as usize) as f32 }).collect()
    }

    fn apart(&self, a: usize, b: usize) -> f64 {
        let d = |a: usize, b: usize| (a as f64 - b as f64) * NODE;
        d(a % self.nx, b % self.nx).hypot(d(a / self.nx, b / self.nx))
    }

    /// The nearest of some nodes to each node ([`NOWHERE`]: there are none): each node asks those beside
    /// it, down the grid and up again. (Now and then a node keeps one that is farther than the nearest
    /// by a part of a node.)
    fn nearest(&self, from: impl Iterator<Item = usize>) -> Vec<u32> {
        let (nx, nz) = (self.nx as i64, self.nz as i64);
        let mut near = vec![NOWHERE; self.nx * self.nz];
        from.for_each(|n| near[n] = n as u32);
        let ask = |near: &mut Vec<u32>, i: i64, k: i64, beside: &[(i64, i64)]| {
            let n = (k * nx + i) as usize;
            let far = |m: u32| (m as i64 % nx - i).pow(2) + (m as i64 / nx - k).pow(2);
            let mut have = if near[n] == NOWHERE { i64::MAX } else { far(near[n]) };
            if have == 0 {
                return;
            }
            for (a, b) in beside {
                let (x, z) = (i + a, k + b);
                if x < 0 || z < 0 || x >= nx || z >= nz {
                    continue;
                }
                let m = near[(z * nx + x) as usize];
                if m != NOWHERE && m != near[n] && far(m) < have {
                    have = far(m);
                    near[n] = m;
                }
            }
        };
        for (rows, way) in [((0..nz).collect::<Vec<_>>(), -1), ((0..nz).rev().collect(), 1)] {
            for k in rows {
                (0..nx).for_each(|i| ask(&mut near, i, k, &[(-1, way), (0, way), (1, way), (-1, 0)]));
                (0..nx).rev().for_each(|i| ask(&mut near, i, k, &[(1, 0)]));
            }
        }
        near
    }
}
const NOWHERE: u32 = u32::MAX;

/// From 1 at `a` and nearer down to 0 at `b` and farther.
fn fade(v: f64, a: f64, b: f64) -> f64 {
    if b > a { ((b - v) / (b - a)).clamp(0.0, 1.0) } else { (v <= a) as u8 as f64 }
}

/// Turns of the relaxation at each size of the grid (chosen: with the coarser grid's answer to
/// start from, more of them move the ground by less than its heights are off).
const TURNS: usize = 24;
/// How far past the mean of its neighbours a node is moved each turn (as in `holes.rs`).
const PAST: f64 = 1.6;

/// The surface a sheet takes that is held at the nodes with a value (NaN: free): each free node the mean
/// of the four beside it, nearly ([`TURNS`]). Found on grids of half as many nodes a side each, the coarsest first.
fn sheet(nx: usize, nz: usize, held: &[f64]) -> Vec<f64> {
    let (cx, cz) = (nx.div_ceil(2), nz.div_ceil(2));
    let mut v = if nx.max(nz) <= 2 {
        let all: Vec<f64> = held.iter().copied().filter(|h| !h.is_nan()).collect();
        vec![if all.is_empty() { 0.0 } else { all.iter().sum::<f64>() / all.len() as f64 }; nx * nz]
    } else {
        let (mut sum, mut many) = (vec![0.0; cx * cz], vec![0u32; cx * cz]);
        for (n, h) in held.iter().enumerate().filter(|(_, h)| !h.is_nan()) {
            let to = n / nx / 2 * cx + n % nx / 2;
            sum[to] += h;
            many[to] += 1;
        }
        let coarser: Vec<f64> = sum.iter().zip(&many).map(|(s, &m)| if m == 0 { f64::NAN } else { s / m as f64 }).collect();
        let c = sheet(cx, cz, &coarser);
        // (a coarse node's middle lies between its four: three parts of the nearest and one of the next)
        let part = |n: usize, of: usize| (n / 2, if n % 2 == 0 { (n / 2).saturating_sub(1) } else { (n / 2 + 1).min(of - 1) });
        let row = |k: usize| {
            let (a, b) = part(k, cz);
            (0..nx).map(|i| {
                let (p, q) = part(i, cx);
                let at = |k: usize| 0.75 * c[k * cx + p] + 0.25 * c[k * cx + q];
                0.75 * at(a) + 0.25 * at(b)
            }).collect::<Vec<_>>()
        };
        (0..nz).flat_map(row).collect()
    };
    for (v, h) in v.iter_mut().zip(held).filter(|(_, h)| !h.is_nan()) {
        *v = *h;
    }
    for turn in 0..2 * TURNS {
        for k in 0..nz {
            for i in ((k + turn) % 2..nx).step_by(2) {
                let n = k * nx + i;
                if !held[n].is_nan() {
                    continue;
                }
                let (mut sum, mut many) = (0.0, 0.0);
                for (there, m) in [(k > 0, n.wrapping_sub(nx)), (i > 0, n.wrapping_sub(1)), (i + 1 < nx, n + 1), (k + 1 < nz, n + nx)] {
                    if there {
                        sum += v[m];
                        many += 1.0;
                    }
                }
                v[n] += PAST * (sum / many - v[n]);
            }
        }
    }
    v
}

/// The means of the values that fell on each node; NaN where none did. (Summed from the least up: the
/// order the files are listed in has no say.)
fn means(n: usize, all: impl Iterator<Item = (usize, f64)>) -> Vec<f64> {
    let mut all: Vec<(usize, f64)> = all.collect();
    all.sort_unstable_by(|a, b| a.0.cmp(&b.0).then(a.1.total_cmp(&b.1)));
    let mut out = vec![f64::NAN; n];
    for of in all.chunk_by(|a, b| a.0 == b.0) {
        out[of[0].0] = of.iter().map(|v| v.1).sum::<f64>() / of.len() as f64;
    }
    out
}

/// A line's places in the piece (and a node or two round it), a node or less apart, its corners among them;
/// no height between two corners of which one has none.
fn along(p: &Piece, pts: &[At]) -> Vec<At> {
    let mut out = Vec::new();
    for w in pts.windows(2) {
        let by = [0, 1, 2].map(|d| w[1][d] - w[0][d]);
        let many = by[0].hypot(by[1]).ceil().max(1.0);
        // (which of them lie in the piece: a corner far off costs nothing)
        let (mut a, mut b) = (0.0f64, many - 1.0);
        for (d, end) in [(0, p.nx), (1, p.nz)] {
            let at = |v: f64| (v - w[0][d]) / by[d] * many;
            if by[d] != 0.0 {
                let (s, t) = (at(-1.0), at(end as f64));
                (a, b) = (a.max(s.min(t).floor()), b.min(s.max(t).ceil()));
            } else if !(-1.0..=end as f64).contains(&w[0][d]) {
                b = -1.0;
            }
        }
        if a <= b {
            out.extend((a as u64..=b as u64).map(|m| if m == 0 { w[0] } else { [0, 1, 2].map(|d| w[0][d] + by[d] * m as f64 / many) }));
        }
    }
    out.extend(pts.last());
    out
}

/// The nodes inside an outline that closes (a line that does not has none); a court counts as the inside.
fn inside(p: &Piece, pts: &[At]) -> Vec<usize> {
    let mut out = Vec::new();
    if pts.len() < 4 || pts[0][..2] != pts[pts.len() - 1][..2] {
        return out;
    }
    let b = hull(pts.iter().map(|p| [p[0], p[1]]));
    let ends = |a: f64, b: f64, n: usize| a.ceil().clamp(0.0, n as f64) as usize..(b.floor() + 1.0).clamp(0.0, n as f64) as usize;
    for k in ends(b[1], b[3], p.nz) {
        let z = k as f64;
        let mut over: Vec<f64> = pts.windows(2).filter(|w| (w[0][1] <= z) != (w[1][1] <= z)).map(|w| w[0][0] + (w[1][0] - w[0][0]) * (z - w[0][1]) / (w[1][1] - w[0][1])).collect();
        over.sort_by(f64::total_cmp);
        out.extend(over.chunks_exact(2).flat_map(|x| ends(x[0], x[1], p.nx)).map(|i| k * p.nx + i));
    }
    out
}

/// The coarse model at each node of a piece whose node (0, 0) is the frame's `at` [m], on the straight
/// line between its posts; NaN where one is missing, and where all four lie at 0, the level it gives the sea.
fn coarse_ground(p: &Piece, at: (i64, i64), frame: &Tangent, coarse: &Coarse) -> Vec<f64> {
    each(p.nz, |k| {
        (0..p.nx).map(|i| {
            let ll = frame.local_to_latlon((at.0 + i as i64) as f64 * NODE, (at.1 + k as i64) as f64 * NODE).map(|v| v * POSTS);
            let (a, b) = (ll[0].floor(), ll[1].floor());
            let (y, x) = (ll[0] - a, ll[1] - b);
            let mut h = [0.0; 4];
            for (n, h) in h.iter_mut().enumerate() {
                *h = coarse.post(a as i64 + n as i64 / 2, b as i64 + n as i64 % 2).unwrap_or(f64::NAN);
            }
            if h == [0.0; 4] { f64::NAN } else { (h[0] * (1.0 - x) + h[1] * x) * (1.0 - y) + (h[2] * (1.0 - x) + h[3] * x) * y }
        }).collect::<Vec<_>>()
    }).concat()
}

/// How many nodes past the maps' heights ground can be made.
pub fn reach(r: &rules::Survey) -> i64 {
    (r.gone_m / NODE).ceil() as i64 + 1
}

/// A surveyed map: its region's name, what it says, its source's bit.
pub type Map<'a> = (&'a str, &'a Survey, u32);

/// The ground that maps make together round `measured` heights, whose node (0, 0) is the frame's node `at`: for
/// the nodes that have none. `whose` is what gave each measured height, `posts` the coarse model's bit. Which map
/// comes first has no say.
pub fn made(maps: &[Map], r: &rules::Survey, measured: &Dem, whose: &[u32], at: (i64, i64), frame: &Tangent, coarse: &Coarse, posts: u32) -> Result<Made, String> {
    // [nodes of the frame]
    let local = |p: &[f64; 3]| {
        let l = frame.latlon_to_local(p[0], p[1]);
        [l[0] / NODE, l[1] / NODE, p[2]]
    };
    let mut lines: Vec<(Is, usize, Vec<At>)> = maps.iter().enumerate().flat_map(|(n, m)| m.1.lines.iter().map(move |l| (l.is, n, l.pts.iter().map(local).collect()))).collect();
    // The piece of the grid that ground is made in, and what lies on it from its own corner.
    let round = hull(lines.iter().filter(|l| l.0.has_height()).flat_map(|l| &l.2).filter(|p| p[2].is_finite()).map(|p| [p[0], p[1]]));
    let more = reach(r) as f64;
    let side = |v: f64, first: i64, most: usize| (v - first as f64).clamp(0.0, most as f64) as usize;
    let (i, k) = (side((round[0] - more).floor(), at.0, measured.nx), side((round[1] - more).floor(), at.1, measured.nz));
    let whole = Piece { nx: side((round[2] + more).ceil(), at.0, measured.nx) - i, nz: side((round[3] + more).ceil(), at.1, measured.nz) - k };
    let first = (at.0 + i as i64, at.1 + k as i64);
    for l in &mut lines {
        l.2.iter_mut().for_each(|p| *p = [p[0] - first.0 as f64, p[1] - first.1 as f64, p[2]]);
    }
    // (houses and bridges: the nodes under them)
    let under = |of: Is| lines.iter().filter(|l| l.0 == of).flat_map(|l| inside(&whole, &l.2)).collect::<Vec<_>>();
    let (houses, decks) = (under(Is::House), under(Is::Bridge));
    lines.iter_mut().for_each(|l| l.2 = along(&whole, &l.2));
    let all = |of: &'static [Is]| lines.iter().filter(move |l| of.contains(&l.0)).flat_map(|l| l.2.iter().map(|p| (l.1, p)));
    let on = |of: &'static [Is]| all(of).filter_map(|(_, p)| whole.node(p));
    let n = whole.nx * whole.nz;
    let dem = Dem { x0: measured.x0 + i as f64 * NODE, z0: measured.z0 + k as f64 * NODE, nx: whole.nx, nz: whole.nz, h: vec![f64::NAN; n] };
    let mut out = Made { dem, whose: vec![0; n], i, k };
    // (a node of the piece in the measured grid)
    let there = |n: usize| (k + n / whole.nx) * measured.nx + i + n % whole.nx;
    let ground = coarse_ground(&whole, first, frame, coarse);
    // How far the coarse model is to be moved at a height of the map.
    let shift = |p: &At| Some((whole.node(p)?, p[2] - whole.between(&ground, p))).filter(|s| s.1.is_finite());
    let contours: Vec<(usize, (usize, f64))> = all(&[Is::Contour]).filter_map(|(m, p)| Some((m, shift(p)?))).collect();
    if let Some(m) = (0..maps.len()).find(|m| contours.iter().all(|c| c.0 != *m)) {
        return Err(format!("{}: a surveyed map, and no land of the coarse model under its contours: ground is made of both", maps[m].0));
    }
    let alone = sheet(whole.nx, whole.nz, &means(n, contours.into_iter().map(|c| c.1)));
    let bridges = whole.far(on(&[Is::Bridge]).chain(decks));
    let fair = |p: &At| whole.node(p).is_some_and(|n| bridges[n] as f64 > r.bridge_m) && shift(p).is_some_and(|s| (s.1 - whole.between(&alone, p)).abs() <= r.wrong_m);
    // (the contours, and the other heights that are no slips)
    let heights: Vec<(usize, f64)> = all(&[Is::Contour]).chain(all(&[Is::Spot, Is::Built, Is::Stream]).filter(|p| fair(p.1))).filter_map(|(_, p)| shift(p)).collect();
    drop((alone, bridges));
    let near = whole.far(heights.iter().map(|h| h.0));
    let built = whole.far(on(&[Is::Built, Is::House]).chain(houses));
    let moved = sheet(whole.nx, whole.nz, &means(n, heights.into_iter()));
    let own: Vec<f64> = (0..n).map(|n| {
        let share = r.open_share + (1.0 - r.open_share) * fade(built[n] as f64, r.built_m, r.open_m);
        if near[n] as f64 > r.gone_m { f64::NAN } else { ground[n] + moved[n] * share * fade(near[n] as f64, r.full_m, r.gone_m) }
    }).collect();
    drop((near, built, moved, ground));
    // The measured ground's edge: how much the made one lies over it there, spread as the move is, so that
    // between two edges the ground goes from the one to the other.
    let is = |n: usize| measured.h[there(n)].is_finite();
    let beside = |n: usize| {
        let (i, k) = (n % whole.nx, n / whole.nx);
        [(i > 0).then(|| n - 1), (i + 1 < whole.nx).then_some(n + 1), (k > 0).then(|| n - whole.nx), (k + 1 < whole.nz).then_some(n + whole.nx)].into_iter().flatten()
    };
    let edge: Vec<usize> = (0..n).filter(|&n| is(n) && own[n].is_finite() && beside(n).any(|m| !is(m))).collect();
    let far = whole.far(edge.iter().copied());
    let over = if edge.is_empty() { vec![0.0; n] } else { sheet(whole.nx, whole.nz, &means(n, edge.iter().map(|&n| (n, own[n] - measured.h[there(n)])))) };
    // Whose it is: the coarse model's, every map's (the spread carries each one's say on, less and less), and
    // beside the edge every lidar's that has a part of it.
    let all_maps = maps.iter().fold(posts, |of, m| of | m.2);
    let lidars = edge.iter().fold(0, |of, &n| of | whose[there(n)]);
    for n in (0..n).filter(|&n| !is(n) && own[n].is_finite()) {
        let left = fade(far[n] as f64, 0.0, r.blend_m);
        out.dem.h[n] = own[n] - over[n] * left;
        out.whose[n] = all_maps | if left > 0.0 { lidars } else { 0 };
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_line_has_places_in_the_piece_alone() {
        let p = Piece { nx: 100, nz: 50 };
        // (through the piece from far off on both sides, past it, and to a corner far off)
        for (a, b, most) in [([-1.0e7, 20.0, 0.0], [1.0e7, 20.0, 0.0], 110), ([-1.0e7, 90.0, 0.0], [1.0e7, 90.0, 0.0], 1), ([50.0, 20.0, 0.0], [9.0e6, 20.0, 0.0], 60)] {
            let all = along(&p, &[a, b]);
            assert!(all.len() <= most, "{}", all.len());
            let on: BTreeSet<_> = all.iter().filter_map(|q| p.node(q)).collect();
            assert_eq!(on.len(), if most == 110 { 100 } else if most == 1 { 0 } else { 50 });
        }
    }
}

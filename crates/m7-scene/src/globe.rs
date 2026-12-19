//! The globe of the world scene: the earth as a sphere with its land, its lakes and the
//! S2 grid of the world's objects (docs/superpowers/specs/2026-12-19-world-globe-design.md).
//! Nothing here draws: the game's `globe` module does, from what this one hands it.
//!
//! - [`Globe`]: the land and the water as finished triangles, the coast and the shores as
//!   lines, read from one small file made once by `examples/globe_pack.rs` from Natural
//!   Earth's 1:50 million land and lakes (public domain). The game computes none of it.
//! - [`grid_lines`]: the edges of one S2 level's cells over the part of the earth in view.
//! - [`cell_patch`]: one cell as a patch of triangles on the sphere.
//! - [`lit`]: the cells of a coarser level holding any of a set of tiles.
//!
//! Places are longitude and latitude in degrees, in that order, in the file and in
//! [`Fill`]; directions are S2's unit vectors (`s2cell::xyz_of_latlon`).

use crate::s2cell::{self, Cell};
use std::collections::{BTreeSet, HashMap};

/// Triangles on the sphere: the corners (longitude, latitude) [deg] and three indices a
/// triangle. No triangle is longer than [`MAX_EDGE`] degrees, so the flat triangles stay
/// within a kilometre of the sphere (the sagitta of a 2 degree chord of the earth).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Fill {
    pub points: Vec<[f32; 2]>,
    pub tris: Vec<u32>,
}

/// The longest edge of a filled triangle [deg of arc].
pub const MAX_EDGE: f64 = 2.0;

/// The earth's land and water for the globe.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Globe {
    /// The land (drawn over the sea's sphere).
    pub land: Fill,
    /// The water on the land: the lakes, and the seas the land set leaves as holes (the
    /// Caspian). Drawn over the land.
    pub water: Fill,
    /// The islands in that water. Drawn over it.
    pub islands: Fill,
    /// The coast: the land's outlines as lines of (longitude, latitude), without the
    /// edges the data only has because its map is flat (along the 180th meridian and at
    /// the south pole).
    pub coast: Vec<Vec<[f32; 2]>>,
    /// The shores of the water on the land, and of its islands.
    pub shore: Vec<Vec<[f32; 2]>>,
}

const MAGIC: &[u8; 8] = b"M7GLOBE\0";
const VERSION: u32 = 1;

impl Globe {
    /// The file: the magic, the version, the length of what follows inflated, that
    /// deflated (the three fills, then the two sets of lines), and FNV-1a 64 of all
    /// before it.
    pub fn write(&self) -> Vec<u8> {
        let mut raw = Vec::new();
        for f in [&self.land, &self.water, &self.islands] {
            raw.extend((f.points.len() as u32).to_le_bytes());
            for p in &f.points {
                raw.extend(p[0].to_le_bytes());
                raw.extend(p[1].to_le_bytes());
            }
            raw.extend((f.tris.len() as u32).to_le_bytes());
            // (each index as its difference from the one before: small numbers deflate well)
            let mut last = 0u32;
            for &i in &f.tris {
                raw.extend(i.wrapping_sub(last).to_le_bytes());
                last = i;
            }
        }
        for lines in [&self.coast, &self.shore] {
            raw.extend((lines.len() as u32).to_le_bytes());
            for l in lines {
                raw.extend((l.len() as u32).to_le_bytes());
                for p in l {
                    raw.extend(p[0].to_le_bytes());
                    raw.extend(p[1].to_le_bytes());
                }
            }
        }
        let mut out = Vec::new();
        out.extend(MAGIC);
        out.extend(VERSION.to_le_bytes());
        out.extend((raw.len() as u64).to_le_bytes());
        out.extend(miniz_oxide::deflate::compress_to_vec_zlib(&raw, 9));
        let sum = crate::format::fnv1a(&out);
        out.extend(sum.to_le_bytes());
        out
    }

    pub fn read(bytes: &[u8]) -> Result<Globe, String> {
        if bytes.len() < 28 || &bytes[..8] != MAGIC {
            return Err("globe: not a globe file".into());
        }
        let (body, sum) = bytes.split_at(bytes.len() - 8);
        if crate::format::fnv1a(body) != u64::from_le_bytes(sum.try_into().unwrap()) {
            return Err("globe: checksum does not match".into());
        }
        let version = u32::from_le_bytes(body[8..12].try_into().unwrap());
        if version != VERSION {
            return Err(format!("globe: version {version}, this program reads {VERSION}"));
        }
        let len = u64::from_le_bytes(body[12..20].try_into().unwrap()) as usize;
        let raw = miniz_oxide::inflate::decompress_to_vec_zlib_with_limit(&body[20..], len).map_err(|e| format!("globe: deflate: {e:?}"))?;
        if raw.len() != len {
            return Err("globe: wrong length".into());
        }
        let mut at = 0usize;
        let mut take = |n: usize| -> Result<&[u8], String> {
            let s = raw.get(at..at + n).ok_or("globe: cut short")?;
            at += n;
            Ok(s)
        };
        let u32_of = |b: &[u8]| u32::from_le_bytes(b.try_into().unwrap());
        let f32_of = |b: &[u8]| f32::from_le_bytes(b.try_into().unwrap());
        let mut fills = Vec::new();
        for _ in 0..3 {
            let n = u32_of(take(4)?) as usize;
            let points: Vec<[f32; 2]> = take(n.checked_mul(8).ok_or("globe: size")?)?.chunks_exact(8).map(|c| [f32_of(&c[..4]), f32_of(&c[4..])]).collect();
            let n = u32_of(take(4)?) as usize;
            let mut last = 0u32;
            let tris: Vec<u32> = take(n.checked_mul(4).ok_or("globe: size")?)?
                .chunks_exact(4)
                .map(|c| {
                    last = last.wrapping_add(u32_of(c));
                    last
                })
                .collect();
            if tris.len() % 3 != 0 || tris.iter().any(|&i| i as usize >= points.len()) {
                return Err("globe: a triangle names no point".into());
            }
            fills.push(Fill { points, tris });
        }
        let mut lines = Vec::new();
        for _ in 0..2 {
            let n = u32_of(take(4)?) as usize;
            let mut set = Vec::new();
            for _ in 0..n {
                let k = u32_of(take(4)?) as usize;
                set.push(take(k.checked_mul(8).ok_or("globe: size")?)?.chunks_exact(8).map(|c| [f32_of(&c[..4]), f32_of(&c[4..])]).collect());
            }
            lines.push(set);
        }
        let shore = lines.pop().unwrap();
        let coast = lines.pop().unwrap();
        let islands = fills.pop().unwrap();
        let water = fills.pop().unwrap();
        let land = fills.pop().unwrap();
        Ok(Globe { land, water, islands, coast, shore })
    }
}

/// The unit vector of a (longitude, latitude) [deg].
pub fn xyz(p: [f64; 2]) -> [f64; 3] {
    s2cell::xyz_of_latlon(p[1], p[0])
}

fn dot(a: [f64; 3], b: [f64; 3]) -> f64 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}

fn unit(a: [f64; 3]) -> [f64; 3] {
    let l = dot(a, a).sqrt();
    [a[0] / l, a[1] / l, a[2] / l]
}

/// The angle between two directions [rad] (from the cross and the dot product: exact for
/// near and far alike).
pub fn angle(a: [f64; 3], b: [f64; 3]) -> f64 {
    let c = [a[1] * b[2] - a[2] * b[1], a[2] * b[0] - a[0] * b[2], a[0] * b[1] - a[1] * b[0]];
    dot(c, c).sqrt().atan2(dot(a, b))
}

// ---- Making the fills (the pack tool) ----------------------------------------------------

fn cross2(o: [f64; 2], a: [f64; 2], b: [f64; 2]) -> f64 {
    (a[0] - o[0]) * (b[1] - o[1]) - (a[1] - o[1]) * (b[0] - o[0])
}

/// Twice the signed area of a ring in the plane (positive: counter-clockwise).
fn area2(ring: &[[f64; 2]]) -> f64 {
    (0..ring.len()).map(|i| { let (a, b) = (ring[i], ring[(i + 1) % ring.len()]); a[0] * b[1] - b[0] * a[1] }).sum()
}

/// Whether `p` is in the triangle (a, b, c), counter-clockwise, its edges counted in.
fn in_triangle(p: [f64; 2], a: [f64; 2], b: [f64; 2], c: [f64; 2]) -> bool {
    cross2(a, b, p) >= 0.0 && cross2(b, c, p) >= 0.0 && cross2(c, a, p) >= 0.0
}

/// A simple ring (no hole) as triangles, by cutting ears: indices into `ring`, three a
/// triangle, counter-clockwise. The ring may run either way and may repeat its first
/// point at the end. The ear with the shortest cut on the sphere goes first, so the
/// coast's small bays and capes are closed by small triangles and few long ones are left
/// for the inland. Also returned: how many ears had to be cut although a point lay in
/// them (0 for a ring that does not touch itself).
pub fn ears(ring: &[[f64; 2]]) -> (Vec<u32>, usize) {
    use std::cmp::Reverse;
    let mut idx: Vec<u32> = (0..ring.len() as u32).collect();
    if idx.len() > 1 && ring[0] == ring[ring.len() - 1] {
        idx.pop();
    }
    idx.dedup_by(|a, b| ring[*a as usize] == ring[*b as usize]);
    if idx.len() < 3 {
        return (Vec::new(), 0);
    }
    let pts: Vec<[f64; 2]> = idx.iter().map(|&i| ring[i as usize]).collect();
    if area2(&pts) < 0.0 {
        idx.reverse();
    }
    let at = |i: u32| ring[i as usize];
    let n = idx.len();
    // The ring as a doubly linked list over `idx`.
    let mut prev: Vec<usize> = (0..n).map(|i| (i + n - 1) % n).collect();
    let mut next: Vec<usize> = (0..n).map(|i| (i + 1) % n).collect();
    let mut gone = vec![false; n];
    let turn_at = |i: usize, prev: &[usize], next: &[usize]| cross2(at(idx[prev[i]]), at(idx[i]), at(idx[next[i]]));
    let mut reflex: Vec<bool> = (0..n).map(|i| turn_at(i, &prev, &next) < 0.0).collect();
    // Whether corner i can be cut now: it turns left (or not at all) and no reflex corner
    // of what is left lies in its triangle (its own three apart, and points on them).
    let is_ear = |i: usize, prev: &[usize], next: &[usize], reflex: &[bool]| -> bool {
        let (p, q) = (prev[i], next[i]);
        let (a, b, c) = (at(idx[p]), at(idx[i]), at(idx[q]));
        let turn = cross2(a, b, c);
        if turn < 0.0 {
            return false;
        }
        if turn == 0.0 {
            return true;
        }
        let mut k = next[q];
        while k != p {
            if reflex[k] {
                let x = at(idx[k]);
                if x != a && x != b && x != c && in_triangle(x, a, b, c) {
                    return false;
                }
            }
            k = next[k];
        }
        true
    };
    // The cut an ear makes, as a whole number for the queue (a billionth of a degree).
    let cut = |i: usize, prev: &[usize], next: &[usize]| (edge_deg(at(idx[prev[i]]), at(idx[next[i]])) * 1e9) as u64;
    // The queue holds (cut, corner, the corner's stamp): an entry whose stamp is old is
    // skipped, a corner whose neighbour was cut gets a new stamp and is asked again.
    let mut stamp = vec![0u32; n];
    let mut queue = std::collections::BinaryHeap::new();
    for i in 0..n {
        if is_ear(i, &prev, &next, &reflex) {
            queue.push(Reverse((cut(i, &prev, &next), i, 0u32)));
        }
    }
    let mut left = n;
    let mut out = Vec::with_capacity(3 * (n - 2));
    let mut forced = 0usize;
    let mut live = 0usize; // a corner still in the ring
    while left > 3 {
        let i = loop {
            match queue.pop() {
                Some(Reverse((_, i, s))) if !gone[i] && stamp[i] == s => break Some(i),
                Some(_) => {}
                None => break None,
            }
        };
        let i = match i {
            Some(i) => i,
            None => {
                // A corner became an ear because the point in its triangle was cut
                // elsewhere: ask every corner again. If none is an ear (a ring that
                // touches itself), cut the corner that turns left the most.
                while gone[live] {
                    live = next[live];
                }
                let mut any = false;
                let mut best = (f64::NEG_INFINITY, live);
                let mut k = live;
                loop {
                    if is_ear(k, &prev, &next, &reflex) {
                        stamp[k] += 1;
                        queue.push(Reverse((cut(k, &prev, &next), k, stamp[k])));
                        any = true;
                    }
                    let t = turn_at(k, &prev, &next);
                    if t > best.0 {
                        best = (t, k);
                    }
                    k = next[k];
                    if k == live {
                        break;
                    }
                }
                if any {
                    continue;
                }
                forced += 1;
                best.1
            }
        };
        let (p, q) = (prev[i], next[i]);
        if turn_at(i, &prev, &next) > 0.0 {
            out.extend([idx[p], idx[i], idx[q]]);
        }
        gone[i] = true;
        next[p] = q;
        prev[q] = p;
        left -= 1;
        live = p;
        for k in [p, q] {
            reflex[k] = turn_at(k, &prev, &next) < 0.0;
            stamp[k] += 1;
            if left > 3 && is_ear(k, &prev, &next, &reflex) {
                queue.push(Reverse((cut(k, &prev, &next), k, stamp[k])));
            }
        }
    }
    while gone[live] {
        live = next[live];
    }
    if turn_at(live, &prev, &next) > 0.0 {
        out.extend([idx[prev[live]], idx[live], idx[next[live]]]);
    }
    (out, forced)
}

/// How long an edge of the flat map is on the sphere [deg]: its chord's arc, or, when it
/// runs round a pole (two near points far apart in longitude), the arc of latitude it
/// sweeps. It depends on the edge's two ends only, so the triangles on its two sides
/// split it alike.
fn edge_deg(a: [f64; 2], b: [f64; 2]) -> f64 {
    let arc = angle(xyz(a), xyz(b)).to_degrees();
    let sweep = (a[0] - b[0]).abs() * a[1].abs().min(b[1].abs()).to_radians().cos();
    arc.max(sweep)
}

/// Splits triangles of the flat map until none has an edge over `max` degrees
/// ([`edge_deg`]), halving the longest edge at its middle on the map. A shared edge is
/// halved at the same point from both sides, so the triangles still meet corner to corner.
pub fn refine(points: &mut Vec<[f64; 2]>, tris: &[u32], max: f64) -> Vec<u32> {
    let mut mids: HashMap<(u32, u32), u32> = HashMap::new();
    let mut out = Vec::with_capacity(tris.len());
    let mut stack: Vec<[u32; 3]> = tris.chunks_exact(3).map(|t| [t[0], t[1], t[2]]).collect();
    while let Some(t) = stack.pop() {
        let p = t.map(|i| points[i as usize]);
        let len = [edge_deg(p[0], p[1]), edge_deg(p[1], p[2]), edge_deg(p[2], p[0])];
        let e = (0..3).max_by(|&a, &b| len[a].total_cmp(&len[b])).unwrap();
        if len[e] <= max {
            out.extend(t);
            continue;
        }
        let (a, b, c) = (t[e], t[(e + 1) % 3], t[(e + 2) % 3]);
        let key = (a.min(b), a.max(b));
        let m = *mids.entry(key).or_insert_with(|| {
            let (pa, pb) = (points[a as usize], points[b as usize]);
            points.push([(pa[0] + pb[0]) / 2.0, (pa[1] + pb[1]) / 2.0]);
            points.len() as u32 - 1
        });
        stack.push([a, m, c]);
        stack.push([m, b, c]);
    }
    out
}

/// What the pack tool reports beside the globe.
#[derive(Clone, Debug, Default)]
pub struct PackReport {
    /// Rings and points read, per fill (land, water, islands).
    pub rings: [usize; 3],
    pub points: [usize; 3],
    /// Ears cut although a point lay in them ([`ears`]).
    pub forced: usize,
    /// Edges of the land left out of the coast: on the 180th meridian, at the south pole.
    pub seam_edges: usize,
    /// The rings' own area as a share of the sphere, per fill (the equal-area sum over
    /// their edges): what each fill's triangles must add up to.
    pub ring_share: [f64; 3],
}

/// A ring's area as a share of the sphere: the sum over its edges on the equal-area map
/// (longitude against the sine of latitude).
fn ring_share(ring: &[[f64; 2]]) -> f64 {
    let n = ring.len();
    let sum: f64 = (0..n).map(|i| { let (a, b) = (ring[i], ring[(i + 1) % n]); (b[0] - a[0]).to_radians() * (2.0 + a[1].to_radians().sin() + b[1].to_radians().sin()) }).sum();
    sum.abs() / 2.0 / (4.0 * std::f64::consts::PI)
}

struct FillMaker {
    points: Vec<[f64; 2]>,
    tris: Vec<u32>,
}

impl FillMaker {
    fn add(&mut self, ring: &[[f64; 2]]) -> usize {
        let base = self.points.len() as u32;
        let (t, forced) = ears(ring);
        self.points.extend_from_slice(ring);
        self.tris.extend(t.into_iter().map(|i| i + base));
        forced
    }
    fn finish(mut self) -> Fill {
        let tris = refine(&mut self.points, &self.tris, MAX_EDGE);
        // Only the points a triangle uses, in the order of first use.
        let mut slot = vec![u32::MAX; self.points.len()];
        let mut points = Vec::new();
        let tris = tris
            .into_iter()
            .map(|i| {
                if slot[i as usize] == u32::MAX {
                    slot[i as usize] = points.len() as u32;
                    let p = self.points[i as usize];
                    points.push([p[0] as f32, p[1] as f32]);
                }
                slot[i as usize]
            })
            .collect();
        Fill { points, tris }
    }
}

/// A ring as lines for drawing: its edges no longer than a degree (points put in along
/// the flat map's straight line), broken wherever `skip` names an edge (a ring broken
/// once is one line: its end runs on into its start).
fn outline(ring: &[[f64; 2]], skip: impl Fn([f64; 2], [f64; 2]) -> bool, out: &mut Vec<Vec<[f32; 2]>>) -> usize {
    let mut line: Vec<[f32; 2]> = Vec::new();
    let mut skipped = 0;
    let n = ring.len();
    let first = out.len();
    for i in 0..n {
        let (a, b) = (ring[i], ring[(i + 1) % n]);
        if a == b {
            continue;
        }
        if skip(a, b) {
            skipped += 1;
            if line.len() > 1 {
                out.push(std::mem::take(&mut line));
            }
            line.clear();
            continue;
        }
        if line.is_empty() {
            line.push([a[0] as f32, a[1] as f32]);
        }
        let k = edge_deg(a, b).ceil().max(1.0) as usize;
        for j in 1..=k {
            let f = j as f64 / k as f64;
            line.push([(a[0] + (b[0] - a[0]) * f) as f32, (a[1] + (b[1] - a[1]) * f) as f32]);
        }
    }
    if line.len() > 1 {
        // The ring's last line ends where its first began, unless the ring was never broken.
        if skipped > 0 && out.len() > first && out[first].first() == line.last() {
            line.extend(out[first].iter().skip(1));
            out[first] = line;
        } else {
            out.push(line);
        }
    }
    skipped
}

/// The rings of a GeoJSON feature collection of polygons: per polygon, its outer ring and
/// its holes, each without the repeated last point.
fn rings_of(geojson: &str) -> Result<Vec<Vec<Vec<[f64; 2]>>>, String> {
    let v: serde_json::Value = serde_json::from_str(geojson).map_err(|e| format!("globe: GeoJSON: {e}"))?;
    let mut out = Vec::new();
    let ring = |r: &serde_json::Value| -> Result<Vec<[f64; 2]>, String> {
        let mut pts = Vec::new();
        for p in r.as_array().ok_or("globe: a ring is not a list")? {
            let (Some(x), Some(y)) = (p.get(0).and_then(|v| v.as_f64()), p.get(1).and_then(|v| v.as_f64())) else {
                return Err("globe: a point is not two numbers".into());
            };
            if !(-180.0..=180.0).contains(&x) || !(-90.0..=90.0).contains(&y) {
                return Err(format!("globe: ({x}, {y}) is not a longitude and latitude"));
            }
            pts.push([x, y]);
        }
        if pts.len() > 1 && pts[0] == pts[pts.len() - 1] {
            pts.pop();
        }
        Ok(pts)
    };
    for f in v.get("features").and_then(|f| f.as_array()).ok_or("globe: no features")? {
        let g = f.get("geometry").ok_or("globe: a feature without geometry")?;
        let coords = g.get("coordinates").and_then(|c| c.as_array()).ok_or("globe: no coordinates")?;
        let polys: Vec<&serde_json::Value> = match g.get("type").and_then(|t| t.as_str()) {
            Some("Polygon") => vec![g.get("coordinates").unwrap()],
            Some("MultiPolygon") => coords.iter().collect(),
            other => return Err(format!("globe: geometry {other:?} is not a polygon")),
        };
        for p in polys {
            let rs = p.as_array().ok_or("globe: a polygon is not a list")?;
            let poly = rs.iter().map(ring).collect::<Result<Vec<_>, _>>()?;
            if poly.first().is_some_and(|r| r.len() >= 3) {
                out.push(poly);
            }
        }
    }
    Ok(out)
}

/// The globe from Natural Earth's land and lakes as GeoJSON (`examples/globe_pack.rs`).
///
/// - Land: every polygon's outer ring, filled. A hole in the land is water the lakes set
///   does not have (the Caspian): it goes to the water.
/// - Lakes: outer rings to the water, their holes to the islands.
/// - The rings are cut into triangles on the flat map of longitude and latitude, where
///   the data's rings are simple (it cuts them at the 180th meridian itself), then split
///   until they follow the sphere ([`refine`]).
pub fn pack(land_geojson: &str, lakes_geojson: &str) -> Result<(Globe, PackReport), String> {
    let mut rep = PackReport::default();
    let mut fills = [(); 3].map(|_| FillMaker { points: Vec::new(), tris: Vec::new() });
    let (mut coast, mut shore) = (Vec::new(), Vec::new());
    let mut put = |which: usize, ring: &[[f64; 2]], rep: &mut PackReport| {
        rep.rings[which] += 1;
        rep.points[which] += ring.len();
        rep.ring_share[which] += ring_share(ring);
        rep.forced += fills[which].add(ring);
    };
    // Edges the flat map adds: both ends on the 180th meridian, or both at the south pole.
    let seam = |a: [f64; 2], b: [f64; 2]| (a[0].abs() >= 179.999 && b[0].abs() >= 179.999) || (a[1] <= -89.99 && b[1] <= -89.99);
    for poly in rings_of(land_geojson)? {
        put(0, &poly[0], &mut rep);
        rep.seam_edges += outline(&poly[0], seam, &mut coast);
        for hole in &poly[1..] {
            put(1, hole, &mut rep);
            outline(hole, |_, _| false, &mut shore);
        }
    }
    for poly in rings_of(lakes_geojson)? {
        put(1, &poly[0], &mut rep);
        outline(&poly[0], |_, _| false, &mut shore);
        for hole in &poly[1..] {
            put(2, hole, &mut rep);
            outline(hole, |_, _| false, &mut shore);
        }
    }
    let [land, water, islands] = fills.map(FillMaker::finish);
    Ok((Globe { land, water, islands, coast, shore }, rep))
}

impl Fill {
    /// Its area as a share of the sphere's: the triangles' areas on the sphere, each with
    /// its sign (a triangle that faces inwards counts against), which is the area of the
    /// region they cover together.
    pub fn share_of_sphere(&self) -> f64 {
        let mut sum = 0.0;
        for t in self.tris.chunks_exact(3) {
            let [a, b, c] = [t[0], t[1], t[2]].map(|i| { let p = self.points[i as usize]; xyz([p[0] as f64, p[1] as f64]) });
            let triple = a[0] * (b[1] * c[2] - b[2] * c[1]) - a[1] * (b[0] * c[2] - b[2] * c[0]) + a[2] * (b[0] * c[1] - b[1] * c[0]);
            sum += 2.0 * triple.atan2(1.0 + dot(a, b) + dot(b, c) + dot(c, a));
        }
        sum / (4.0 * std::f64::consts::PI)
    }

    /// How many of its triangles face inwards on the sphere. Near the poles a thin
    /// triangle of the flat map can turn over; its neighbours then cover its place twice,
    /// so the fill is drawn from both sides and nothing shows.
    pub fn inward(&self) -> usize {
        self.tris
            .chunks_exact(3)
            .filter(|t| {
                let [a, b, c] = [t[0], t[1], t[2]].map(|i| { let p = self.points[i as usize]; xyz([p[0] as f64, p[1] as f64]) });
                a[0] * (b[1] * c[2] - b[2] * c[1]) - a[1] * (b[0] * c[2] - b[2] * c[0]) + a[2] * (b[0] * c[1] - b[1] * c[0]) < 0.0
            })
            .count()
    }

    /// Whether a (longitude, latitude) is in one of its triangles on the flat map.
    pub fn holds(&self, p: [f64; 2]) -> bool {
        self.tris.chunks_exact(3).any(|t| {
            let [a, b, c] = [t[0], t[1], t[2]].map(|i| { let q = self.points[i as usize]; [q[0] as f64, q[1] as f64] });
            in_triangle(p, a, b, c)
        })
    }
}

// ---- The grid ----------------------------------------------------------------------------

/// The most lines [`grid_lines`] makes for one face in one direction; a view that would
/// need more gets none (the level is too fine for it).
pub const MAX_LINES: usize = 600;

/// The edges of the level's cells over a cap of the sphere (its middle, a unit vector,
/// and its radius [rad]): lines of directions on the sphere, each piece of a line no
/// longer than `piece` [rad] so that drawn straight it stays near the sphere. A cell's
/// edge is a line of constant s or t on its face, a great circle; a line is given once
/// for all the cells it borders, across the cap's reach on that face.
pub fn grid_lines(middle: [f64; 3], radius: f64, level: u8, piece: f64) -> Vec<Vec<[f64; 3]>> {
    let size = (1u64 << level) as f64;
    // The cap's reach on each face in (s, t), from points over the cap: its middle and
    // rings round it.
    let radius = radius.clamp(1e-9, std::f64::consts::FRAC_PI_2 * 1.2);
    let m = unit(middle);
    // Two directions square to the middle.
    let h = if m[0].abs() < 0.9 { [1.0, 0.0, 0.0] } else { [0.0, 1.0, 0.0] };
    let e1 = unit([m[1] * h[2] - m[2] * h[1], m[2] * h[0] - m[0] * h[2], m[0] * h[1] - m[1] * h[0]]);
    let e2 = [m[1] * e1[2] - m[2] * e1[1], m[2] * e1[0] - m[0] * e1[2], m[0] * e1[1] - m[1] * e1[0]];
    const RINGS: usize = 24;
    const SPOKES: usize = 64;
    let mut reach = [[f64::INFINITY, f64::NEG_INFINITY, f64::INFINITY, f64::NEG_INFINITY]; 6];
    let mut see = |p: [f64; 3]| {
        let (f, s, t) = s2cell::face_st(p);
        let r = &mut reach[f as usize];
        *r = [r[0].min(s), r[1].max(s), r[2].min(t), r[3].max(t)];
    };
    see(m);
    for k in 1..=RINGS {
        let a = radius * k as f64 / RINGS as f64;
        for j in 0..SPOKES {
            let b = std::f64::consts::TAU * j as f64 / SPOKES as f64;
            let (ca, sa) = (a.cos(), a.sin());
            see([0, 1, 2].map(|i| ca * m[i] + sa * (b.cos() * e1[i] + b.sin() * e2[i])));
        }
    }
    // The points are a ring's step apart: grow each face's reach by that, as a share of
    // a face (90 degrees of arc at least), and by a cell.
    let grow = 1.5 * (radius / RINGS as f64).max(radius * std::f64::consts::TAU / SPOKES as f64) / std::f64::consts::FRAC_PI_2 + 1.0 / size;
    let mut out = Vec::new();
    for (face, r) in reach.iter().enumerate() {
        if r[0] > r[1] {
            continue;
        }
        let b = [(r[0] - grow).max(0.0), (r[1] + grow).min(1.0), (r[2] - grow).max(0.0), (r[3] + grow).min(1.0)];
        let dir = |s: f64, t: f64| unit(s2cell::uv_xyz(face as u8, s2cell::st_to_uv(s), s2cell::st_to_uv(t)));
        // Lines of constant s (along t), then of constant t (along s).
        for along_t in [true, false] {
            let (lo, hi, from, to) = if along_t { (b[0], b[1], b[2], b[3]) } else { (b[2], b[3], b[0], b[1]) };
            let (k0, k1) = ((lo * size).ceil() as u64, (hi * size).floor() as u64);
            if k1 < k0 || (k1 - k0) as usize > MAX_LINES {
                if k1 >= k0 {
                    return Vec::new();
                }
                continue;
            }
            // (the line's ends on whole cells, so that lines of the two directions meet)
            let (from, to) = ((from * size).floor() / size, (to * size).ceil() / size);
            for k in k0..=k1 {
                let c = k as f64 / size;
                let at = |x: f64| if along_t { dir(c, x) } else { dir(x, c) };
                // Even steps of s or t are not even steps of arc: take more until the
                // longest piece fits.
                let mut n = (angle(at(from), at(to)) / piece).ceil().clamp(1.0, 4096.0) as usize;
                let line = loop {
                    let l: Vec<[f64; 3]> = (0..=n).map(|i| at(from + (to - from) * i as f64 / n as f64)).collect();
                    let longest = l.windows(2).map(|w| angle(w[0], w[1])).fold(0.0, f64::max);
                    if longest <= piece || n >= 4096 {
                        break l;
                    }
                    n = ((n as f64 * longest / piece * 1.05).ceil() as usize).clamp(n + 1, 4096);
                };
                out.push(line);
            }
        }
    }
    out
}

/// A cell as a patch on the sphere: `n` by `n` squares of its (s, t), their corners as
/// unit vectors row by row (`(n + 1)^2` of them), and the triangles (counter-clockwise
/// seen from outside).
pub fn cell_patch(c: Cell, n: usize) -> (Vec<[f64; 3]>, Vec<u32>) {
    st_patch(c.face, c.st_bounds(), n)
}

/// A cell with a square in its middle set apart: the square, `share` of the cell's
/// (s, t) area (0 to 1), and the frame round it, each as patches ([`st_patch`]) that
/// together cover the cell once. A share of 0 gives no square, of 1 no frame.
#[allow(clippy::type_complexity)]
pub fn cell_inset(c: Cell, n: usize, share: f64) -> (Vec<(Vec<[f64; 3]>, Vec<u32>)>, Vec<(Vec<[f64; 3]>, Vec<u32>)>) {
    let b = c.st_bounds();
    let share = share.clamp(0.0, 1.0);
    if share <= 0.0 {
        return (Vec::new(), vec![st_patch(c.face, b, n)]);
    }
    if share >= 1.0 {
        return (vec![st_patch(c.face, b, n)], Vec::new());
    }
    let k = share.sqrt();
    let (ms, mt, hs, ht) = ((b[0] + b[1]) / 2.0, (b[2] + b[3]) / 2.0, (b[1] - b[0]) / 2.0 * k, (b[3] - b[2]) / 2.0 * k);
    let q = [ms - hs, ms + hs, mt - ht, mt + ht];
    let square = vec![st_patch(c.face, q, n)];
    // The frame: a strip below and above across the cell, and one each side between them.
    let frame = [[b[0], b[1], b[2], q[2]], [b[0], b[1], q[3], b[3]], [b[0], q[0], q[2], q[3]], [q[1], b[1], q[2], q[3]]].map(|r| st_patch(c.face, r, n)).to_vec();
    (square, frame)
}

/// A rectangle of a face's (s, t), [s0, s1, t0, t1], as a patch on the sphere: `n` by `n`
/// squares, their corners as unit vectors row by row, and the triangles (counter-clockwise
/// seen from outside).
pub fn st_patch(face: u8, b: [f64; 4], n: usize) -> (Vec<[f64; 3]>, Vec<u32>) {
    let n = n.max(1);
    let mut pts = Vec::with_capacity((n + 1) * (n + 1));
    for j in 0..=n {
        for i in 0..=n {
            let (s, t) = (b[0] + (b[1] - b[0]) * i as f64 / n as f64, b[2] + (b[3] - b[2]) * j as f64 / n as f64);
            pts.push(unit(s2cell::uv_xyz(face, s2cell::st_to_uv(s), s2cell::st_to_uv(t))));
        }
    }
    // Which way round is outwards: S2's faces alternate, so ask the first triangle.
    let w = n as u32 + 1;
    let (a, b2, d) = (pts[0], pts[1], pts[w as usize]);
    let (u, v) = ([b2[0] - a[0], b2[1] - a[1], b2[2] - a[2]], [d[0] - a[0], d[1] - a[1], d[2] - a[2]]);
    let nrm = [u[1] * v[2] - u[2] * v[1], u[2] * v[0] - u[0] * v[2], u[0] * v[1] - u[1] * v[0]];
    let out = dot(nrm, a) > 0.0;
    let mut tris = Vec::with_capacity(6 * n * n);
    for j in 0..n as u32 {
        for i in 0..n as u32 {
            let (p00, p10, p01, p11) = (j * w + i, j * w + i + 1, (j + 1) * w + i, (j + 1) * w + i + 1);
            if out {
                tris.extend([p00, p10, p11, p00, p11, p01]);
            } else {
                tris.extend([p00, p11, p10, p00, p01, p11]);
            }
        }
    }
    (pts, tris)
}

/// The cells of `level` that hold any of the tiles (cells of a finer level; a tile of a
/// coarser one is left out).
pub fn lit(tiles: impl IntoIterator<Item = Cell>, level: u8) -> BTreeSet<Cell> {
    tiles.into_iter().filter(|c| c.level >= level).map(|c| c.parent(level)).collect()
}

/// Where a ray (from `origin`, along `dir`, any length) first meets the unit sphere, as a
/// unit vector.
pub fn ray_hit(origin: [f64; 3], dir: [f64; 3]) -> Option<[f64; 3]> {
    let d = unit(dir);
    let b = dot(origin, d);
    let disc = b * b - (dot(origin, origin) - 1.0);
    if disc < 0.0 {
        return None;
    }
    let t = -b - disc.sqrt();
    (t > 0.0).then(|| unit([0, 1, 2].map(|i| origin[i] + t * d[i])))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ears_fill_a_ring() {
        // A square, an L and a comb, either way round, with and without the repeated end.
        let square = vec![[0.0, 0.0], [2.0, 0.0], [2.0, 2.0], [0.0, 2.0]];
        let l = vec![[0.0, 0.0], [3.0, 0.0], [3.0, 1.0], [1.0, 1.0], [1.0, 3.0], [0.0, 3.0]];
        let mut comb = vec![[0.0, 0.0]];
        for k in 0..20 {
            let x = k as f64;
            comb.extend([[x + 0.25, 0.0], [x + 0.5, 5.0], [x + 0.75, 0.0]]);
        }
        comb.extend([[20.0, 0.0], [20.0, -1.0], [0.0, -1.0]]);
        for ring in [square, l, comb] {
            let want = area2(&ring).abs() / 2.0;
            let mut closed = ring.clone();
            closed.push(ring[0]);
            let mut back = ring.clone();
            back.reverse();
            for r in [&ring, &closed, &back] {
                let (t, forced) = ears(r);
                assert_eq!(forced, 0);
                let got: f64 = t.chunks_exact(3).map(|t| cross2(r[t[0] as usize], r[t[1] as usize], r[t[2] as usize]) / 2.0).sum();
                assert!(t.chunks_exact(3).all(|t| cross2(r[t[0] as usize], r[t[1] as usize], r[t[2] as usize]) > 0.0));
                assert!((got - want).abs() < 1e-9, "{got} against {want}");
            }
        }
    }

    #[test]
    fn refined_triangles_meet_corner_to_corner() {
        // Two triangles of a 40 by 30 degree box: after splitting, no edge is over the
        // limit, the area on the map is kept, and every edge inside is used by exactly two
        // triangles (none ends in the middle of another).
        let mut pts = vec![[0.0, 10.0], [40.0, 10.0], [40.0, 40.0], [0.0, 40.0]];
        let tris = refine(&mut pts, &[0, 1, 2, 0, 2, 3], MAX_EDGE);
        let mut edges: HashMap<(u32, u32), usize> = HashMap::new();
        let mut area = 0.0;
        for t in tris.chunks_exact(3) {
            area += cross2(pts[t[0] as usize], pts[t[1] as usize], pts[t[2] as usize]) / 2.0;
            for k in 0..3 {
                let (a, b) = (t[k], t[(k + 1) % 3]);
                assert!(edge_deg(pts[a as usize], pts[b as usize]) <= MAX_EDGE);
                *edges.entry((a.min(b), a.max(b))).or_default() += 1;
            }
        }
        assert!((area - 1200.0).abs() < 1e-6);
        let on_box = |p: [f64; 2]| p[0] == 0.0 || p[0] == 40.0 || p[1] == 10.0 || p[1] == 40.0;
        for ((a, b), n) in edges {
            let (pa, pb) = (pts[a as usize], pts[b as usize]);
            let rim = on_box(pa) && on_box(pb) && (pa[0] == pb[0] || pa[1] == pb[1]);
            assert_eq!(n, if rim { 1 } else { 2 }, "edge {pa:?} {pb:?}");
        }
    }

    #[test]
    fn an_edge_round_the_pole_is_split() {
        // Near the pole two points close on the sphere can be far apart on the map; such
        // an edge is split by what it sweeps, an edge on the pole itself is not.
        assert!(edge_deg([-180.0, -89.0], [0.0, -89.0]) > MAX_EDGE);
        assert!(edge_deg([-180.0, -90.0], [180.0, -90.0]) < 1e-6);
        assert!((edge_deg([10.0, 45.0], [10.0, 46.0]) - 1.0).abs() < 1e-9);
    }

    fn tiny() -> Globe {
        let land = r#"{"features":[{"geometry":{"type":"Polygon","coordinates":[[[0,0],[10,0],[10,10],[0,10],[0,0]],[[4,4],[6,4],[6,6],[4,6],[4,4]]]}},
            {"geometry":{"type":"MultiPolygon","coordinates":[[[[170,-10],[180,-10],[180,10],[170,10],[170,-10]]]]}}]}"#;
        let lakes = r#"{"features":[{"geometry":{"type":"Polygon","coordinates":[[[1,1],[3,1],[3,3],[1,3],[1,1]],[[1.5,1.5],[2.5,1.5],[2.5,2.5],[1.5,2.5],[1.5,1.5]]]}}]}"#;
        pack(land, lakes).unwrap().0
    }

    #[test]
    fn pack_sorts_land_water_and_islands() {
        let g = tiny();
        // Land is the outer rings whole; its hole and the lake are water; the lake's hole
        // an island.
        assert!(g.land.holds([8.0, 8.0]) && g.land.holds([5.0, 5.0]) && g.land.holds([175.0, 0.0]));
        assert!(!g.land.holds([20.0, 0.0]));
        assert!(g.water.holds([5.0, 5.0]) && g.water.holds([1.2, 1.2]) && !g.water.holds([8.0, 8.0]));
        assert!(g.islands.holds([2.0, 2.0]) && !g.islands.holds([1.2, 1.2]));
        // The coast: the first ring whole (closed), the second without its edge on the
        // 180th meridian; no piece is over a degree.
        assert_eq!(g.coast.len(), 2);
        assert_eq!(g.coast[0].first(), g.coast[0].last());
        assert!(g.coast[1].iter().filter(|p| p[0] == 180.0).count() == 2);
        for l in g.coast.iter().chain(&g.shore) {
            for w in l.windows(2) {
                assert!(edge_deg([w[0][0] as f64, w[0][1] as f64], [w[1][0] as f64, w[1][1] as f64]) <= 1.0 + 1e-4);
            }
        }
        assert_eq!(g.shore.len(), 3);
    }

    #[test]
    fn the_file_comes_back_as_written() {
        let g = tiny();
        let bytes = g.write();
        assert_eq!(Globe::read(&bytes).unwrap(), g);
        // A changed byte, a cut file and another file are refused.
        let mut bad = bytes.clone();
        bad[30] ^= 1;
        assert!(Globe::read(&bad).is_err());
        assert!(Globe::read(&bytes[..bytes.len() - 3]).is_err());
        assert!(Globe::read(b"not a globe file, not a globe file").is_err());
    }

    #[test]
    fn grid_lines_are_cell_edges_over_the_view() {
        // Over the Busa at tile level: every point of every line lies on an edge of a
        // level-13 cell of face 2, and the four edges of the start's tile are among them.
        let m = s2cell::xyz_of_latlon(45.885, 10.842);
        let radius = 4000.0 / 6_371_000.0;
        let lines = grid_lines(m, radius, 13, 0.01);
        assert!(!lines.is_empty());
        let size = (1u64 << 13) as f64;
        let on_line = |x: f64| ((x * size).round() - x * size).abs() < 1e-6;
        let tile = Cell::of_latlon(45.885, 10.842, 13);
        let (mut s_lines, mut t_lines) = (BTreeSet::new(), BTreeSet::new());
        for l in &lines {
            let st: Vec<(u8, f64, f64)> = l.iter().map(|&p| s2cell::face_st(p)).collect();
            assert!(st.iter().all(|x| x.0 == 2));
            if st.iter().all(|x| on_line(x.1)) && (st[0].1 - st[st.len() - 1].1).abs() < 1e-12 {
                s_lines.insert((st[0].1 * size).round() as u32);
            } else {
                assert!(st.iter().all(|x| on_line(x.2)), "a line off the grid");
                t_lines.insert((st[0].2 * size).round() as u32);
            }
            // It reaches across the cap.
            assert!(angle(l[0], l[l.len() - 1]) > radius);
        }
        assert!(s_lines.contains(&tile.i) && s_lines.contains(&(tile.i + 1)));
        assert!(t_lines.contains(&tile.j) && t_lines.contains(&(tile.j + 1)));
        // A few lines, not the face's 8,193.
        assert!(s_lines.len() < 40 && t_lines.len() < 40, "{} {}", s_lines.len(), t_lines.len());
    }

    #[test]
    fn grid_lines_over_the_whole_earth() {
        // From far away, at directory level: lines on three faces or more, each piece
        // short; a level too fine for the view gives none.
        let m = s2cell::xyz_of_latlon(45.885, 10.842);
        let lines = grid_lines(m, 1.3, 5, 0.02);
        let faces: BTreeSet<u8> = lines.iter().map(|l| s2cell::face_of(l[l.len() / 2])).collect();
        assert!(faces.len() >= 3, "{faces:?}");
        for l in &lines {
            for w in l.windows(2) {
                assert!(angle(w[0], w[1]) <= 0.02 + 1e-9);
            }
        }
        assert!(grid_lines(m, 1.3, 13, 0.02).is_empty());
    }

    #[test]
    fn a_cell_patch_covers_its_cell() {
        let c = Cell::of_latlon(45.885, 10.842, 13);
        let (pts, tris) = cell_patch(c, 2);
        assert_eq!((pts.len(), tris.len()), (9, 24));
        // Its corners are the cell's, its triangles face outwards, its middle is in it.
        let k = c.corners_xyz().map(unit);
        for (a, b) in [(pts[0], k[0]), (pts[2], k[1]), (pts[8], k[2]), (pts[6], k[3])] {
            assert!(angle(a, b) < 1e-12);
        }
        for t in tris.chunks_exact(3) {
            let [a, b, d] = [t[0], t[1], t[2]].map(|i| pts[i as usize]);
            let (u, v) = ([b[0] - a[0], b[1] - a[1], b[2] - a[2]], [d[0] - a[0], d[1] - a[1], d[2] - a[2]]);
            let n = [u[1] * v[2] - u[2] * v[1], u[2] * v[0] - u[0] * v[2], u[0] * v[1] - u[1] * v[0]];
            assert!(dot(n, a) > 0.0);
        }
        assert_eq!(Cell::of_xyz(pts[4], 13), c);
        // A face whose (s, t) runs the other way round (face 1) faces outwards too.
        let (pts, tris) = cell_patch(Cell { face: 1, level: 3, i: 2, j: 5 }, 1);
        let [a, b, d] = [tris[0], tris[1], tris[2]].map(|i| pts[i as usize]);
        let (u, v) = ([b[0] - a[0], b[1] - a[1], b[2] - a[2]], [d[0] - a[0], d[1] - a[1], d[2] - a[2]]);
        let n = [u[1] * v[2] - u[2] * v[1], u[2] * v[0] - u[0] * v[2], u[0] * v[1] - u[1] * v[0]];
        assert!(dot(n, a) > 0.0);
    }

    #[test]
    fn an_inset_covers_its_cell_once() {
        // The square and its frame add up to the cell's area on the sphere, the square
        // having its share of the (s, t) area; none and all are the cell alone.
        let c = Cell::of_latlon(45.885, 10.842, 9);
        let area = |parts: &[(Vec<[f64; 3]>, Vec<u32>)]| -> f64 {
            parts
                .iter()
                .flat_map(|(p, t)| t.chunks_exact(3).map(move |t| [t[0], t[1], t[2]].map(|i| p[i as usize])))
                .map(|[a, b, d]| {
                    let (u, v) = ([b[0] - a[0], b[1] - a[1], b[2] - a[2]], [d[0] - a[0], d[1] - a[1], d[2] - a[2]]);
                    let n = [u[1] * v[2] - u[2] * v[1], u[2] * v[0] - u[0] * v[2], u[0] * v[1] - u[1] * v[0]];
                    0.5 * dot(n, n).sqrt()
                })
                .sum()
        };
        let whole = area(&[cell_patch(c, 4)]);
        let (square, frame) = cell_inset(c, 4, 0.25);
        assert_eq!((square.len(), frame.len()), (1, 4));
        assert!((area(&square) + area(&frame) - whole).abs() < 1e-6 * whole);
        assert!((area(&square) / whole - 0.25).abs() < 0.01);
        let (square, frame) = cell_inset(c, 4, 0.0);
        assert!(square.is_empty() && (area(&frame) - whole).abs() < 1e-12 * whole);
        let (square, frame) = cell_inset(c, 4, 1.0);
        assert!(frame.is_empty() && (area(&square) - whole).abs() < 1e-12 * whole);
    }

    #[test]
    fn lit_cells_and_the_ray() {
        let tile = Cell::of_latlon(45.885, 10.842, 13);
        let far = lit([tile, tile.neighbours()[0].unwrap()], 9);
        assert_eq!(far.into_iter().collect::<Vec<_>>(), vec![tile.parent(9)]);
        assert!(lit([tile.parent(9)], 13).is_empty());
        // A ray from above the Busa straight down meets it; one past the earth misses.
        let m = s2cell::xyz_of_latlon(45.885, 10.842);
        let hit = ray_hit(m.map(|x| 3.0 * x), m.map(|x| -x)).unwrap();
        assert!(angle(hit, m) < 1e-12);
        assert!(ray_hit([3.0, 0.0, 0.0], [0.0, 1.0, 0.0]).is_none());
        assert!(ray_hit(m.map(|x| 3.0 * x), m).is_none());
    }
}

#[cfg(test)]
mod earth_tests {
    use super::*;

    /// The file the game carries (`examples/globe_pack.rs`).
    const EARTH: &[u8] = include_bytes!("../globe/earth.m7globe");

    #[test]
    fn the_earth_file() {
        let g = Globe::read(EARTH).unwrap();
        // The land: 28.83 % of the sphere, the area of Natural Earth's 1:50 million rings
        // (the pack tool prints both); the water on it 0.29 %.
        assert!((g.land.share_of_sphere() - 0.28825).abs() < 2e-4, "{}", g.land.share_of_sphere());
        assert!((g.water.share_of_sphere() - 0.00287).abs() < 2e-4, "{}", g.water.share_of_sphere());
        // Places: Rome and the south pole's ice are land, the mid Atlantic is not; the
        // Caspian (a hole in the land set) and Lake Superior are water.
        assert!(g.land.holds([12.5, 41.9]) && g.land.holds([40.0, -85.0]));
        assert!(!g.land.holds([-30.0, 30.0]));
        assert!(g.water.holds([51.0, 42.0]) && g.water.holds([-87.5, 47.7]));
        assert!(!g.water.holds([12.5, 41.9]));
        // No triangle is longer than the limit; the coast has no piece over a degree and
        // none along the 180th meridian.
        for f in [&g.land, &g.water, &g.islands] {
            for t in f.tris.chunks_exact(3) {
                for k in 0..3 {
                    let (a, b) = (f.points[t[k] as usize], f.points[t[(k + 1) % 3] as usize]);
                    assert!(edge_deg([a[0] as f64, a[1] as f64], [b[0] as f64, b[1] as f64]) <= MAX_EDGE + 1e-3);
                }
            }
        }
        for l in &g.coast {
            for w in l.windows(2) {
                assert!(edge_deg([w[0][0] as f64, w[0][1] as f64], [w[1][0] as f64, w[1][1] as f64]) <= 1.0 + 1e-3);
                assert!(!(w[0][0].abs() >= 179.999 && w[1][0].abs() >= 179.999));
            }
        }
    }
}

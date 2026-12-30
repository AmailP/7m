//! The lines of the map, roads, streams, rails and tracks, and its houses, as one mesh for a height.

use super::*;
use m7_osm_format::way;

/// The lines and houses of a cell.
#[derive(Default)]
pub(super) struct Lines {
    pub(super) ways: Vec<Way>,
    /// Three corners a triangle.
    pub(super) houses: Vec<[f64; 3]>,
}

/// A line of the map: what it is, whether it is in a tunnel, and its points on the sphere.
pub(super) struct Way {
    pub(super) rank: u8,
    pub(super) under: bool,
    /// Of a main road seen from far: the brick's cell it lies in, whose own roads take its place.
    pub(super) of: Option<Cell>,
    pub(super) pts: Vec<[f64; 3]>,
}

pub(super) const STREAM: u8 = 20;
pub(super) const RAIL: u8 = 21;
pub(super) const TRACK: u8 = 12;

/// A road's rank: 0 a motorway, 5 a street, 6 a way to a house; its width on the ground [m] and on screen [points], the
/// height it is drawn from [km], its colour.
fn look(rank: u8) -> (f64, f64, f64, C3) {
    match rank {
        0 => (20.0, 3.0, 400.0, [0.89, 0.50, 0.38]),
        1 => (12.0, 2.6, 300.0, [0.94, 0.64, 0.40]),
        2 => (9.0, 2.4, 260.0, [0.97, 0.78, 0.44]),
        3 => (7.5, 2.0, 90.0, [0.98, 0.88, 0.56]),
        4 => (6.5, 1.7, 45.0, [0.99, 0.95, 0.76]),
        5 => (5.5, 1.25, 20.0, [1.0, 1.0, 1.0]),
        6 => (4.0, 0.9, 9.0, [1.0, 1.0, 1.0]),
        TRACK => (2.0, 0.7, 7.0, [0.66, 0.56, 0.44]),
        STREAM => (5.0, 1.1, 40.0, PALE.water),
        _ => (3.0, 1.0, 60.0, [0.45, 0.43, 0.45]),
    }
}

pub(super) fn rank_of(kind: u8) -> u8 {
    match kind {
        way::MOTORWAY => 0,
        way::TRUNK | way::MOTORWAY_LINK => 1,
        way::PRIMARY | way::TRUNK_LINK => 2,
        way::SECONDARY | way::PRIMARY_LINK => 3,
        way::TERTIARY | way::SECONDARY_LINK | way::TERTIARY_LINK => 4,
        way::SERVICE | way::PEDESTRIAN => 6,
        _ => 5,
    }
}

/// A simple outline as triangles, by cutting ears.
pub(super) fn ears(p: &[P]) -> Vec<[usize; 3]> {
    let turn = |a: P, b: P, c: P| (b[0] - a[0]) * (c[1] - a[1]) - (b[1] - a[1]) * (c[0] - a[0]);
    let mut left: Vec<usize> = (0..p.len()).collect();
    if (0..p.len()).map(|i| { let (a, b) = (p[i], p[(i + 1) % p.len()]); a[0] * b[1] - b[0] * a[1] }).sum::<f64>() < 0.0 {
        left.reverse();
    }
    let mut out = Vec::new();
    while left.len() > 3 {
        let n = left.len();
        let ear = (0..n).find(|&i| {
            let [a, b, c] = [left[(i + n - 1) % n], left[i], left[(i + 1) % n]];
            turn(p[a], p[b], p[c]) > 0.0 && left.iter().all(|&q| q == a || q == b || q == c || !(turn(p[a], p[b], p[q]) >= 0.0 && turn(p[b], p[c], p[q]) >= 0.0 && turn(p[c], p[a], p[q]) >= 0.0))
        });
        let i = ear.unwrap_or(0);
        out.push([left[(i + n - 1) % n], left[i], left[(i + 1) % n]]);
        left.remove(i);
    }
    if left.len() == 3 {
        out.push([left[0], left[1], left[2]]);
    }
    out
}

/// A band of `half` kilometres to each side of a line, its corners cut square where it turns sharply.
fn band(pos: &mut Vec<[f32; 3]>, nor: &mut Vec<[f32; 3]>, col: &mut Vec<[f32; 4]>, idx: &mut Vec<u32>, l: &[[f64; 3]], half: f64, c: [f32; 4]) {
    let side = |a: [f64; 3], b: [f64; 3]| unit(cross(a, b));
    let sides: Vec<Option<[f64; 3]>> = l.windows(2).map(|w| (w[0] != w[1]).then(|| side(w[0], w[1]))).collect();
    let base = pos.len() as u32;
    let mut last = None;
    for (n, p) in l.iter().enumerate() {
        let before = (0..n).rev().find_map(|k| sides[k]).or(last);
        let after = (n..sides.len()).find_map(|k| sides[k]);
        let (Some(a), Some(b)) = (before.or(after), after.or(before)) else { return };
        last = Some(a);
        // (a line that turns right back has no middle between its two sides)
        let sum = [0, 1, 2].map(|i| a[i] + b[i]);
        let m = if dot(sum, sum) > 1e-9 { unit(sum) } else { a };
        let longer = (1.0 / dot(m, a).abs().max(0.45)).min(2.2);
        for s in [1.0, -1.0] {
            let q = [0, 1, 2].map(|i| p[i] + s * m[i] * half * longer / R);
            pos.push(vertex(q, R));
            nor.push(vertex(q, 1.0));
            col.push(c);
        }
        if n > 0 {
            let k = base + 2 * n as u32;
            idx.extend([k - 2, k - 1, k, k, k - 1, k + 1]);
        }
    }
}

/// The mesh of the lines and houses of some cells from a height, `km` of ground to a point of the screen.
pub(super) fn lines_mesh(all: &[(Cell, Arc<Lines>)], up: f64, km: f64, dark: bool) -> Option<Mesh> {
    let ink = Ink::of(dark);
    let (mut pos, mut nor, mut col, mut idx) = (Vec::new(), Vec::new(), Vec::new(), Vec::new());
    let clear = |from: f64| ((from / up).ln() / 0.35).clamp(0.0, 1.0) as f32;
    let own: BTreeSet<Cell> = all.iter().filter(|l| l.0.level > 9 && l.1.ways.iter().any(|w| w.rank < TRACK)).map(|l| l.0).collect();
    let shown = |w: &&Way| clear(look(w.rank).2) > 0.0 && w.of.is_none_or(|c| !own.contains(&c));
    let mut order: Vec<&Way> = all.iter().flat_map(|l| &l.1.ways).filter(shown).collect();
    order.sort_by_key(|w| std::cmp::Reverse(w.rank));
    let of = |c: C3, a: f32| linear([c[0], c[1], c[2], a]);
    let width = |w: &Way| {
        let (m, points, ..) = look(w.rank);
        (0.5 * points * km).max(0.0005 * m)
    };
    for w in order.iter().filter(|w| w.rank == STREAM && !w.under) {
        band(&mut pos, &mut nor, &mut col, &mut idx, &w.pts, width(w), of(if dark { [0.24, 0.40, 0.52] } else { ink.water }, clear(40.0)));
    }
    let seen = clear(26.0);
    if seen > 0.0 {
        let c = of(ink.house, 0.95 * seen);
        for d in all.iter().flat_map(|l| &l.1.houses) {
            idx.push(pos.len() as u32);
            pos.push(vertex(*d, R));
            nor.push(vertex(*d, 1.0));
            col.push(c);
        }
    }
    for w in order.iter().filter(|w| w.rank == TRACK || w.rank == RAIL) {
        let (.., from, c) = look(w.rank);
        band(&mut pos, &mut nor, &mut col, &mut idx, &w.pts, width(w), of(c, clear(from) * if w.under { 0.25 } else { 0.8 }));
    }
    // (every road's edge under every road, so that they open into each other where they meet)
    for edge in [true, false] {
        for w in order.iter().filter(|w| w.rank < TRACK) {
            let (.., from, c) = look(w.rank);
            let a = clear(from) * if w.under { 0.35 } else { 1.0 };
            // (white streets glare on the dark ground)
            let c = if dark { c.map(|v| 0.88 * v) } else { c };
            let (half, c) = if edge { (width(w) + 0.55 * km, of(ink.edge, 0.8 * a)) } else { (width(w), of(c, a)) };
            band(&mut pos, &mut nor, &mut col, &mut idx, &w.pts, half, c);
        }
    }
    (!idx.is_empty()).then(|| {
        Mesh::new(PrimitiveTopology::TriangleList, RenderAssetUsages::RENDER_WORLD)
            .with_inserted_attribute(Mesh::ATTRIBUTE_POSITION, pos)
            .with_inserted_attribute(Mesh::ATTRIBUTE_NORMAL, nor)
            .with_inserted_attribute(Mesh::ATTRIBUTE_COLOR, col)
            .with_inserted_indices(Indices::U32(idx))
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    /// An outline with a corner that goes in is cut into triangles of its own area, whichever way round it is given.
    #[test]
    fn an_outline_is_cut_into_its_own_area() {
        let mut p: Vec<P> = vec![[0.0, 0.0], [4.0, 0.0], [4.0, 1.0], [1.0, 1.0], [1.0, 3.0], [0.0, 3.0]];
        for _ in 0..2 {
            let t = ears(&p);
            let area: f64 = t.iter().map(|t| { let [a, b, c] = t.map(|i| p[i]); ((b[0] - a[0]) * (c[1] - a[1]) - (b[1] - a[1]) * (c[0] - a[0])).abs() / 2.0 }).sum();
            assert_eq!((t.len(), area), (4, 6.0));
            p.reverse();
        }
        assert!(ears(&p[..2]).is_empty());
    }

    /// A road's band has two corners at each of its points, half its width to each side.
    #[test]
    fn a_band_is_as_wide_as_asked() {
        let l: Vec<_> = (0..3).map(|i| s2cell::xyz_of_latlon(0.0, 0.01 * i as f64)).collect();
        let (mut pos, mut nor, mut col, mut idx) = (Vec::new(), Vec::new(), Vec::new(), Vec::new());
        band(&mut pos, &mut nor, &mut col, &mut idx, &l, 0.5, [1.0; 4]);
        assert_eq!((pos.len(), nor.len(), col.len(), idx.len()), (6, 6, 6, 12));
        for k in pos.chunks(2) {
            let wide = Vec3::from(k[0]).distance(Vec3::from(k[1]));
            assert!((wide - 1.0).abs() < 2e-3, "{wide}");
        }
        // One that turns right back, or stands still, has no corner that is no number.
        band(&mut pos, &mut nor, &mut col, &mut idx, &[l[0], l[1], l[1], l[0]], 0.5, [1.0; 4]);
        assert!(pos.len() == 14 && pos.iter().flatten().all(|v| v.is_finite()));
    }
}

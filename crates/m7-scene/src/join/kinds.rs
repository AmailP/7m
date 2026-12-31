//! Areas of ours that say what kind of ground lies there: each is laid over the map's land as one more piece of it. A paved
//! one is a paved square of the plan too ([`super::meets::Plan`]), wherever it lies.

use super::meets::WIDEST;
use super::plan::{bounds, dist, inside, metres, rings, to_piece, P2};
use super::Maps;
use m7_osm_format::{key, land, line, Brick, Land, Tags};

/// What of ours lies on the ground in an outline (`crate::placed::Look::ground`).
#[derive(Clone, Debug, PartialEq)]
pub struct KindArea {
    /// `land::*`. Paving is a `SQUARE`: in a car park the walls of the map would go.
    pub kind: u8,
    /// `surface::*`, of paving, and always said there.
    pub surface: Option<i32>,
    /// `grows::*`, of an orchard: vines make a vineyard of it.
    pub grows: Option<i32>,
    /// Corners in turn, in the brick's frame [m].
    pub outline: Vec<P2>,
}

/// Lays the areas over a map's land, in their order, after all the map has there. The map is one put together already: in
/// several bricks' maps an area would be there several times.
pub fn lay(map: &mut Brick, kinds: &[KindArea]) {
    let piece = |a: &KindArea| {
        let mut tags = Tags::default();
        tags.say(key::SURFACE, a.surface);
        tags.say(key::GROWS, a.grows);
        Land { kind: a.kind, tags, rings: vec![a.outline.iter().map(|p| p.map(|v| (v * 100.0).round() as i32)).collect()] }
    };
    map.land.extend(kinds.iter().map(piece));
}

/// Whether the ring `b` lies in the ring `a` with all it goes round.
fn wholly(a: &[P2], b: &[P2]) -> bool {
    b.iter().all(|p| inside(a, *p)) && !cross(a, b)
}

/// Whether a side of one ring crosses one of the other.
fn cross(a: &[P2], b: &[P2]) -> bool {
    let sides = |r: &[P2]| (0..r.len()).map(|i| (r[i], r[(i + 1) % r.len()])).collect::<Vec<_>>();
    // (above 0: `p` lies right of the way from `a` to `b`, x being east and z south)
    let right = |(a, b): (P2, P2), p: P2| (b[0] - a[0]) * (p[1] - a[1]) - (b[1] - a[1]) * (p[0] - a[0]);
    let of_b = sides(b);
    let meets = |s: (P2, P2), t: (P2, P2)| (right(s, t.0) > 0.0) != (right(s, t.1) > 0.0) && (right(t, s.0) > 0.0) != (right(t, s.1) > 0.0);
    sides(a).into_iter().any(|s| of_b.iter().any(|t| meets(s, *t)))
}

/// Whether one of these areas lies over all of a ring: what is paved in it is no paving any more.
pub fn covered(kinds: &[KindArea], ring: &[P2]) -> bool {
    kinds.iter().any(|a| wholly(&a.outline, ring))
}

/// The paving among the areas, but for what a later one covers wholly.
pub fn paved(kinds: &[KindArea]) -> impl Iterator<Item = &KindArea> {
    kinds.iter().enumerate().filter(|(n, a)| a.kind == land::SQUARE && !covered(&kinds[n + 1..], &a.outline)).map(|(_, a)| a)
}

/// Whether paving in this outline is too wide for a square that a street joins: it is paved ground alone, as a car park of
/// the map so wide is.
pub fn too_wide(outline: &[P2]) -> bool {
    let b = bounds(outline);
    b[1] - b[0] >= WIDEST || b[3] - b[2] >= WIDEST
}

/// Whether an outline holds open water by the map alone: a lake of it, or the sea, which lies right of its coast's lines.
/// `maps`: of the bricks the outline lies in. (Not by the ground as measured, which a brick knows a little past its sides
/// alone: two bricks have to say the same.)
pub fn on_water(maps: &Maps, outline: &[P2]) -> bool {
    let lake = |w: &m7_osm_format::Water| {
        let r = rings(&w.rings);
        let holds = |p: &P2| r.iter().filter(|r| inside(r, *p)).count() % 2 == 1;
        outline.iter().any(holds) || r.iter().any(|r| r.iter().any(|p| inside(outline, *p)) || cross(outline, r))
    };
    if maps.iter().flat_map(|m| &m.1.waters).any(lake) {
        return true;
    }
    let coast = || maps.iter().flat_map(|m| &m.1.lines).filter(|l| l.kind == line::COAST).map(|l| metres(&l.pts));
    let sides: Vec<(P2, P2)> = coast().flat_map(|l| l.windows(2).map(|w| (w[0], w[1])).collect::<Vec<_>>()).collect();
    let over = |&(a, b): &(P2, P2)| inside(outline, a) || inside(outline, b) || cross(outline, &[a, b]);
    if sides.iter().any(over) {
        return true;
    }
    // (none crosses it: all of it lies on one side of the nearest. Of two that meet in the nearest point the one that is
    // seen more squarely says which)
    let p = outline[0];
    let off = |&(a, b): &(P2, P2)| {
        let l = dist(a, b).max(1e-9);
        (to_piece(p, a, b), ((b[0] - a[0]) * (p[1] - a[1]) - (b[1] - a[1]) * (p[0] - a[0])) / l)
    };
    let near = sides.iter().map(off).min_by(|a, b| if (a.0 - b.0).abs() < 1e-6 { b.1.abs().total_cmp(&a.1.abs()) } else { a.0.total_cmp(&b.0) });
    near.is_some_and(|n| n.1 > 0.0)
}

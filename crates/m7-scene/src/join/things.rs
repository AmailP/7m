//! What stands and grows on the ground of a brick: houses, walls, trees, the railway, lamps
//! and signs, and the land's cover.

use super::held;
use super::houses;
use super::land::{Land, DRY};
use super::laid::{Boxes, Outlines};
use super::meets::{Paved, Plan};
use super::plan::{along, bounds, dist, fill, inside, metres, rings, split, to_piece, Draw, Win, P2};
use super::roads::Roads;
use super::{TreeArea, TreeList, Trees};
use crate::shapes::DeckFrame;
use crate::terrain::RAIL_TOP;
use crate::format::{prop, Behind, roof, scenery, wall, Building, Cover, CoverGrid, Line3, Marks, Prop, RoadKind, Scenery, StructKind, Structure, Tree, Wall, BAYS, COVER_TILE, STONE_WALLS};
use crate::lattice::{Dense, Lattice};
use m7_cells::object::LEVEL;
use m7_cells::s2frame::S2Frame;
use crate::ground::STATION;
use m7_osm_format::{barrier, grows, house, key, land, line, over, roof as said, thing, way, Brick, Line};
use m7_open_format::{Top, NODE};
use std::collections::HashSet;

/// Plaster: whites, creams, ochres, pale pinks (as photographs of the coast's towns show
/// them; our own choice of colours).
const PLASTER: [[u8; 3]; 12] = [[238, 234, 224], [232, 224, 204], [236, 222, 188], [226, 200, 150], [214, 180, 120], [232, 204, 186], [224, 186, 168], [218, 208, 190], [242, 238, 230], [206, 190, 160], [240, 196, 156], [238, 206, 200]];
/// Terracotta tiles, the older roofs' tan ones, and flat roofs' greys and creams.
const TILES: [[u8; 3]; 5] = [[208, 112, 78], [202, 108, 74], [212, 118, 82], [204, 114, 80], [200, 106, 72]];
const TAN_TILES: [[u8; 3]; 3] = [[176, 132, 96], [168, 124, 90], [184, 140, 104]];
const FLAT: [[u8; 3]; 3] = [[196, 194, 188], [214, 208, 192], [184, 180, 172]];
const POSTS: [[u8; 3]; 2] = [[150, 146, 140], [170, 168, 162]];
/// From this outline on a house may have a flat roof [m²]: the blocks of flats, schools and
/// halls; the small ones have tiles.
const LARGE: f64 = 150.0;
/// A storey [m].
const STOREY: f64 = 3.0;
/// A house of a tight row has four storeys at most: what stands higher is a block or a church, drawn whole [m].
const IN_ROWS: f64 = 4.0 * STOREY + 0.5;

pub fn area(p: &[P2]) -> f64 {
    0.5 * (0..p.len()).map(|i| (p[i], p[(i + 1) % p.len()])).map(|(a, b)| a[0] * b[1] - b[0] * a[1]).sum::<f64>().abs()
}

/// The smallest rectangle round an outline, one of its sides along one of the outline's: the
/// heading of its long side (0 along x, towards -z positive) and its short side [m].
fn rectangle(pts: &[P2]) -> (f64, f64) {
    let mut best = (f64::INFINITY, 0.0, 0.0);
    for i in 0..pts.len() {
        let (a, b) = (pts[i], pts[(i + 1) % pts.len()]);
        let l = dist(a, b);
        if l < 0.05 {
            continue;
        }
        let u = [(b[0] - a[0]) / l, (b[1] - a[1]) / l];
        let turned: Vec<P2> = pts.iter().map(|p| [p[0] * u[0] + p[1] * u[1], p[1] * u[0] - p[0] * u[1]]).collect();
        let r = bounds(&turned);
        let (w, d) = (r[1] - r[0], r[3] - r[2]);
        if w * d < best.0 - 1e-6 {
            let long = if w >= d { u } else { [-u[1], u[0]] };
            best = (w * d, (-long[1]).atan2(long[0]).rem_euclid(std::f64::consts::PI), w.min(d));
        }
    }
    (best.1, best.2)
}

fn colour(h: &Line, k: u8) -> Option<[u8; 3]> {
    h.tags.get(k).map(|c| [(c >> 16) as u8, (c >> 8) as u8, c as u8])
}

/// How high the battlements of a castle, a fort or a tower stand over its wall [m] (an estimate).
const MERLON: f64 = 0.6;

/// A house on its ground: as the map describes it, as high as the lidar shows it. That is the 90th percentile over it;
/// an open house (`open`) has its middle there, since one outline may hold roofs at several heights.
fn building(h: &Line, land: &Land, open: bool) -> Option<Building> {
    let pts = metres(&h.pts);
    let foots: Vec<f64> = split(&[&pts[..], &pts[..1]].concat(), 4.0).iter().map(|p| land.at(*p)).filter(|y| y.is_finite()).collect();
    if foots.is_empty() {
        return None;
    }
    let (foot, floor) = foots.iter().fold((f64::MAX, f64::MIN), |a, y| (a.0.min(*y), a.1.max(*y)));
    let size = area(&pts);
    let (ridge, short) = rectangle(&pts);
    let mut d = Draw::of([h.id as i64, 1, 0]);
    let r = d.next();
    let stone = h.tags.is(key::HISTORIC, 1) || matches!(h.kind, house::RUIN | house::STRONGHOLD | house::PLAIN_TOWER | house::CHURCH);
    // What it is likely to be, where neither the map nor the lidar says: all our own estimates, a castle or a
    // town's gate 6 to 7 m high.
    let (mut height, mut top) = match h.kind {
        house::SHELTER => (2.8 + 0.4 * r, roof::SHELTER),
        house::RUIN => (1.6 + 1.6 * r, roof::NONE),
        house::STRONGHOLD | house::PLAIN_TOWER => (6.0 + r, roof::BASTION),
        house::CHURCH => (8.0 + r, roof::GABLE),
        house::STATION => (6.4 + 0.2 * r, roof::HIP),
        house::GREENHOUSE => (2.6 + 0.4 * r, roof::GABLE),
        house::HALL if size >= LARGE => (4.2 + r, roof::FLAT),
        _ if size < 90.0 => (2.8 + 0.6 * r, roof::GABLE),
        _ if size < 250.0 => (if d.next() < 0.6 { 6.1 + 0.5 * r } else { 3.3 + 0.4 * r }, roof::GABLE),
        _ => (6.3 + 0.6 * r, roof::FLAT),
    };
    let house = !matches!(top, roof::NONE | roof::BASTION | roof::SHELTER);
    if house {
        top = match h.tags.get(key::ROOF) {
            Some(said::FLAT) => roof::FLAT,
            Some(said::GABLE) => roof::GABLE,
            Some(said::HIP) => roof::HIP,
            _ => top,
        };
    }
    let mut rise = if matches!(top, roof::GABLE | roof::HIP) { (0.19 * short).clamp(0.5, 2.4) } else if top == roof::SHELTER { 0.25 } else { 0.0 };
    let tagged = h.tags.get(key::HEIGHT).map(|v| v as f64 * 0.01).or_else(|| h.tags.get(key::STOREYS).filter(|n| *n > 0).map(|n| STOREY * n as f64 + 0.5 + rise));
    // What the lidar shows over it: 1 m in from its walls where it is that wide.
    let mut seen: Vec<[f64; 2]> = Vec::new();
    let b = bounds(&pts);
    let (nx, nz) = ((b[1] - b[0]).ceil() as usize, (b[3] - b[2]).ceil() as usize);
    for k in 0..nz.min(400) {
        for i in 0..nx.min(400) {
            let p = [b[0] + 0.5 + i as f64, b[2] + 0.5 + k as f64];
            if inside(&pts, p) {
                let up = land.stands(p);
                let deep = (0..pts.len()).all(|i| to_piece(p, pts[i], pts[(i + 1) % pts.len()]) >= 1.0);
                seen.push([up + land.at(p) - floor, if deep { up } else { -1.0 - up }]);
            }
        }
    }
    let deep = seen.iter().filter(|s| s[1] >= 0.0).count() >= 3;
    let of = |k: usize, f: f64| {
        let mut v: Vec<f64> = seen.iter().filter(|s| !deep || s[1] >= 0.0).map(|s| if k == 1 && s[1] < 0.0 { -1.0 - s[1] } else { s[k] }).filter(|v| v.is_finite()).collect();
        v.sort_by(f64::total_cmp);
        (v.len() >= 3).then(|| v[((v.len() - 1) as f64 * f).round() as usize])
    };
    let shown = of(1, 0.9).zip(of(0, 0.9)).filter(|(up, t)| (2.5..=60.0).contains(up) && (2.2..=60.0).contains(t)).map(|x| x.1);
    let low = of(0, 0.1).unwrap_or(0.0);
    let amid = if open { of(0, 0.5) } else { None };
    match shown {
        Some(t) if house => {
            if top == roof::FLAT || (t - low < 0.4 && size >= LARGE && h.tags.get(key::ROOF).is_none()) {
                (top, rise, height) = (roof::FLAT, 0.0, amid.map_or(t, |m| m.max(2.2)));
            } else {
                rise = ((t - low) / 0.8).clamp(0.5, 3.0).min(0.5 * t);
                // (half a pitched roof lies under the middle of its rise)
                height = amid.map_or(t - rise, |m| m - 0.5 * rise).max(2.2);
            }
        }
        Some(t) if top == roof::BASTION => height = t.max(3.0),
        _ => {
            if let Some(t) = tagged {
                // (an open house's own figure is a middle too)
                height = (t - if open { 0.5 * rise } else { rise }).max(2.2);
            }
        }
    }
    let wall = match h.kind {
        house::STATION => STATION,
        house::SHELTER => d.pick(&POSTS),
        house::GREENHOUSE => FLAT[1],
        _ if stone => d.pick(&STONE_WALLS),
        _ => d.pick(&PLASTER),
    };
    let tiles = d.next();
    let cover = match top {
        roof::NONE | roof::BASTION => d.pick(&STONE_WALLS),
        roof::FLAT | roof::SHELTER => d.pick(&FLAT),
        _ if h.kind == house::GREENHOUSE => FLAT[1],
        _ if tiles < 0.15 => d.pick(&TAN_TILES),
        _ => d.pick(&TILES),
    };
    if h.kind == house::STRONGHOLD {
        rise = MERLON;
    }
    Some(Building { pts, foot, floor, height, roof: top, roof_h: rise, ridge, wall_rgb: colour(h, key::WALL_COLOUR).unwrap_or(wall), roof_rgb: colour(h, key::ROOF_COLOUR).unwrap_or(cover), marks: Marks::default() })
}

/// The houses: the map's, each with the look its tags give it, and the open ones in use ([`houses`]).
/// What the lidar shows where neither has one is vegetation ([`trees`]), and is listed by [`unmapped`]; in the ground's areas that say so
/// ([`m7_open_format::Area`]) a town's blocks get houses there ([`lots`]), but not on what is kept `clear`. With each, whether it is an open one.
pub fn buildings(map: &Brick, paved: &[Paved], land: &Land, roads: &Roads, clear: &[Vec<P2>]) -> Vec<(Building, bool)> {
    let marked = |h: &Line, b: Building| {
        let in_rows = h.tags.is(key::IN_ROWS, 1) && b.height < IN_ROWS && h.kind != house::STATION;
        Building { marks: Marks { in_rows, ..Marks::default() }, ..b }
    };
    let one = |h: &Line| match houses::is_open(h) {
        true => building(h, land, true).map(|b| (b, true)),
        false => building(h, land, false).map(|b| (marked(h, b), false)),
    };
    let mut out: Vec<(Building, bool)> = super::side::each(&map.houses, one).into_iter().flatten().collect();
    let areas: Vec<Vec<P2>> = land.ground.areas.iter().filter(|a| a.houses_from_lidar).map(|a| metres(&a.outline)).collect();
    if !areas.is_empty() {
        // (one that lies across an area's outline goes by its middle, in every brick that has a part of it)
        let within = |h: &Line| {
            let p = m7_osm_format::middle(&h.pts).map(|v| v as f64 * 0.01);
            areas.iter().any(|a| inside(a, p))
        };
        let more = lots(map, paved, land, roads, clear);
        out.extend(more.iter().filter(|(h, _)| within(h)).filter_map(|(h, ridge)| Some((Building { ridge: *ridge, ..building(h, land, false)? }, false))));
    }
    out
}

/// Something that stands on a town's ground in the lidar and that the map does not have.
pub struct Unmapped {
    /// Its middle.
    pub at: P2,
    /// Its size [m²] and its greatest height [m].
    pub area: f64,
    pub height: f64,
    /// The share of it that is even as a roof is (blocks of houses 0.32 to 0.53, trees standing
    /// together 0.13 to 0.28: measured on blocks of 600 m² and more).
    pub even: f64,
}

/// A block of what stands in a town where the map has nothing: its nodes, side by side, and how much of
/// it has a surface like a roof's (0 to 1).
struct Block {
    nodes: Vec<usize>,
    even: f64,
}

/// On land the map calls a town, what stands there in the lidar clear of the roads, the squares, the
/// walls, the mapped houses and what is kept `clear`.
fn blocks(map: &Brick, paved: &[Paved], land: &Land, roads: &Roads, clear: &[Vec<P2>]) -> Vec<Block> {
    /// A roof is straight along its ridge or its slope: its surface bends less than this over two
    /// nodes [m] in one direction at least; a crown bends in all.
    const BEND: f64 = 0.25;
    let w = land.win;
    let mut town = vec![false; w.len()];
    for l in lands(map) {
        fill(&rings(&l.rings), &w, |n| town[n] = l.kind == land::TOWN);
    }
    if !town.contains(&true) {
        return Vec::new();
    }
    let mut stop = |r: &[Vec<P2>]| fill(r, &w, |n| town[n] = false);
    paved.iter().for_each(|s| stop(std::slice::from_ref(&s.ring)));
    let outlines: Vec<(Vec<P2>, [f64; 4])> = map.houses.iter().map(|h| metres(&h.pts)).chain(clear.iter().cloned()).map(|p| (bounds(&p), p)).map(|(b, p)| (p, b)).collect();
    // (a wall between a lane and a garden, a track and its poles)
    let lines = mapped(map).chain(rails(map)).chain(tracks(map)).map(|l| &l.pts).map(|p| metres(p));
    let round = |p: &[P2]| [&p[..], &p[..1]].concat();
    for l in outlines.iter().map(|(p, _)| round(p)).chain(lines) {
        along(&l, 1.0, |p, _| {
            if let Some(n) = w.nearest(p) {
                town[n] = false;
            }
        });
    }
    outlines.iter().for_each(|(p, _)| fill(std::slice::from_ref(p), &w, |n| town[n] = false));
    let bored = |r: usize, i: usize| roads.bored(r, i);
    let mut open: Vec<bool> = (0..w.len()).map(|n| town[n] && land.stands(w.place(n)) > 0.0 && land.h[n].is_finite() && land.wet[n] == DRY && roads.gap(w.place(n), bored) >= 1.0).collect();
    // (the surface at a node and beside it, whoever's it is)
    let top = |n: usize| land.h[n] as f64 + land.stands(w.place(n));
    let even = |n: usize| {
        let (i, k) = (n % w.ni, n / w.ni);
        i > 0 && k > 0 && i + 1 < w.ni && k + 1 < w.nk && [1, w.ni, w.ni + 1, w.ni - 1].iter().any(|d| (top(n - d) + top(n + d) - 2.0 * top(n)).abs() < BEND)
    };
    let mut out = Vec::new();
    for start in 0..w.len() {
        if !std::mem::take(&mut open[start]) {
            continue;
        }
        let mut block = vec![start];
        let mut at = 0;
        while at < block.len() {
            w.beside(block[at], |n| {
                if std::mem::take(&mut open[n]) {
                    block.push(n);
                }
            });
            at += 1;
        }
        let even = block.iter().filter(|n| even(**n)).count() as f64 / block.len() as f64;
        out.push(Block { nodes: block, even });
    }
    out
}

/// What stands in the lidar on land the map calls a town, clear of the roads, the squares, the walls and
/// the map's houses: its nodes side by side are one thing.
pub fn unmapped(map: &Brick, paved: &[Paved], land: &Land, roads: &Roads, clear: &[Vec<P2>]) -> Vec<Unmapped> {
    let w = land.win;
    let of = |b: Block| {
        let (n, area) = (b.nodes.len() as f64, b.nodes.len() as f64 * w.cell * w.cell);
        (area >= BLOCK).then(|| {
            let sum = b.nodes.iter().map(|n| w.place(*n)).fold([0.0; 2], |s, p| [s[0] + p[0], s[1] + p[1]]);
            let height = b.nodes.iter().map(|n| land.stands(w.place(*n))).fold(0.0, f64::max);
            Unmapped { at: sum.map(|v| v / n), area, height, even: b.even }
        })
    };
    blocks(map, paved, land, roads, clear).into_iter().filter_map(of).collect()
}

/// A house's width along its street [m] (an old town's roofs between their party walls), and
/// the depth from which a lot is two houses back to back [m] (estimates).
const FRONT: [f64; 2] = [5.0, 8.0];
const DEEP: f64 = 16.0;
/// The least block, and the least house of one [m²] (chosen: less is a shed, a car, a tree).
const BLOCK: f64 = 30.0;
const LOT: f64 = 15.0;
/// The least share of a block with a surface like a roof's. Measured on the coast road's town brick: blocks
/// of houses of 600 m² and more have 0.32 to 0.53 of it, trees standing together 0.13 to 0.28.
const ROOFED: f64 = 0.3;

/// The houses of a town's blocks that the map leaves out, and the heading of their ridges:
/// on land the map calls a town, what stands there in the lidar with a surface like a roof's,
/// clear of the roads, the squares, the walls and the mapped houses. A block (nodes side by
/// side) is cut along its longer side into lots as wide as a house, a deep one across too.
fn lots(map: &Brick, paved: &[Paved], land: &Land, roads: &Roads, kept: &[Vec<P2>]) -> Vec<(Line, f64)> {
    let w = land.win;
    let bored = |r: usize, i: usize| roads.bored(r, i);
    let outlines: Vec<(Vec<P2>, [f64; 4])> = map.houses.iter().map(|h| metres(&h.pts)).chain(kept.iter().cloned()).map(|p| (bounds(&p), p)).map(|(b, p)| (p, b)).collect();
    let half = 0.5 * w.cell;
    let mut out = Vec::new();
    for Block { nodes: block, .. } in blocks(map, paved, land, roads, kept).into_iter().filter(|b| b.even >= ROOFED && b.nodes.len() as f64 * w.cell * w.cell >= BLOCK) {
        let corners: Vec<P2> = block.iter().flat_map(|&n| [[-half, -half], [half, -half], [half, half], [-half, half]].map(|d| [w.place(n)[0] + d[0], w.place(n)[1] + d[1]])).collect();
        let (ridge, _) = rectangle(&hull(corners));
        let u = [ridge.cos(), -ridge.sin()];
        let turned: Vec<(P2, usize)> = block.iter().map(|&n| (w.place(n), n)).map(|(p, n)| ([p[0] * u[0] + p[1] * u[1], p[1] * u[0] - p[0] * u[1]], n)).collect();
        let b = bounds(turned.iter().map(|t| &t.0));
        // (its lots are drawn by the frame's own node: the same in every brick that holds it)
        let first = w.node(*block.iter().min_by_key(|n| w.node(**n)).unwrap());
        let mut d = Draw::of([first.0, first.1, 4]);
        let (mut from, end) = (b[0] - half, b[1] + half);
        while from < end {
            let wide = FRONT[0] + (FRONT[1] - FRONT[0]) * d.next();
            let to = if from + wide + FRONT[0] > end { end } else { from + wide };
            let mut strip: Vec<(f64, usize)> = turned.iter().filter(|t| t.0[0] >= from && t.0[0] < to).map(|t| (t.0[1], t.1)).collect();
            strip.sort_by(|a, b| a.0.total_cmp(&b.0));
            // (a gap of a node or more: a yard, or a lane the map does not have)
            for run in strip.chunk_by(|a, b| b.0 - a.0 <= 1.5 * w.cell) {
                let (lo, hi) = (run[0].0 - half, run[run.len() - 1].0 + half);
                let parts = ((hi - lo) / DEEP).ceil().max(1.0);
                for part in 0..parts as usize {
                    let (a, b) = (lo + (hi - lo) * part as f64 / parts, lo + (hi - lo) * (part + 1) as f64 / parts);
                    let own: Vec<usize> = run.iter().filter(|r| r.0 >= a && r.0 < b).map(|r| r.1).collect();
                    let near: Vec<&(Vec<P2>, [f64; 4])> = {
                        let c = [0.5 * (from + to), 0.5 * (a + b)];
                        let c = [c[0] * u[0] - c[1] * u[1], c[0] * u[1] + c[1] * u[0]];
                        outlines.iter().filter(|o| c[0] > o.1[0] - 20.0 && c[0] < o.1[1] + 20.0 && c[1] > o.1[2] - 20.0 && c[1] < o.1[3] + 20.0).collect()
                    };
                    let bad = |s: f64, t: f64| {
                        let p = [s * u[0] - t * u[1], s * u[1] + t * u[0]];
                        roads.gap(p, bored) < 0.3 || near.iter().any(|o| inside(&o.0, p))
                    };
                    let Some([p0, p1, a, b]) = clear([from, to, a, b], bad) else { continue };
                    if own.is_empty() || (p1 - p0) * (b - a) < LOT {
                        continue;
                    }
                    let pts = [[p0, a], [p1, a], [p1, b], [p0, b]].map(|q| [q[0] * u[0] - q[1] * u[1], q[0] * u[1] + q[1] * u[0]].map(|v: f64| (v * 100.0).round() as i32));
                    let id = w.node(own[0]);
                    out.push((Line { id: ((id.0 as u32 as u64) << 32) | id.1 as u32 as u64, pts: pts.to_vec(), ..Default::default() }, ridge));
                }
            }
            from = to;
        }
    }
    out
}

/// A lot [from, to along its block, from, to across it], its sides moved in by half a metre
/// at a time until nothing `bad` is on it; None: less than 3 m are left between two.
fn clear(mut lot: [f64; 4], bad: impl Fn(f64, f64) -> bool) -> Option<[f64; 4]> {
    for _ in 0..12 {
        let [p0, p1, a, b] = lot;
        if p1 - p0 < 3.0 || b - a < 3.0 {
            return None;
        }
        // (what is bad moves the side it is nearest to)
        let mut hit = [0; 4];
        for (i, k) in (0..=6).flat_map(|k| (0..=6).map(move |i| (i, k))) {
            let (p, t) = (p0 + (p1 - p0) * i as f64 / 6.0, a + (b - a) * k as f64 / 6.0);
            if bad(p, t) {
                let to = [p - p0, p1 - p, t - a, b - t];
                hit[(0..4).min_by(|x, y| to[*x].total_cmp(&to[*y])).unwrap()] += 1;
            }
        }
        let Some(side) = (0..4).filter(|s| hit[*s] > 0).max_by_key(|s| hit[*s]) else { return Some(lot) };
        lot[side] += if side % 2 == 0 { 0.5 } else { -0.5 };
    }
    None
}

/// The points round some others, in turn.
fn hull(mut p: Vec<P2>) -> Vec<P2> {
    p.sort_by(|a, b| a[0].total_cmp(&b[0]).then(a[1].total_cmp(&b[1])));
    let mut out: Vec<P2> = Vec::new();
    for _ in 0..2 {
        let from = out.len();
        for &q in &p {
            while out.len() >= from + 2 {
                let (a, b) = (out[out.len() - 2], out[out.len() - 1]);
                if (b[0] - a[0]) * (q[1] - a[1]) - (b[1] - a[1]) * (q[0] - a[0]) > 0.0 {
                    break;
                }
                out.pop();
            }
            out.push(q);
        }
        out.pop();
        p.reverse();
    }
    out
}

/// The ground `laid` behind and before walls, with that round it: how much it was moved fades beyond it as a
/// bank slopes, so that it does not end in an upright face. Beside a road its own bank does this.
fn run_out(laid: &std::collections::BTreeMap<usize, f64>, land: &Land, roads: &Roads) -> std::collections::BTreeMap<usize, f64> {
    use crate::terrain::EMBANK_SLOPE;
    let w = land.win;
    // (of all the laid nodes that reach a place, the nearer the more: what is left of each one's, and weights)
    let mut moved: std::collections::BTreeMap<usize, (f64, f64)> = std::collections::BTreeMap::new();
    for (n, y) in laid {
        let ((i, k), by) = (w.node(*n), y - land.h[*n] as f64);
        let reach = (by.abs() / EMBANK_SLOPE / w.cell) as i64;
        let round = |to: i64| (-to..=to).flat_map(move |a| (-to..=to).map(move |b| (a, b)));
        if !by.is_finite() || round(1).all(|(a, b)| w.index(i + a, k + b).is_none_or(|m| laid.contains_key(&m))) {
            continue;
        }
        for (a, b) in round(reach) {
            let far = w.cell * (a as f64).hypot(b as f64);
            let left = by.abs() - EMBANK_SLOPE * far;
            let Some(m) = w.index(i + a, k + b).filter(|m| left > 0.0 && !laid.contains_key(m)) else { continue };
            let weight = (left / by.abs() / far).powi(2);
            let sum = moved.entry(m).or_default();
            *sum = (sum.0 + weight * left.copysign(by), sum.1 + weight);
        }
    }
    // (a node this near to a road is joined with those under it)
    let joined = w.cell * std::f64::consts::SQRT_2;
    moved.retain(|m, _| !land.measured(w.place(*m)) && roads.gap(w.place(*m), |r, i| roads.off_ground[r][i]) > joined);
    laid.iter().map(|(n, y)| (*n, *y)).chain(moved.into_iter().map(|(m, (by, weight))| (m, land.h[m] as f64 + by / weight))).collect()
}

/// The map's walls: all of them, whether they stand ([`held::stands`]) or not.
fn mapped(map: &Brick) -> impl Iterator<Item = &Line> {
    map.barriers.iter().filter(|w| matches!(w.kind, barrier::WALL | barrier::RETAINING | barrier::TOWN_WALL))
}

fn rails(map: &Brick) -> impl Iterator<Item = &Line> {
    map.lines.iter().filter(|l| l.kind == line::RAILWAY)
}

/// The tracks on the ground, those of the map that go on from one another as one: a road crosses a
/// track once, wherever the map cuts it.
fn grounded(map: &Brick) -> Vec<Vec<P2>> {
    let mut all: Vec<Vec<[i32; 2]>> = rails(map).filter(|l| l.tags.get(key::OVER).is_none() && l.pts.len() > 1).map(|l| l.pts.clone()).collect();
    let ends = |all: &[Vec<[i32; 2]>], p: [i32; 2]| all.iter().flat_map(|l| [l[0], l[l.len() - 1]]).filter(|q| *q == p).count();
    let mut i = 0;
    while i < all.len() {
        let end = all[i][all[i].len() - 1];
        // (three that meet are a switch)
        let next = (0..all.len()).find(|&j| j != i && (all[j][0] == end || all[j][all[j].len() - 1] == end)).filter(|_| ends(&all, end) == 2);
        let start = all[i][0];
        let head = || (0..all.len()).find(|&j| j != i && all[j][0] == start).filter(|_| ends(&all, start) == 2);
        if let Some(j) = next {
            let mut on = all[j].clone();
            if on[0] != end {
                on.reverse();
            }
            all[i].extend(&on[1..]);
            all.remove(j);
            i -= usize::from(j < i);
        } else if let Some(j) = head() {
            // (drawn away from one another: the other is turned)
            let mut on = all[j].clone();
            on.reverse();
            on.extend(&all[i][1..]);
            all[i] = on;
            all.remove(j);
            i -= usize::from(j < i);
        } else {
            i += 1;
        }
    }
    all.iter().map(|l| metres(l)).collect()
}

/// Half the width of a railway's deck [m].
const RAIL_DECK: f64 = 3.0;

/// The railway's bridges: their middle lines and half their width [m].
pub fn rail_decks(map: &Brick) -> Vec<(Vec<P2>, f64)> {
    rails(map).filter(|l| l.tags.is(key::OVER, over::BRIDGE) && l.pts.len() > 1).map(|l| (metres(&l.pts), RAIL_DECK)).collect()
}

/// The tracks and private ways that are drawn.
fn tracks(map: &Brick) -> impl Iterator<Item = &Line> {
    map.paths.iter().filter(|l| matches!(l.kind, way::UNCLASSIFIED..=way::SERVICE | way::TRACK))
}

/// Whether a place lies on land the map calls a town.
pub fn built_up(map: &Brick, land: &Land) -> impl Fn(P2) -> bool {
    let w = land.win;
    let mut town = vec![false; w.len()];
    map.land.iter().filter(|l| l.kind == land::TOWN).for_each(|l| fill(&rings(&l.rings), &w, |n| town[n] = true));
    move |p| w.nearest(p).is_some_and(|n| town[n])
}

/// Whether a place is in a town: on land the map calls one, or among houses.
pub fn town<'a>(map: &Brick, houses: &'a Outlines, land: &Land) -> impl Fn(P2) -> bool + use<'a> {
    /// So near to a house's corner is among houses [m]: no room for a bank beside a road (an
    /// estimate: two lanes, a pavement and a garden).
    const AMONG: f64 = 20.0;
    let town = built_up(map, land);
    let among = move |p: P2| houses.near.find(crate::world::grow(bounds([&p]), AMONG)).iter().any(|h| houses.rings[*h].iter().any(|q| dist(*q, p) < AMONG));
    move |p| town(p) || among(p)
}

/// The walls of the map that stand, off the roads: said on the ground as measured, before anything is cut in it.
/// On the coarse model's ground a wall is fitted to its road ([`held::fitted`]).
pub fn standing(map: &Brick, land: &Land, roads: &Roads) -> Lines {
    /// Points of a wall, 2 m apart: gaps up to so many are closed.
    const GAP: usize = 2;
    /// Part of a wall shorter than this is left out [m]; a whole one stands however short.
    const LEAST: f64 = 8.0;
    let mut runs = Vec::new();
    for w in mapped(map) {
        let (high, thick) = match w.kind {
            barrier::RETAINING => (1.0, 0.35),
            barrier::TOWN_WALL => (4.2, 0.8),
            _ => (1.8, 0.35),
        };
        let said = w.tags.get(key::HEIGHT).map(|v| v as f64 * 0.01);
        let high = said.unwrap_or(high);
        let mut pts = split(&metres(&w.pts), 2.0);
        let line = pts.clone();
        let way = |i: usize| {
            let (a, b) = (line[i.max(1) - 1], line[(i + 1).min(line.len() - 1)]);
            [b[0] - a[0], b[1] - a[1]].map(|v| v / dist(a, b).max(1e-9))
        };
        let mut fits: Vec<Option<held::Fitted>> = (0..line.len()).map(|i| held::fitted(line[i], way(i), roads, land).filter(|_| w.kind == barrier::RETAINING)).collect();
        // (at a kink of the map's line it does not run along the road: the wall goes on between the two sides)
        for gap in held::runs(&fits.iter().map(|f| f.is_none()).collect::<Vec<_>>()) {
            if gap.0 > 0 && gap.1 + 1 < fits.len() && gap.1 - gap.0 < GAP {
                let between = |i: usize| fits[gap.0 - 1].as_ref()?.between(fits[gap.1 + 1].as_ref()?, (i - gap.0 + 1) as f64 / (gap.1 - gap.0 + 2) as f64);
                let new: Vec<_> = (gap.0..=gap.1).map(between).collect();
                fits.splice(gap.0..=gap.1, new);
            }
        }
        // (the hill's height over the road, a mean over 20 m each way, and how much of it the wall holds)
        let hill = |i: usize| {
            let own = fits[i].as_ref()?;
            let near = fits[i.saturating_sub(10)..(i + 11).min(fits.len())].iter().flatten().filter(|f| held::same(f.of, own.of, 45));
            let (n, sum) = near.fold((0.0, 0.0), |(n, s), f| (n + 1.0, s + f.hill));
            Some((sum / n, said.map_or_else(|| held::holds(sum / n), |h| h.copysign(sum))))
        };
        let hills: Vec<Option<(f64, f64)>> = (0..fits.len()).map(hill).collect();
        let below = |i: usize| hills[i].is_some_and(|h| h.1 < 0.0);
        for (i, f) in fits.iter().enumerate().filter_map(|(i, f)| Some((i, f.as_ref()?))) {
            pts[i] = if below(i) { f.edge } else { f.on };
        }
        // (the middle of one at the road's edge is half its thickness from it)
        let free = |i: usize| land.at(pts[i]).is_finite() && roads.gap(pts[i], |r, i| roads.off_ground[r][i]) > if below(i) { 0.5 * thick - 0.03 } else { 0.3 };
        let mut by: Vec<Vec<held::Beside>> = (0..pts.len()).map(|i| held::beside(roads, pts[i]).into_iter().filter(|b| free(i) && fits[i].as_ref().map_or_else(|| held::stands(w.kind, pts[i], way(i), b, land), |f| held::same(f.of, b.of, 8))).collect()).collect();
        let mut on: Vec<bool> = by.iter().map(|b| !b.is_empty()).collect();
        for gap in held::runs(&on.iter().map(|o| !o).collect::<Vec<_>>()) {
            if gap.0 > 0 && gap.1 + 1 < on.len() && gap.1 - gap.0 < GAP && (gap.0..=gap.1).all(free) {
                on[gap.0..=gap.1].fill(true);
                // (it holds there what it holds before the gap)
                for i in gap.0..=gap.1 {
                    let last: Vec<_> = by[i - 1].iter().map(|b| b.of).collect();
                    by[i] = held::beside(roads, pts[i]).into_iter().filter(|b| b.along(way(i)) && last.iter().any(|l| held::same(*l, b.of, 8))).collect();
                }
            }
        }
        let long = |r: &(usize, usize)| *r == (0, pts.len() - 1) || pts[r.0..=r.1].windows(2).map(|w| dist(w[0], w[1])).sum::<f64>() >= LEAST;
        for (a, b) in held::runs(&on).into_iter().filter(|r| r.1 > r.0).filter(long) {
            runs.push(Run { pts: pts[a..=b].to_vec(), way: (a..=b).map(way).collect(), by: by[a..=b].to_vec(), hills: hills[a..=b].to_vec(), high, thick });
        }
    }
    Lines::new(runs)
}

/// What the walls that stand are, and where they hold the roads. The ground before one that
/// holds the ground over a road is cut down to the road, or to the terrace behind the next wall towards the
/// road; what is cut behind it for that the wall keeps ([`Behind`]). On the coarse model's ground it
/// is level with the road up to the wall, and goes from what the wall holds to the model's hill behind it.
pub fn walls(map: &Brick, beside: &Lines, land: &mut Land, roads: &Roads, town: impl Fn(P2) -> bool) -> (Vec<Wall>, held::Mapped) {
    /// So many road points each way of the one beside a wall's place are beside the wall (a road's points
    /// are 1 m apart, a wall's 2 m, and inside a bend the road has more of them).
    const EACH: usize = 2;
    let track = on_track(map);
    let runs = &beside.runs;
    let (mut out, mut holds) = (Vec::new(), held::Mapped::new());
    let mut laid: std::collections::BTreeMap<usize, (f64, f64)> = std::collections::BTreeMap::new();
    // By node of the ground: the walls it is cut for.
    let mut cut: std::collections::BTreeMap<usize, Vec<Cut>> = std::collections::BTreeMap::new();
    // By wall: those between it and the road.
    let mut before: Vec<std::collections::BTreeSet<usize>> = vec![Default::default(); runs.len()];
    for (n, run) in runs.iter().enumerate() {
        let ends = beside.ends(n, run);
        let along = |i: usize, k: usize| run.pts[i.min(k)..=i.max(k)].windows(2).map(|w| dist(w[0], w[1])).sum::<f64>();
        for (at, p, b, hill) in run.pts.iter().zip(&run.by).zip(&run.hills).enumerate().flat_map(|(at, ((p, by), hill))| by.iter().map(move |b| (at, *p, b, *hill))) {
            // (along the wall, which may bend back past its own beginning: a node lies at most 3.2 m from its place, so on
            // a straight wall every place of one within a cell of the end is within three cells of it)
            let ends: Vec<_> = ends.iter().filter(|e| along(at, e.0) <= 3.0 * land.win.cell).collect();
            let ((r, i, k), over) = (b.of, hill.map_or_else(|| b.over(p, land), |h| h.1 > 0.0));
            let last = roads.roads[r].samples.len() - 1;
            // (a street's side below is held as one of ours holds it)
            let face = over || roads.roads[r].kind == RoadKind::Street;
            (i.saturating_sub(EACH)..=(i + EACH).min(last)).filter(|i| !roads.off_ground[r][*i]).for_each(|i| *holds.entry((r, i, k)).or_default() |= face);
            if let Some((hill, holds)) = hill {
                // (a node belongs to the nearest of the wall's places; those on its low side go first)
                let low = b.before(p, &land.win, b.to_road(&land.win)).into_iter().filter(|_| holds > 0.0).map(|(n, _)| (n, 0.0, b.level));
                let behind = b.behind(p, &land.win, holds < 0.0).into_iter().map(|(n, t, d)| (n, d, b.level + holds + t * (hill - holds)));
                for (n, d, y) in low.chain(behind).filter(|v| !land.measured(land.win.place(v.0))) {
                    let at = laid.entry(n).or_insert((d, y));
                    *at = if (d, y) < *at { (d, y) } else { *at };
                }
            } else if over {
                // The ground before it is the road's, or that of the terrace behind the next wall towards the road.
                let (out, joined) = (b.out(), b.joined(&land.win));
                for (node, d) in b.before(p, &land.win, b.to_road(&land.win)) {
                    // (seen from the place of the wall the node lies before or behind: another may end beside `p`)
                    let on = land.win.place(node);
                    // (behind it only where the wall and its earth hide the cut: the cells round a node reach
                    // one cell on, and past the wall's end the ground is as it was measured)
                    if d > 0.0 && ends.iter().any(|(_, e, way)| (on[0] - e[0]) * way[0] + (on[1] - e[1]) * way[1] > -land.win.cell) {
                        continue;
                    }
                    let on = [0, 1].map(|c| on[c] - d * out[c]);
                    let between = beside.next(n, on, out.map(|v| -v), b.past());
                    before[n].extend(between.iter().map(|w| w.1));
                    let level = match between.first() {
                        None => b.level,
                        // (the ground on the far side of that one is its own)
                        Some((to, _)) if d < -to => continue,
                        Some((to, _)) => {
                            // (as far off as the nodes reach, and no nearer to the one wall than to the other)
                            let back = joined.min(0.5 * to);
                            land.at([0, 1].map(|c| on[c] - back * out[c])).max(b.level)
                        }
                    };
                    let all = cut.entry(node).or_default();
                    match all.iter_mut().find(|c| c.wall == n) {
                        Some(c) => *c = Cut { level: c.level.min(level), off: if d.abs() < c.off.abs() { d } else { c.off }, ..*c },
                        None => all.push(Cut { wall: n, level, off: d }),
                    }
                }
            }
        }
        // A wall that holds ground reaches from its low side to its high one.
        let sides = |i: usize| {
            let at = |to: P2| {
                // (no nearer to the next wall than to this one)
                let d = beside.next(n, run.pts[i], to, 2.0 * SIDE).first().map_or(SIDE, |w| 0.5 * w.0);
                land.at([0, 1].map(|c| run.pts[i][c] + d * to[c]))
            };
            let (g, h) = (at([-run.way[i][1], run.way[i][0]]), at([run.way[i][1], -run.way[i][0]]));
            if g.is_finite() && h.is_finite() { (g.min(h), g.max(h)) } else { (land.at(run.pts[i]), land.at(run.pts[i])) }
        };
        let of = |i: usize| {
            let (p, by) = (run.pts[i], &run.by[i]);
            if let (Some((_, holds)), Some(b)) = (run.hills[i], by.first()) {
                return match holds > 0.0 {
                    true => [b.level - 0.2, b.level + holds],
                    false => [b.level + holds - 0.2, if town(p) { b.parapet() } else { b.level }],
                };
            }
            let (lo, hi) = sides(i);
            let street = by.iter().filter(|_| town(p)).map(|b| b.parapet()).filter(|y| *y < hi + 2.0).fold(hi, f64::max);
            // (the ground before it is cut to the road, with no other wall between the two)
            let foot = by.iter().filter(|b| b.over(p, land) && beside.next(n, p, b.out().map(|v| -v), b.past()).is_empty()).map(|b| b.level).fold(lo, f64::min);
            [foot - 0.2, street.max(lo + run.high)]
        };
        let y: Vec<[f64; 2]> = (0..run.pts.len()).map(of).collect();
        out.push(Wall { pts: run.pts.clone(), foot: y.iter().map(|y| y[0]).collect(), top: y.iter().map(|y| y[1]).collect(), thick: run.thick, kind: wall::RETAINING, behind: None });
    }
    for (n, y) in run_out(&laid.into_iter().map(|(n, (_, y))| (n, y)).collect(), land, roads) {
        if land.wet[n] == DRY && land.h[n].is_finite() && !track(land.win.place(n)) {
            land.h[n] = y as f32;
        }
    }
    // (a railway behind a wall keeps its bed)
    cut.retain(|n, _| land.wet[*n] == DRY && land.h[*n].is_finite() && !track(land.win.place(*n)));
    let own: std::collections::BTreeSet<usize> = cut.values().flatten().map(|c| c.wall).collect();
    for n in own {
        out[n].behind = behind(n, runs, &before, &cut, land).map(std::sync::Arc::new);
    }
    for (n, by) in cut {
        land.h[n] = by.iter().fold(land.h[n], |h, c| h.min(c.level as f32));
    }
    (out, holds)
}

/// On either side of a wall the ground is read this far from it [m]: nearer, the nodes still show the slope
/// they make of the face.
const SIDE: f64 = 2.5;

/// Past its end a wall's place still speaks for the ground this far [m] (its places are 2 m apart).
const PAST: f64 = 1.5;

/// A run of a wall of the map that stands, a place every 2 m or so.
struct Run {
    pts: Vec<P2>,
    /// At each place the way it runs, the roads it is beside, and on the coarse model's ground the hill
    /// over the road and what the wall holds of it.
    way: Vec<P2>,
    by: Vec<Vec<held::Beside>>,
    hills: Vec<Option<(f64, f64)>>,
    high: f64,
    thick: f64,
}

/// The walls of the map that stand, and their pieces, found by place.
pub struct Lines {
    runs: Vec<Run>,
    near: Boxes,
    pieces: Vec<(usize, f64, [P2; 2])>,
}

impl Lines {
    fn new(runs: Vec<Run>) -> Lines {
        let mut out = Lines { runs: Vec::new(), near: Boxes::new(16.0), pieces: Vec::new() };
        for (n, r) in runs.iter().enumerate() {
            for p in r.pts.windows(2) {
                out.near.add(out.pieces.len(), bounds(p));
                out.pieces.push((n, r.thick, [p[0], p[1]]));
            }
            // (a wall's terrace goes on as far past its end as the ground is cut for one of its places)
            for (e, way) in [(r.pts[0], r.way[0].map(|v| -v)), (r.pts[r.pts.len() - 1], r.way[r.way.len() - 1])] {
                let past = [e, [0, 1].map(|c| e[c] + PAST * way[c])];
                out.near.add(out.pieces.len(), bounds(&past));
                out.pieces.push((n, r.thick, past));
            }
        }
        out.runs = runs;
        out
    }

    /// Whether one of them stands between two places.
    pub fn between(&self, a: P2, b: P2) -> bool {
        let side = |p: P2, q: P2, r: P2| (q[0] - p[0]) * (r[1] - p[1]) - (q[1] - p[1]) * (r[0] - p[0]);
        let cross = |&[p, q]: &[P2; 2]| (side(p, q, a) > 0.0) != (side(p, q, b) > 0.0) && (side(a, b, p) > 0.0) != (side(a, b, q) > 0.0);
        self.near.find(bounds([&a, &b])).into_iter().any(|k| cross(&self.pieces[k].2))
    }

    /// The ends of wall `n` that touch no other wall, nor each other: the number of the place, the place and the way out.
    fn ends(&self, n: usize, run: &Run) -> Vec<(usize, P2, P2)> {
        let last = run.pts.len() - 1;
        // (a closed one has places on three sides at least)
        if last > 2 && dist(run.pts[0], run.pts[last]) <= run.thick {
            return Vec::new();
        }
        let on = |e: P2| self.near.find(bounds([&e])).into_iter().any(|k| self.pieces[k].0 != n && to_piece(e, self.pieces[k].2[0], self.pieces[k].2[1]) <= 0.5 * (self.pieces[k].1 + self.runs[n].thick));
        [(0, run.pts[0], run.way[0].map(|v| -v)), (last, run.pts[last], run.way[last])].into_iter().filter(|e| !on(e.1)).collect()
    }

    /// The other walls that stand along wall `n` from its place `p` the way `to`, up to `far` off: how far
    /// each is, the nearest first. (Two whose faces touch are one wall.)
    fn next(&self, n: usize, p: P2, to: P2, far: f64) -> Vec<(f64, usize)> {
        let end = [0, 1].map(|c| p[c] + far * to[c]);
        let met = |&(o, thick, [a, b]): &(usize, f64, [P2; 2])| {
            let (v, s) = ([b[0] - a[0], b[1] - a[1]], [a[0] - p[0], a[1] - p[1]]);
            let l = v[0].hypot(v[1]);
            let across = to[0] * v[1] - to[1] * v[0];
            // (under 45 degrees to it: one that runs away from it is not behind it)
            if o == n || l < 1e-9 || across.abs() < 0.7 * l {
                return None;
            }
            let (d, f) = ((s[0] * v[1] - s[1] * v[0]) / across, (s[0] * to[1] - s[1] * to[0]) / across);
            ((0.5 * (thick + self.runs[n].thick)..=far).contains(&d) && (0.0..=1.0).contains(&f)).then_some((d, o))
        };
        let mut out: Vec<(f64, usize)> = self.near.find(bounds([&p, &end])).into_iter().filter_map(|k| met(&self.pieces[k])).collect();
        out.sort_by(|a, b| a.0.total_cmp(&b.0));
        out
    }
}

/// What a node of the ground is cut to for a wall [m], and how far out from the wall it lies (negative:
/// before it).
#[derive(Clone, Copy)]
struct Cut {
    wall: usize,
    level: f64,
    off: f64,
}

/// The ground behind wall `n`, over what the cuts leave of it: the measured ground, and before a wall that
/// stands farther back or to the side what that one is cut to.
fn behind(n: usize, runs: &[Run], before: &[std::collections::BTreeSet<usize>], cut: &std::collections::BTreeMap<usize, Vec<Cut>>, land: &Land) -> Option<Behind> {
    /// A cut node is at most 1.4 cells behind its wall, and the ground between it and the next ones as many
    /// more: so many nodes each way.
    const ROUND: i64 = 3;
    let w = &land.win;
    let mut out = Behind::default();
    for p in &runs[n].pts {
        let (i, k) = ((p[0] / w.cell).round() as i64, (p[1] / w.cell).round() as i64);
        for (i, k) in (-ROUND..=ROUND).flat_map(|a| (-ROUND..=ROUND).map(move |b| (i + a, k + b))) {
            let Some((node, cuts)) = w.index(i, k).and_then(|q| Some((q, cut.get(&q)?))) else { continue };
            // (what lies before a wall, this one too, stays as it is cut; so does the terrace before one farther back)
            let bounds = |c: &&Cut| c.off < 0.0 || before[c.wall].contains(&n);
            let to = |h: f32, c: &Cut| h.min(c.level as f32);
            let up = cuts.iter().filter(bounds).fold(land.h[node], to) - cuts.iter().fold(land.h[node], to);
            if up > 0.0 {
                out.up.insert((i, k), up);
            }
        }
    }
    (!out.up.is_empty()).then_some(out)
}

/// A row of bollards where a way on foot leaves a street of a town, so that no car follows it.
pub fn bollards(map: &Brick, land: &Land, roads: &Roads, plan: &Plan) -> Vec<Wall> {
    /// How high one is and how thick, how far apart they stand across the way, and how far past the
    /// street's edge [m].
    const HIGH: f64 = 0.9;
    const THICK: f64 = 0.16;
    const APART: f64 = 1.0;
    const PAST: f64 = 0.4;
    let town = town(map, plan.houses(), land);
    let gap = |p: P2| roads.gap(p, |r, i| roads.off_ground[r][i]).min(plan.paving(p));
    let mut out = Vec::new();
    for l in map.paths.iter().filter(|l| matches!(l.kind, way::PEDESTRIAN | way::PATH..=way::CYCLEWAY) && l.tags.get(key::OVER).is_none()) {
        let pts = split(&metres(&l.pts), 0.25);
        if !pts.iter().any(|p| town(*p)) {
            continue;
        }
        let on: Vec<bool> = pts.iter().map(|p| gap(*p) < 0.0).collect();
        for i in 1..pts.len() {
            // (from the street out, whichever way the path was drawn)
            let (from, step) = match (on[i - 1], on[i]) {
                (true, false) => (i - 1, 1i64),
                (false, true) => (i, -1),
                _ => continue,
            };
            let to = (from as i64 + step * (1.0 + PAST / 0.25).round() as i64).clamp(0, pts.len() as i64 - 1) as usize;
            let (a, c) = (pts[from], pts[to]);
            let d = dist(a, c);
            if d < 1e-6 || gap(c) < 0.0 {
                continue;
            }
            let u = [(c[0] - a[0]) / d, (c[1] - a[1]) / d];
            for off in [-APART, 0.0, APART] {
                let q = [c[0] - off * u[1], c[1] + off * u[0]];
                let street = held::beside(roads, q).into_iter().min_by(|a, b| a.past().total_cmp(&b.past()));
                let y = street.map_or(land.at(q), |b| b.on_bank(land.at(q)));
                if gap(q) >= 0.1 && y.is_finite() {
                    let end = |s: f64| [q[0] + 0.5 * s * THICK * u[0], q[1] + 0.5 * s * THICK * u[1]];
                    out.push(Wall { pts: vec![end(-1.0), end(1.0)], foot: vec![y - 0.1; 2], top: vec![y + HIGH; 2], thick: THICK, kind: wall::FREE, behind: None });
                }
            }
        }
    }
    out
}

/// The level of a railway's bank at the ends of its bridges: what the lidar has for ground falls away
/// a few metres before each. Read this far past an end, along the deck [m].
const BANK: [usize; 2] = [10, 30];

fn bank_level(land: &Land, end: P2, from: P2) -> Option<f64> {
    let d = dist(end, from).max(1e-9);
    let mut y: Vec<f64> = (BANK[0]..=BANK[1]).step_by(2).map(|k| [0, 1].map(|i| end[i] + (end[i] - from[i]) / d * k as f64)).map(|p| land.at(p)).filter(|y| y.is_finite()).collect();
    y.sort_by(f64::total_cmp);
    y.get(y.len() / 2).copied().filter(|y| land.at(end).is_nan() || *y > land.at(end))
}

/// Whether a place is on a railway's bed, where the track lies on the ground.
pub fn on_track(map: &Brick) -> impl Fn(P2) -> bool + use<> {
    /// Half the width of the bed [m] (an estimate: sleepers of 2.6 m and the ballast's shoulders).
    const BED: f64 = 2.0;
    let parts: Vec<[P2; 2]> = grounded(map).iter().flat_map(|l| l.windows(2).map(|w| [w[0], w[1]]).collect::<Vec<_>>()).collect();
    let mut near = Boxes::new(16.0);
    parts.iter().enumerate().for_each(|(n, w)| near.add(n, crate::world::grow(bounds(w), BED)));
    move |p| near.find(bounds([&p])).iter().any(|n| to_piece(p, parts[*n][0], parts[*n][1]) < BED)
}

/// How near its ground a road's surface lies where a track crosses it at its level [m] (a track of
/// the map's with no bridge that lies farther off is a bridge the map leaves out), and how long the
/// track takes to come down to the road from its bed [m] (chosen: 2 to 3 cm a metre).
const NEAR: f64 = 2.0;
const DOWN: f64 = 40.0;

/// Where tracks cross roads at their level: the place, the bed's height that has the rails' tops
/// flush with the road, and how much lower than the ground there that is.
fn at_level(map: &Brick, land: &Land, roads: &Roads) -> Vec<(P2, f64, f64)> {
    let on = |(p, ground): (P2, f64)| {
        // (a little past the paving, so that its edge is flush too)
        let over = roads.standing(p, 1.0).filter(|(r, i, _)| !roads.off_ground[*r][*i]).map(|q| q.2).reduce(f64::max)?;
        let y = over - RAIL_TOP;
        Some((p, y, ground - y)).filter(|q| (q.2 - RAIL_TOP).abs() < NEAR)
    };
    let level = |l: Vec<P2>| {
        let pts = split(&l, TRACK);
        let ground: Vec<f64> = pts.iter().map(|p| land.at(*p)).collect();
        (0..pts.len()).map(|i| (pts[i], even(&ground, i, EVEN))).collect::<Vec<_>>()
    };
    grounded(map).into_iter().flat_map(level).filter_map(on).collect()
}

/// The points of a track are this far apart at most [m] (a road's narrowest paving has one).
const TRACK: f64 = 2.0;
/// A track is even over so many of them each way; the lidar's ground is not.
const EVEN: usize = 6;

/// The mean of what was measured up to `r` places from `i`, none of it past a gap.
fn even(ground: &[f64], i: usize, r: usize) -> f64 {
    let (a, b) = ground.split_at(i);
    let near: Vec<f64> = a.iter().rev().take(r).take_while(|y| y.is_finite()).chain(b.iter().take(r + 1).take_while(|y| y.is_finite())).copied().collect();
    near.iter().sum::<f64>() / near.len() as f64
}

/// So near to another a rail is the same one [m].
const SAME_RAIL: f64 = 3.0;

/// Whether a place lies by one of these lines ([`SAME_RAIL`]).
fn by_line<I: Iterator<Item = Vec<P2>>>(lines: I) -> impl Fn(P2) -> bool + use<I> {
    let mut near = Boxes::new(8.0);
    let parts: Vec<[P2; 2]> = lines.flat_map(|l| l.windows(2).map(|w| [w[0], w[1]]).collect::<Vec<_>>()).collect();
    parts.iter().enumerate().for_each(|(n, w)| near.add(n, crate::world::grow(bounds(w), SAME_RAIL)));
    move |p: P2| near.find(bounds([&p])).iter().any(|n| to_piece(p, parts[*n][0], parts[*n][1]) <= SAME_RAIL)
}

/// The map's own guard rails.
fn guard_rails(map: &Brick) -> impl Iterator<Item = Vec<P2>> + '_ {
    map.barriers.iter().filter(|l| l.kind == barrier::GUARD_RAIL).map(|l| metres(&l.pts))
}

/// The guard rails: those along the roads ([`Roads::rails`]), and what else the map draws, on the
/// ground. A rail runs with its road on the right: its posts stand on its left.
pub fn rails_beside(map: &Brick, land: &Land, roads: &Roads, plan: &Plan) -> Vec<Line3> {
    let mut out = roads.rails(land, plan, built_up(map, land), by_line(guard_rails(map)));
    let there = by_line(out.iter().map(|l| l.pts.iter().map(|p| [p[0], p[2]]).collect::<Vec<P2>>()).collect::<Vec<_>>().into_iter());
    for l in guard_rails(map) {
        let pts: Vec<[f64; 3]> = split(&l, 1.0).into_iter().map(|p| [p[0], if there(p) { f64::NAN } else { land.at(p) }, p[1]]).collect();
        for part in pts.split(|p| !p[1].is_finite()).filter(|p| p.len() > 4) {
            // (the nearest road on its right, whichever way the map draws it)
            let left = |w: &[[f64; 3]]| {
                let (r, i, _) = roads.nearest([w[0][0], w[0][2]])?;
                let p = roads.roads[r].samples[i].p;
                Some(((p[0] - w[0][0]) * (w[1][2] - w[0][2]) - (p[1] - w[0][2]) * (w[1][0] - w[0][0])).signum())
            };
            let mut pts = part.to_vec();
            if part.windows(2).filter_map(left).sum::<f64>() > 0.0 {
                pts.reverse();
            }
            out.push(Line3 { pts });
        }
    }
    out
}

/// A road's shoulder that a bridge keeps free [m], the headroom it leaves where the track is high enough
/// [m], and how deep a girder deck is at most and at least, over girders of 1.2 m [m] (estimates: a
/// lorry is 4 m high, a plate girder deck of a short span about 0.6 m thick).
const SHOULDER: f64 = 0.5;
const HEADROOM: f64 = 4.2;
const DEPTH: [f64; 2] = [0.6, 1.3];
const GIRDER: f64 = 1.2;
/// How far past its ends in the map a bridge is made longer at most [m].
const LONGER: f64 = 12.0;

/// A railway's bridge as it clears the roads under it: girders on two blocks beside the road, their
/// faces along it, as deep as its headroom lets them be; what is left of a long one either side
/// stays on its arches.
fn over_roads(sc: Scenery, roads: &Roads) -> Vec<Scenery> {
    let Some(df) = DeckFrame::new(&sc) else { return vec![sc] };
    // (the road at a place, if its paving or its shoulder is there and a bridge can be over it)
    let under = |p: P2, y: f64| {
        roads.standing(p, 3.0).find(|&(r, i, at)| {
            let s = &roads.roads[r].samples[i];
            let d = (p[0] - s.p[0]) * s.n[0] + (p[1] - s.p[1]) * s.n[1];
            let k = usize::from(d >= 0.0);
            !roads.off_ground[r][i] && at < y - 2.0 && d.abs() < s.hw[k] + s.kerb[k].max(SHOULDER) + 0.1
        })
    };
    let steps = |a: f64, b: f64, by: f64| (0..=((b - a) / by).ceil() as i64).map(move |k| (a + k as f64 * by).min(b));
    let mut met: Vec<(f64, usize, usize, f64)> = Vec::new();
    for u in steps(-LONGER, df.total + LONGER, 0.5) {
        let (p, y, n) = df.along(u);
        for d in steps(-sc.half, sc.half, 0.5) {
            met.extend(under([p[0] + d * n[0], p[1] + d * n[1]], y).map(|(r, i, at)| (u, r, i, y - at)));
        }
    }
    if !met.iter().any(|m| (0.0..=df.total).contains(&m.0)) {
        return vec![sc];
    }
    let part = |from: f64, to: f64, kind: u8, height: f64, ends: [Option<P2>; 2]| {
        let within = steps(0.0, df.total, TRACK).filter(|u| *u > from + 0.5 && *u < to - 0.5);
        let pts: Vec<[f64; 3]> = std::iter::once(from).chain(within).chain([to]).map(|u| df.along(u)).map(|(p, y, _)| [p[0], y, p[1]]).collect();
        // (an end face points to the left of the deck, as its own square one does)
        let face = |k: usize| {
            let n = df.along([from, to][k]).2;
            ends[k].map_or(n, |c| if c[0] * n[0] + c[1] * n[1] < 0.0 { [-c[0], -c[1]] } else { c })
        };
        Scenery { kind, pts, half: sc.half, height, ends: Some([face(0), face(1)]) }
    };
    let along = |u: f64| met.iter().min_by(|a, b| (a.0 - u).abs().total_cmp(&(b.0 - u).abs())).map(|m| roads.roads[m.1].samples[m.2].n).map(|n| [n[1], -n[0]]);
    // From the map's ends, a long one from the road's edges, outwards until both blocks are clear.
    let arched = sc.kind == scenery::RAIL_ARCH;
    let inside = || met.iter().map(|m| m.0).filter(|u| (0.0..=df.total).contains(u));
    let mut at = if arched { [inside().fold(f64::MAX, f64::min), inside().fold(0.0, f64::max)] } else { [0.0, df.total] };
    let most = [at[0].min(0.0) - LONGER, at[1].max(df.total) + LONGER];
    let faces = [along(at[0]), along(at[1])];
    let room = met.iter().map(|m| m.3).fold(f64::MAX, f64::min);
    let height = (DEPTH[1] - (HEADROOM - (room - DEPTH[1] - GIRDER)).max(0.0)).max(DEPTH[0]);
    let mut clear = [false; 2];
    while !(clear[0] && clear[1]) {
        let deck = part(at[0], at[1], scenery::RAIL_GIRDER, height, faces);
        let Some(f) = DeckFrame::new(&deck) else { return vec![sc] };
        for k in 0..2 {
            let ([a, b, c, d], y) = f.abutment(k, sc.half);
            let on = |s: f64, t: f64| [0, 1].map(|i| (a[i] + s * (b[i] - a[i])) * (1.0 - t) + (d[i] + s * (c[i] - d[i])) * t);
            clear[k] = steps(0.0, 1.0, 0.05).all(|s| steps(0.0, 1.0, 0.2).all(|t| under(on(s, t), y).is_none()));
            if !clear[k] {
                at[k] += [-0.5, 0.5][k];
            }
        }
        // (a road along the track: no bridge clears it)
        if at[0] < most[0] || at[1] > most[1] {
            return vec![sc];
        }
    }
    if !arched {
        return vec![part(at[0], at[1], scenery::RAIL_GIRDER, height, faces)];
    }
    // (an arch and its two ends take 8 m)
    let rest = [at[0] > 8.0, df.total - at[1] > 8.0];
    let at = [if rest[0] { at[0] } else { at[0].min(0.0) }, if rest[1] { at[1] } else { at[1].max(df.total) }];
    let mut out = vec![part(at[0], at[1], scenery::RAIL_GIRDER, height, faces)];
    if rest[0] {
        out.push(part(0.0, at[0], scenery::RAIL_ARCH, sc.height, [None, faces[0]]));
    }
    if rest[1] {
        out.push(part(at[1], df.total, scenery::RAIL_ARCH, sc.height, [faces[1], None]));
    }
    out
}

/// The mouth of a railway tunnel: its foot, the unit vector into the hill, the track's height, and
/// how far into the hill it stands from the map's place [m] (out of it: negative).
pub struct Mouth {
    foot: P2,
    u: P2,
    y: f64,
    moved: f64,
}

impl Mouth {
    /// The headwall's half length, and from where to where it goes along the track [m] (as the
    /// game draws it, `structures_view.rs` portal_scenery).
    const HEAD: f64 = 6.2;
    const THICK: [f64; 2] = [-0.5, 3.0];

    /// The point `a` into the hill and `d` across the track.
    fn at(&self, a: f64, d: f64) -> P2 {
        [self.foot[0] + a * self.u[0] - d * self.u[1], self.foot[1] + a * self.u[1] + d * self.u[0]]
    }

    fn portal(&self) -> Scenery {
        let to = self.at(1.0, 0.0);
        Scenery { kind: scenery::PORTAL, pts: vec![[self.foot[0], self.y, self.foot[1]], [to[0], self.y, to[1]]], half: 3.2, height: 6.8, ends: None }
    }

    /// Whether its headwall, moved by `m`, stands beside every road.
    fn clear(&self, m: f64, roads: &Roads) -> bool {
        /// From a road's verge or pavement [m] (chosen).
        const ASIDE: f64 = 0.5;
        let steps = |a: f64, b: f64| (0..=((b - a) / 0.5).ceil() as usize).map(move |k| (a + 0.5 * k as f64).min(b));
        steps(Self::THICK[0], Self::THICK[1]).all(|a| steps(-Self::HEAD, Self::HEAD).all(|d| roads.gap(self.at(a + m, d), |r, i| roads.off_ground[r][i]) >= ASIDE))
    }
}

/// The mouths of the railway's tunnels that lie on ground at hand. One whose wall would stand in a
/// road is moved along the track to the nearest place beside it: into the hill, the ground before
/// it cut down to the track, or out of it.
pub fn mouths(map: &Brick, land: &mut Land, roads: &Roads) -> Vec<Mouth> {
    /// The farthest one is moved, and the half width of the cutting [m] (chosen).
    const MOST: f64 = 10.0;
    const CUTTING: f64 = 5.0;
    let mut out = Vec::new();
    for l in rails(map).filter(|l| l.tags.is(key::OVER, over::TUNNEL)) {
        let pts = split(&metres(&l.pts), TRACK);
        if pts.windows(2).map(|w| dist(w[0], w[1])).sum::<f64>() <= 20.0 {
            continue;
        }
        for (from, to) in [(pts[0], pts[1]), (pts[pts.len() - 1], pts[pts.len() - 2])] {
            let y = land.at(from);
            let open = rails(map).any(|o| !o.tags.is(key::OVER, over::TUNNEL) && [o.pts.first(), o.pts.last()].into_iter().flatten().any(|q| dist(q.map(|v| v as f64 * 0.01), from) < 1.0));
            if !y.is_finite() || !open {
                continue;
            }
            let d = dist(from, to).max(1e-9);
            let mut m = Mouth { foot: from, u: [0, 1].map(|k| (to[k] - from[k]) / d), y, moved: 0.0 };
            m.moved = (0..=(MOST / 0.5) as usize).flat_map(|k| [0.5, -0.5].map(|s| s * k as f64)).find(|a| m.clear(*a, roads)).unwrap_or(0.0);
            m.foot = m.at(m.moved, 0.0);
            if m.moved < 0.0 {
                m.y = m.y.min(land.at(m.foot));
            }
            out.push(m);
        }
    }
    let w = land.win;
    for m in out.iter().filter(|m| m.moved > 0.0) {
        let e = crate::world::grow(bounds(&[m.foot]), m.moved + CUTTING + Mouth::THICK[1]);
        let [i0, i1, k0, k1] = [(e[0], 1.0), (e[1], -1.0), (e[2], 1.0), (e[3], -1.0)].map(|(v, up)| (up * (up * v / w.cell).ceil()) as i64);
        for n in (k0..=k1).flat_map(|k| (i0..=i1).map(move |i| (i, k))).filter_map(|(i, k)| w.index(i, k)) {
            let v = [w.place(n)[0] - m.foot[0], w.place(n)[1] - m.foot[1]];
            let (a, d) = (v[0] * m.u[0] + v[1] * m.u[1], v[1] * m.u[0] - v[0] * m.u[1]);
            if (-m.moved..=Mouth::THICK[1]).contains(&a) && d.abs() <= CUTTING && land.wet[n] == DRY {
                land.h[n] = land.h[n].min(m.y as f32);
            }
        }
    }
    out
}

/// The railway's tracks, its bridges and the mouths of its tunnels; and the tracks and private
/// ways, drawn only.
pub fn lines(map: &Brick, land: &Land, roads: &Roads, mouths: &[Mouth]) -> (Vec<Line3>, Vec<Line3>, Vec<Scenery>) {
    let (mut rail, mut minor, mut built) = (Vec::new(), Vec::new(), Vec::new());
    let level = |l: &[P2], end: bool| if end { bank_level(land, l[l.len() - 1], l[l.len() - 2]) } else { bank_level(land, l[0], l[1]) };
    let ends: Vec<(P2, f64)> = rail_decks(map).iter().flat_map(|(l, _)| [level(l, false).map(|y| (l[0], y)), level(l, true).map(|y| (l[l.len() - 1], y))]).flatten().collect();
    let flush = at_level(map, land, roads);
    let over = |l: &Line| l.tags.get(key::OVER);
    let built_on = rails(map).filter(|l| over(l).is_some()).map(|l| (metres(&l.pts), over(l), true));
    let drawn = tracks(map).map(|l| (metres(&l.pts), over(l), false));
    for (l, lies, track) in grounded(map).into_iter().map(|l| (l, None, true)).chain(built_on).chain(drawn) {
        let pts = split(&l, if track { TRACK } else { 4.0 });
        let mut ground: Vec<f64> = pts.iter().map(|p| land.at(*p)).collect();
        if track && lies.is_none_or(|o| o == over::BRIDGE) {
            // (wholly at the bank's level up to 4 m short of where that was read)
            for (p, y) in pts.iter().zip(&mut ground) {
                if let Some((d, up)) = ends.iter().map(|e| (dist(e.0, *p), e.1)).min_by(|a, b| a.0.total_cmp(&b.0)) {
                    let w = ((BANK[0] as f64 - d) / 4.0).clamp(0.0, 1.0);
                    *y = if y.is_finite() { *y + w * (up - *y).max(0.0) } else { *y };
                }
            }
        }
        if pts.len() < 2 {
            continue;
        }
        if lies.is_none() {
            for run in (0..pts.len()).filter(|&i| ground[i].is_finite()).collect::<Vec<_>>().chunk_by(|a, b| *b == a + 1).filter(|r| r.len() >= 2) {
                let down = |i: usize| {
                    let (a, b) = (pts[i.max(1) - 1], pts[(i + 1).min(pts.len() - 1)]);
                    let u = [(b[0] - a[0]) / dist(a, b).max(1e-9), (b[1] - a[1]) / dist(a, b).max(1e-9)];
                    let (mut all, mut sum) = (0.0, 0.0);
                    // (the crossings of this track, not of the one beside it: the nearest counts most)
                    for (d, by) in flush.iter().map(|q| ([q.0[0] - pts[i][0], q.0[1] - pts[i][1]], q.2)).filter(|(d, _)| track && (d[0] * u[1] - d[1] * u[0]).abs() < 2.0) {
                        let far = d[0].hypot(d[1]);
                        let (w, near) = ((1.0 - far / DOWN).max(0.0), far.max(0.01).powi(-4));
                        all += near;
                        sum += near * w * w * (3.0 - 2.0 * w) * by;
                    }
                    if all > 0.0 { sum / all } else { 0.0 }
                };
                let pts = run.iter().map(|&i| {
                    let y = even(&ground, i, if track { EVEN } else { 0 });
                    let own = flush.iter().find(|q| track && dist(q.0, pts[i]) < 0.02);
                    [pts[i][0], own.map_or(y - down(i), |q| q.1), pts[i][1]]
                });
                let to = if track { &mut rail } else { &mut minor };
                to.push(Line3 { pts: pts.collect() });
            }
            continue;
        }
        let (y0, y1) = (ground[0], ground[pts.len() - 1]);
        let long: f64 = pts.windows(2).map(|w| dist(w[0], w[1])).sum();
        if lies == Some(over::BRIDGE) {
            if !(y0 + y1).is_finite() {
                continue;
            }
            let mut s = 0.0;
            let deck: Vec<[f64; 3]> = (0..pts.len())
                .map(|i| {
                    s += if i > 0 { dist(pts[i - 1], pts[i]) } else { 0.0 };
                    [pts[i][0], y0 + (y1 - y0) * s / long.max(1e-9), pts[i][1]]
                })
                .collect();
            if track {
                // (a short span is a steel girder, a long crossing an arched viaduct: estimate)
                let (kind, height) = if long < 40.0 { (scenery::RAIL_GIRDER, 1.3) } else { (scenery::RAIL_ARCH, 1.2) };
                built.extend(over_roads(Scenery { kind, pts: deck.clone(), half: RAIL_DECK, height, ends: None }, roads));
                rail.push(Line3 { pts: deck });
            } else {
                minor.push(Line3 { pts: deck });
            }
        }
    }
    for m in mouths {
        built.push(m.portal());
        // (the track goes on to a mouth moved into the hill)
        if m.moved > 0.0 {
            rail.push(Line3 { pts: [-m.moved, 0.0].map(|a| m.at(a, 0.0)).map(|p| [p[0], m.y, p[1]]).to_vec() });
        }
    }
    (rail, minor, built)
}

/// The walls beside the mouths of the railway's tunnels, that hold the hill it runs into: none on
/// a side where the ground is not higher than the track, or where a road lies.
pub fn wings(built: &[Scenery], land: &Land, roads: &Roads) -> Vec<Wall> {
    /// From the track's middle to a wall [m], and how high the ground behind stands at least.
    const ASIDE: f64 = 5.3;
    const HOLDS: f64 = 0.8;
    let mut out = Vec::new();
    for (mouth, into) in built.iter().filter(|b| b.kind == scenery::PORTAL).map(|b| (b.pts[0], b.pts[1])) {
        let u = [into[0] - mouth[0], into[2] - mouth[2]];
        for side in [-1.0, 1.0] {
            let at = |back: f64, d: f64| [mouth[0] - back * u[0] - side * d * u[1], mouth[2] - back * u[1] + side * d * u[0]];
            let stands = |back: &f64| {
                let p = at(*back, ASIDE);
                let behind = land.at(at(*back, ASIDE + 1.2)).max(land.at(at(*back, ASIDE + 2.2)));
                (behind > mouth[1] + HOLDS && roads.gap(p, |_, _| false) > 1.2).then_some((p, behind + 0.3))
            };
            let (pts, top): (Vec<P2>, Vec<f64>) = [0.5, 2.0, 3.5, 5.0, 6.5].iter().map_while(stands).unzip();
            if pts.len() >= 2 {
                out.push(Wall { foot: vec![mouth[1] - 0.5; pts.len()], pts, top, thick: 0.6, kind: wall::RETAINING, behind: None });
            }
        }
    }
    out
}

/// A culvert where a stream meets a road that no bridge or tunnel carries there.
pub fn culverts(map: &Brick, roads: &Roads, plan: &Plan) -> Vec<Structure> {
    /// Its bore, how far it reaches past the verge, and the least from the next one or from a
    /// bridge along the road [m] (estimates).
    const BORE: f64 = 1.0;
    const PAST: f64 = 2.0;
    const APART: f64 = 5.0;
    let mut out: Vec<Structure> = Vec::new();
    for l in map.lines.iter().filter(|l| l.kind == line::STREAM) {
        for w in split(&metres(&l.pts), 4.0).windows(2) {
            let u = [w[1][0] - w[0][0], w[1][1] - w[0][1]];
            for (r, i, _) in roads.around(w[0]) {
                let ss = &roads.roads[r].samples;
                let Some(b) = ss.get(i + 1) else { continue };
                let (a, v) = (&ss[i], [b.p[0] - ss[i].p[0], b.p[1] - ss[i].p[1]]);
                let q = [w[0][0] - a.p[0], w[0][1] - a.p[1]];
                let turn = v[0] * u[1] - v[1] * u[0];
                let (t, along) = ((q[0] * u[1] - q[1] * u[0]) / turn, (q[0] * v[1] - q[1] * v[0]) / turn);
                if turn.abs() < 1e-9 || !(0.0..1.0).contains(&t) || !(0.0..1.0).contains(&along) || plan.inset(a.p) > 0.0 {
                    continue;
                }
                let s = a.s + t * (b.s - a.s);
                if roads.structures.iter().chain(&out).any(|o| o.road as usize == r && s > o.s[0] - APART && s < o.s[1] + APART) {
                    continue;
                }
                out.push(Structure { kind: StructKind::Culvert, road: r as u32, s: [s - 0.5 * BORE, s + 0.5 * BORE], half: a.hw.map(|h| h + a.verge + PAST), height: BORE, piers: Vec::new(), name: String::new() });
            }
        }
    }
    out
}

/// The heading of a direction (0 along x, towards -z positive).
pub fn heading(d: P2) -> f64 {
    (-d[1]).atan2(d[0])
}

/// The lamps and the milestones.
pub fn props(map: &Brick, land: &Land, roads: &Roads) -> Vec<Prop> {
    let one = |t: &m7_osm_format::Thing| {
        let kind = match t.kind {
            thing::LAMP => prop::LAMP,
            thing::MILESTONE => prop::MILESTONE,
            _ => return None,
        };
        let mut p = t.at.map(|v| v as f64 * 0.01);
        // (one mapped on the road's line stands beside it)
        let near = roads.nearest(p).map(|(r, i, _)| roads.roads[r].samples[i]);
        if let Some(s) = near {
            let d = (p[0] - s.p[0]) * s.n[0] + (p[1] - s.p[1]) * s.n[1];
            let k = (d >= 0.0) as usize;
            let off = s.hw[k] + s.verge.max(s.kerb[k]).min(0.5) + 0.4;
            if d.abs() < off {
                let side = if d >= 0.0 { off } else { -off };
                p = [p[0] + (side - d) * s.n[0], p[1] + (side - d) * s.n[1]];
            }
        }
        let y = land.at(p);
        let to_road = near.map(|s| [s.p[0] - p[0], s.p[1] - p[1]]);
        let looks = t.tags.get(key::FACES).map(|a| (a as f64).to_radians()).map_or(to_road.unwrap_or([1.0, 0.0]), |a| [a.sin(), -a.cos()]);
        y.is_finite().then(|| Prop { kind, p: [p[0], y, p[1]], yaw: heading(looks), value: t.tags.get(key::KM).unwrap_or(0) as f32 })
    };
    map.things.iter().filter_map(one).collect()
}

/// The map's land that has a cover of its own here.
fn lands(map: &Brick) -> impl Iterator<Item = &m7_osm_format::Land> {
    map.land.iter().filter(|l| !matches!(l.kind, land::PITCH | land::POOL | land::CEMETERY))
}

/// Whether vines grow on a piece of the map's land.
fn vines(l: &m7_osm_format::Land) -> bool {
    l.kind == land::ORCHARD && l.tags.is(key::GROWS, grows::VINES)
}

/// What a piece of the map's land is to the car and the eye.
fn cover_of(l: &m7_osm_format::Land) -> Cover {
    match l.kind {
        land::SAND => Cover::Sand,
        land::GRASS | land::TOWN => Cover::Grass,
        land::TREES => Cover::Trees,
        land::ROCK => Cover::Rock,
        land::ORCHARD if vines(l) => Cover::Vineyard,
        land::ORCHARD => Cover::Orchard,
        land::WETLAND => Cover::Wetland,
        land::GRAVEL => Cover::Gravel,
        land::PARKING | land::SQUARE => Cover::Paved,
        _ => Cover::Scrub,
    }
}

/// Land the map says nothing of, or too steep for what it says.
fn bare(h: f64, slope: f64, p: P2) -> Cover {
    // (whether trees stand there is seen, not guessed)
    match Cover::unmapped(h, slope, p[0], p[1]) {
        Cover::Trees => Cover::Scrub,
        c => c,
    }
}

/// The land of a coarse grid, a class a node: the map's, and by the ground's steepness.
pub fn far_cover(map: &Brick, far: &Dense, wet: impl Fn(usize) -> bool) -> Dense {
    let w = Win { i0: (far.x0 / far.cell).round() as i64, k0: (far.z0 / far.cell).round() as i64, ni: far.nx, nk: far.nz, cell: far.cell, off: 0.0 };
    let mut kind = vec![None; w.len()];
    for l in lands(map) {
        fill(&rings(&l.rings), &w, |n| kind[n] = Some(cover_of(l)));
    }
    let class = |n: usize| {
        let h = far.h[n] as f64;
        if !h.is_finite() {
            return f32::NAN;
        }
        if wet(n) {
            return Cover::Sea as u8 as f32;
        }
        let (i, k) = (n % far.nx, n / far.nx);
        let at = |i: usize, k: usize| Some(far.h[k.min(far.nz - 1) * far.nx + i.min(far.nx - 1)] as f64).filter(|v| v.is_finite()).unwrap_or(h);
        let slope = (at(i + 1, k) - at(i.saturating_sub(1), k)).hypot(at(i, k + 1) - at(i, k.saturating_sub(1))) / (2.0 * far.cell);
        let c = kind[n].filter(|_| slope <= STEEP).unwrap_or_else(|| Cover::unmapped(h, slope, w.place(n)[0], w.place(n)[1]));
        c as u8 as f32
    };
    Dense { h: (0..w.len()).map(class).collect(), ..far.clone() }
}

/// Steeper than this it is rock, whatever grows round it (48 degrees).
const STEEP: f64 = 1.1;

/// Steeper than this no tree stands but a listed one: it is a wall (60 degrees; our choice). The two lidar models put a
/// cliff's edge about a metre apart, so the cliff's own height reads there as a tree's. In a sample of one region's tops, held
/// against its 0.5 m models, that begins to show here among the tall ones (1 in 100 from 55 to 65 degrees, 12 over 76; of the
/// low ones 20 in 100 from 55 to 60, 78 over 76). The 2 m nodes at hand do not tell such a top from a tree on a ledge, so
/// real ones on a wall go too. A list says that a tree stands there, and has the word.
const WALL: f64 = 1.73;

/// The cover's cells of a brick [m].
const CELL: f64 = 4.0;

/// The land of a brick, a class a cell of 4 m: the map's, what the lidar shows standing where
/// the map says nothing, bare rock where it is steep, paving between the houses of a town.
pub fn cover(map: &Brick, land: &Land) -> CoverGrid {
    let lw = land.win;
    let b = [lw.place(0)[0], lw.place(lw.len() - 1)[0], lw.place(0)[1], lw.place(lw.len() - 1)[1]];
    let w = Win::over(b, CELL, 0.5, COVER_TILE as i64);
    let mut kind = vec![None; w.len()];
    for l in lands(map) {
        fill(&rings(&l.rings), &w, |n| kind[n] = Some((l.kind, cover_of(l))));
    }
    let mut house = vec![1e9f32; w.len()];
    for h in &map.houses {
        fill(&[metres(&h.pts)], &w, |n| house[n] = 0.0);
    }
    w.spread(&mut house);
    let mut class: Vec<f32> = (0..w.len())
        .map(|n| {
            let p = w.place(n);
            let Some(m) = lw.nearest(p) else { return f32::NAN };
            if !land.h[m].is_finite() {
                return f32::NAN;
            }
            let c = match land.wet[m] {
                DRY => {
                    let slope = land.slope(p);
                    match kind[n] {
                        // (a yard or an alley; further from a house a garden)
                        Some((land::TOWN, _)) | None if house[n] < 5.0 => Cover::Paved,
                        Some((land::PARKING | land::SQUARE, _)) => Cover::Paved,
                        _ if slope > STEEP => Cover::Rock,
                        // (green under the trees of a park or a garden)
                        Some((land::TOWN | land::GRASS, _)) if land.stands(p) > 0.0 => Cover::Scrub,
                        Some((_, c)) => c,
                        None if land.stands(p) > 0.0 => Cover::Trees,
                        None => bare(land.h[m] as f64, slope, p),
                    }
                }
                // (a lake is water as the sea is)
                _ => Cover::Sea,
            };
            c as u8 as f32
        })
        .collect();
    for l in rails(map).filter(|l| l.tags.get(key::OVER).is_none()) {
        along(&metres(&l.pts), 2.0, |p, d| {
            for side in [-1.5, 1.5] {
                if let Some(n) = w.nearest([p[0] - side * d[1], p[1] + side * d[0]]) {
                    if class[n].is_finite() {
                        class[n] = Cover::Ballast as u8 as f32;
                    }
                }
            }
        });
    }
    CoverGrid { cells: Lattice::from_dense(w.i0 as f64 * CELL, w.k0 as f64 * CELL, CELL, w.ni, w.nk, COVER_TILE, &class), far: Dense::default() }
}

/// How near to a flat surface's level its edge lies [m] (an estimate: a parapet's height).
const EDGE: f64 = 1.0;
/// Where something flat stands that the map does not have, a tree every so many nodes (6 m, the spacing
/// of crowns that touch), no higher than this [m] (both figures
/// are our own choice: nothing says what it is).
const EVERY: i64 = 3;
const MOST: f32 = 8.0;
/// A tree stands no lower and no higher than this [m], whatever is measured (our choices).
const LOWEST: f64 = 0.8;
pub const HIGHEST: f64 = 22.0;

/// The kind of a top by its draw `r` (0 to 1): of an area's `shares`, by the kinds' numbers, and for what these leave of 1 the
/// kinds of the `default` that the area does not name, in the default's order and in its proportions. Where none of those is
/// left the shares are all there is, made to sum to 1; an area with no share leaves the default.
fn kind_of(default: &[(u8, f64)], shares: &[(u8, f64)], r: f64) -> u8 {
    let left: f64 = default.iter().filter(|d| shares.iter().all(|s| s.0 != d.0)).map(|d| d.1).sum();
    let own: f64 = shares.iter().map(|s| s.1).sum();
    let (of_own, of_left) = match (own > 0.0, left > 0.0) {
        (_, true) => (1.0, (1.0 - own).max(0.0) / left),
        (true, false) => (1.0 / own, 0.0),
        (false, false) => return kind_of(default, &[], r),
    };
    let rest = default.iter().filter(|d| shares.iter().all(|s| s.0 != d.0)).map(|d| (d.0, d.1 * of_left));
    let (mut to, mut last) = (0.0, 0);
    for (kind, share) in shares.iter().map(|s| (s.0, s.1 * of_own)).chain(rest).filter(|s| s.1 > 0.0) {
        to += share;
        last = kind;
        if r < to {
            break;
        }
    }
    // (the last of them has what the last bits of the sum leave)
    last
}

/// An outline as a brick's places ask it: its sides alone that a place of the box [x0, x1, z0, z1] has to its east,
/// or one up to a node outside it (a tree stands a little off its node: `Win::nearest` takes it from half a node outside).
struct Ring(Vec<[P2; 2]>);

impl Ring {
    fn over(ring: &[P2], b: [f64; 4]) -> Ring {
        let b = [b[0] - NODE, b[1] + NODE, b[2] - NODE, b[3] + NODE];
        let sides = (0..ring.len()).map(|i| [ring[i], ring[(i + 1) % ring.len()]]);
        Ring(sides.filter(|[p, q]| p[1].min(q[1]) <= b[3] && p[1].max(q[1]) >= b[2] && p[0].max(q[0]) >= b[0]).collect())
    }

    /// (By the outline alone, so that two bricks say the same of one place.)
    fn holds(&self, p: P2) -> bool {
        let passes = |[a, b]: &&[P2; 2]| (a[1] > p[1]) != (b[1] > p[1]) && p[0] < a[0] + (p[1] - a[1]) * (b[0] - a[0]) / (b[1] - a[1]);
        self.0.iter().filter(passes).count() % 2 == 1
    }
}

/// From this slope of a whole field on [rise over run] its pergolas are single. Our choice: the growers' protocol of Trentino's
/// wine sector (2009) has single ones in the hillside vineyards and mostly double ones on the valley floor, and gives no slope. Of
/// the vineyards round Arco three quarters of the land is flatter.
const LEVEL_VINES: f64 = 0.05;
/// No bay stands where the ground along it is steeper than this [rise over run], or lies farther than this [m] off the line between
/// its ends by its middle. By eye: each leaves 97 in 100 of the single bays round Arco, and nearly every double one.
const OVER_A_BANK: [f64; 2] = [0.4, 0.25];

/// A field that lies in more than one brick is judged by its ground this near the lines between them [m]: all of it that each of
/// them has, which is [`super::MARGIN`] past its own line (64 m) but for the last nodes. (Assumed: that no field lies in three bricks,
/// or in two and near a third one's line. Two bricks would then have other nodes of it and could still differ. Of the 66 cut fields
/// with vines on both sides in the bricks of 29 December 2026 none does; a sure rule needs ground that every brick has over a whole field.)
const SHARED: f64 = 50.0;

/// Whether a side of a piece of land lies along the edge of a brick: the land was cut there.
fn is_cut(frame: &S2Frame, (a, b): (P2, P2)) -> bool {
    let (m, l) = ([0.5 * (a[0] + b[0]), 0.5 * (a[1] + b[1])], dist(a, b).max(1e-9));
    let n = [(b[1] - a[1]) / l * 0.1, (a[0] - b[0]) / l * 0.1];
    frame.cell(m[0] + n[0], m[1] + n[1], LEVEL) != frame.cell(m[0] - n[0], m[1] - n[1], LEVEL)
}

fn sides(r: &[Vec<P2>]) -> impl Iterator<Item = (P2, P2)> + '_ {
    r.iter().flat_map(|r| (0..r.len()).map(|i| (r[i], r[(i + 1) % r.len()])))
}

/// The vineyards, each with the number of its first piece among the land: its pieces' rings. What a brick's edge cut is one
/// field. (Of the land the first `cut` are the map's: an area of ours is whole.)
fn vineyards(frame: &S2Frame, land: &[m7_osm_format::Land], cut: usize) -> Vec<(usize, Vec<Vec<Vec<P2>>>)> {
    let mut out: Vec<(usize, Vec<Vec<Vec<P2>>>)> = Vec::new();
    let mut seams: Vec<Vec<(P2, P2)>> = Vec::new();
    for (n, l) in land.iter().enumerate().filter(|(_, l)| vines(l)) {
        let (mut first, mut pieces) = (n, vec![rings(&l.rings)]);
        let mut seam: Vec<(P2, P2)> = if n < cut { sides(&pieces[0]).filter(|s| is_cut(frame, *s)).collect() } else { Vec::new() };
        // (the two parts' sides lie some centimetres apart: `round::over`)
        let along = |s: &(P2, P2), t: &(P2, P2)| to_piece([0.5 * (s.0[0] + s.1[0]), 0.5 * (s.0[1] + s.1[1])], t.0, t.1) < 0.1;
        for k in (0..out.len()).rev().filter(|_| !seam.is_empty()).collect::<Vec<_>>() {
            if seams[k].iter().any(|s| seam.iter().any(|t| along(s, t) || along(t, s))) {
                let (n, mut before) = out.remove(k);
                before.append(&mut pieces);
                (first, pieces) = (first.min(n), before);
                seam.append(&mut seams.remove(k));
            }
        }
        out.push((first, pieces));
        seams.push(seam);
    }
    out
}

/// How the ground in a field rises as a whole, for a metre each way: that of the plane that fits its nodes best, so terraces,
/// each of them level, are a slope. Level where too few nodes have ground. A field in two bricks is judged by the ground that both
/// have, so that they say the same of it.
fn rise(frame: &S2Frame, land: &Land, field: &[Vec<Vec<P2>>]) -> P2 {
    let cell = |p: P2| frame.cell(p[0], p[1], LEVEL);
    let shared = |p: P2| [[SHARED, 0.0], [-SHARED, 0.0], [0.0, SHARED], [0.0, -SHARED]].iter().any(|d| cell([p[0] + d[0], p[1] + d[1]]) != cell(p));
    let mut corners = field.iter().flatten().flatten().map(|p| cell(*p));
    let first = corners.next();
    let whole = corners.all(|c| Some(c) == first);
    let mut at = Vec::new();
    for r in field {
        fill(r, &land.win, |n| {
            let p = land.win.place(n);
            if land.h[n].is_finite() && (whole || shared(p)) {
                at.push([p[0], p[1], land.h[n] as f64]);
            }
        });
    }
    let mean = [0, 1, 2].map(|k| at.iter().map(|v| v[k]).sum::<f64>() / at.len().max(1) as f64);
    let sum = |a: usize, b: usize| at.iter().map(|v| (v[a] - mean[a]) * (v[b] - mean[b])).sum::<f64>();
    let (xx, xz, zz, xy, zy) = (sum(0, 0), sum(0, 1), sum(1, 1), sum(0, 2), sum(1, 2));
    let det = xx * zz - xz * xz;
    // (nodes in one line, or none, say nothing of the slope across it)
    if det <= 1e-6 * (xx + zz).powi(2) {
        return [0.0; 2];
    }
    [(xy * zz - zy * xz) / det, (zy * xx - xy * xz) / det]
}

/// The places of a field planted in rows along its longest side, `every` metres [along a row, from row to row], those near box
/// `b` alone: their numbers and the way of the rows. They are the frame's own places, so that two bricks agree. `field`: the rings
/// of its pieces.
fn in_rows(frame: &S2Frame, field: &[Vec<Vec<P2>>], b: [f64; 4], every: P2, mut plant: impl FnMut(i64, i64, P2)) {
    let all: Vec<(P2, P2)> = field.iter().flat_map(|r| sides(r)).collect();
    let longest = |v: &mut dyn Iterator<Item = &(P2, P2)>| v.max_by(|a, b| dist(a.0, a.1).total_cmp(&dist(b.0, b.1))).copied();
    let Some((a, z)) = longest(&mut all.iter().filter(|s| !is_cut(frame, **s))).or_else(|| longest(&mut all.iter())) else { return };
    // (to 5 degrees: an orchard's parts in two bricks have the same rows in most cases)
    let turn = ((heading([z[0] - a[0], z[1] - a[1]]).to_degrees() / 5.0).round() * 5.0).rem_euclid(180.0);
    let u = [turn.to_radians().cos(), -turn.to_radians().sin()];
    let turned = |p: &P2| [(p[0] * u[0] + p[1] * u[1]) / every[0], (p[1] * u[0] - p[0] * u[1]) / every[1]];
    // (the rows are laid out from all of it and walked in the box)
    let here = bounds(&[[0, 2], [1, 2], [1, 3], [0, 3]].map(|[i, k]| turned(&[b[i], b[k]])));
    for r in field {
        let turned: Vec<Vec<P2>> = r.iter().map(|r| r.iter().map(turned).collect()).collect();
        let e = bounds(turned.iter().flatten());
        let e = [e[0].max(here[0]), e[1].min(here[1]), e[2].max(here[2]), e[3].min(here[3])];
        if e[0] > e[1] || e[2] > e[3] {
            continue;
        }
        let rows = Win::over(e, 1.0, 0.0, 1);
        fill(&turned, &rows, |n| {
            let (i, k) = rows.node(n);
            plant(i, k, u);
        });
    }
}

/// Trees and bushes at the tops the lidar shows, where neither a road, a house, a wall, a
/// track nor water is, nor what is kept `clear`, nor a wall of rock (but for listed ones); rows in the orchards, pergolas in the vineyards. `ours`: which of them grow in an area of ours, and
/// trees that stand in an outline in the place of the lidar's. `laid`: how many of the last pieces of the map's land are areas
/// of ours ([`super::Records::kinds`]).
#[allow(clippy::too_many_arguments)]
pub fn trees(frame: &S2Frame, map: &Brick, tops: &[Top], land: &Land, roads: &Roads, cover: &CoverGrid, houses: &[Building], walls: &[Wall], clear: &[Vec<P2>], ours: &Trees, laid: usize) -> Vec<Tree> {
    let w = land.win;
    let mut taken = vec![1e9f32; w.len()];
    let stood = || houses.iter().map(|h| &h.pts).chain(clear);
    for ring in stood() {
        fill(std::slice::from_ref(ring), &w, |n| taken[n] = 0.0);
    }
    let mut stamp = |pts: &[P2], less: f32| {
        along(pts, 1.0, |p, _| {
            if let Some(n) = w.nearest(p) {
                taken[n] = taken[n].min(less);
            }
        })
    };
    // (3 m clear of a house and of a wall 1 m, of a track 4 m: a wall's node counts as 2 m on)
    stood().filter(|r| !r.is_empty()).for_each(|r| stamp(&[&r[..], &r[..1]].concat(), 0.0));
    walls.iter().for_each(|w| stamp(&w.pts, 1.5));
    rails(map).for_each(|l| stamp(&metres(&l.pts), -1.0));
    tracks(map).for_each(|l| stamp(&metres(&l.pts), 0.5));
    w.spread(&mut taken);
    let room = |p: P2, road: f64| {
        let n = w.nearest(p)?;
        let ok = taken[n] >= 2.5 && land.wet[n] == DRY && land.h[n].is_finite() && roads.gap(p, |_, _| false) > road;
        ok.then(|| land.at(p))
    };
    // (Within some 4 m of the margin's far edge the slope's nodes are not all there, and the brick beside may say otherwise of a
    // tree. It is left: past that edge this brick has no trees at all, it draws what stands in its own cell alone, and keeps
    // the parked cars of its own cell alone, 60 m from there.)
    let clear = |p: P2, road: f64| room(p, road).filter(|_| !(land.slope(p) > WALL));
    let (at, side) = ([w.i0, w.k0].map(|v| v as f64 * w.cell), [w.ni, w.nk].map(|v| v as f64 * w.cell));
    let b = [at[0], at[0] + side[0], at[1], at[1] + side[1]];
    let areas: Vec<(&TreeArea, Ring)> = ours.areas.iter().map(|a| (a, Ring::over(&a.outline, b))).filter(|a| !a.1 .0.is_empty()).collect();
    let lists: Vec<(&TreeList, Ring)> = ours.lists.iter().map(|l| (l, Ring::over(&l.outline, b))).filter(|l| !l.1 .0.is_empty()).collect();
    let listed = |p: P2| lists.iter().any(|l| l.1.holds(p));
    let mut out = Vec::new();
    // (the tall trees of an outline with a list go, but not before what grows round about is known: it keeps off them,
    // and outside the outline all is to stay as it is without the list)
    let mut goes = Vec::new();
    for t in tops {
        let mut d = Draw::of([t.i, t.k, 2]);
        let p = [t.i as f64 * NODE + 1.2 * (d.next() - 0.5), t.k as f64 * NODE + 1.2 * (d.next() - 0.5)];
        let class = cover.at(p[0], p[1]);
        if matches!(class, Cover::Sea | Cover::Sand | Cover::Ballast | Cover::Orchard | Cover::Vineyard) || t.low && matches!(class, Cover::Paved | Cover::Wetland) {
            continue;
        }
        // (the edge of a deck or a roof, as high as the flat surface beside it, is no crown)
        let at = [t.i as f64 * NODE, t.k as f64 * NODE];
        let level = land.at(at) + t.dm as f64 * 0.1;
        let round = (-1..=1).flat_map(|a| (-1..=1).map(move |b| [at[0] + a as f64 * NODE, at[1] + b as f64 * NODE]));
        if !t.low && round.filter_map(|q| land.flat(q)).any(|f| (f - level).abs() < EDGE) {
            continue;
        }
        let Some(y) = clear(p, if t.low { 0.8 } else { 1.5 }) else { continue };
        // (nor is the edge of a bank, as high as the road or the terrace above it)
        if !t.low && land.level_beside(at, level) {
            continue;
        }
        let height = (t.dm as f64 * 0.1).clamp(LOWEST, HIGHEST);
        let r = d.next();
        let wood = class == Cover::Trees;
        let area = areas.iter().rev().find(|a| !t.low && (wood || a.0.any) && a.1.holds(p));
        let kind = match () {
            _ if t.low => 3,
            // (its odds are those of the arms below)
            _ if area.is_some() => {
                let default: &[(u8, f64)] = match height > 9.0 {
                    _ if !wood => &[(0, 1.0)],
                    true => &[(1, 0.45), (0, 0.43), (2, 0.12)],
                    false => &[(0, 0.88), (2, 0.12)],
                };
                area.map_or(0, |a| kind_of(default, &a.0.at(height), r))
            }
            _ if class == Cover::Trees && height > 9.0 && r < 0.45 => 1,
            _ if class == Cover::Trees && r > 0.88 => 2,
            _ => 0,
        };
        goes.push(!t.low && listed(p));
        out.push(Tree { p: [p[0] as f32, y as f32, p[1] as f32], height: height as f32, kind, row: None });
    }
    // Something flat stands in the lidar and the map has nothing there: growth, not bare ground. The
    // surface has no tops of its own there, or they are its edges': a tree in most places of a grid.
    let mut has = vec![1e9f32; w.len()];
    out.iter().filter_map(|t: &Tree| w.nearest([t.p[0] as f64, t.p[2] as f64])).for_each(|n| has[n] = 0.0);
    w.spread(&mut has);
    let mut goes = goes.into_iter();
    out.retain(|_| !goes.next().unwrap_or(false));
    for n in (0..w.len()).filter(|n| has[*n] >= EVERY as f32 * NODE as f32) {
        let (i, k) = w.node(n);
        let mut d = Draw::of([i, k, 5]);
        if i.rem_euclid(EVERY) != 0 || k.rem_euclid(EVERY) != 0 || d.next() > 0.8 {
            continue;
        }
        let at = w.place(n);
        let p = [at[0] + 2.0 * (d.next() - 0.5), at[1] + 2.0 * (d.next() - 0.5)];
        let (stands, class) = (land.stands(at), cover.at(p[0], p[1]));
        if stands == 0.0 || land.flat(at).is_none() || matches!(class, Cover::Sea | Cover::Sand | Cover::Ballast | Cover::Orchard | Cover::Vineyard | Cover::Paved | Cover::Wetland) {
            continue;
        }
        if let Some(y) = clear(p, 1.5).filter(|_| !listed(p)) {
            out.push(Tree { p: [p[0] as f32, y as f32, p[1] as f32], height: (stands as f32).min(MOST) * (0.7 + 0.3 * d.next() as f32), kind: 0, row: None });
        }
    }
    // The listed trees, where a tall one of the lidar's could stand, on a wall too, and as high as one may be.
    for (list, ring) in &lists {
        for (p, height, kind) in list.trees.iter().filter(|t| ring.holds(t.0)) {
            if let Some(y) = room(*p, 1.5) {
                out.push(Tree { p: [p[0] as f32, y as f32, p[1] as f32], height: height.clamp(LOWEST, HIGHEST) as f32, kind: *kind, row: None });
            }
        }
    }
    // Vineyards and orchards: rows along their longest side, walked where this brick has ground (a field may be as wide as a
    // country). An area of ours has its own rows, whatever lies under it.
    let upper = |n: usize| -> Vec<Vec<P2>> {
        let over = &map.land[(n + 1).max(map.land.len() - laid)..];
        over.iter().filter(|o| o.kind == land::ORCHARD).map(|o| metres(&o.rings[0])).collect()
    };
    for (n, field) in vineyards(frame, &map.land, map.land.len() - laid) {
        let upper = upper(n);
        let up = rise(frame, land, &field);
        let single = up[0].hypot(up[1]) >= LEVEL_VINES;
        let [long, apart, height] = BAYS[usize::from(single)];
        let holds = |p: P2| field.iter().any(|r| r.iter().filter(|r| inside(r, p)).count() % 2 == 1) && !upper.iter().any(|r| inside(r, p));
        // (parts lie a few centimetres over each other: a place in two of them is one)
        let mut met = HashSet::new();
        in_rows(frame, &field, b, [long, apart], |i, k, u| {
            let at = |s: f64| [s * u[0] - k as f64 * apart * u[1], s * u[1] + k as f64 * apart * u[0]];
            let of = [0.0, -0.5, 0.5].map(|e| at(long * (i as f64 + e)));
            if !met.insert((i, k)) || cover.at(of[0][0], of[0][1]) != Cover::Vineyard || !of.iter().all(|p| holds(*p)) {
                return;
            }
            let [Some(y), Some(a), Some(z)] = of.map(|p| clear(p, 2.0)) else { return };
            // (over a bank's edge a row has a gap)
            if ((z - a) / long).abs() > OVER_A_BANK[0] || (y - 0.5 * (a + z)).abs() > OVER_A_BANK[1] {
                return;
            }
            // (right of the way u lies [-u1, u0]: a single one's arm hangs out downhill)
            let way = if single && up[1] * u[0] - up[0] * u[1] > 0.0 { -1.0 } else { 1.0 };
            let row = [u[0], (z - a) / long, u[1]].map(|v| (way * v) as f32);
            out.push(Tree { p: [of[0][0] as f32, (0.5 * (a + z)) as f32, of[0][1] as f32], height: height as f32, kind: if single { 11 } else { 10 }, row: Some(row) });
        });
    }
    for (n, l) in map.land.iter().enumerate().filter(|(_, l)| l.kind == land::ORCHARD && !vines(l)) {
        let upper = upper(n);
        // An orchard: rows 5.5 m apart, a tree every 5 m (as groves are commonly planted; estimate).
        in_rows(frame, &[rings(&l.rings)], b, [5.0, 5.5], |i, k, u| {
            let mut d = Draw::of([i, k, 3]);
            let (s, t) = (5.0 * i as f64 + 0.35 * (d.next() - 0.5), 5.5 * k as f64 + 0.35 * (d.next() - 0.5));
            let p = [s * u[0] - t * u[1], s * u[1] + t * u[0]];
            if cover.at(p[0], p[1]) == Cover::Orchard && !upper.iter().any(|r| inside(r, p)) {
                if let Some(y) = clear(p, 2.0) {
                    out.push(Tree { p: [p[0] as f32, y as f32, p[1] as f32], height: (3.0 + 1.5 * d.next()) as f32, kind: 4, row: None });
                }
            }
        });
    }
    out
}

#[cfg(test)]
mod tests {
    use super::{kind_of, Ring};

    /// The default's odds in woods, over 9 m and up to it, and elsewhere.
    const TALL: &[(u8, f64)] = &[(1, 0.45), (0, 0.43), (2, 0.12)];
    const LOW: &[(u8, f64)] = &[(0, 0.88), (2, 0.12)];
    const OPEN: &[(u8, f64)] = &[(0, 1.0)];

    /// How many of 1000 draws are of each kind.
    fn counts(default: &[(u8, f64)], shares: &[(u8, f64)]) -> [i32; 10] {
        let mut n = [0; 10];
        (0..1000).for_each(|i| n[kind_of(default, shares, i as f64 / 1000.0) as usize] += 1);
        n
    }

    fn near(got: [i32; 10], want: &[(usize, i32)]) {
        for (k, n) in got.iter().enumerate() {
            let w = want.iter().find(|w| w.0 == k).map_or(0, |w| w.1);
            assert!((n - w).abs() <= 2, "{got:?}, not {want:?}");
        }
    }

    #[test]
    fn the_default_keeps_its_picks() {
        let at = |r: f64| kind_of(TALL, &[], r);
        assert_eq!([0.0, 0.44, 0.46, 0.87, 0.89, 0.999_999].map(at), [1, 1, 0, 0, 2, 2]);
        near(counts(OPEN, &[]), &[(0, 1000)]);
    }

    #[test]
    fn an_areas_kinds_come_first_and_the_rest_keep_their_proportions() {
        let shares = [(2, 0.3)];
        assert_eq!([0.0, 0.29, 0.31, 0.999].map(|r| kind_of(TALL, &shares, r)), [2, 2, 1, 0]);
        near(counts(TALL, &shares), &[(2, 300), (1, 358), (0, 342)]);
        near(counts(TALL, &[(2, 0.2), (6, 0.4)]), &[(2, 200), (6, 400), (1, 205), (0, 195)]);
        near(counts(TALL, &[(6, 1.0)]), &[(6, 1000)]);
        near(counts(TALL, &[(6, 0.4), (7, 0.6)]), &[(6, 400), (7, 600)]);
        // (a share of none: the kind does not grow there)
        near(counts(LOW, &[(2, 0.0)]), &[(0, 1000)]);
    }

    /// Where the area names every kind the default has there, its shares are all there is.
    #[test]
    fn a_rest_that_nobody_takes_goes_to_the_areas_kinds() {
        near(counts(OPEN, &[(0, 0.4)]), &[(0, 1000)]);
        near(counts(LOW, &[(0, 0.4), (2, 0.2)]), &[(0, 667), (2, 333)]);
        near(counts(OPEN, &[(0, 0.1), (6, 0.3)]), &[(0, 250), (6, 750)]);
        // With no share at all the default stays.
        near(counts(OPEN, &[(0, 0.0)]), &[(0, 1000)]);
        near(counts(LOW, &[(0, 0.0), (2, 0.0)]), &[(0, 880), (2, 120)]);
    }

    /// A tree may stand up to half a node outside the window: a side out there beside it counts as any other.
    #[test]
    fn an_outline_is_asked_right_beside_the_window() {
        let window = [0.0, 100.0, 0.0, 100.0];
        // (its west side and its north side lie just outside)
        let ring = [[-0.6, -0.6], [50.0, -0.6], [50.0, 50.0], [-0.6, 50.0]];
        let r = Ring::over(&ring, window);
        for (p, inside) in [([-0.9, 5.0], false), ([-0.3, 5.0], true), ([5.0, -0.9], false), ([5.0, -0.3], true), ([5.0, 5.0], true), ([60.0, 5.0], false)] {
            assert_eq!(r.holds(p), inside, "{p:?}");
        }
        // One that ends there: all of it is outside the window.
        let r = Ring::over(&[[-0.9, 0.0], [-0.3, 0.0], [-0.3, 50.0], [-0.9, 50.0]], window);
        assert!(r.holds([-0.6, 5.0]) && !r.holds([-0.95, 5.0]) && !r.holds([0.0, 5.0]));
    }
}

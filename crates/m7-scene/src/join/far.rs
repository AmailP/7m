//! What is seen from far: a brick's ground every 16 m with its land and lakes, and a level-9
//! cell's ground, places and seas.

use super::kinds::{self, KindArea};
use super::plan::{bounds, fill, metres, rings, seaward, Win, P2};
use super::near::Near;
use super::round::{over, Maps};
use super::things::far_cover;
use crate::format::{Cover, Place, Scene, Water, GRID_TILE, NO_SEA};
use crate::decks::Deck;
use crate::lattice::{Dense, Lattice};
use m7_cells::s2cell::Cell;
use m7_cells::s2frame::S2Frame;
use m7_open_format::{Far, FAR_NODE, POSTS};
use m7_osm_format::{line, Brick};

/// The nodes of the ground of a level-9 cell, laid on the frame [m], and how far beyond the
/// cell they go [m].
const PANO: f64 = 64.0;
const PANO_MARGIN: f64 = 1024.0;
/// The sea's bed where nothing was measured [m] (it is under water from far).
const BED: f32 = -2.0;
/// From how many nodes a lake's level is their middle one (an estimate: fewer may all be its shore's).
const SURFACE: usize = 5;

/// Whether a level ([`Lake::level`]) was read from a lake's surface, and not maybe from its shore alone: then the lake is
/// drawn past what was measured too.
pub fn of_surface(level: Option<(f64, usize)>) -> bool {
    level.is_some_and(|l| l.1 >= SURFACE)
}

/// What is seen of a brick from far.
#[derive(Clone, Debug, Default)]
pub struct Coarse {
    /// Every 16 m [m]; NaN where nothing was measured, but for a lake's bed.
    pub far: Dense,
    /// `Cover` numbers on the same nodes; NaN likewise.
    pub cover: Dense,
    /// The lakes by their numbers in the map, their levels [m], and which node lies in which
    /// (0: none, else its place in the list + 1).
    pub lakes: Vec<(u64, f64)>,
    pub water: Dense,
}

/// One lake of the map, in however many parts, as rings [m].
pub struct Lake(Vec<Vec<Vec<P2>>>);

impl Lake {
    /// The lake `id` of some cells of the far view; None where they have no part of it.
    pub fn of(maps: &Maps, id: u64) -> Option<Lake> {
        let parts = maps.iter().flat_map(|(c, m)| {
            let near = Near::of(*c);
            m.waters.iter().filter(|w| w.id == id).map(move |w| rings(&over(&near, &w.rings))).collect::<Vec<_>>()
        });
        Some(Lake(parts.collect())).filter(|l| !l.0.is_empty())
    }

    /// The box round it [x0, x1, z0, z1].
    pub fn bounds(&self) -> [f64; 4] {
        bounds(self.0.iter().flatten().flatten())
    }

    /// Its level in a brick's own ground, to 10 cm, and how many nodes of its surface that was read
    /// from; None where the brick measured none of it. Of its surface the middle height, and of a few
    /// nodes the lowest.
    pub fn level(&self, own: &Far) -> Option<(f64, usize)> {
        let n = &own.nodes;
        let w = Win { i0: n.i0, k0: n.k0, ni: n.ni, nk: n.nk, cell: FAR_NODE, off: 0.0 };
        let mut inside = Vec::new();
        self.0.iter().for_each(|r| fill(r, &w, |m| inside.push(m)));
        inside.sort_unstable();
        inside.dedup();
        let mut seen: Vec<i32> = inside.into_iter().filter_map(|m| n.get(w.node(m).0, w.node(m).1)).collect();
        seen.sort_unstable();
        let cm = *seen.get(if seen.len() >= SURFACE { (seen.len() - 1) / 2 } else { 0 })?;
        Some(((cm as f64 * 0.1).round() * 0.1, seen.len()))
    }
}

/// Level-11 cell `c` from far, from its ground and that of the bricks beside it (which tell how steep it is at
/// its edges). A lake whose surface was measured ([`of_surface`]) is there as far as the cell goes, whether its ground was measured or not (a cell
/// without any has its lakes alone), so that its water ends at its shore and not where a survey did.
/// `maps`: the far view's cells that come near it. `level`: the level of a lake that all
/// its bricks have it at, and from how many nodes ([`Lake::level`]); where none measured it, the lowest of its shore is. `decks`:
/// its level platforms, which stand over all of it. `kinds`: the areas of ours that come near it ([`super::Records::kinds`]).
pub fn coarse(c: Cell, maps: &Maps, own: &Far, beside: &[&Far], decks: &[Deck], kinds: &[KindArea], level: impl FnMut(u64) -> Option<(f64, usize)>) -> Coarse {
    let of = ground(c, maps, own, beside, kinds, level);
    if decks.is_empty() {
        return of;
    }
    let tops: Vec<Dense> = decks.iter().map(|d| d.grid(FAR_NODE, 1)).collect();
    let on = |v: f32| tops.iter().map(move |t| Dense { h: t.h.iter().map(|h| if h.is_nan() { *h } else { v }).collect(), ..t.clone() }).collect::<Vec<_>>();
    let under = |tops: &[Dense], of: &Dense| merged(tops.iter().chain([of]));
    Coarse { far: under(&tops, &of.far), cover: under(&on(Cover::Paved as u8 as f32), &of.cover), water: under(&on(0.0), &of.water), lakes: of.lakes }
}

/// The nodes of cell `c` that `parts` of a lake cover, and that do not lie in `known`.
fn past(c: Cell, parts: &[m7_osm_format::Water], known: &Win) -> Vec<(i64, i64)> {
    let cell = Win::over(m7_open_format::frame_of(c).bbox(c), FAR_NODE, 0.0, 1);
    let mut out = Vec::new();
    parts.iter().for_each(|l| fill(&rings(&l.rings), &cell, |m| out.push(cell.node(m))));
    out.retain(|&(i, k)| known.index(i, k).is_none());
    out
}

fn ground(c: Cell, maps: &Maps, own: &Far, beside: &[&Far], kinds: &[KindArea], mut level: impl FnMut(u64) -> Option<(f64, usize)>) -> Coarse {
    let mut map = super::round::far(maps);
    kinds::lay(&mut map, kinds);
    let map = &map;
    let n = &own.nodes;
    // What was measured and a node round it (a brick may have nothing measured, a platform at sea) ...
    let [ni, nk] = [n.ni, n.nk].map(|v| if v == 0 { 0 } else { v + 2 });
    let known = Win { i0: n.i0 - 1, k0: n.k0 - 1, ni, nk, cell: FAR_NODE, off: 0.0 };
    // ... and as far beyond it as the cell's lakes go.
    let mut nodes: Vec<(i64, i64)> = known.len().checked_sub(1).map(|last| [known.node(0), known.node(last)]).into_iter().flatten().collect();
    for parts in map.waters.chunk_by(|a, b| a.id == b.id) {
        let more = past(c, parts, &known);
        if !more.is_empty() && of_surface(level(parts[0].id)) {
            nodes.extend(more);
        }
    }
    let Some(&first) = nodes.first() else { return Coarse::default() };
    let (lo, hi) = nodes.iter().fold((first, first), |(a, b), p| ((a.0.min(p.0), a.1.min(p.1)), (b.0.max(p.0), b.1.max(p.1))));
    let w = Win { i0: lo.0, k0: lo.1, ni: (hi.0 - lo.0 + 1) as usize, nk: (hi.1 - lo.1 + 1) as usize, ..known };
    let is_known = |m: usize| known.index(w.node(m).0, w.node(m).1).is_some();
    let coast: Vec<Vec<P2>> = map.lines.iter().filter(|l| l.kind == line::COAST).map(|l| metres(&l.pts)).collect();
    let dense = |h: Vec<f32>| Dense { x0: w.i0 as f64 * w.cell, z0: w.k0 as f64 * w.cell, cell: w.cell, nx: w.ni, nz: w.nk, h };
    let seen = |m: usize| {
        let (i, k) = w.node(m);
        n.get(i, k).or_else(|| beside.iter().find_map(|g| g.nodes.get(i, k)))
    };
    // (as near by, `Land`: what was measured above 0 is no sea; what was not measured is, on
    // the water side of the coast, and else it is left to the panorama)
    let sea = seaward(&w, &coast, |m| is_known(m) && seen(m).is_none_or(|cm| cm < 0));
    let h = (0..w.len()).map(|m| if !is_known(m) { f32::NAN } else if sea[m] { BED } else { seen(m).map_or(f32::NAN, |cm| cm as f32 * 0.01) });
    let mut far = dense(h.collect());
    let mut water = vec![0f32; w.len()];
    let mut lakes: Vec<(u64, f64)> = Vec::new();
    for parts in map.waters.chunk_by(|a, b| a.id == b.id) {
        let mut own = Vec::new();
        parts.iter().for_each(|l| fill(&rings(&l.rings), &w, |m| own.push(m)));
        own.sort_unstable();
        own.dedup();
        own.retain(|&m| water[m] == 0.0);
        if own.is_empty() {
            continue;
        }
        let level = level(parts[0].id);
        if !of_surface(level) {
            own.retain(|&m| is_known(m));
        }
        let shore = || {
            let mut low = f32::INFINITY;
            own.iter().for_each(|&m| w.beside(m, |m| low = low.min(far.h[m])));
            low.is_finite().then(|| (low as f64 * 10.0).round() / 10.0)
        };
        let Some(level) = level.map(|l| l.0).or_else(shore) else { continue };
        lakes.push((parts[0].id, level));
        for m in own {
            water[m] = lakes.len() as f32;
            far.h[m] = far.h[m].min(level as f32 - 1.0);
            if far.h[m].is_nan() {
                far.h[m] = level as f32 - 1.0;
            }
        }
    }
    let mut cover = far_cover(map, &far, |m| water[m] > 0.0 || sea[m]);
    // (what another brick has is that one's to say)
    let foreign = |m: usize| {
        let (i, k) = w.node(m);
        n.get(i, k).is_none() && seen(m).is_some()
    };
    // (and of the land past the measured ground nothing is known here)
    for m in 0..w.len() {
        if !foreign(m) && (is_known(m) || water[m] > 0.0) {
            continue;
        }
        (far.h[m], cover.h[m], water[m]) = (f32::NAN, f32::NAN, f32::NAN);
    }
    Coarse { cover, water: dense(water), far, lakes }
}

/// Grids of one step laid side by side: a node's value the first that is one, NaN where no
/// grid has any.
pub fn merged<'a>(parts: impl Iterator<Item = &'a Dense> + Clone) -> Dense {
    let mut some = parts.clone().filter(|d| !d.is_empty());
    let Some(cell) = some.clone().next().map(|d| d.cell) else { return Dense::default() };
    let b = some.clone().fold([f64::MAX, f64::MIN, f64::MAX, f64::MIN], |b, d| [b[0].min(d.x0), b[1].max(d.x0 + d.nx as f64 * cell), b[2].min(d.z0), b[3].max(d.z0 + d.nz as f64 * cell)]);
    let (nx, nz) = (((b[1] - b[0]) / cell).round() as usize, ((b[3] - b[2]) / cell).round() as usize);
    let mut out = Dense { x0: b[0], z0: b[2], cell, nx, nz, h: vec![f32::NAN; nx * nz] };
    some.by_ref().for_each(|d| {
        let (di, dk) = (((d.x0 - b[0]) / cell).round() as usize, ((d.z0 - b[2]) / cell).round() as usize);
        for k in 0..d.nz {
            for i in 0..d.nx {
                let to = &mut out.h[(dk + k) * nx + di + i];
                if to.is_nan() {
                    *to = d.h[k * d.nx + i];
                }
            }
        }
    });
    out
}

/// The lakes of some bricks as one scene has them, and their nodes: one lake one level,
/// the middle one of those its bricks give.
pub fn waters(parts: &[&Coarse]) -> (Vec<Water>, Dense) {
    let mut levels: std::collections::BTreeMap<u64, Vec<f64>> = Default::default();
    parts.iter().flat_map(|c| &c.lakes).for_each(|(id, l)| levels.entry(*id).or_default().push(*l));
    let ids: Vec<u64> = levels.keys().copied().collect();
    let own: Vec<Dense> = parts
        .iter()
        .map(|c| {
            let of: Vec<f32> = c.lakes.iter().map(|(id, _)| ids.binary_search(id).unwrap() as f32 + 1.0).collect();
            Dense { h: c.water.h.iter().map(|v| if *v > 0.0 { of[*v as usize - 1] } else { *v }).collect(), ..c.water.clone() }
        })
        .collect();
    let mut all = merged(own.iter());
    all.h.iter_mut().filter(|v| v.is_nan()).for_each(|v| *v = 0.0);
    let list = levels.into_values().map(|mut v| {
        v.sort_by(f64::total_cmp);
        let level = v[(v.len() - 1) / 2];
        Water { name: format!("water at {level:.2} m"), level }
    });
    (list.collect(), all)
}

/// The ground of level-9 cell `c` and round it, every 64 m of frame `f`, from that of the cell and of
/// those beside it. The frame is the one it is seen in: another level-5 cell's than its own past the
/// side of a region.
pub fn panorama(f: &S2Frame, c: Cell, grounds: &[&Far]) -> Dense {
    let w = Win::over(crate::world::grow(f.bbox(c), PANO_MARGIN), PANO, 0.0, 4);
    let at = |m: usize| {
        let p = w.place(m);
        let ll = m7_cells::s2cell::latlon_of_xyz(f.xyz(p[0], p[1]));
        // (a node is the mean of two by two posts, its place between them)
        let (u, v) = ((ll[1] * POSTS - 0.5) / 2.0, (0.5 - ll[0] * POSTS) / 2.0);
        let (i, k) = (u.floor(), v.floor());
        let (mut sum, mut all) = (0.0, 0.0);
        for (di, dk) in [(0.0, 0.0), (1.0, 0.0), (0.0, 1.0), (1.0, 1.0)] {
            if let Some(h) = grounds.iter().find_map(|g| g.nodes.get((i + di) as i64, (k + dk) as i64)) {
                let t = (1.0 - (u - i - di).abs()) * (1.0 - (v - k - dk).abs());
                sum += t * h as f64 * 0.1;
                all += t;
            }
        }
        // (the coarse model has open water at 0)
        if all <= 1e-6 { f32::NAN } else if (sum / all).abs() < 0.05 { BED } else { (sum / all) as f32 }
    };
    Dense { x0: w.i0 as f64 * PANO, z0: w.k0 as f64 * PANO, cell: PANO, nx: w.ni, nz: w.nk, h: (0..w.len()).map(at).collect() }
}

/// Whether a panorama shows open water: a coarse model has it at 0, or leaves out what holds nothing else
/// (the ground round a platform far off shore).
pub fn open_water(panorama: &Dense) -> bool {
    panorama.h.contains(&BED) || panorama.h.iter().all(|h| h.is_nan())
}

/// The header of level-9 cell `c` seen in the frame of the cells round `home`: that frame, its sea, its places, and the box its bricks'
/// near ground is drawn in. (The credits are the folders' own licence files'.)
/// `water`: open water is seen there ([`open_water`]); off shore there is no coast line.
pub fn header(home: Cell, c: Cell, map: &Brick, water: bool) -> Scene {
    let f = m7_open_format::frame_of(home);
    let mut s = super::empty(home);
    let block = GRID_TILE as i64;
    let w = Win::over(crate::world::grow(f.bbox(c), 256.0), 2.0, 0.0, block);
    s.grid.fine = Lattice::new(w.i0 as f64 * 2.0, w.k0 as f64 * 2.0, 2.0, w.ni, w.nk, GRID_TILE);
    s.cover.cells = Lattice::new(w.i0 as f64 * 2.0, w.k0 as f64 * 2.0, 4.0, w.ni / 2, w.nk / 2, crate::format::COVER_TILE);
    s.sea_level = if water || map.lines.iter().any(|l| l.kind == line::COAST) { 0.0 } else { NO_SEA };
    let at = |p: &[i32; 2]| -> P2 { metres(&[*p])[0] };
    let mut places: Vec<Place> = map
        .places
        .iter()
        .filter(|p| f.cell(at(&p.at)[0], at(&p.at)[1], c.level) == c)
        .map(|p| {
            let q = at(&p.at);
            let stop = matches!(p.kind.as_str(), "city" | "town" | "village");
            Place { name: p.name.clone(), kind: p.kind.clone(), s: 0.0, p: q, start: stop.then_some([q[0], q[1], 0.0]) }
        })
        .collect();
    places.sort_by(|a, b| a.name.cmp(&b.name).then(a.p[0].total_cmp(&b.p[0])).then(a.p[1].total_cmp(&b.p[1])));
    s.places = places;
    s
}

/// The far ground with what the panorama has where no brick measured any; the sea's bed
/// under it where that is at sea level, and the deepest bed there is, which is out of sight, where it has nothing.
pub fn over_panorama(far: &mut Dense, cover: &mut Dense, panorama: &Dense, sea: bool) {
    for m in (0..far.h.len()).filter(|&m| far.h[m].is_nan()).collect::<Vec<_>>() {
        let p = [far.x0 + (m % far.nx) as f64 * far.cell, far.z0 + (m / far.nx) as f64 * far.cell];
        let h = if panorama.is_empty() { f64::NAN } else { panorama.sample(p[0], p[1]) };
        let wet = !h.is_finite() || sea && h <= 0.05;
        far.h[m] = if !h.is_finite() { -super::land::BED[2] as f32 } else if wet { BED } else { h as f32 };
        cover.h[m] = if wet { Cover::Sea } else { Cover::unmapped(h, 0.0, p[0], p[1]) } as u8 as f32;
    }
}

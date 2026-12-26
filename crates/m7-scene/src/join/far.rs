//! What is seen from far: a brick's ground every 16 m with its land and lakes, and a level-9
//! cell's ground, places and seas.

use super::plan::{fill, metres, rings, Win, P2};
use super::things::far_cover;
use crate::format::{Cover, Place, Scene, Water, GRID_TILE, NO_SEA};
use crate::lattice::{Dense, Lattice};
use m7_cells::s2cell::Cell;
use m7_open_format::{Far, FAR_NODE, POSTS};
use m7_osm_format::{line, Brick};

/// The nodes of the ground of a level-9 cell, laid on the frame [m], and how far beyond the
/// cell they go [m].
const PANO: f64 = 64.0;
const PANO_MARGIN: f64 = 1024.0;
/// The sea's bed where nothing was measured [m] (it is under water from far).
const BED: f32 = -2.0;

/// What is seen of a brick from far.
#[derive(Clone, Debug)]
pub struct Coarse {
    /// Every 16 m [m]; NaN where nothing was measured.
    pub far: Dense,
    /// `Cover` numbers on the same nodes; NaN likewise.
    pub cover: Dense,
    /// The lakes by their numbers in the map, their levels [m], and which node lies in which
    /// (0: none, else its place in the list + 1).
    pub lakes: Vec<(u64, f64)>,
    pub water: Dense,
}

pub fn coarse(map: &Brick, ground: &Far) -> Coarse {
    let n = &ground.nodes;
    let w = Win { i0: n.i0, k0: n.k0, ni: n.ni, nk: n.nk, cell: FAR_NODE, off: 0.0 };
    let coast = map.lines.iter().any(|l| l.kind == line::COAST);
    let dense = |h: Vec<f32>| Dense { x0: w.i0 as f64 * w.cell, z0: w.k0 as f64 * w.cell, cell: w.cell, nx: w.ni, nz: w.nk, h };
    let h = (0..w.len()).map(|m| {
        let (i, k) = w.node(m);
        match n.get(i, k) {
            // (at a coast the surface of the sea was measured in places)
            Some(cm) if coast && cm < 20 => BED,
            Some(cm) => cm as f32 * 0.01,
            None if coast => BED,
            None => f32::NAN,
        }
    });
    let mut far = dense(h.collect());
    let mut water = vec![0f32; w.len()];
    let mut lakes: Vec<(u64, f64)> = Vec::new();
    for l in &map.waters {
        let mut own = Vec::new();
        fill(&rings(&l.rings), &w, |m| own.push(m));
        own.retain(|&m| water[m] == 0.0);
        let mut seen: Vec<f32> = own.iter().map(|&m| far.h[m]).filter(|h| h.is_finite()).collect();
        let half = seen.len() >= 5;
        if seen.is_empty() {
            for &m in &own {
                w.beside(m, |m| if far.h[m].is_finite() { seen.push(far.h[m]) });
            }
        }
        if own.is_empty() || seen.is_empty() {
            continue;
        }
        seen.sort_by(f32::total_cmp);
        // (to 10 cm: two bricks that each see a part of one lake say the same)
        let level = (seen[if half { (seen.len() - 1) / 2 } else { 0 }] as f64 * 10.0).round() / 10.0;
        lakes.push((l.id, level));
        for m in own {
            water[m] = lakes.len() as f32;
            far.h[m] = far.h[m].min(level as f32 - 1.0);
            if far.h[m].is_nan() {
                far.h[m] = level as f32 - 1.0;
            }
        }
    }
    let cover = far_cover(map, &far, |m| water[m] > 0.0 || coast && far.h[m] <= BED);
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
            Dense { h: c.water.h.iter().map(|v| if *v > 0.0 { of[*v as usize - 1] } else { 0.0 }).collect(), ..c.water.clone() }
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

/// The ground of level-9 cell `c` and round it, every 64 m of the frame.
pub fn panorama(c: Cell, ground: &Far) -> Dense {
    let f = m7_open_format::frame_of(c);
    let w = Win::over(crate::world::grow(f.bbox(c), PANO_MARGIN), PANO, 0.0, 4);
    let at = |m: usize| {
        let p = w.place(m);
        let ll = m7_cells::s2cell::latlon_of_xyz(f.xyz(p[0], p[1]));
        // (a node is the mean of two by two posts, its place between them)
        let (u, v) = ((ll[1] * POSTS - 0.5) / 2.0, (0.5 - ll[0] * POSTS) / 2.0);
        let (i, k) = (u.floor(), v.floor());
        let (mut sum, mut all) = (0.0, 0.0);
        for (di, dk) in [(0.0, 0.0), (1.0, 0.0), (0.0, 1.0), (1.0, 1.0)] {
            if let Some(h) = ground.nodes.get((i + di) as i64, (k + dk) as i64) {
                let t = (1.0 - (u - i - di).abs()) * (1.0 - (v - k - dk).abs());
                sum += t * h as f64 * 0.1;
                all += t;
            }
        }
        if all > 1e-6 { (sum / all) as f32 } else { f32::NAN }
    };
    Dense { x0: w.i0 as f64 * PANO, z0: w.k0 as f64 * PANO, cell: PANO, nx: w.ni, nz: w.nk, h: (0..w.len()).map(at).collect() }
}

/// The header of level-9 cell `c`: its frame, its sea, its places, and the box its bricks'
/// near ground is drawn in. (The credits are the folders' own licence files'.)
pub fn header(c: Cell, map: Option<&Brick>) -> Scene {
    let f = m7_open_format::frame_of(c);
    let mut s = super::empty(c);
    let block = GRID_TILE as i64;
    let w = Win::over(crate::world::grow(f.bbox(c), 256.0), 2.0, 0.0, block);
    s.grid.fine = Lattice::new(w.i0 as f64 * 2.0, w.k0 as f64 * 2.0, 2.0, w.ni, w.nk, GRID_TILE);
    s.cover.cells = Lattice::new(w.i0 as f64 * 2.0, w.k0 as f64 * 2.0, 4.0, w.ni / 2, w.nk / 2, crate::format::COVER_TILE);
    let Some(map) = map else { return s };
    s.sea_level = if map.lines.iter().any(|l| l.kind == line::COAST) { 0.0 } else { NO_SEA };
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
/// under it where that is at sea level.
pub fn over_panorama(far: &mut Dense, cover: &mut Dense, panorama: &Dense, sea: bool) {
    for m in (0..far.h.len()).filter(|&m| far.h[m].is_nan()).collect::<Vec<_>>() {
        let p = [far.x0 + (m % far.nx) as f64 * far.cell, far.z0 + (m / far.nx) as f64 * far.cell];
        let h = if panorama.is_empty() { f64::NAN } else { panorama.sample(p[0], p[1]) };
        let wet = !h.is_finite() || sea && h <= 0.05;
        far.h[m] = if wet { BED } else { h as f32 };
        cover.h[m] = if wet { Cover::Sea } else { Cover::unmapped(h, 0.0, p[0], p[1]) } as u8 as f32;
    }
}

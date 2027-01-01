//! A baked real-road scene on screen, in the game's flat-shaded vertex-colour style:
//! terrain (fine near the road, coarse away from it), the road ribbons with their
//! markings, guard rails, end barriers, the railway, minor roads, trees and the sea.
//!
//! Every height comes from the same `SceneTerrain` the physics uses, so the drawn road is
//! the driven road. Meshes are cut into 128 m tiles so Bevy can cull what is off screen.

pub(crate) use crate::area_look::Tint;
use crate::area_look::AreaLook;
use crate::blend::{hash, mix, smooth01};
use crate::meshes::{cylinder, MeshBuilder};
use crate::scene::{water_level, RoadScene};
pub(crate) use crate::scene::bbox2;
use bevy::prelude::*;
use m7_scene::format::flags;
use m7_scene::placed::Tone;
use m7_scene::terrain::{shoulder, DASH, DASH_PERIOD, LINE_W};
use m7_scene::{Cover, SceneTerrain};
use std::collections::BTreeMap;

const TILE: f64 = 128.0;
pub(crate) const PAINT_LIFT: f64 = 0.012;

pub(crate) const ASPHALT: [f32; 4] = [0.27, 0.28, 0.31, 1.0];
pub(crate) const VERGE: [f32; 4] = [0.55, 0.50, 0.42, 1.0];
/// A gravel carriageway (`surf::GRAVEL`): the ground cover's gravel.
pub(crate) const GRAVEL: [f32; 4] = [0.76, 0.73, 0.66, 1.0];
pub(crate) const SKIRT: [f32; 4] = [0.42, 0.36, 0.28, 1.0];
/// The skirts under a ribbon's formation edges: the earth of the shoulder's cut face (the
/// terrain sits 0.15 m under the edge there, so a strip of it shows along the whole route;
/// in `SKIRT`'s dark brown it read as a gap between the verge and the grass).
pub(crate) const FORMATION_SKIRT: [f32; 4] = [0.56, 0.50, 0.40, 1.0];
pub(crate) const PAINT: [f32; 4] = [0.95, 0.95, 0.92, 1.0];
pub(crate) const PAVEMENT: [f32; 4] = [0.66, 0.64, 0.60, 1.0];
pub(crate) const POST: [f32; 4] = [0.45, 0.47, 0.50, 1.0];
/// Open sea: deep navy (Sentinel-2 true colour, 2025-04-11, 1-1.4 km off the coast here:
/// about (5, 19, 39) of 255 - the hue kept, brightened for the game's sun).
pub(crate) const SEA: [f32; 4] = [0.07, 0.29, 0.52, 1.0];
/// Sea over a shallow seabed (at the shore): clear turquoise-green.
const SHALLOW: [f32; 4] = [0.22, 0.68, 0.66, 1.0];
/// Deeper teal between the shallows and the open sea.
const TEAL: [f32; 4] = [0.09, 0.45, 0.54, 1.0];
/// Surf at the waterline.
const SURF: [f32; 4] = [0.93, 0.95, 0.93, 1.0];
/// Depth [m] where the shallow-water layer has faded out into the sea plane.
const WATER_FADE: f32 = 4.0;
/// How far under the water's surface ground is not drawn [m]: the surface hides it (`deep_bed`).
const DEEP: f32 = 3.0;
/// Layer (and draw group, alpha-blended over the sea plane) of the shallow-water band.
pub(crate) const LAYER_WATER: u8 = 12;
/// Layer (and draw group) of the triangles laid in setts: stone streets, the junction
/// pieces that are theirs and the squares paved in setts, drawn with the setts' pattern
/// (`setts_view`). The same triangles the plain paving had; they cast no shadow.
pub(crate) const LAYER_SETTS: u8 = 20;

/// Colour and opacity of the shallow-water layer over a seabed `depth` m down (negative:
/// on land, where the waterline crosses the triangle): a thin white surf line at the
/// waterline, clear turquoise over the first metre or two, deeper teal, then fading out
/// into the sea plane's blue by `WATER_FADE` - smooth, no steps (the layer's vertex colours
/// are interpolated across each triangle).
pub(crate) fn shallow_water(depth: f32) -> [f32; 4] {
    if depth <= 0.0 {
        return [SURF[0], SURF[1], SURF[2], 0.9];
    }
    let surf = smooth01(1.0 - depth / 0.35);
    let teal = smooth01((depth - 0.6) / 1.8);
    let mut c = mix(SHALLOW, TEAL, teal);
    c = mix(c, SURF, 0.85 * surf);
    c[3] = 0.9 * (1.0 - smooth01((depth - 1.2) / (WATER_FADE - 1.2)));
    c
}

/// One upward-facing water triangle with per-vertex colours.
fn water_tri(b: &mut MeshBuilder, p: [Vec3; 3], c: [[f32; 4]; 3]) {
    let mut n = (p[1] - p[0]).cross(p[2] - p[0]);
    if n.length_squared() < 1e-12 {
        return;
    }
    let (mut p, mut c) = (p, c);
    if n.y < 0.0 {
        p.swap(1, 2);
        c.swap(1, 2);
        n = -n;
    }
    let n = n.normalize();
    for k in 0..3 {
        b.pos.push(p[k].into());
        b.nor.push(n.into());
        b.col.push(c[k]);
    }
}
/// Layer of the roadside detail (grass tufts, small shrubs, delineator posts): drawn
/// near the car only, casts no shadow, none on `low`.
pub(crate) const LAYER_VERGE: u8 = 13;
/// Thin things drawn as open panels on purpose (the contact wire, level crossing signs
/// and booms): drawn with layer 2
/// (`stream::layer_group`).
pub(crate) const LAYER_THIN: u8 = 17;
/// A chunk's guard rails (`rails_view`): open panels as the thin things, and a group of
/// their own (`stream::layer_group`), drawn and casting as layer 2, so that the chunk's
/// rails are one mesh that is made again when a car bends one while the rest of the chunk,
/// and its bricks, stay as built. One more draw in a chunk with rails, and one more in each
/// shadow pass.
pub(crate) const LAYER_RAILS: u8 = 21;
/// The minor roads' strip (`minor_road`): a group of its own (`stream::layer_group`) only
/// so that it casts no shadow (`stream::chunk_casts`). It is a mesh of its own in every
/// chunk already (indexed, `stream::merge_groups`), so the group adds no draw; lying 12 mm
/// on the drawn terrain, its shadow fell under the terrain's own, and casting it drew one
/// more mesh into every shadow cascade of every chunk with a track. Its own group also gives
/// it its own draw range: 200 m on `low` (`quality::Preset::range`),
/// which the old town's `low` triangle budget counts on.
pub(crate) const LAYER_MINOR: u8 = 18;
/// The minor roads' strip where it lies on the earth behind a wall (`minor_strip`): drawn
/// with the walls' range (`quality::Preset::range`), so it goes about where the earth under it
/// goes (the strip on the terrain under it, `LAYER_MINOR`, shows instead). A group of its own (`stream::layer_group`): the walls' group casts
/// shadows, this one does not (`stream::chunk_casts`), as the rest of the strip. One more
/// mesh, indexed, in a chunk whose tracks cross such earth.
pub(crate) const LAYER_MINOR_EARTH: u8 = 19;

/// Whether a layer is one of the minor roads' strips (indexed, `build_chunk`).
#[cfg(test)]
pub(crate) fn is_minor_layer(layer: u8) -> bool {
    layer == LAYER_MINOR || layer == LAYER_MINOR_EARTH
}

/// Meshes by tile, one builder per (tile, layer). With `keep` set (building one streamed
/// chunk [x0, x1, z0, z1]) only geometry anchored inside it is kept, one builder per layer;
/// the rest goes to a scratch builder that is thrown away. With `split` too (the world
/// bricks' pictures, `world_bake`), what is kept goes to a builder per (S2 cell of its
/// anchor, layer), and the ground's triangles (`ground`) to a builder per layer, to be
/// clipped to the cells afterwards.
///
/// In split mode the terrain's plain grid triangles and the drawing calls that make many
/// triangles from a few numbers (trees, hillside shrubs, masonry: `Call`) are kept as
/// records, not triangles (`take_grids`, `take_calls`): `world_bake` keeps them so,
/// and draws them with these same functions.
#[derive(Default)]
pub(crate) struct Tiles {
    map: BTreeMap<(i32, i32, u8), MeshBuilder>,
    keep: Option<[f64; 4]>,
    sink: MeshBuilder,
    split: Option<Split>,
    /// More borders for `apart` (`with_borders`).
    #[cfg(test)]
    borders: Option<(m7_scene::s2frame::S2Frame, u8)>,
    ground: BTreeMap<u8, MeshBuilder>,
    grids: Vec<GridPiece>,
    calls: BTreeMap<(i32, i32, u8), Vec<Call>>,
}

/// `Tiles`' split mode: the frame's cells of `level` (all on `face`).
pub(crate) struct Split {
    pub frame: m7_scene::s2frame::S2Frame,
    pub face: u8,
    pub level: u8,
}

/// A drawing call that makes many triangles from a few numbers, kept as a record by
/// `world_bake` and drawn with the same function (`draw`), so the triangles
/// are the same bits. What it draws at `low` follows `low_geometry` when drawn (the game
/// sets it per chunk: `with_low`).
#[derive(Clone, Debug, PartialEq)]
pub(crate) enum Call {
    /// A tree of the scene (`tree`): placed (`place_tree`), and the seed of its look: its
    /// foot's place on the earth (`scenery_view::point_key`).
    Tree { tr: m7_scene::format::Tree, k: u32 },
    /// A hillside olive crown (`hill_cover`); `base` from the build origin its chunk is
    /// built and drawn from (`meshes::with_origin`), as a mesh's numbers are.
    Olive { base: Vec3, r: f32, twist: f32, colour: [f32; 4] },
    /// A hillside scrub clump (`hill_cover`); `base` as the olive's.
    Scrub { base: Vec3, r: f32, twist: f32, colour: [f32; 4] },
    /// A wall's masonry face (`scenery_view::masonry`).
    Masonry(crate::scenery_view::MasonryArgs),
}

impl Call {
    pub(crate) fn draw(&self, b: &mut MeshBuilder) {
        match self {
            Call::Tree { tr, k } => tree(b, tr, *k as usize),
            Call::Olive { base, r, twist, colour } => {
                b.colour = *colour;
                blob(b, *base + Vec3::Y * (0.6 * r + 0.45), *r, Vec3::new(1.0, 0.62, 1.0), 6, 3, *twist);
            }
            Call::Scrub { base, r, twist, colour } => {
                b.colour = *colour;
                dome(b, *base, *r, 0.7 * r, 5, *twist);
            }
            Call::Masonry(m) => crate::scenery_view::masonry_of(b, m),
        }
    }

    /// As stored: a kind and 32-bit words (f32 bits, f64 bits as two words, a colour as
    /// sRGB bytes; colours are stored as the picture stores them, in 1 / 255).
    pub(crate) fn to_words(&self) -> (u8, Vec<u32>) {
        let f = |v: f32| v.to_bits();
        let d = |v: f64| [v.to_bits() as u32, (v.to_bits() >> 32) as u32];
        let col = |c: &[f32; 4]| u32::from_le_bytes(m7_scene::picture::quantise_colour(*c));
        match self {
            Call::Tree { tr, k } => {
                let mut w = vec![f(tr.p[0]), f(tr.p[1]), f(tr.p[2]), f(tr.height), tr.kind as u32, *k];
                w.extend(tr.row.into_iter().flatten().map(f));
                (0, w)
            }
            Call::Olive { base, r, twist, colour } => (1, vec![f(base.x), f(base.y), f(base.z), f(*r), f(*twist), col(colour)]),
            Call::Scrub { base, r, twist, colour } => (2, vec![f(base.x), f(base.y), f(base.z), f(*r), f(*twist), col(colour)]),
            Call::Masonry(m) => {
                let mut w = vec![m.seed as u64 as u32, ((m.seed as u64) >> 32) as u32];
                for v in [m.a[0], m.a[1], m.b[0], m.b[1], m.u0, m.u1, m.foot[0], m.foot[1], m.top[0], m.top[1]] {
                    w.extend(d(v));
                }
                w.extend([f(m.out.x), f(m.out.y), f(m.out.z)]);
                (3, w)
            }
        }
    }

    pub(crate) fn from_words(kind: u8, w: &[u32]) -> Option<Call> {
        let f = |i: usize| f32::from_bits(w[i]);
        let d = |i: usize| f64::from_bits(w[i] as u64 | (w[i + 1] as u64) << 32);
        let col = |i: usize| w[i].to_le_bytes().map(|v| v as f32 / 255.0);
        Some(match (kind, w.len()) {
            (0, 6 | 9) => {
                let row = (w.len() == 9).then(|| [f(6), f(7), f(8)]);
                Call::Tree { tr: m7_scene::format::Tree { p: [f(0), f(1), f(2)], height: f(3), kind: w[4] as u8, row }, k: w[5] }
            }
            (1, 6) => Call::Olive { base: Vec3::new(f(0), f(1), f(2)), r: f(3), twist: f(4), colour: col(5) },
            (2, 6) => Call::Scrub { base: Vec3::new(f(0), f(1), f(2)), r: f(3), twist: f(4), colour: col(5) },
            (3, 25) => Call::Masonry(crate::scenery_view::MasonryArgs {
                seed: (w[0] as u64 | (w[1] as u64) << 32) as i64,
                a: [d(2), d(4)],
                b: [d(6), d(8)],
                u0: d(10),
                u1: d(12),
                foot: [d(14), d(16)],
                top: [d(18), d(20)],
                out: Vec3::new(f(22), f(23), f(24)),
            }),
            _ => return None,
        })
    }
}

/// A terrain piece's grid triangles (`terrain_mesh_on`), kept as a record by the picture
/// bake: the piece's corner, resolution and vertex heights, per triangle drawn its number
/// (`(k n + i) 2 + sub`) and colour, and per skirt quad drawn along its edges its segment
/// (`side n + e`, sides as `terrain_mesh_on` numbers them) and depth. `draw` makes the
/// triangles the terrain mesh makes, the same bits.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct GridPiece {
    pub ax: f64,
    pub az: f64,
    pub res: f64,
    pub n: usize,
    pub hs: Vec<f32>,
    pub tris: Vec<(u32, [f32; 4])>,
    pub skirts: Vec<(u32, f32)>,
}

impl GridPiece {
    /// Triangle `idx`'s corners (world, f32) as the terrain mesh makes them.
    pub(crate) fn corners(&self, idx: u32) -> [Vec3; 3] {
        let (n, idx) = (self.n, idx as usize);
        let (cell, sub) = (idx / 2, idx % 2);
        let (i, k) = (cell % n, cell / n);
        let p = |i: usize, k: usize| v3(self.ax + i as f64 * self.res, self.hs[k * (n + 1) + i] as f64, self.az + k as f64 * self.res);
        let (a, bb, cc, d) = (p(i, k), p(i + 1, k), p(i + 1, k + 1), p(i, k + 1));
        if sub == 0 {
            [a, bb, cc]
        } else {
            [a, cc, d]
        }
    }

    /// One triangle, as `terrain_mesh_on` draws it.
    pub(crate) fn draw_one(&self, b: &mut MeshBuilder, idx: u32, colour: [f32; 4]) {
        let tri = self.corners(idx);
        let centre = (tri[0] + tri[1] + tri[2]) / 3.0;
        b.colour = colour;
        b.tri(tri[0], tri[1], tri[2], Some(centre - Vec3::Y));
    }

    /// The piece's skirts, as `terrain_mesh_on` draws them.
    pub(crate) fn draw_skirts(&self, b: &mut MeshBuilder) {
        let n = self.n;
        let p = |i: usize, k: usize| v3(self.ax + i as f64 * self.res, self.hs[k * (n + 1) + i] as f64, self.az + k as f64 * self.res);
        let c = [self.ax + 0.5 * PIECE, self.az + 0.5 * PIECE];
        let inside = v3(c[0], self.hs[(n / 2) * (n + 1) + n / 2] as f64 + 50.0, c[1]);
        b.colour = SKIRT;
        for &(seg, depth) in &self.skirts {
            let (k, e) = (seg as usize / n, seg as usize % n);
            let (pa, pb) = [(p(e, 0), p(e + 1, 0)), (p(e, n), p(e + 1, n)), (p(0, e), p(0, e + 1)), (p(n, e), p(n, e + 1))][k];
            let down = Vec3::Y * depth;
            b.quad(pa, pb, pb - down, pa - down, Some(inside));
        }
    }

    #[cfg(test)]
    pub(crate) fn draw(&self, b: &mut MeshBuilder) {
        for &(idx, c) in &self.tris {
            self.draw_one(b, idx, c);
        }
        self.draw_skirts(b);
    }
}

impl Tiles {
    pub(crate) fn chunk(keep: [f64; 4]) -> Tiles {
        Tiles {
            keep: Some(keep),
            ..Default::default()
        }
    }

    /// A chunk's square [x0, x1, z0, z1] built for `world_bake` (see the type).
    pub(crate) fn split(keep: [f64; 4], split: Split) -> Tiles {
        Tiles {
            keep: Some(keep),
            split: Some(split),
            ..Default::default()
        }
    }

    /// With the borders of the frame's cells of `level` and of the square chunks beside its
    /// own, for `apart`: two builds cut in different ways draw the same pieces.
    #[cfg(test)]
    pub(crate) fn with_borders(mut self, f: &m7_scene::s2frame::S2Frame, level: u8) -> Tiles {
        self.borders = Some((*f, level));
        self
    }

    /// The brick the point (x, z) lies in: the square chunk, in split mode the S2 cell.
    fn brick(&self, x: f64, z: f64) -> (i32, i32) {
        match &self.split {
            Some(sp) => {
                let c = sp.frame.cell(x, z, sp.level);
                (c.i as i32, c.j as i32)
            }
            None => ((x / CHUNK).floor() as i32, (z / CHUNK).floor() as i32),
        }
    }

    /// Whether the points lie in more bricks than one: what is filed at any of them is then
    /// drawn in its finest pieces, so that two bricks in different details leave no gap.
    pub(crate) fn apart(&self, p: &[[f64; 2]]) -> bool {
        #[cfg(test)]
        if let Some((f, level)) = &self.borders {
            let at = |q: &[f64; 2]| (f.cell(q[0], q[1], *level), (q[0] / CHUNK).floor() as i32, (q[1] / CHUNK).floor() as i32);
            if p[1..].iter().any(|q| at(q) != at(&p[0])) {
                return true;
            }
        }
        let first = self.brick(p[0][0], p[0][1]);
        p[1..].iter().any(|q| self.brick(q[0], q[1]) != first)
    }

    /// Where a part at `p` of a thing filed at `from` goes: to `p` in a cut chunk, as long as
    /// that is in the chunk; with the thing elsewhere.
    fn beside(&self, from: [f64; 2], p: [f64; 2]) -> [f64; 2] {
        let cut = match &self.split {
            Some(sp) => {
                let up = sp.level.saturating_sub(crate::world_bricks::CHUNK_LEVEL);
                let chunk = |q: [f64; 2]| {
                    let b = self.brick(q[0], q[1]);
                    (b.0 >> up, b.1 >> up)
                };
                up > 0 && chunk(from) == chunk(p)
            }
            None => false,
        };
        if cut && self.near(p[0], p[1], 0.0) {
            p
        } else {
            from
        }
    }

    /// The builder for the ground's own triangles (the terrain mesh, the shallow-water
    /// band) anchored at (x, z): `at` but in the split mode, where they are kept apart.
    pub(crate) fn ground(&mut self, x: f64, z: f64, layer: u8) -> &mut MeshBuilder {
        if self.split.is_none() {
            return self.at(x, z, layer);
        }
        let r = self.keep.expect("split mode has a square");
        if x < r[0] || x >= r[1] || z < r[2] || z >= r[3] {
            if self.sink.pos.len() > 30_000 || self.sink.setts.is_some() {
                self.sink = MeshBuilder::new();
            }
            return &mut self.sink;
        }
        self.ground.entry(layer).or_insert_with(MeshBuilder::new)
    }

    /// The split mode's ground builders, by layer.
    pub(crate) fn take_ground(&mut self) -> BTreeMap<u8, MeshBuilder> {
        std::mem::take(&mut self.ground)
    }

    /// Whether steep rock is drawn in beds (`rock_faces`): in the full geometry's chunks, not in the bricks that `low` cuts
    /// them in round a car (docs/superpowers/specs/2026-12-31-rock-faces-design.md, "Where rows are not pushed, or not drawn").
    fn rows(&self) -> bool {
        !low_geometry() && self.split.as_ref().is_none_or(|s| s.level <= crate::world_bricks::CHUNK_LEVEL)
    }

    /// Whether (x, z) is kept in split mode (else: not in split mode, or outside).
    pub(crate) fn split_keeps(&self, x: f64, z: f64) -> bool {
        self.split.is_some() && self.keep.is_some_and(|r| x >= r[0] && x < r[1] && z >= r[2] && z < r[3])
    }

    /// A terrain piece's grid triangles kept as a record (split mode).
    pub(crate) fn push_grid(&mut self, g: GridPiece) {
        self.grids.push(g);
    }

    pub(crate) fn take_grids(&mut self) -> Vec<GridPiece> {
        std::mem::take(&mut self.grids)
    }

    /// The split mode's drawing calls, by (S2 cell i, j, layer).
    pub(crate) fn take_calls(&mut self) -> BTreeMap<(i32, i32, u8), Vec<Call>> {
        std::mem::take(&mut self.calls)
    }

    /// A drawing call anchored at (x, z) in `layer`: drawn now (`at`), or in split mode kept
    /// as a record in the cell of its anchor.
    pub(crate) fn call(&mut self, x: f64, z: f64, layer: u8, c: Call) {
        if self.split.is_none() {
            c.draw(self.at(x, z, layer));
            return;
        }
        if !self.split_keeps(x, z) {
            return;
        }
        let sp = self.split.as_ref().unwrap();
        let cell = sp.frame.cell(x, z, sp.level);
        assert_eq!(cell.face, sp.face, "a brick's pictures lie on one cube face");
        self.calls.entry((cell.i as i32, cell.j as i32, layer)).or_default().push(c);
    }

    pub(crate) fn at(&mut self, x: f64, z: f64, layer: u8) -> &mut MeshBuilder {
        // (debug: `M7_HIDE_LAYERS=1,13` draws nothing of those layers)
        static HIDDEN: std::sync::OnceLock<Vec<u8>> = std::sync::OnceLock::new();
        if HIDDEN
            .get_or_init(|| {
                std::env::var("M7_HIDE_LAYERS")
                    .map(|s| s.split(',').filter_map(|v| v.trim().parse().ok()).collect())
                    .unwrap_or_default()
            })
            .contains(&layer)
        {
            if self.sink.pos.len() > 30_000 || self.sink.setts.is_some() {
                self.sink = MeshBuilder::new();
            }
            return &mut self.sink;
        }
        let k = match self.keep {
            Some(r) => {
                if x < r[0] || x >= r[1] || z < r[2] || z >= r[3] {
                    if self.sink.pos.len() > 30_000 || self.sink.setts.is_some() {
                        self.sink = MeshBuilder::new();
                    }
                    return &mut self.sink;
                }
                match &self.split {
                    None => (0, 0, layer),
                    Some(sp) => {
                        let c = sp.frame.cell(x, z, sp.level);
                        assert_eq!(c.face, sp.face, "a brick's pictures lie on one cube face");
                        (c.i as i32, c.j as i32, layer)
                    }
                }
            }
            None => ((x / TILE).floor() as i32, (z / TILE).floor() as i32, layer),
        };
        self.map.entry(k).or_insert_with(MeshBuilder::new)
    }

    /// Whether (x, z) is within `m` of the kept region (always without one).
    #[inline]
    pub(crate) fn near(&self, x: f64, z: f64, m: f64) -> bool {
        self.keep
            .is_none_or(|r| x >= r[0] - m && x < r[1] + m && z >= r[2] - m && z < r[3] + m)
    }

    /// Whether the box [x0, x1, z0, z1] comes within `m` of the kept region.
    #[inline]
    pub(crate) fn overlaps(&self, bb: [f64; 4], m: f64) -> bool {
        self.keep.is_none_or(|r| {
            bb[0] < r[1] + m && bb[1] >= r[0] - m && bb[2] < r[3] + m && bb[3] >= r[2] - m
        })
    }

    /// Places the triangles laid in setts on their paving (`setts_view::place`): once the
    /// chunk's meshes are built, before they are taken (`into_layers`).
    pub(crate) fn lay_setts(&mut self, t: &SceneTerrain) {
        for b in self.map.values_mut() {
            if let Some(s) = &mut b.setts {
                crate::setts_view::place(Some(t), s);
            }
        }
    }

    /// The layers' meshes by cell. The triangles laid in setts, met in whichever layer
    /// (`MeshBuilder::tri`), are one layer of their cell, `LAYER_SETTS`; any not placed
    /// yet (`lay_setts`) are placed by the scene's metres. So are the vines' leaves, `leaves_view::LAYER_LEAVES`.
    pub(crate) fn into_layers(mut self) -> impl Iterator<Item = ((i32, i32, u8), MeshBuilder)> {
        let setts: Vec<((i32, i32, u8), Box<MeshBuilder>)> = self.map.iter_mut().filter_map(|(k, b)| b.setts.take().map(|s| ((k.0, k.1, LAYER_SETTS), s))).collect();
        for (k, mut s) in setts {
            crate::setts_view::place(None, &mut s);
            let b = self.map.entry(k).or_insert_with(MeshBuilder::new);
            b.append(*s);
        }
        let leaves: Vec<_> = self.map.iter_mut().filter_map(|(k, b)| b.leaves.take().map(|l| ((k.0, k.1, crate::leaves_view::LAYER_LEAVES), l))).collect();
        for (k, l) in leaves {
            self.map.entry(k).or_insert_with(MeshBuilder::new).append(*l);
        }
        self.map.into_iter()
    }
}

/// A world point as a mesh's vertex, measured from the thread's origin
/// (`meshes::origin`: the world's, except for a scene brick's pictures).
pub(crate) fn v3(x: f64, y: f64, z: f64) -> Vec3 {
    let o = crate::meshes::origin();
    Vec3::new((x - o[0]) as f32, y as f32, (z - o[1]) as f32)
}

/// A world half-plane `a x + b z + c <= 0` as one over a mesh's vertices, measured from
/// the thread's origin as `v3` measures them (the same numbers at the world's origin).
pub(crate) fn model_plane(g: [f64; 3]) -> [f32; 3] {
    let o = crate::meshes::origin();
    let c = if o == [0.0, 0.0] { g[2] } else { g[2] + g[0] * o[0] + g[1] * o[1] };
    [g[0] as f32, g[1] as f32, c as f32]
}

pub(crate) fn shade(c: [f32; 4], k: f32) -> [f32; 4] {
    [c[0] * k, c[1] * k, c[2] * k, 1.0]
}

/// The grass of a gore island between two diverging ribbons (their verges facing each
/// other, and a junction patch's verge there): the flat-ground grass of the terrain, so
/// the island's visible edge is the asphalt's edge, not the stepped verge contour. `tint`: the
/// areas at its place, as the ground's beside it.
pub(crate) fn gore_grass(jit: f32, tint: &Tint) -> [f32; 4] {
    ground_colour(cover_rgb(Cover::Grass), shown(tint, Cover::Grass), tint, 0.0, 0.0, jit)
}

/// A hole or narrow seam in the paving (`SceneTerrain::paving_hole`), drawn paved: the
/// asphalt around it.
pub(crate) fn hole_paving(jit: f32) -> [f32; 4] {
    shade(ASPHALT, 0.97 + 0.06 * jit)
}

/// Colour of a terrain face (or of the ground strip beside a formation) with centre `c`:
/// the cover's ground colour and hillside detail; on a gore island enclosed by paving the
/// island's grass (like the verges and patch cells around it); in a hole or narrow seam
/// of the paving the paving.
pub(crate) fn terrain_colour(
    t: &SceneTerrain,
    scene: &m7_scene::Scene,
    c: Vec3,
    slope: f32,
    jit: f32,
    ylo: f32,
    yhi: f32,
) -> [f32; 4] {
    let (x, z) = (crate::meshes::wx(c.x), crate::meshes::wz(c.z));
    if t.enclosed_by_paving(x, z) {
        return gore_grass(jit, &tint_at([x, z]));
    }
    if t.paving_hole(x, z) {
        return hole_paving(jit);
    }
    let tint = tint_at([x, z]);
    let (base, shown) = blends(&scene.cover, x, z, &tint);
    let c0 = hillside_detail(
        ground_colour(base, shown, &tint, slope, c.y, jit),
        base,
        slope,
        x,
        z,
        ylo,
        yhi,
    );
    // A darker wet band on the beaches at the waterline (up to about 0.6 m over the sea).
    let beach = 1.0 - (dist3(base, cover_rgb(Cover::Sand)).min(dist3(base, cover_rgb(Cover::Ballast))) / 0.12).min(1.0);
    let above = c.y - water_level(t, x, z) as f32;
    let wet = beach * (1.0 - smooth01((above - 0.25) / 0.45)) * smooth01((above + 0.5) / 0.4);
    if wet > 0.0 {
        return mix(c0, [0.46, 0.43, 0.38, 1.0], 0.75 * wet);
    }
    c0
}

fn dist3(a: [f32; 4], b: [f32; 4]) -> f32 {
    ((a[0] - b[0]).powi(2) + (a[1] - b[1]).powi(2) + (a[2] - b[2]).powi(2)).sqrt()
}

/// Base colour of a ground cover, the code's own: what a colour decides goes by it. (What is seen is `shown`.)
pub(crate) fn cover_rgb(cover: Cover) -> [f32; 4] {
    match cover {
        Cover::Sea => [0.72, 0.66, 0.50, 1.0],
        // (The pebble beaches: very pale, nearly white, a little warm, as the owner's photos
        // of the beach west of Castel di Tusa's headland show.)
        Cover::Sand => [0.80, 0.77, 0.70, 1.0],
        // (Greens: darker and less yellow, towards the olive and forest greens of the
        // Sentinel-2 view of this coast - hillsides there about (37-47, 59-68, 33-34) of 255.)
        Cover::Grass => [0.52, 0.48, 0.33, 1.0],
        Cover::Scrub => [0.38, 0.40, 0.25, 1.0],
        Cover::Trees => [0.26, 0.39, 0.19, 1.0],
        // (Grey limestone and the dark rocks at the points.)
        Cover::Rock => [0.50, 0.49, 0.46, 1.0],
        // (Pale concrete and stone: yards, the seafront, car parks.)
        Cover::Paved => [0.62, 0.61, 0.58, 1.0],
        // (Also the coarse grey-brown sand low on the fishing beach below the castle.)
        Cover::Ballast => [0.52, 0.47, 0.42, 1.0],
        Cover::Orchard => [0.42, 0.48, 0.28, 1.0],
        // (Earth between an orchard's green and a field's brown: by eye. Under vines it is worked, with grass between the rows.)
        Cover::Vineyard => [0.47, 0.455, 0.30, 1.0],
        Cover::Wetland => [0.38, 0.46, 0.30, 1.0],
        Cover::Gravel => [0.76, 0.73, 0.66, 1.0],
    }
}

/// The colour a ground cover is shown in where `tint`'s areas lie (`area_look`), else the code's own.
pub(crate) fn shown(tint: &Tint, cover: Cover) -> [f32; 4] {
    let code = cover_rgb(cover);
    Tone::of_cover(cover).map_or(code, |t| tint.colour(t, code))
}

/// Cover colour blended bilinearly between the 4 m cover cells (no blocky patches).
pub(crate) fn cover_blend(cg: &m7_scene::format::CoverGrid, x: f64, z: f64) -> [f32; 4] {
    blend(cg, x, z, cover_rgb)
}

/// The same of the colours shown.
pub(crate) fn shown_blend(cg: &m7_scene::format::CoverGrid, x: f64, z: f64, tint: &Tint) -> [f32; 4] {
    blend(cg, x, z, |c| shown(tint, c))
}

/// Both: the code's, which decides, and the one shown.
pub(crate) fn blends(cg: &m7_scene::format::CoverGrid, x: f64, z: f64, tint: &Tint) -> ([f32; 4], [f32; 4]) {
    let base = cover_blend(cg, x, z);
    (base, if tint.is_none() { base } else { shown_blend(cg, x, z, tint) })
}

fn blend(cg: &m7_scene::format::CoverGrid, x: f64, z: f64, of: impl Fn(Cover) -> [f32; 4]) -> [f32; 4] {
    let fx = (x - cg.x0) / cg.cell - 0.5;
    let fz = (z - cg.z0) / cg.cell - 0.5;
    let (i, k) = (fx.floor(), fz.floor());
    let (u, v) = ((fx - i) as f32, (fz - k) as f32);
    let at = |di: f64, dk: f64| {
        let (ii, kk) = (i + di, k + dk);
        let c = if ii < 0.0 || kk < 0.0 || ii >= cg.nx as f64 || kk >= cg.nz as f64 {
            Cover::Scrub
        } else {
            cg.class(ii as usize, kk as usize).unwrap_or_else(|| {
                cg.far_at(
                    cg.x0 + (ii as f64 + 0.5) * cg.cell,
                    cg.z0 + (kk as f64 + 0.5) * cg.cell,
                )
            })
        };
        of(c)
    };
    let top = mix(at(0.0, 0.0), at(1.0, 0.0), u);
    let bot = mix(at(0.0, 1.0), at(1.0, 1.0), u);
    mix(top, bot, v)
}

/// Darker olive-and-scrub green of the hillsides (see `ground_colour`).
const HILL_GREEN: [f32; 4] = [0.26, 0.31, 0.18, 1.0];
/// The bare rock and earth of steep ground (see `ground_colour`).
const STEEP_EARTH: [f32; 4] = [0.56, 0.52, 0.46, 1.0];

/// The colour of steep ground at (x, z) of the frame, an area's where one gives it.
pub(crate) fn steep_earth(p: [f64; 2]) -> [f32; 4] {
    tint_at(p).colour(Tone::Steep, STEEP_EARTH)
}

/// How green a cover colour is (grass, scrub, orchard, wood: 1; sand, rock, paving: 0).
fn greenness(base: [f32; 4]) -> f32 {
    ((base[1] - base[2] - 0.10) / 0.12).clamp(0.0, 1.0)
}

/// How much of a hillside a face of a green cover is: 0 on flat ground (fields and the
/// coastal strip by the road keep their lighter colour) to 1 from about 30 % up.
fn hillness(base: [f32; 4], slope: f32) -> f32 {
    greenness(base) * smooth01((slope - 0.06) / 0.24)
}

/// Where the ground turns to bare rock, whatever grows below: from the first height to the
/// second [m]. ESTIMATE from the published belts of vegetation, by kind: the Alps' tree line
/// at about 1,900 to 2,200 m, Etna's last plants thinning out from about 2,000 to 2,500 m.
const BARE_FROM: [f32; 2] = [2000.0, 2500.0];

/// How much of the ground at height `y` is bare rock (`BARE_FROM`).
fn bareness(y: f32) -> f32 {
    smooth01((y - BARE_FROM[0]) / (BARE_FROM[1] - BARE_FROM[0]))
}

/// Ground colour from a base colour, steepness and height: `base`, the code's colour of what grows there, says how much of
/// a hillside it is, and `shown` is what is seen of it (the same where no area lies, `blends`). The areas of `tint` give the
/// green of the slopes, the steep earth and the rock over the tree line their colours too.
pub(crate) fn ground_colour(base: [f32; 4], shown: [f32; 4], tint: &Tint, slope: f32, y: f32, jitter: f32) -> [f32; 4] {
    // Green covers on slopes: the darker, denser Mediterranean green of the hills (olive
    // groves, scrub) instead of the pale yellow-green of the flat fields.
    let c = mix(shown, tint.colour(Tone::Hill, HILL_GREEN), 0.8 * hillness(base, slope));
    // Steep ground shows bare rock and earth; high ground gets a little drier.
    let rocky = ((slope - 0.7) / 0.8).clamp(0.0, 0.8);
    let c = mix(c, tint.colour(Tone::Steep, STEEP_EARTH), rocky);
    let c = mix(
        c,
        [0.58, 0.55, 0.40, 1.0],
        ((y - 150.0) / 500.0).clamp(0.0, 0.18),
    );
    let c = mix(c, self::shown(tint, Cover::Rock), bareness(y));
    shade(c, 0.93 + 0.14 * jitter)
}

/// Smooth value noise in [0, 1) on a `cell` m lattice (bilinear between hashed nodes).
pub(crate) fn value_noise(x: f64, z: f64, cell: f64, seed: i64) -> f32 {
    let (fx, fz) = (x / cell, z / cell);
    let (i, k) = (fx.floor(), fz.floor());
    let (u, v) = (smooth01((fx - i) as f32), smooth01((fz - k) as f32));
    let (i, k) = (i as i64, k as i64);
    let h = |a: i64, b: i64| hash(a * 7919 + seed, b * 104_729 - seed);
    let top = h(i, k) + (h(i + 1, k) - h(i, k)) * u;
    let bot = h(i, k + 1) + (h(i + 1, k + 1) - h(i, k + 1)) * u;
    top + (bot - top) * v
}

/// Terrace height step on the hillsides [m] and the share of it shown as a pale
/// dry-stone band.
const TERRACE_STEP: f32 = 3.6;
const TERRACE_BAND: f32 = 0.24;

/// Near-terrain detail on a hillside face (`ground_colour` already applied as `c`):
/// patches of dry ochre ground and darker scrub (40-60 m value noise), and on slopes of
/// about 15-45 % horizontal terracing, pale dry-stone bands every `TERRACE_STEP` of height
/// (the share of the face's height range inside a band, so faces of any size give the
/// same mean tint and no aliasing; with `y_hi` NaN, as the far field calls it, that mean
/// tint alone).
pub(crate) fn hillside_detail(
    c: [f32; 4],
    base: [f32; 4],
    slope: f32,
    x: f64,
    z: f64,
    y_lo: f32,
    y_hi: f32,
) -> [f32; 4] {
    let hill = hillness(base, slope) * (1.0 - bareness(y_lo));
    if hill <= 0.0 {
        return c;
    }
    let n = value_noise(x, z, 46.0, 11);
    let mut c = c;
    if n > 0.62 {
        c = mix(
            c,
            [0.55, 0.49, 0.31, 1.0],
            hill * 0.55 * smooth01((n - 0.62) / 0.14),
        );
    } else if n < 0.34 {
        c = shade(c, 1.0 - hill * 0.16 * smooth01((0.34 - n) / 0.12));
    }
    // Terraces where the slope suits them (and not everywhere: a 70 m noise picks them).
    let tw = smooth01((slope - 0.12) / 0.06) * (1.0 - smooth01((slope - 0.42) / 0.12));
    let pick = smooth01((value_noise(x, z, 70.0, 23) - 0.35) / 0.15);
    let w = hill * tw * pick;
    if w > 0.0 {
        // Coverage of the periodic band [0, band) in [y_lo, y_hi].
        if y_hi.is_nan() {
            // (far field: the mean tint of the bands, no stripes)
            return mix(c, [0.63, 0.59, 0.49, 1.0], w * 0.45 * TERRACE_BAND);
        }
        let (p, bw) = (TERRACE_STEP, TERRACE_STEP * TERRACE_BAND);
        let cum = |y: f32| (y / p).floor() * bw + ((y / p).fract() * p).min(bw);
        let cov = if y_hi - y_lo > 0.05 {
            (cum(y_hi) - cum(y_lo)) / (y_hi - y_lo)
        } else if ((y_lo / p).fract()) < TERRACE_BAND {
            1.0
        } else {
            0.0
        };
        c = mix(c, [0.63, 0.59, 0.49, 1.0], w * 0.45 * cov);
        // (the tread just above a band a little darker: the wall's shadow line)
        let cov2 = {
            let cum2 = |y: f32| cum(y - bw);
            if y_hi - y_lo > 0.05 {
                (cum2(y_hi) - cum2(y_lo)) / (y_hi - y_lo)
            } else {
                0.0
            }
        };
        c = shade(c, 1.0 - w * 0.10 * cov2);
    }
    c
}

/// Scene-wide data the chunk builders share (built once per scene).
pub(crate) struct Shared {
    rects: crate::junction_view::Rects,
    isl: crate::junction_view::Islands,
    portals: Portals,
    /// Road points every 4 m (terrain resolution by distance to the roads), by 256 m cell.
    road_pts: std::collections::HashMap<(i32, i32), Vec<[f64; 2]>>,
    /// Railway points every 8 m, by 256 m cell (the terrain under and beside the track bed
    /// at least 4 m fine, 8 m on `low`: coarser, its triangles stood over the ballast or
    /// left it floating).
    rail_pts: std::collections::HashMap<(i32, i32), Vec<[f64; 2]>>,
    /// Retaining walls, by 8 m cell (`WallSeg`).
    walls: std::collections::HashMap<(i32, i32), Vec<WallSeg>>,
    /// Memos of the terrain pieces' level of detail (`piece_lod`), by piece index and
    /// `low_geometry`: the chunks and their neighbours all ask.
    lod_memo: LodMemo,
    /// The arrows' stations on each road (`arrow_stations`), found for the first chunk that asks.
    arrows: Vec<std::sync::OnceLock<Vec<f64>>>,
}

/// Memos behind `piece_lod`, each bounded (`Memo`): what they hold is a function of the
/// terrain alone, worked out again when it has been let go.
#[derive(Default)]
struct LodMemo {
    /// (resolution by the roads, bound) of a piece (`piece_rule`).
    rule: std::sync::Mutex<Memo<(f64, f64)>>,
    /// What a piece's own lattice allows (`piece_own`).
    own: std::sync::Mutex<Memo<std::sync::Arc<Own>>>,
    /// The resolution and vertex drops a piece is drawn with (`piece_lod`).
    lod: std::sync::Mutex<Memo<std::sync::Arc<Lod>>>,
}

/// Pieces a memo keeps in each of its two generations: about 128 chunks' worth, more than
/// the near field holds while driving. A choice: the memo only saves work.
const MEMO_GEN: usize = 8192;

/// A memo by piece in two generations: when the newer one is full it becomes the older and
/// the older is let go; what is looked up in the older moves to the newer. At most
/// 2 x `MEMO_GEN` entries.
struct Memo<V> {
    new: std::collections::HashMap<PieceKey, V>,
    old: std::collections::HashMap<PieceKey, V>,
}

impl<V> Default for Memo<V> {
    fn default() -> Self {
        Memo {
            new: Default::default(),
            old: Default::default(),
        }
    }
}

impl<V: Clone> Memo<V> {
    fn get(&mut self, k: &PieceKey) -> Option<V> {
        if let Some(v) = self.new.get(k) {
            return Some(v.clone());
        }
        let v = self.old.remove(k)?;
        self.insert(*k, v.clone());
        Some(v)
    }
    fn insert(&mut self, k: PieceKey, v: V) {
        if self.new.len() >= MEMO_GEN {
            self.old = std::mem::take(&mut self.new);
        }
        self.new.insert(k, v);
    }
}

/// A terrain piece's index on the 32 m grid and `low_geometry`.
type PieceKey = (i64, i64, bool);

/// A retaining wall's segment as the terrain mesh sees it.
#[derive(Clone, Copy)]
pub(crate) struct WallSeg {
    a: [f64; 2],
    b: [f64; 2],
    /// The low side's level at a and b (the foot, 0.3 m up) and the top.
    low: [f64; 2],
    top: [f64; 2],
    /// The range of the projection onto a-b kept (not beyond the wall's ends).
    ends: [f64; 2],
    /// Beside a village street (`wall_pulls_terrain`).
    street: bool,
    /// The high side: +1 along the left normal [-(b-a).z, (b-a).x], -1 the other.
    high: f64,
    thick: f64,
    /// The scene's wall it belongs to.
    wall: usize,
}

impl WallSeg {
    fn normal(&self) -> [f64; 2] {
        let d = [self.b[0] - self.a[0], self.b[1] - self.a[1]];
        let l = d[0].hypot(d[1]).max(1e-12);
        [-d[1] / l, d[0] / l]
    }
    /// (projection onto a-b as a fraction, signed distance along the left normal)
    fn locate(&self, x: f64, z: f64) -> (f64, f64) {
        let d = [self.b[0] - self.a[0], self.b[1] - self.a[1]];
        let l2 = (d[0] * d[0] + d[1] * d[1]).max(1e-12);
        let u = ((x - self.a[0]) * d[0] + (z - self.a[1]) * d[1]) / l2;
        let n = self.normal();
        (u, (x - self.a[0]) * n[0] + (z - self.a[1]) * n[1])
    }
}

/// Whether the terrain behind retaining wall `w` is pulled down to its foot (see
/// `terrain_y`): beside village streets always, elsewhere (the road's own cuttings) only
/// with the full geometry (`low` keeps the terrain as baked there).
pub(crate) fn wall_pulls_terrain(street: bool) -> bool {
    street || !low_geometry()
}

/// How far from a retaining wall terrain vertices on its high side are lowered [m] (a
/// little over the finest terrain resolution).
pub(crate) const WALL_REACH: f64 = 2.1;
/// Beside a village street, how far past a retaining wall's lower face terrain vertices are
/// lowered to its foot [m] (`terrain_y`).
const WALL_FACE_REACH: f64 = 0.6;

pub(crate) fn shared(t: &SceneTerrain, scene: &m7_scene::Scene) -> Shared {
    let mut road_pts: std::collections::HashMap<(i32, i32), Vec<[f64; 2]>> = Default::default();
    for ri in 0..t.road_count() {
        for s in t.samples(ri).iter().step_by(4) {
            road_pts
                .entry((
                    (s.p[0] / 256.0).floor() as i32,
                    (s.p[1] / 256.0).floor() as i32,
                ))
                .or_default()
                .push(s.p);
        }
    }
    // (In the village, within a street's reach, walls stand on steps of up to 4 m between
    // roads a few metres apart; along the road they hold up its cuttings, where the 2 m
    // terrain would otherwise rise in front of the face in shards.)
    let mut walls: std::collections::HashMap<(i32, i32), Vec<WallSeg>> = Default::default();
    for (wi, w) in scene
        .walls
        .iter()
        .enumerate()
        .filter(|(_, w)| m7_scene::format::wall::holds_ground(w.kind) && w.pts.len() >= 2)
    {
        let street = w.pts.iter().any(|p| {
            t.hits(p[0], p[1])
                .into_iter()
                .flatten()
                .any(|h| t.is_street(h.road))
        });
        for i in 0..w.pts.len() - 1 {
            let (a, b) = (w.pts[i], w.pts[i + 1]);
            let ends = [
                if i == 0 { 0.0 } else { f64::NEG_INFINITY },
                if i + 2 == w.pts.len() {
                    1.0
                } else {
                    f64::INFINITY
                },
            ];
            // (the high side: where the ground 2.2 m off the line stands higher, summed
            // along the segment)
            let l = (b[0] - a[0]).hypot(b[1] - a[1]).max(1e-9);
            let nr = [-(b[1] - a[1]) / l, (b[0] - a[0]) / l];
            let m = l.ceil().max(1.0) as usize;
            // (where the terrain was cut down for the wall: the side its earth lies on)
            let earth = w.behind.as_ref().and_then(|_| t.backfill(wi)).map(|b| b.segs[i]).filter(|s| s.1);
            let vote: f64 = earth.map_or_else(|| (0..=m)
                .map(|j| {
                    let f = j as f64 / m as f64;
                    let p = [a[0] + f * (b[0] - a[0]), a[1] + f * (b[1] - a[1])];
                    t.ground_at(p[0] + 2.2 * nr[0], p[1] + 2.2 * nr[1]) - t.ground_at(p[0] - 2.2 * nr[0], p[1] - 2.2 * nr[1])
                })
                .sum(), |s| s.0);
            let seg = WallSeg {
                a,
                b,
                low: [w.foot[i] + 0.3, w.foot[i + 1] + 0.3],
                top: [w.top[i], w.top[i + 1]],
                ends,
                street,
                high: if vote >= 0.0 { 1.0 } else { -1.0 },
                thick: w.thick,
                wall: wi,
            };
            let (c0, c1) = (
                wall_cell(a[0].min(b[0]) - WALL_REACH, a[1].min(b[1]) - WALL_REACH),
                wall_cell(a[0].max(b[0]) + WALL_REACH, a[1].max(b[1]) + WALL_REACH),
            );
            for x in c0.0..=c1.0 {
                for z in c0.1..=c1.1 {
                    walls.entry((x, z)).or_default().push(seg);
                }
            }
        }
    }
    let mut rail_pts: std::collections::HashMap<(i32, i32), Vec<[f64; 2]>> = Default::default();
    for l in &scene.railway {
        for w in l.pts.windows(2) {
            let len = (w[1][0] - w[0][0]).hypot(w[1][2] - w[0][2]);
            let k = (len / 8.0).ceil().max(1.0) as usize;
            for j in 0..=k {
                let f = j as f64 / k as f64;
                let p = [
                    w[0][0] + f * (w[1][0] - w[0][0]),
                    w[0][2] + f * (w[1][2] - w[0][2]),
                ];
                rail_pts
                    .entry(((p[0] / 256.0).floor() as i32, (p[1] / 256.0).floor() as i32))
                    .or_default()
                    .push(p);
            }
        }
    }
    Shared {
        rects: crate::junction_view::Rects::new(crate::junction_view::patch_rects(t)),
        isl: crate::junction_view::Islands::new(scene),
        portals: Portals::new(t),
        road_pts,
        rail_pts,
        walls,
        lod_memo: Default::default(),
        arrows: vec![Default::default(); t.road_count()],
    }
}

/// Ground height as drawn at `p`, `d` from road `ri`'s centre line at station `s` (signed
/// by side; its edge, verge included, `edge` from it): the verge on the ribbon, the ground
/// strip beyond the edge (`STRIP`, at the ground's height), the terrain beyond
/// (`ChunkGround::surface`).
#[allow(clippy::too_many_arguments)]
pub(crate) fn verge_ground_y(
    t: &SceneTerrain,
    sh: &Shared,
    ground: &ChunkGround,
    ri: usize,
    s: f64,
    d: f64,
    edge: f64,
    p: [f64; 2],
) -> f64 {
    if d.abs() <= edge {
        road_y(t, ri, s, d, p[0], p[1])
    } else if d.abs() <= edge + STRIP && !low_geometry() {
        t.ground_at(p[0], p[1])
    } else {
        ground.surface(t, sh, p[0], p[1]).0
    }
}

/// Where a tree of the scene is drawn, if it is: never sunk below the ground (over a
/// tunnel the hill is raised above the bore, so a tree on the baked natural ground would
/// stand in the bore); none under a deck; moved down as far as the drawn terrain lies
/// under the lattice there (`ChunkGround::below`), so it stands on a coarse piece's
/// lowered triangles as on the lattice.
pub(crate) fn place_tree(
    t: &SceneTerrain,
    sh: &Shared,
    ground: &ChunkGround,
    tr: &m7_scene::format::Tree,
) -> Option<m7_scene::format::Tree> {
    let (x, z) = (tr.p[0] as f64, tr.p[2] as f64);
    let mut tr = *tr;
    let g = t.ground_at(x, z);
    if g > tr.p[1] as f64 + 0.3 {
        tr.p[1] = g as f32;
    }
    if let Some(l) = t.level_at(x, z) {
        if g < l && (tr.p[1] + tr.height) as f64 > l - 1.0 {
            return None;
        }
    }
    tr.p[1] -= ground.below(t, sh, x, z) as f32;
    Some(tr)
}

fn wall_cell(x: f64, z: f64) -> (i32, i32) {
    ((x / 8.0).floor() as i32, (z / 8.0).floor() as i32)
}

/// Whether a wall that cuts the ground's triangles (`wall_cut_tri`) may cut one whose middle is within `r` of (x, z), east
/// and west, north and south.
pub(crate) fn wall_by(sh: &Shared, x: f64, z: f64, r: f64) -> bool {
    let (a, b) = (wall_cell(x - r, z - r), wall_cell(x + r, z + r));
    (a.0..=b.0).flat_map(|i| (a.1..=b.1).map(move |k| (i, k))).any(|c| sh.walls.get(&c).is_some_and(|w| w.iter().any(|w| w.street)))
}

/// Size of a square chunk [m] (the ground set's chunk, `m7_scene::ground`).
pub const CHUNK: f64 = m7_scene::ground::CHUNK;

/// All meshes of chunk `key` (world [key.0 * CHUNK, +CHUNK) x [key.1 * CHUNK, +CHUNK)):
/// (layer, mesh with vertices relative to the chunk's corner, triangles).
///
/// Measured from the middle of the scene (`scene_origin`) while it is built.
#[cfg(test)]
pub(crate) fn build_chunk(
    road: &RoadScene,
    sh: &Shared,
    key: (i32, i32),
) -> Vec<(u8, Mesh, usize)> {
    crate::meshes::with_origin(scene_origin(road), || build_chunk_here(road, sh, key))
}

/// Where a scene's chunks and its far ground are built from (`meshes::with_origin`): the
/// middle of its fine ground, on a corner of the chunks' squares. A scene lies up to about
/// 200 km from the centre of its frame, a level-5 cell's, where an f32 number steps by
/// 16 mm; from here every one is within about 15 km (1 mm). One origin for the whole
/// scene, so a point two meshes share comes out the same in both.
#[cfg(test)]
pub(crate) fn scene_origin(road: &RoadScene) -> [f64; 2] {
    let g = road.terrain.grid();
    [(0.5 * (g.x0 + g.x_max()) / CHUNK).round() * CHUNK, (0.5 * (g.z0 + g.z_max()) / CHUNK).round() * CHUNK]
}

#[cfg(test)]
fn build_chunk_here(road: &RoadScene, sh: &Shared, key: (i32, i32)) -> Vec<(u8, Mesh, usize)> {
    let (x0, z0) = (key.0 as f64 * CHUNK, key.1 as f64 * CHUNK);
    let tiles = chunk_tiles(road, sh, key, Tiles::chunk([x0, x0 + CHUNK, z0, z0 + CHUNK]));
    // (the minor roads' layers last, indexed)
    let (minor, rest): (Vec<_>, Vec<_>) = tiles.into_layers().partition(|((_, _, layer), _)| is_minor_layer(*layer));
    rest.into_iter().chain(minor).filter_map(|((_, _, layer), b)| layer_mesh(key, layer, b, is_minor_layer(layer))).collect()
}

/// A layer of chunk `key` as its mesh, the vertices measured from the chunk's corner.
#[cfg(test)]
fn layer_mesh(key: (i32, i32), layer: u8, mut b: MeshBuilder, indexed: bool) -> Option<(u8, Mesh, usize)> {
    if b.pos.is_empty() {
        return None;
    }
    let off = crate::meshes::to_f32(key.0 as f64 * CHUNK, key.1 as f64 * CHUNK);
    for p in &mut b.pos {
        p[0] -= off[0];
        p[2] -= off[1];
    }
    let n = b.pos.len() / 3;
    Some((layer, if indexed { crate::meshes::indexed(&b, 0..n, None).0 } else { b.build() }, n))
}

/// Everything of chunk `key` drawn into `tiles` (world coordinates; `tiles` keeps what is
/// anchored in the chunk's square).
pub(crate) fn chunk_tiles(road: &RoadScene, sh: &Shared, key: (i32, i32), mut tiles: Tiles) -> Tiles {
    let t = road.terrain.as_ref();
    let scene = &road.scene;
    // (where the scene's metres lie on the earth: the seed of the trees', walls' and
    // earth's looks, `scenery_view::point_key`)
    let geo = m7_scene::world::georef(scene);
    let ground = ChunkGround::new(t, sh, key);
    terrain_mesh_on(&mut tiles, t, scene, sh, key, &ground);
    if !low_geometry() {
        hill_cover(&mut tiles, t, scene, sh, key, &ground);
    }
    // (a road's pieces and lines are cut at the junctions near them alone)
    let rects: Vec<[f64; 4]> = sh.rects.all().iter().copied().filter(|r| tiles.overlaps(*r, RECTS_NEAR)).collect();
    for ri in 0..t.road_count() {
        road_mesh(&mut tiles, t, scene, sh, ri, &rects);
        paint(&mut tiles, t, ri, &rects);
        if scene.roads.get(ri).is_some_and(|r| r.oneway && r.arrows) && t.is_street(ri) {
            oneway_arrows(&mut tiles, t, ri, sh);
        }
        repairs(&mut tiles, t, ri, &rects);
        if !low_geometry() {
            verge_detail(&mut tiles, t, scene, sh, &ground, ri);
        }
    }
    crate::junction_view::spawn_junctions(&mut tiles, scene, t, &sh.isl);
    crate::structures_view::spawn_structures(&mut tiles, scene, t);
    let line_box = |pts: &[[f64; 3]]| bbox2(pts.iter().map(|p| [p[0], p[2]]));
    for p in crate::rails_view::chunk_rails(&scene.rails, &tiles) {
        crate::rails_view::draw_straight(tiles.at(p.a[0], p.a[2], LAYER_RAILS), &p);
    }
    for l in &scene.barriers {
        if tiles.overlaps(line_box(&l.pts), 4.0) {
            barrier(&mut tiles, &l.pts);
        }
    }
    let stations: Vec<[f64; 2]> = scene
        .buildings
        .iter()
        .filter(|b| crate::structures_view::is_station(b))
        .map(|b| crate::structures_view::centre(&b.pts))
        .collect();
    let decks = rail_decks(scene);
    for l in &scene.railway {
        if tiles.overlaps(line_box(&l.pts), 4.0) {
            railway(&mut tiles, t, &l.pts, &stations, &decks);
        }
    }
    ground_set(&mut tiles, t, &geo, key);
    for c in t.crossings() {
        if tiles.overlaps(line_box(&c.pts), 12.0) {
            level_crossing(&mut tiles, scene, t, c);
        }
    }
    // (the minor roads' strips, in layers of their own: `build_chunk` makes each a mesh of
    // its own, indexed, the pieces on one terrain triangle sharing their corners)
    // (the earth behind walls the strips may lie on, gathered once: within reach of the
    // segments that start in the chunk, the ones it draws)
    let mut reach = [
        f64::INFINITY,
        f64::NEG_INFINITY,
        f64::INFINITY,
        f64::NEG_INFINITY,
    ];
    for l in &scene.minor {
        for w in l.pts.windows(2) {
            if tiles.near(w[0][0], w[0][2], 0.0) {
                for p in w {
                    reach[0] = reach[0].min(p[0] - MINOR_REACH);
                    reach[1] = reach[1].max(p[0] + MINOR_REACH);
                    reach[2] = reach[2].min(p[2] - MINOR_REACH);
                    reach[3] = reach[3].max(p[2] + MINOR_REACH);
                }
            }
        }
    }
    let earth = if reach[0] <= reach[1] {
        MinorEarth::over(t, reach)
    } else {
        MinorEarth::default()
    };
    for l in &scene.minor {
        if tiles.overlaps(line_box(&l.pts), 4.0) {
            minor_road(&mut tiles, t, sh, &ground, &earth, &l.pts);
        }
    }
    let trees = tree_calls(&scene.trees, &geo, |tr| {
        if !tiles.near(tr.p[0] as f64, tr.p[2] as f64, 0.0) {
            return None;
        }
        place_tree(t, sh, &ground, tr)
    });
    for (p, c) in trees {
        tiles.call(p[0], p[1], 3, c);
    }
    crate::scenery_view::spawn_scenery(&mut tiles, scene, t, &|x, z| ground.below(t, sh, x, z));
    crate::parking_view::draw(&mut tiles, road);
    // (No chunk carries a start box: every challenge's start is drawn by one path on every
    // ground, `world::spawn_start`, so a box moved in its file needs no new chunks or
    // bricks.)
    tiles.lay_setts(t);
    tiles
}

/// The drawing calls of `trees` (a scene's, in its list's order) that `place` places (the
/// tree as placed, or None: not drawn), each with its anchor (its foot in the scene's
/// metres) and the seed of its look (`tree`): the foot's place on the earth
/// (`scenery_view::point_key`, `geo`: the scene's georeference), never its place in the
/// list. `chunk_tiles` draws the scene's trees through it.
pub(crate) fn tree_calls(
    trees: &[m7_scene::format::Tree],
    geo: &m7_scene::geo::Georef,
    mut place: impl FnMut(&m7_scene::format::Tree) -> Option<m7_scene::format::Tree>,
) -> Vec<([f64; 2], Call)> {
    trees
        .iter()
        .filter_map(|tr| {
            let p = [tr.p[0] as f64, tr.p[2] as f64];
            let tr = place(tr)?;
            Some((p, Call::Tree { tr, k: crate::scenery_view::point_key(p, geo) as u32 }))
        })
        .collect()
}

/// Whether all of these points' box lies in a lake with its surface at the lake's own level. By the terrain's water
/// cells, of one making with the far view's water the surfaces are drawn over (`lake_quads`): ground beside a lake
/// may lie under its level and be dry, or be a small pond the cells do not have, or another, lower lake's, over
/// which the higher one's surface hangs.
fn in_lake(t: &SceneTerrain, pts: &[Vec3]) -> bool {
    let step = t.water_cells().cell;
    let span = |v: fn(&Vec3) -> f64| {
        let (a, b) = pts.iter().map(v).fold((f64::INFINITY, f64::NEG_INFINITY), |(a, b), x| (a.min(x), b.max(x)));
        let n = ((b - a) / step).ceil().max(1.0) as usize;
        (0..=n).map(move |i| a + (b - a) * i as f64 / n as f64)
    };
    let own = |x: f64, z: f64| t.lake_at(x, z).is_some_and(|l| t.water_near(x, z) == Some(l as f32 as f64));
    span(|p| crate::meshes::wx(p.x)).all(|x| span(|p| crate::meshes::wz(p.z)).all(|z| own(x, z)))
}

/// Whether ground through these points, `y` at its highest or middle, is bed too deep to see: more than `DEEP`
/// under the surface over it. `water` is the level there (`water_level`), a lake's or the sea's, whose surface runs
/// on under the land.
fn deep_bed(t: &SceneTerrain, water: f64, lake: bool, pts: &[Vec3], y: f32) -> bool {
    y < water as f32 - DEEP && (!lake || in_lake(t, pts))
}

/// The longest side of a piece of a lake's surface [m]. The game lowers what is far off for the earth's curvature, a
/// corner at a time, and a flat piece of this length sags 2 cm under the curve; one of 7 km sags by the metre that a
/// lake's bed lies under it from far (`join::coarse`), which then stood out of the water as an island.
pub(crate) const LAKE_PIECE: f64 = 1024.0;

/// The surfaces of the scene's lakes and reservoirs, each flat at its own level, as
/// quads of `LAKE_PIECE` at most: inside the scene's grid over the land cover's water cells (4 m squares; the game
/// builds them from a far view's scene, whose cover and water have 16 m nodes) and the cells
/// round them, at the level of the highest lake near (`SceneTerrain::water_near`), outside it
/// over the coarse water cells (`Scene::water`). The quads
/// reach a cell past the water: the shore is where the ground rises through them. Inside
/// the grid's box, where the ground has no data (between two areas of scene bricks: the
/// grid of their joined header spans both) the coarse cells draw them, as outside it.
pub(crate) fn lake_quads(road: &RoadScene, sea: &mut MeshBuilder) -> usize {
    let t = road.terrain.as_ref();
    if t.waters().is_empty() {
        return 0;
    }
    let before = sea.pos.len();
    let mut run = |x0: f64, x1: f64, z0: f64, z1: f64, y: f64| {
        sea.quad(v3(x0, y, z0), v3(x1, y, z0), v3(x1, y, z1), v3(x0, y, z1), Some(v3(0.5 * (x0 + x1), y - 1.0, 0.5 * (z0 + z1))));
    };
    // Rows of cells: a run is the cells in a row with the same level, one after another, and rows with the same run are
    // one quad. They are cut on whole multiples of `LAKE_PIECE`.
    let mut rows = |x0: f64, z0: f64, cell: f64, nx: usize, nz: usize, level: &dyn Fn(usize, usize) -> f32| {
        let piece = (LAKE_PIECE / cell) as i64;
        let cut = |from: f64, n: usize| ((from / cell).floor() as i64 + n as i64).rem_euclid(piece) == 0;
        // (the runs not drawn yet: their first and last + 1 cell, their level and the row they began in)
        let mut open: Vec<(usize, usize, f32, usize)> = Vec::new();
        for k in 0..=nz {
            let mut now = Vec::new();
            let mut i = 0;
            while k < nz && i < nx {
                let (a, l) = (i, level(i, k));
                i += 1;
                if l.is_nan() {
                    continue;
                }
                while i < nx && !cut(x0, i) && level(i, k) == l {
                    i += 1;
                }
                let above = open.iter().position(|o| (o.0, o.1, o.2) == (a, i, l)).filter(|_| !cut(z0, k));
                now.push((a, i, l, above.map_or(k, |o| open.swap_remove(o).3)));
            }
            for (a, b, l, from) in std::mem::replace(&mut open, now) {
                run(x0 + a as f64 * cell, x0 + b as f64 * cell, z0 + from as f64 * cell, z0 + k as f64 * cell, l as f64);
            }
        }
    };
    // Inside the grid: the cover's water cells by a lake, and the cells touching them.
    let cg = &road.scene.cover;
    let g = t.grid();
    let (cell, nx, nz) = (cg.cells.cell, cg.cells.nx, cg.cells.nz);
    let (cx0, cz0) = (cg.cells.x0, cg.cells.z0);
    let mut lv = vec![f32::NAN; nx * nz];
    for k in 0..nz {
        for i in 0..nx {
            let (x, z) = (cx0 + (i as f64 + 0.5) * cell, cz0 + (k as f64 + 0.5) * cell);
            if let Some(l) = t.water_near(x, z) {
                if cg.at(x, z) == Cover::Sea && !g.sample(x, z).is_nan() {
                    lv[k * nx + i] = l as f32;
                }
            }
        }
    }
    // (the highest of the three by three cells: of three in a row, then of three such rows)
    let wide: Vec<f32> = lv.chunks(nx.max(1)).flat_map(|r| (0..nx).map(|i| r[i].max(r[i.saturating_sub(1)]).max(r[(i + 1).min(nx - 1)]))).collect();
    let grown: Vec<f32> = (0..nx * nz).map(|j| wide[j].max(wide[if j < nx { j } else { j - nx }]).max(wide[if j + nx < nx * nz { j + nx } else { j }])).collect();
    rows(cx0, cz0, cell, nx, nz, &|i, k| grown[k * nx + i]);
    // Outside it: the coarse cells, each a square round its node.
    let w = t.water_cells();
    let inside = |x: f64, z: f64| x >= g.x0 && x <= g.x_max() && z >= g.z0 && z <= g.z_max() && !g.sample(x, z).is_nan();
    rows(w.x0 - 0.5 * w.cell, w.z0 - 0.5 * w.cell, w.cell, w.nx, w.nz, &|i, k| {
        let id = w.h[k * w.nx + i] as usize;
        if id == 0 || inside(w.x0 + i as f64 * w.cell, w.z0 + k as f64 * w.cell) {
            f32::NAN
        } else {
            t.waters()[id - 1].level as f32
        }
    });
    (sea.pos.len() - before) / 6
}

/// Tunnel portals as the terrain mesh sees them: per tunnel (road, station range, half
/// widths, bounding box of the portal zones).
struct Portals {
    v: Vec<(usize, [f64; 2], [f64; 2], [f64; 4])>,
    /// Per tunnel: (road, station range, half widths, bore height, bounding box of the
    /// band `BORE_BAND` beside the bore).
    bores: Vec<(usize, [f64; 2], [f64; 2], f64, [f64; 4])>,
}

/// Terrain vertices within this far beyond a road tunnel's bore walls are kept 0.5 m over
/// its crown (`terrain_y`): a triangle reaching over the bore has all its corners in the
/// band [m] (at the finest terrain resolution, 2 m, a cell's diagonal is 2.8 m).
const BORE_BAND: f64 = 3.5;
/// The terrain stands at least this far over a bore's crown [m] (as `SceneTerrain::clear`
/// keeps it).
const OVER_CROWN: f64 = 0.5;

/// The terrain mesh is cut away this far either side of a bore along a portal face [m]
/// (the headwall and its wings cover it, see `structures_view::portal`).
const PORTAL_CUT: f64 = 4.5;

/// Whether a place lies past the end of its road (true) or before its start (false), where the road
/// goes on as another: it is located at that end's own station, so in a tunnel that starts or ends
/// with its road it would count as inside.
fn past_end(t: &SceneTerrain, h: &m7_scene::terrain::Hit) -> Option<bool> {
    let q = t.samples(h.road);
    let at = |q: &m7_scene::RoadSample| (h.raw.2 - q.s).abs() < 1e-6 && q.flags & m7_scene::format::flags::ATTACHED != 0;
    if h.beyond == 0.0 {
        None
    } else if at(&q[0]) {
        Some(false)
    } else {
        q.last().is_some_and(at).then_some(true)
    }
}

impl Portals {
    fn new(t: &SceneTerrain) -> Portals {
        let (mut v, mut bores) = (Vec::new(), Vec::new());
        for ri in 0..t.road_count() {
            for g in t
                .gaps(ri)
                .iter()
                .filter(|g| g.kind == m7_scene::format::StructKind::Tunnel)
            {
                let mut bb = [
                    f64::INFINITY,
                    f64::NEG_INFINITY,
                    f64::INFINITY,
                    f64::NEG_INFINITY,
                ];
                for s in [g.s[0], g.s[1], 0.5 * (g.s[0] + g.s[1])] {
                    for a in [-12.0, 12.0] {
                        for d in [-g.half[0] - PORTAL_CUT - 4.0, g.half[1] + PORTAL_CUT + 4.0] {
                            let (p, _, _) = t.road_point(ri, s + a, d);
                            bb = [
                                bb[0].min(p[0]),
                                bb[1].max(p[0]),
                                bb[2].min(p[1]),
                                bb[3].max(p[1]),
                            ];
                        }
                    }
                }
                // (a road that starts or ends in its tunnel has no point of its own past the portal)
                let ends = t.samples(ri);
                if g.s[0] <= ends[0].s || ends.last().is_some_and(|q| g.s[1] >= q.s) {
                    bb = [bb[0] - 12.0, bb[1] + 12.0, bb[2] - 12.0, bb[3] + 12.0];
                }
                v.push((ri, g.s, g.half, bb));
                let mut bb = [
                    f64::INFINITY,
                    f64::NEG_INFINITY,
                    f64::INFINITY,
                    f64::NEG_INFINITY,
                ];
                let m = ((g.s[1] - g.s[0]) / 4.0).ceil().max(1.0) as usize;
                for j in 0..=m {
                    let s = g.s[0] + (g.s[1] - g.s[0]) * j as f64 / m as f64;
                    for d in [-g.half[0] - BORE_BAND - 1.0, g.half[1] + BORE_BAND + 1.0] {
                        let (p, _, _) = t.road_point(ri, s, d);
                        bb = [
                            bb[0].min(p[0] - 3.0),
                            bb[1].max(p[0] + 3.0),
                            bb[2].min(p[1] - 3.0),
                            bb[3].max(p[1] + 3.0),
                        ];
                    }
                }
                bores.push((ri, g.s, g.half, g.height, bb));
            }
        }
        Portals { v, bores }
    }

    /// The least height of the terrain at (x, z) over a road tunnel: 0.5 m over the bore's
    /// crown within `BORE_BAND` beside its walls, between its portals (as the ground model
    /// keeps it over the bore itself, `SceneTerrain::clear`); None elsewhere.
    fn over_bore(&self, t: &SceneTerrain, x: f64, z: f64) -> Option<f64> {
        let mut best: Option<f64> = None;
        for (ri, s, half, h, bb) in &self.bores {
            if x < bb[0] || x > bb[1] || z < bb[2] || z > bb[3] {
                continue;
            }
            let Some(hit) = t.locate(*ri, x, z) else {
                continue;
            };
            let (sr, d) = (hit.raw.2, hit.d);
            if past_end(t, &hit).is_some() || sr < s[0] || sr > s[1] || d < -half[0] - BORE_BAND || d > half[1] + BORE_BAND {
                continue;
            }
            let y = t.design_y(*ri, sr, d.clamp(-half[0], half[1])) + h + OVER_CROWN;
            best = Some(best.map_or(y, |b: f64| b.max(y)));
        }
        best
    }

    /// The lowest the foot of a strip of earth under the ground's edge from `a` to `c` may
    /// reach: the shell of a road tunnel's vault (0.3 m over the crown,
    /// `structures_view::tunnel`) anywhere under the edge, so that no strip hangs into a
    /// bore and none leaves a crack over it; minus infinity elsewhere.
    fn strip_foot(&self, t: &SceneTerrain, a: Vec3, c: Vec3) -> f32 {
        let n = ((c.x - a.x).hypot(c.z - a.z) as f64 / (0.5 * BORE_BAND)).ceil().max(1.0) as usize;
        (0..=n)
            .filter_map(|k| {
                let p = a.lerp(c, k as f32 / n as f32);
                self.over_bore(t, crate::meshes::wx(p.x), crate::meshes::wz(p.z))
            })
            .fold(f64::NEG_INFINITY, |a, y| a.max(y - OVER_CROWN + 0.3)) as f32
    }

    /// Which side of a portal (x, z) is on near a bore: -1 before the tunnel, 0 inside,
    /// 1 after it; 2 elsewhere. Where the road itself starts or ends at the portal, joined
    /// to another road there, what is past its end is outside the tunnel too.
    fn tag(&self, t: &SceneTerrain, x: f64, z: f64) -> i8 {
        for (ri, s, half, bb) in &self.v {
            if x < bb[0] || x > bb[1] || z < bb[2] || z > bb[3] {
                continue;
            }
            let Some(h) = t.locate(*ri, x, z) else {
                continue;
            };
            let (sr, d) = (h.raw.2, h.d);
            let lim = if d < 0.0 { half[0] } else { half[1] } + PORTAL_CUT;
            if d.abs() > lim || sr < s[0] - 10.0 || sr > s[1] + 10.0 {
                continue;
            }
            let past = past_end(t, &h);
            return if sr < s[0] || past == Some(false) {
                -1
            } else if sr > s[1] || past == Some(true) {
                1
            } else {
                0
            };
        }
        2
    }
}

/// `Portals::strip_foot` for the builders of the strips under a cell's ground.
pub(crate) fn strip_foot(t: &SceneTerrain, sh: &Shared, a: Vec3, c: Vec3) -> f32 {
    sh.portals.strip_foot(t, a, c)
}

/// Edge of a terrain piece [m]. Pieces sit on the absolute 32 m grid (multiples of
/// `PIECE` in world x and z), so a chunk's terrain covers its square exactly.
pub(crate) const PIECE: f64 = 32.0;
/// The near terrain exists on `near_extent`, snapped inwards to this step (the far
/// field's fine cell, so a far cell is either wholly covered by a chunk's terrain or not
/// at all) [m].
pub(crate) const SEAM_STEP: f64 = 64.0;

/// Where chunk terrain meshes exist: the terrain grid snapped inwards to `SEAM_STEP`,
/// [x0, x1, z0, z1]. The far field cuts holes only inside it.
pub(crate) fn near_extent(g: &m7_scene::format::Grid) -> [f64; 4] {
    let (x1, z1) = (
        g.x0 + g.cell * (g.nx - 1) as f64,
        g.z0 + g.cell * (g.nz - 1) as f64,
    );
    [
        (g.x0 / SEAM_STEP).ceil() * SEAM_STEP,
        (x1 / SEAM_STEP).floor() * SEAM_STEP,
        (g.z0 / SEAM_STEP).ceil() * SEAM_STEP,
        (z1 / SEAM_STEP).floor() * SEAM_STEP,
    ]
}

/// How far the drawn terrain may run under the 2 m lattice the tyres feel off the road
/// (`SceneTerrain::natural`) on medium and high [m]; it never stands over it
/// (`piece_lod`). A choice, not a measurement: a few centimetres, what grass and a tyre's
/// sidewall hide at a wheel (the problem it solves: pieces drawn at 4-16 m by their
/// distance from the roads stood up to 0.9 m over the lattice on hillsides and metres on
/// rock, and the wheels sank into them). See docs/design.md, "Terrain resolution", for the
/// triangles it costs against other bounds.
pub(crate) const GROUND_BOUND: f64 = 0.05;
/// The bound on `low` in the pieces a road runs through, and on their borders [m]: where
/// the car mostly is, and the most a vertex there is lowered by a coarse neighbour (no
/// ledge deeper beside a road). The tighter bound asked for, 0.15 m within 64 m of a road,
/// cost far more triangles. With 1.5 m elsewhere it draws 345 k at worst on the route
/// (Castel di Tusa), counted as `--bench` counts; looser bounds (1.5 m and
/// 3 m: 325 k) let the car float over the drawn ground, and the owner chose to raise
/// `low`'s triangle limit to 360 k instead (450 k now), the target then 300 k (400 k now)
/// (`bench::BUDGET_TRIS_LIMIT`, `BUDGET_TRIS_TARGET`; docs/design.md, "Terrain
/// resolution").
pub(crate) const LOW_ROAD_BOUND: f64 = 0.5;
/// The bound on `low` elsewhere [m] (as `LOW_ROAD_BOUND`).
pub(crate) const LOW_BOUND: f64 = 1.5;

/// A terrain piece's mesh: its resolution [m] and how far each of its vertices is lowered
/// under the terrain height by its own triangles (row by row along x, (n + 1)^2 for n
/// cells a side; empty at 2 m, where its triangles are the lattice's own). A vertex on a
/// border between pieces is lowered by the largest drop of the pieces it is a vertex of
/// (`node_drop`).
#[derive(Debug)]
pub(crate) struct Lod {
    pub res: f64,
    drop: Vec<f64>,
}

impl Lod {
    /// The largest of its vertices' own drops.
    #[cfg(test)]
    pub(crate) fn max_drop(&self) -> f64 {
        self.drop.iter().copied().fold(0.0, f64::max)
    }
    /// The piece's own drop at world point (x, z) if that is one of its vertices (its
    /// corner at (ax, az)).
    fn drop_at_point(&self, ax: f64, az: f64, x: f64, z: f64) -> Option<f64> {
        drop_at_point(self.res, &self.drop, ax, az, x, z)
    }
}

/// The drop at world point (x, z) of a piece with corner (ax, az) drawn at `res` with
/// vertex drops `drop` (empty: none), if the point is one of its vertices.
fn drop_at_point(res: f64, drop: &[f64], ax: f64, az: f64, x: f64, z: f64) -> Option<f64> {
    let (fi, fk) = ((x - ax) / res, (z - az) / res);
    let n = PIECE / res;
    if fi != fi.round() || fk != fk.round() || fi < 0.0 || fk < 0.0 || fi > n || fk > n {
        return None;
    }
    Some(if drop.is_empty() {
        0.0
    } else {
        drop[fk as usize * (n as usize + 1) + fi as usize]
    })
}

/// What a piece's own lattice allows: each resolution it may be drawn at (coarsest first,
/// at most its roads' rule, 2 m not listed), with its vertices' drops (the largest height
/// its triangles touching the vertex stand over the lattice). A resolution is listed when
/// its triangles, so lowered, run nowhere more than the piece's bound (`piece_rule`) under
/// the lattice (`lowered_within`), no vertex on its border drops more than the smallest
/// bound of the pieces meeting there, and no vertex on dry land drops under the sea
/// (`vertex_cap`).
#[derive(Debug)]
pub(crate) struct Own {
    cands: Vec<Cand>,
    /// Its lattice heights (`fine_heights`) while a resolution coarser than 2 m is listed
    /// and the piece's own `piece_lod` has not yet taken them.
    h: Option<std::sync::Arc<Vec<f64>>>,
}

#[derive(Debug)]
struct Cand {
    res: f64,
    drop: Vec<f64>,
}

/// Mesh resolution of the terrain piece with corner (ax, az) [m] (`piece_lod`).
pub(crate) fn piece_res(t: &SceneTerrain, sh: &Shared, ax: f64, az: f64) -> f64 {
    piece_lod(t, sh, ax, az).res
}

fn piece_key(ax: f64, az: f64) -> PieceKey {
    (
        (ax / PIECE).round() as i64,
        (az / PIECE).round() as i64,
        low_geometry(),
    )
}

/// The resolution the roads ask of the piece at (ax, az) (`piece_res_rule`) and its bound:
/// `GROUND_BOUND`; on `low` `LOW_ROAD_BOUND` where a road runs through, else `LOW_BOUND`.
pub(crate) fn piece_rule(sh: &Shared, ax: f64, az: f64) -> (f64, f64) {
    let key = piece_key(ax, az);
    if let Some(r) = sh.lod_memo.rule.lock().unwrap().get(&key) {
        return r;
    }
    let rule = piece_res_rule(sh, ax, az);
    let bound = if !low_geometry() {
        GROUND_BOUND
    } else if rule <= 2.0 {
        LOW_ROAD_BOUND
    } else {
        LOW_BOUND
    };
    sh.lod_memo.rule.lock().unwrap().insert(key, (rule, bound));
    (rule, bound)
}

/// The most the vertex at (x, z) (terrain height `y`) may drop: the smallest bound of the
/// pieces it belongs to, and on dry land no lower than the sea, or the lake it is by (a
/// lowered shore drew land under the water's surface).
fn vertex_cap(t: &SceneTerrain, sh: &Shared, x: f64, z: f64, y: f64) -> f64 {
    let mut cap = f64::INFINITY;
    for (px, pz) in pieces_at(x, z) {
        cap = cap.min(piece_rule(sh, px, pz).1);
    }
    let sl = water_level(t, x, z);
    if y >= sl {
        cap = cap.min(y - sl);
    }
    cap
}

/// The corners of the pieces a point belongs to (one inside a piece, two on an edge, four
/// at a corner).
pub(crate) fn pieces_at(x: f64, z: f64) -> impl Iterator<Item = (f64, f64)> {
    let (fx, fz) = (x / PIECE, z / PIECE);
    let (ix, iz) = (fx.floor(), fz.floor());
    let xs: &'static [f64] = if fx == ix { &[-1.0, 0.0] } else { &[0.0] };
    let zs: &'static [f64] = if fz == iz { &[-1.0, 0.0] } else { &[0.0] };
    xs.iter().flat_map(move |dx| {
        zs.iter()
            .map(move |dz| ((ix + dx) * PIECE, (iz + dz) * PIECE))
    })
}

/// What the piece at (ax, az) allows by its own lattice (`Own`), measured once (while
/// memoised).
pub(crate) fn piece_own(t: &SceneTerrain, sh: &Shared, ax: f64, az: f64) -> std::sync::Arc<Own> {
    let key = piece_key(ax, az);
    if let Some(o) = sh.lod_memo.own.lock().unwrap().get(&key) {
        return o;
    }
    let (rule, bound) = piece_rule(sh, ax, az);
    // (the water this piece is by: a lake near its middle, else the sea)
    let sea = water_level(t, ax + 0.5 * PIECE, az + 0.5 * PIECE);
    let mut cands = Vec::new();
    let mut kept = None;
    if rule > 2.0 {
        let h = fine_heights(t, sh, ax, az);
        let mut res = rule;
        while res > 2.0 {
            let c = piece_error(&h, res);
            let n = (PIECE / res) as usize;
            let m = (res / 2.0).round() as usize;
            let tri_ok = lowered_within(&h, res, &c.drop, bound, sea);
            let cap_ok = tri_ok
                && (0..=n).all(|k| {
                    (0..=n).all(|i| {
                        let d = c.drop[k * (n + 1) + i];
                        let border = i == 0 || k == 0 || i == n || k == n;
                        let y = h[k * m * FINE_N + i * m];
                        // (interior vertices are within the bound and over the sea by
                        // their triangles)
                        d <= 0.0
                            || !border
                            || d <= vertex_cap(t, sh, ax + i as f64 * res, az + k as f64 * res, y)
                    })
                });
            if cap_ok {
                cands.push(c);
            }
            res *= 0.5;
        }
        if !cands.is_empty() {
            kept = Some(std::sync::Arc::new(h));
        }
    }
    let o = std::sync::Arc::new(Own { cands, h: kept });
    sh.lod_memo.own.lock().unwrap().insert(key, o.clone());
    o
}

/// The two triangles of a cell as offsets of their corners from its (i, k) corner (as
/// `terrain_mesh` and `SceneTerrain::natural` split it).
const TRI: [[(usize, usize); 3]; 2] = [[(0, 0), (1, 0), (1, 1)], [(0, 0), (1, 1), (0, 1)]];

/// The largest drop another piece meeting the piece at (ax, az) on its border may give the
/// vertex at (x, z): of every piece it belongs to but this one, the largest drop there at
/// any resolution that piece's own lattice allows (`Own`) - whichever it is drawn at.
fn others_drop(t: &SceneTerrain, sh: &Shared, ax: f64, az: f64, x: f64, z: f64) -> f64 {
    let mut d = 0.0f64;
    for (px, pz) in pieces_at(x, z) {
        if px == ax && pz == az {
            continue;
        }
        for c in &piece_own(t, sh, px, pz).cands {
            if let Some(v) = drop_at_point(c.res, &c.drop, px, pz, x, z) {
                d = d.max(v);
            }
        }
    }
    d
}

/// Resolution and vertex drops of the terrain piece with corner (ax, az) (`Lod`; shared by
/// the chunk meshes and their neighbours' skirts). A piece a road runs by keeps 2 m (`piece_res_rule`). Any other
/// is drawn at the coarsest resolution its lattice allows (`Own`) whose triangles stay
/// within its bound with the drops its neighbours may give its border vertices
/// (`others_drop`), else at 2 m; each vertex lowered by the largest height its triangles
/// stand over the lattice, so the drawn terrain nowhere stands over the lattice and each
/// triangle runs at most its piece's bound under it, borders included. Measured once per
/// piece (`Shared::lod_memo`).
pub(crate) fn piece_lod(t: &SceneTerrain, sh: &Shared, ax: f64, az: f64) -> std::sync::Arc<Lod> {
    piece_lod_h(t, sh, ax, az).0
}

/// `piece_lod`, and the piece's lattice heights when its measurement had them at hand
/// (for its mesh: `ChunkGround`).
fn piece_lod_h(
    t: &SceneTerrain,
    sh: &Shared,
    ax: f64,
    az: f64,
) -> (std::sync::Arc<Lod>, Option<std::sync::Arc<Vec<f64>>>) {
    let key = piece_key(ax, az);
    if let Some(l) = sh.lod_memo.lod.lock().unwrap().get(&key) {
        return (l, None);
    }
    let own = piece_own(t, sh, ax, az);
    let bound = piece_rule(sh, ax, az).1;
    // (the water this piece is by: a lake near its middle, else the sea)
    let sea = water_level(t, ax + 0.5 * PIECE, az + 0.5 * PIECE);
    let mut lod = Lod {
        res: 2.0,
        drop: Vec::new(),
    };
    // (the lattice, if a coarser resolution is allowed: kept by `piece_own` or read again)
    let mut h = own.h.clone();
    for c in &own.cands {
        let n = (PIECE / c.res) as usize;
        // (the border vertices' largest drop from the neighbours)
        let other: Vec<f64> = (0..=n)
            .flat_map(|k| (0..=n).map(move |i| (i, k)))
            .map(|(i, k)| {
                if i == 0 || k == 0 || i == n || k == n {
                    others_drop(t, sh, ax, az, ax + i as f64 * c.res, az + k as f64 * c.res)
                } else {
                    0.0
                }
            })
            .collect();
        let worst: Vec<f64> = c.drop.iter().zip(&other).map(|(a, b)| a.max(*b)).collect();
        let hs = h.get_or_insert_with(|| std::sync::Arc::new(fine_heights(t, sh, ax, az)));
        if lowered_within(hs, c.res, &worst, bound, sea) {
            lod = Lod {
                res: c.res,
                drop: c.drop.clone(),
            };
            break;
        }
    }
    // (the piece's own measurement lets its lattice go: the neighbours need only its
    // resolutions)
    if own.h.is_some() {
        let lean = std::sync::Arc::new(Own {
            cands: own
                .cands
                .iter()
                .map(|c| Cand {
                    res: c.res,
                    drop: c.drop.clone(),
                })
                .collect(),
            h: None,
        });
        sh.lod_memo.own.lock().unwrap().insert(key, lean);
    }
    let l = std::sync::Arc::new(lod);
    sh.lod_memo.lod.lock().unwrap().insert(key, l.clone());
    (l, h)
}

/// Whether the piece's triangles at `res`, their vertices lowered by `drop`, run at most
/// `bound` under its 2 m lattice `h`, and over the sea `sea` wherever the lattice is: at
/// every lattice node, the depth of the unlowered triangle under it plus its corners'
/// drops weighted as at the node (exact, as `piece_error`).
fn lowered_within(h: &[f64], res: f64, drop: &[f64], bound: f64, sea: f64) -> bool {
    let m = (res / 2.0).round() as usize;
    let n = (FINE_N - 1) / m;
    let at = |i: usize, k: usize| h[k * FINE_N + i];
    let d = |i: usize, k: usize| drop[k * (n + 1) + i];
    for ck in 0..n {
        for ci in 0..n {
            let (i0, k0) = (ci * m, ck * m);
            let (h00, h10, h11, h01) = (
                at(i0, k0),
                at(i0 + m, k0),
                at(i0 + m, k0 + m),
                at(i0, k0 + m),
            );
            let (d00, d10, d11, d01) = (d(ci, ck), d(ci + 1, ck), d(ci + 1, ck + 1), d(ci, ck + 1));
            for dk in 0..=m {
                for di in 0..=m {
                    let (u, v) = (di as f64 / m as f64, dk as f64 / m as f64);
                    let (c, dr) = if u >= v {
                        (
                            h00 + u * (h10 - h00) + v * (h11 - h10),
                            d00 + u * (d10 - d00) + v * (d11 - d10),
                        )
                    } else {
                        (
                            h00 + v * (h01 - h00) + u * (h11 - h01),
                            d00 + v * (d01 - d00) + u * (d11 - d01),
                        )
                    };
                    let f = at(i0 + di, k0 + dk);
                    if f - (c - dr) > bound || (f >= sea && c - dr < sea) {
                        return false;
                    }
                }
            }
        }
    }
    true
}

/// Nodes per side of a piece's 2 m lattice.
const FINE_N: usize = (PIECE / 2.0) as usize + 1;

/// The terrain heights (`terrain_y`) at the 2 m lattice nodes of the piece at (ax, az),
/// row by row along x.
fn fine_heights(t: &SceneTerrain, sh: &Shared, ax: f64, az: f64) -> Vec<f64> {
    (0..FINE_N)
        .flat_map(|k| (0..FINE_N).map(move |i| (i, k)))
        .map(|(i, k)| terrain_y(t, sh, ax + i as f64 * 2.0, az + k as f64 * 2.0))
        .collect()
}

/// The piece's triangles at `res` against its 2 m lattice `h` (`fine_heights`): per
/// vertex the largest height a triangle touching it stands over the lattice (>= 0) [m]
/// (`Cand`). Exact: the coarse
/// triangles are split along the same diagonal as the 2 m ones and their corners are
/// lattice nodes, so each is a union of 2 m triangles and the difference of the two
/// surfaces is planar over every 2 m triangle, its extremes at the nodes.
fn piece_error(h: &[f64], res: f64) -> Cand {
    let m = (res / 2.0).round() as usize;
    let n = (FINE_N - 1) / m;
    let at = |i: usize, k: usize| h[k * FINE_N + i];
    let mut over = vec![0.0f64; n * n * 2];
    for ck in 0..n {
        for ci in 0..n {
            let (i0, k0) = (ci * m, ck * m);
            let (h00, h10, h11, h01) = (
                at(i0, k0),
                at(i0 + m, k0),
                at(i0 + m, k0 + m),
                at(i0, k0 + m),
            );
            for dk in 0..=m {
                for di in 0..=m {
                    let (u, v) = (di as f64 / m as f64, dk as f64 / m as f64);
                    let d0 = at(i0 + di, k0 + dk);
                    // (a node on the diagonal belongs to both triangles)
                    if u >= v {
                        let c = h00 + u * (h10 - h00) + v * (h11 - h10);
                        let j = (ck * n + ci) * 2;
                        over[j] = over[j].max(c - d0);
                    }
                    if u <= v {
                        let c = h00 + v * (h01 - h00) + u * (h11 - h01);
                        let j = (ck * n + ci) * 2 + 1;
                        over[j] = over[j].max(c - d0);
                    }
                }
            }
        }
    }
    let mut drop = vec![0.0f64; (n + 1) * (n + 1)];
    for j in 0..n * n * 2 {
        let (i, k, sub) = ((j / 2) % n, j / 2 / n, j % 2);
        for (di, dk) in TRI[sub] {
            let v = (k + dk) * (n + 1) + i + di;
            drop[v] = drop[v].max(over[j]);
        }
    }
    Cand { res, drop }
}

/// How far a mesh vertex at (x, z) is lowered: the largest drop of the pieces it is a
/// vertex of (`Lod`), so the pieces meeting there share its height.
pub(crate) fn node_drop(t: &SceneTerrain, sh: &Shared, x: f64, z: f64) -> f64 {
    pieces_at(x, z)
        .filter_map(|(px, pz)| piece_lod(t, sh, px, pz).drop_at_point(px, pz, x, z))
        .fold(0.0, f64::max)
}

/// Height of the drawn terrain mesh's vertex at (x, z): the terrain height (`terrain_y`)
/// less the vertex's drop (`node_drop`).
pub(crate) fn drawn_y(t: &SceneTerrain, sh: &Shared, x: f64, z: f64) -> f64 {
    terrain_y(t, sh, x, z) - node_drop(t, sh, x, z)
}

/// The terrain pieces of a chunk and the ring around it, looked up once (`Lod`) for its
/// meshes: the drawn heights without the memo's locks.
pub(crate) struct ChunkGround {
    x0: f64,
    z0: f64,
    /// 10 x 10 pieces from (x0 - PIECE, z0 - PIECE), row by row along x.
    lods: Vec<std::sync::Arc<Lod>>,
    /// The chunk's own pieces' lattice heights where their measurement had them at hand
    /// (`fine_heights`, 8 x 8 from (x0, z0)): their meshes take them.
    fine: Vec<Option<std::sync::Arc<Vec<f64>>>>,
    /// Drawn heights of mesh vertices already worked out (`drawn_y`), by their (even,
    /// whole-metre) position: the trees, tufts, walls and crowns on a cell ask for its
    /// corners again.
    heights: std::cell::RefCell<std::collections::HashMap<(i64, i64), f64>>,
    /// Terrain heights (`terrain_y`) at 2 m lattice nodes already worked out (`lattice_y`).
    lattice: std::cell::RefCell<std::collections::HashMap<(i64, i64), f64>>,
}

impl ChunkGround {
    pub(crate) fn new(t: &SceneTerrain, sh: &Shared, key: (i32, i32)) -> ChunkGround {
        let (x0, z0) = (key.0 as f64 * CHUNK, key.1 as f64 * CHUNK);
        let w = (CHUNK / PIECE) as i64 + 2;
        let mut fine = vec![None; ((w - 2) * (w - 2)) as usize];
        let mut lods = Vec::with_capacity((w * w) as usize);
        for k in 0..w {
            for i in 0..w {
                let (lod, h) = piece_lod_h(
                    t,
                    sh,
                    x0 + (i - 1) as f64 * PIECE,
                    z0 + (k - 1) as f64 * PIECE,
                );
                if i > 0 && k > 0 && i < w - 1 && k < w - 1 {
                    fine[((k - 1) * (w - 2) + i - 1) as usize] = h;
                }
                lods.push(lod);
            }
        }
        ChunkGround {
            x0,
            z0,
            lods,
            fine,
            heights: Default::default(),
            lattice: Default::default(),
        }
    }

    /// The piece with corner (px, pz), if in the grid.
    pub(crate) fn lod(&self, px: f64, pz: f64) -> Option<&std::sync::Arc<Lod>> {
        let w = (CHUNK / PIECE) as i64 + 2;
        let (i, k) = (
            ((px - self.x0) / PIECE).round() as i64 + 1,
            ((pz - self.z0) / PIECE).round() as i64 + 1,
        );
        (i >= 0 && k >= 0 && i < w && k < w).then(|| &self.lods[(k * w + i) as usize])
    }

    /// The lattice heights of the chunk's own piece with corner (px, pz), if its
    /// measurement had them at hand.
    fn fine(&self, px: f64, pz: f64) -> Option<&std::sync::Arc<Vec<f64>>> {
        let w = (CHUNK / PIECE) as i64;
        let (i, k) = (
            ((px - self.x0) / PIECE).round() as i64,
            ((pz - self.z0) / PIECE).round() as i64,
        );
        if i < 0 || k < 0 || i >= w || k >= w {
            return None;
        }
        self.fine[(k * w + i) as usize].as_ref()
    }

    /// `node_drop` (from the memo beyond the grid).
    pub(crate) fn node_drop(&self, t: &SceneTerrain, sh: &Shared, x: f64, z: f64) -> f64 {
        let mut d = 0.0f64;
        for (px, pz) in pieces_at(x, z) {
            let v = match self.lod(px, pz) {
                Some(l) => l.drop_at_point(px, pz, x, z),
                None => piece_lod(t, sh, px, pz).drop_at_point(px, pz, x, z),
            };
            if let Some(v) = v {
                d = d.max(v);
            }
        }
        d
    }

    /// `drawn_y`.
    pub(crate) fn drawn_y(&self, t: &SceneTerrain, sh: &Shared, x: f64, z: f64) -> f64 {
        let key = (x.round() as i64, z.round() as i64);
        let on = x == key.0 as f64 && z == key.1 as f64;
        if on {
            if let Some(y) = self.heights.borrow().get(&key) {
                return *y;
            }
        }
        let y = self.lattice_y(t, sh, x, z) - self.node_drop(t, sh, x, z);
        if on {
            self.heights.borrow_mut().insert(key, y);
        }
        y
    }

    /// Remember the drawn height `y` of the mesh vertex at (x, z) (`terrain_mesh`).
    fn keep(&self, x: f64, z: f64, y: f64) {
        self.heights
            .borrow_mut()
            .insert((x.round() as i64, z.round() as i64), y);
    }

    /// `terrain_y` at a lattice node (x, z), remembered.
    fn lattice_y(&self, t: &SceneTerrain, sh: &Shared, x: f64, z: f64) -> f64 {
        let key = (x.round() as i64, z.round() as i64);
        if x != key.0 as f64 || z != key.1 as f64 {
            return terrain_y(t, sh, x, z);
        }
        if let Some(y) = self.lattice.borrow().get(&key) {
            return *y;
        }
        let y = terrain_y(t, sh, x, z);
        self.lattice.borrow_mut().insert(key, y);
        y
    }

    /// How far the drawn terrain surface at (x, z) lies under the surface of the 2 m
    /// lattice of terrain heights there (>= 0; 0 in a 2 m piece none of whose vertices is
    /// lowered): what scenery standing on that ground moves down or reaches further down
    /// (`build_chunk`'s trees, `scenery_view::spawn_scenery`).
    pub(crate) fn below(&self, t: &SceneTerrain, sh: &Shared, x: f64, z: f64) -> f64 {
        let lat = on_cell(x, z, 2.0, |a, b| self.lattice_y(t, sh, a, b)).0;
        (lat - self.surface(t, sh, x, z).0).max(0.0)
    }

    /// Height of the drawn terrain surface at any point (x, z), and its gradient's length:
    /// on its piece's triangle there, split as `terrain_mesh` splits it.
    pub(crate) fn surface(&self, t: &SceneTerrain, sh: &Shared, x: f64, z: f64) -> (f64, f64) {
        let (ax, az) = ((x / PIECE).floor() * PIECE, (z / PIECE).floor() * PIECE);
        let res = match self.lod(ax, az) {
            Some(l) => l.res,
            None => piece_res(t, sh, ax, az),
        };
        on_cell(x, z, res, |a, b| self.drawn_y(t, sh, a, b))
    }
}

/// Height at (x, z) of the surface through `y` at the corners of a `res` lattice anchored
/// at world multiples of `res` (two triangles per cell, split along the diagonal from
/// its low corner, as the terrain meshes and `SceneTerrain::natural`), and its gradient's
/// length.
fn on_cell(x: f64, z: f64, res: f64, y: impl Fn(f64, f64) -> f64) -> (f64, f64) {
    let (x0, z0) = ((x / res).floor() * res, (z / res).floor() * res);
    let (u, v) = (
        ((x - x0) / res).clamp(0.0, 1.0),
        ((z - z0) / res).clamp(0.0, 1.0),
    );
    let (h00, h10, h11, h01) = (
        y(x0, z0),
        y(x0 + res, z0),
        y(x0 + res, z0 + res),
        y(x0, z0 + res),
    );
    let h = if u >= v {
        h00 + (h10 - h00) * u + (h11 - h10) * v
    } else {
        h00 + (h11 - h01) * u + (h01 - h00) * v
    };
    let g = ((h10 - h00 + h11 - h01) * 0.5 / res).hypot((h01 - h00 + h11 - h10) * 0.5 / res);
    (h, g)
}

/// The resolution the roads and the railway ask of the piece at (ax, az) [m]: 2 m where a
/// road runs by, else the coarsest `piece_lod` may draw it at, by the distance of its
/// centre from the nearest road; see `low_geometry`.
fn piece_res_rule(sh: &Shared, ax: f64, az: f64) -> f64 {
    let r = piece_res_roads(sh, ax, az);
    // (a piece the railway crosses or touches: at most 4 m; on `low` as by the roads, the
    // track bed's skirts hide the lattice's dips)
    let cap = 4.0;
    if r > cap && !low_geometry() && rail_near(sh, ax, az) {
        cap
    } else {
        r
    }
}

/// Whether the railway passes within 6 m of the 32 m terrain piece at (ax, az).
fn rail_near(sh: &Shared, ax: f64, az: f64) -> bool {
    let (ci, ck) = (
        ((ax + 0.5 * PIECE) / 256.0).floor() as i32,
        ((az + 0.5 * PIECE) / 256.0).floor() as i32,
    );
    (-1..=1).any(|dk| {
        (-1..=1).any(|di| {
            sh.rail_pts.get(&(ci + di, ck + dk)).is_some_and(|v| {
                v.iter().any(|p| {
                    p[0] > ax - 6.0
                        && p[0] < ax + PIECE + 6.0
                        && p[1] > az - 6.0
                        && p[1] < az + PIECE + 6.0
                })
            })
        })
    })
}

fn piece_res_roads(sh: &Shared, ax: f64, az: f64) -> f64 {
    let dist = piece_dist(sh, ax, az);
    if low_geometry() {
        return if dist < 0.0 {
            2.0
        } else if dist < 160.0 {
            8.0
        } else if dist < 420.0 {
            16.0
        } else {
            32.0
        };
    }
    if dist < 45.0 {
        2.0
    } else if dist < 160.0 {
        4.0
    } else if dist < 420.0 {
        8.0
    } else {
        16.0
    }
}

/// Whether what is being built on this thread is a brick's mid detail (`place::Detail`,
/// `with_low`), the lighter one (the physics surface is untouched): the terrain
/// at 2 m in the 32 m pieces a road or street runs through, elsewhere at most 8 m within
/// 160 m of them, 16 m within 420 m and 32 m beyond (each piece as coarse as
/// `LOW_ROAD_BOUND` or `LOW_BOUND` lets it, `piece_lod`); terrain triangles 1 m or more
/// inside a road's formation or a paved street (hidden under them) left out; junction and
/// street paving on a 1.5 or 3 m grid instead of 0.5 m. Else the near one.
#[inline]
pub(crate) fn low_geometry() -> bool {
    LOW_HERE.with(|c| c.get())
}

thread_local! {
    pub(crate) static LOW_HERE: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

/// Run `f` building the mid detail (`low`) or the near one.
pub(crate) fn with_low<R>(low: bool, f: impl FnOnce() -> R) -> R {
    let before = LOW_HERE.with(|c| c.replace(low));
    let r = f();
    LOW_HERE.with(|c| c.set(before));
    r
}

thread_local! {
    /// What the overrides of the set whose bricks are drawn on this thread say (`with_overrides`).
    static OVERRIDES: std::cell::RefCell<Option<std::sync::Arc<crate::overrides::Overrides>>> = const { std::cell::RefCell::new(None) };
}

thread_local! {
    /// How the ground looks by area in the set whose pictures are built on this thread (`with_area_look`).
    static AREA_LOOK: std::cell::RefCell<Option<std::sync::Arc<AreaLook>>> = const { std::cell::RefCell::new(None) };
}

/// The look of the region whose pictures are built on this thread.
pub(crate) fn area_look() -> Option<std::sync::Arc<AreaLook>> {
    AREA_LOOK.with(|c| c.borrow().clone())
}

/// Runs `f` with the ground coloured on this thread taken as of a region with this look. Outside it (the lot, a scene that
/// is no set's) and with None, it has the code's colours. The one before is put back however `f` ends.
pub(crate) fn with_area_look<R>(look: Option<std::sync::Arc<AreaLook>>, f: impl FnOnce() -> R) -> R {
    struct Back(Option<std::sync::Arc<AreaLook>>);
    impl Drop for Back {
        fn drop(&mut self) {
            let before = self.0.take();
            AREA_LOOK.with(|c| *c.borrow_mut() = before);
        }
    }
    let _back = Back(AREA_LOOK.with(|c| c.replace(look)));
    f()
}

/// The areas that give the ground at (x, z) of the frame its colours: asked once for a place, all its colours are taken
/// from it.
pub(crate) fn tint_at(p: [f64; 2]) -> Tint {
    AREA_LOOK.with(|c| c.borrow().as_ref().map_or(Tint::NONE, |l| l.at(p)))
}

/// Runs `f` with what is drawn on this thread taken as of a set of bricks with these overrides. Outside
/// it (the lot, a scene that is no set's) and with None, all is drawn as the code draws it.
///
/// Those before are put back however `f` ends (a panic caught on the thread too).
pub(crate) fn with_overrides<R>(o: Option<std::sync::Arc<crate::overrides::Overrides>>, f: impl FnOnce() -> R) -> R {
    struct Back(Option<std::sync::Arc<crate::overrides::Overrides>>);
    impl Drop for Back {
        fn drop(&mut self) {
            let before = self.0.take();
            OVERRIDES.with(|c| *c.borrow_mut() = before);
        }
    }
    let _back = Back(OVERRIDES.with(|c| c.replace(o)));
    f()
}

/// The model of a kind of tree in the set being drawn, if it has one.
fn tree_model(kind: u8) -> Option<std::sync::Arc<crate::tree_models::TreeModel>> {
    OVERRIDES.with(|c| c.borrow().as_ref()?.trees.get(&kind).cloned())
}

/// Distance from a piece to the nearest road point, less the piece's half diagonal [m].
fn piece_dist(sh: &Shared, ax: f64, az: f64) -> f64 {
    let c = [ax + 0.5 * PIECE, az + 0.5 * PIECE];
    // Only distances below 420 + 0.71 * 32 m matter: two 256 m cells either side suffice.
    let (ci, ck) = ((c[0] / 256.0).floor() as i32, (c[1] / 256.0).floor() as i32);
    let mut best = f64::INFINITY;
    for dk in -2..=2 {
        for di in -2..=2 {
            if let Some(v) = sh.road_pts.get(&(ci + di, ck + dk)) {
                for p in v {
                    best = best.min((p[0] - c[0]).hypot(p[1] - c[1]));
                }
            }
        }
    }
    best - 0.71 * PIECE
}

/// Whether (x, z) is in the zone around a tunnel portal where the terrain mesh may leave
/// triangles out (the headwall covers them).
pub(crate) fn near_portal(sh: &Shared, x: f64, z: f64) -> bool {
    sh.portals.v.iter().any(|(_, _, _, bb)| {
        x >= bb[0] - PIECE && x <= bb[1] + PIECE && z >= bb[2] - PIECE && z <= bb[3] + PIECE
    })
}

/// Width of the ground strip drawn beyond a ribbon's formation edge (`road_mesh`) [m]:
/// a smooth band following the road's edge, at the ground's height, before the terrain's
/// triangles take over (they met the formation edge in saw teeth).
pub(crate) const STRIP: f64 = 1.0;

/// Whether the ground strip runs beside hit `h` on its side: not on `low` (its triangle
/// budget), on a structure, past a ribbon's end, in a closed section, along a retaining
/// wall or where one holds the embankment (the wall's face is the edge there).
pub(crate) fn strip_beside(h: &m7_scene::terrain::Hit) -> bool {
    let side = if h.d < 0.0 { 0 } else { 1 };
    !low_geometry()
        && h.gap == m7_scene::terrain::NO_GAP
        && h.beyond == 0.0
        && strip_lateral(&h.lat, side)
}

/// `strip_beside` from a cross-section and a side (0 left, 1 right).
pub(crate) fn strip_lateral(lat: &m7_scene::terrain::Lateral, side: usize) -> bool {
    let d = if side == 0 { -1.0 } else { 1.0 };
    lat.flags & flags::CLOSED == 0 && !lat.wall(d) && lat.held(d) == 0.0 && lat.wallw[side] == 0.0
}

/// Largest depth `edge_pull` takes a vertex under its formation's edge [m].
const EDGE_PULL_MAX: f64 = 1.2;

/// The height a terrain vertex at (x, z) must stay under so that no triangle reaches over
/// the drawn edge of a road beside it: the ribbon's formation edge, or the ground strip's
/// outer edge where one is drawn (`STRIP`). The terrain's 2 m triangles span the bend
/// where the flat formation meets a cutting's rising slope; with a vertex inside only
/// 0.15 m under the road and one outside on the slope, the triangle crossed the edge above
/// it - the asphalt's or verge's edge in saw teeth, terrain shards over the street.
/// Inside, a vertex is held under the slope beyond the edge extended inwards (its steepest
/// secant over the next 3 m, `m`): `Y - m e - 0.15` at `e` inside the edge whose ground is
/// `Y` (so every triangle from it to a vertex on the slope is under the edge where it
/// crosses it), at most `EDGE_PULL_MAX` down; inside the strip also 0.15 m under the
/// strip, and inside a formation with a
/// strip beside it also under the strip's line extended inwards, at most `EDGE_PULL_MAX`
/// down. None away from every formation.
pub(crate) fn edge_pull(t: &SceneTerrain, sh: &Shared, x: f64, z: f64) -> Option<f64> {
    let mut best: Option<f64> = None;
    let in_rect = sh.rects.hold(x, z);
    for h in t.hits(x, z).iter().flatten() {
        if h.gap != m7_scene::terrain::NO_GAP || h.beyond > 0.0 {
            continue;
        }
        let fe = h.lat.formation(h.d);
        let strip = if !in_rect && strip_beside(h) {
            STRIP
        } else {
            0.0
        };
        let outer = fe + strip;
        let e = outer - h.d.abs();
        if e < 0.0 {
            continue;
        }
        let side = if h.d < 0.0 { -1.0 } else { 1.0 };
        let at = |d: f64| {
            let p = t.point(h.road, h.seg, h.t, side * d);
            t.ground_at(p[0], p[1])
        };
        let yo = at(outer);
        let m = [0.5, 1.0, 2.0, 3.0]
            .iter()
            .map(|&g| (at(outer + g) - yo) / g)
            .fold(0.0, f64::max)
            .min(2.0);
        let mut y = yo - (m * e).min(EDGE_PULL_MAX) - 0.15;
        if strip > 0.0 {
            // (under the strip: linear from the formation edge to its outer edge;
            // inside the formation that line extended inwards, at most
            // `EDGE_PULL_MAX` down: held under the slope beyond the outer edge only, a
            // vertex inside stood over the extension of a strip rising up a bank, and its
            // triangles to the vertices past the strip rose over the verge and to within
            // 3 cm of the asphalt and the pavement, Cefalù's Via dei Mulini in a bake of
            // the coast road with the town, test `no_grass_on_paving`. Where the strip
            // falls the extension stands over the formation's edge and changes nothing.)
            let ye = at(fe);
            let f = (h.d.abs() - fe) / strip;
            let rise = f * (yo - ye);
            let rise = if f < 0.0 {
                rise.max(-EDGE_PULL_MAX)
            } else {
                rise
            };
            y = y.min(ye + rise - 0.15);
        }
        best = Some(best.map_or(y, |b| b.min(y)));
    }
    // A junction patch's drawn edge: its verge's outer contour (1 m past the paving, 2 m
    // where a kerbed pavement runs, `junction_view::patch_surface`), outwards along the
    // distance field's gradient.
    if let Some((pi, sdf)) = t.patch_sdf(x, z) {
        let p = &t.patches().nth(pi).expect("patch");
        let kerbed = !p.kerb.is_empty() && p.sample(&p.kerb, x, z) > 0.0;
        let lim = if kerbed { 2.0 } else { 1.0 };
        let e = lim - sdf;
        let g = [
            p.sample(&p.sdf, x + 0.5, z) - p.sample(&p.sdf, x - 0.5, z),
            p.sample(&p.sdf, x, z + 0.5) - p.sample(&p.sdf, x, z - 0.5),
        ];
        let gl = g[0].hypot(g[1]);
        if e >= 0.0 && gl > 0.2 {
            let n = [g[0] / gl, g[1] / gl];
            let at = |u: f64| t.ground_at(x + n[0] * u, z + n[1] * u);
            let yo = at(e);
            let m = [0.5, 1.0, 2.0, 3.0]
                .iter()
                .map(|&s| (at(e + s) - yo) / s)
                .fold(0.0, f64::max)
                .min(2.0);
            let y = yo - (m * e).min(EDGE_PULL_MAX) - 0.15;
            best = Some(best.map_or(y, |b| b.min(y)));
        }
    }
    best
}

/// Height of a terrain mesh vertex at (x, z): the ground, pulled down under road
/// formations and raised islands.
pub(crate) fn terrain_y(t: &SceneTerrain, sh: &Shared, x: f64, z: f64) -> f64 {
    let h = t.ground_at(x, z);
    let gap = t.formation_gap(x, z);
    let mut h = if gap < 1.0 {
        h - (0.15 * (1.0 - gap).min(1.0) + 0.08 * (-gap).clamp(0.0, 6.0))
    } else {
        h
    };
    // Under a raised island (its top is drawn by the junction view).
    if sh.rects.hold(x, z) && sh.isl.near(x, z, 1.0) {
        h -= 0.5;
    }
    // Within `WALL_REACH` of a retaining wall: no higher than the low side's level (what
    // stands over the wall's top stays over it), so the triangles across the step rise
    // behind the wall, not in front of it as shards. Beside a village street, the low side
    // only: the high side keeps its ground and the triangles across the wall's line are
    // cut along it (`wall_cut_tri`), each side at its own level up to the line - nothing
    // pulled down into folds behind the wall (seen past the earth strip behind the
    // station's wall). (Elsewhere, by a tunnel's portal, the high side's ground kept up
    // stood inside the bore.)
    if let Some(segs) = sh.walls.get(&wall_cell(x, z)) {
        for w in segs {
            if !wall_pulls_terrain(w.street) {
                continue;
            }
            let (u, sd) = w.locate(x, z);
            // (Not past the wall's ends: a pit there, seen from the street.)
            if u < w.ends[0] || u > w.ends[1] || (w.street && sd * w.high > 0.0) {
                continue;
            }
            let u = u.clamp(0.0, 1.0);
            let d = [w.b[0] - w.a[0], w.b[1] - w.a[1]];
            let off = (x - w.a[0] - u * d[0]).hypot(z - w.a[1] - u * d[1]);
            // (beside a village street, where the triangles across the line are cut, only
            // what the lidar's rounded step leaves just past the wall's face: further out on a
            // bank rising to the foot, the terrain sunk below the ground beside it left slots
            // to the sky past the edges of the junction paving)
            let reach = if w.street { 0.5 * w.thick + WALL_FACE_REACH } else { WALL_REACH };
            if off < reach {
                let (low, top) = (w.low[0] + u * (w.low[1] - w.low[0]), w.top[0] + u * (w.top[1] - w.top[0]));
                if h > low + 0.3 {
                    h = h.min(low + (h - top).max(0.0));
                }
            }
        }
    }
    // Under every formation's drawn edge (`edge_pull`).
    if let Some(y) = edge_pull(t, sh, x, z) {
        h = h.min(y);
    }
    // Over a road tunnel: never into its bore (the pulls above took the hill over a
    // tunnel's formation 0.13 m into the vault; triangles to vertices beside the bore
    // where the hill is low sliced through its upper corners - seen from inside as hill
    // through the roof, survey shot struct29_1_right).
    if let Some(y) = sh.portals.over_bore(t, x, z) {
        h = h.max(y);
    }
    h
}

/// The step's face under a cut along a retaining wall's line (`wall_cut_tri`): its four
/// corners (on the line at the low side's level, then at the high side's) and a point
/// behind it.
pub(crate) type Curtain = ([Vec3; 4], Vec3);

/// A terrain triangle across a village retaining wall's line (`terrain_y`), cut along it:
/// the parts either side (each a convex polygon), the points on the line at the low
/// side's level 0.15 m under it on the low side and at the ground 1 m behind the line
/// (at most the wall's top) on the high side. `None` where no wall crosses one of its
/// edges within the wall's ends (of those that do, the segment nearest its middle). A part
/// that another wall's line crosses in turn (two walls a metre or two apart, one ending in front
/// of the other) is cut along that one too, and so on: cut along the nearer wall only, the
/// part behind it kept the ground behind the farther wall up to the farther wall's line
/// and stood in front of that wall's face as a pale spike (r8 shot w11lo).
pub(crate) fn wall_cut_tri(t: &SceneTerrain, sh: &Shared, tri: [Vec3; 3]) -> Option<(Vec<Vec<Vec3>>, Vec<Curtain>)> {
    let c = (tri[0] + tri[1] + tri[2]) / 3.0;
    let segs = sh.walls.get(&wall_cell(crate::meshes::wx(c.x), crate::meshes::wz(c.z)))?;
    let street: Vec<&WallSeg> = segs.iter().filter(|w| w.street).collect();
    // (the distance from a segment, along it past its ends too)
    let dist = |w: &WallSeg, x: f64, z: f64| {
        let (u, sd) = w.locate(x, z);
        let l = (w.b[0] - w.a[0]).hypot(w.b[1] - w.a[1]);
        let along = if u < 0.0 { -u * l } else if u > 1.0 { (u - 1.0) * l } else { 0.0 };
        sd.abs().hypot(along)
    };
    // Per wall: the signed distance from its line (positive on the high side), by the
    // nearest of its segments - the same at a vertex for every triangle sharing it, so the
    // cuts of neighbouring triangles meet on their shared edges (cut by each one's own
    // nearest segment, they parted at a bend of the wall: cracks to the sky).
    // Beyond a bend, on its outer side, the two segments meeting there are equally near (both
    // nearest at the shared corner) over a whole region, not on a line: left to the last
    // digit of the distance, the choice differed from vertex to vertex and between maths
    // libraries (macOS and Linux cut chunk (40, 5) differently, the Linux one with two layers
    // of terrain at one point). Of the segments as near as the nearest, to within a
    // nanometre per metre, the one the point stands farthest off the line of: the one it
    // faces, the usual choice for the side of a point by a polyline's corner (of two
    // equally far off their lines, the earlier along the wall).
    let near = |wall: usize, x: f64, z: f64| {
        let of_wall = || street.iter().filter(|w| w.wall == wall).copied();
        let least = of_wall().map(|w| dist(w, x, z)).min_by(f64::total_cmp)?;
        of_wall()
            .filter(|w| dist(w, x, z) <= least + 1e-9 * (1.0 + least))
            .max_by(|a, b| a.locate(x, z).1.abs().total_cmp(&b.locate(x, z).1.abs()).then(std::cmp::Ordering::Greater))
    };
    let signed = |wall: usize, v: Vec3| {
        near(wall, crate::meshes::wx(v.x), crate::meshes::wz(v.z)).map(|w| {
            let (u, sd) = w.locate(crate::meshes::wx(v.x), crate::meshes::wz(v.z));
            (sd * w.high, u >= w.ends[0] && u <= w.ends[1])
        })
    };
    let mut walls: Vec<usize> = street.iter().map(|w| w.wall).collect();
    walls.sort_unstable();
    walls.dedup();
    // The wall to cut polygon `poly` (middle `m`) along: the nearest to its middle that
    // crosses one of its edges where it stands (the crossing abreast of it, within its ends), of
    // those not in `done`; with the signed distances of the vertices. (Whether an edge is cut
    // is the edge's own, so the two triangles sharing it agree; chosen by the polygon's middle
    // abreast, a triangle past the wall's end kept whole an edge its neighbour cut. Where the
    // line runs on past the wall's end inside a cut triangle, `cut` closes the step there.)
    let pick = |poly: &[Vec3], m: Vec3, done: &[usize]| {
        walls
            .iter()
            .filter(|w| !done.contains(w))
            .filter_map(|&wall| {
                let f: Vec<f64> = poly.iter().map(|&v| signed(wall, v).map(|q| q.0)).collect::<Option<_>>()?;
                // The wall itself must cross the polygon, not only a segment's line carried
                // on past a bend (a step in the ground metres from any wall): a wall across
                // an edge is no farther from its two ends together than the edge is long.
                let d: Vec<f64> = poly.iter().map(|&v| near(wall, crate::meshes::wx(v.x), crate::meshes::wz(v.z)).map(|w| dist(w, crate::meshes::wx(v.x), crate::meshes::wz(v.z)))).collect::<Option<_>>()?;
                let n = poly.len();
                let crossed = (0..n).any(|j| {
                    let k = (j + 1) % n;
                    let len = (poly[k].x as f64 - poly[j].x as f64).hypot(poly[k].z as f64 - poly[j].z as f64);
                    if !(((f[j] > 1e-6 && f[k] < -1e-6) || (f[j] < -1e-6 && f[k] > 1e-6))
                        && d[j] + d[k] <= len + 1e-6)
                    {
                        return false;
                    }
                    // (the crossing as `cut` finds it, from the lower-numbered end)
                    let (pa, pb, ga, gb) = if (poly[j].x, poly[j].z) < (poly[k].x, poly[k].z) {
                        (poly[j], poly[k], f[j], f[k])
                    } else {
                        (poly[k], poly[j], f[k], f[j])
                    };
                    let q = pa.lerp(pb, (ga / (ga - gb)) as f32);
                    signed(wall, q).is_some_and(|s| s.1)
                });
                crossed.then(|| {
                    (
                        wall,
                        f,
                        dist(
                            near(wall, crate::meshes::wx(m.x), crate::meshes::wz(m.z)).unwrap(),
                            crate::meshes::wx(m.x),
                            crate::meshes::wz(m.z),
                        ),
                    )
                })
            })
            .min_by(|a, b| a.2.total_cmp(&b.2))
            .map(|(w, f, _)| (w, f))
    };
    // Polygon `poly` (middle `m`) cut along `wall`'s line: the parts and the step's face.
    let cut = |poly: &[Vec3], m: Vec3, wall: usize, f: &[f64]| -> Option<(Vec<Vec<Vec3>>, Option<Curtain>)> {
        let n = poly.len();
        let mut out = Vec::new();
        let mut on_line: [Vec<Vec3>; 2] = [Vec::new(), Vec::new()];
        for sg in [1.0, -1.0] {
            let high = sg > 0.0;
            let mut part = Vec::new();
            for j in 0..n {
                let k = (j + 1) % n;
                let (fa, fb) = (sg * f[j], sg * f[k]);
                if fa >= 0.0 {
                    part.push(poly[j]);
                }
                if (fa > 0.0 && fb < 0.0) || (fa < 0.0 && fb > 0.0) {
                    // (the crossing from the lower-numbered end, the same for both triangles)
                    let (pa, pb, ga, gb) = if (poly[j].x, poly[j].z) < (poly[k].x, poly[k].z) { (poly[j], poly[k], f[j], f[k]) } else { (poly[k], poly[j], f[k], f[j]) };
                    let q = pa.lerp(pb, (ga / (ga - gb)) as f32);
                    let w = near(wall, crate::meshes::wx(q.x), crate::meshes::wz(q.z))?;
                    let nr = w.normal();
                    let (u, _) = w.locate(crate::meshes::wx(q.x), crate::meshes::wz(q.z));
                    // (a crossing past the wall's end, where the line runs on out of a
                    // triangle cut within the ends: the edge's own height on both sides, as
                    // the triangle beyond it, not cut, has it - the step closes to nothing
                    // there. Split, it left a wedge open to the sky past the end of the
                    // abutment wall at Via Nazario Sauro, x 10098.4 z 1354.9.)
                    let past = u < w.ends[0] || u > w.ends[1];
                    let u = u.clamp(0.0, 1.0);
                    let y = if past {
                        q.y as f64
                    } else if high {
                        let top = w.top[0] + u * (w.top[1] - w.top[0]);
                        t.ground_at(crate::meshes::wx(q.x) + w.high * nr[0], crate::meshes::wz(q.z) + w.high * nr[1]).min(top)
                    } else {
                        w.low[0] + u * (w.low[1] - w.low[0]) - 0.15
                    };
                    part.push(q.with_y(y as f32));
                    on_line[high as usize].push(q.with_y(y as f32));
                }
            }
            if part.len() >= 3 {
                out.push(part);
            }
        }
        // The step's face along the line, facing the low side: closed where the wall's own
        // body does not stand, no slot to the sky.
        let curtain = match (&on_line[0][..], &on_line[1][..]) {
            ([l0, l1], [h0, h1]) => {
                let (h0, h1) = if l0.distance_squared(*h0) <= l0.distance_squared(*h1) { (*h0, *h1) } else { (*h1, *h0) };
                let w = near(wall, crate::meshes::wx(m.x), crate::meshes::wz(m.z))?;
                let nr = w.normal();
                let back = (*l0 + *l1) / 2.0 + Vec3::new((w.high * nr[0]) as f32, 0.0, (w.high * nr[1]) as f32);
                Some(([*l0, *l1, h1, h0], back))
            }
            _ => None,
        };
        Some((out, curtain))
    };
    let (wall, f) = pick(&tri, c, &[])?;
    let (parts, curtain) = cut(&tri, c, wall, &f)?;
    let mut curtains: Vec<Curtain> = curtain.into_iter().collect();
    // (each part, with the walls it was cut along so far; at most three cuts deep)
    let mut todo: std::collections::VecDeque<(Vec<Vec3>, Vec<usize>)> = parts.into_iter().map(|p| (p, vec![wall])).collect();
    let mut out = Vec::new();
    while let Some((poly, done)) = todo.pop_front() {
        let m = poly.iter().copied().sum::<Vec3>() / poly.len() as f32;
        let next = if done.len() < 3 { pick(&poly, m, &done) } else { None };
        match next.and_then(|(w2, f2)| cut(&poly, m, w2, &f2).map(|r| (w2, r))) {
            Some((w2, (parts, curtain))) => {
                curtains.extend(curtain);
                for p in parts {
                    let mut d = done.clone();
                    d.push(w2);
                    todo.push_back((p, d));
                }
            }
            None => out.push(poly),
        }
    }
    Some((out, curtains))
}

/// Terrain mesh: 32 m pieces on the absolute 32 m grid at 2, 4, 8 or 16 m (`piece_lod`:
/// 2 m beside the roads, elsewhere as coarse as stays within a few centimetres of the 2 m
/// lattice the tyres feel, lowered under it), with skirts against cracks between
/// resolutions; a chunk's pieces
/// tile its square exactly (within `near_extent`). It shows the ground level (valleys
/// under bridges, hills over tunnels). Vertices on or next to a road's formation, a
/// junction's paving or an island are pulled down under the road / junction meshes;
/// triangles across a tunnel portal's face are left out (the portal's headwall covers the
/// cut).
#[cfg(test)]
pub(crate) fn terrain_mesh(
    tiles: &mut Tiles,
    t: &SceneTerrain,
    scene: &m7_scene::Scene,
    sh: &Shared,
    key: (i32, i32),
) {
    terrain_mesh_on(tiles, t, scene, sh, key, &ChunkGround::new(t, sh, key));
}

/// `terrain_mesh` with the chunk's pieces looked up (`ChunkGround`; it keeps the vertices'
/// heights for the scenery set on them).
fn terrain_mesh_on(
    tiles: &mut Tiles,
    t: &SceneTerrain,
    scene: &m7_scene::Scene,
    sh: &Shared,
    key: (i32, i32),
    ground: &ChunkGround,
) {
    let ext = near_extent(t.grid());
    let portals = &sh.portals;
    let (kx0, kz0) = (key.0 as f64 * CHUNK, key.1 as f64 * CHUNK);
    let per = (CHUNK / PIECE) as i64;
    let rock = if tiles.rows() { crate::rock_faces::Nodes::new(t, sh, ground) } else { None };
    let mut rows = Vec::new();
    for pz in 0..per {
        for px in 0..per {
            let (ax, az) = (kx0 + px as f64 * PIECE, kz0 + pz as f64 * PIECE);
            if ax < ext[0] || ax + PIECE > ext[1] || az < ext[2] || az + PIECE > ext[3] {
                continue;
            }
            let (cx, cz) = ((ax / PIECE) as i64, (az / PIECE) as i64);
            let c = [ax + 0.5 * PIECE, az + 0.5 * PIECE];
            let lod = ground.lod(ax, az).expect("in the chunk").clone();
            let res = lod.res;
            let n = (PIECE / res) as usize;
            // (the lattice its measurement read, if at hand)
            let fine = ground.fine(ax, az);
            let m = (res / 2.0).round() as usize;
            // (each vertex lowered by its drop; on the border by the largest of the pieces
            // meeting there, `node_drop`)
            let hs: Vec<f64> = (0..=n)
                .flat_map(|k| (0..=n).map(move |i| (i, k)))
                .map(|(i, k)| {
                    let (x, z) = (ax + i as f64 * res, az + k as f64 * res);
                    let y = match &fine {
                        Some(h) => h[k * m * FINE_N + i * m],
                        None => terrain_y(t, sh, x, z),
                    };
                    let y = if i == 0 || k == 0 || i == n || k == n {
                        y - ground.node_drop(t, sh, x, z)
                    } else {
                        y - lod.drop_at_point(ax, az, x, z).unwrap_or(0.0)
                    };
                    ground.keep(x, z, y);
                    y
                })
                .collect();
            let p = |i: usize, k: usize| {
                v3(
                    ax + i as f64 * res,
                    hs[k * (n + 1) + i],
                    az + k as f64 * res,
                )
            };
            // Portal sides of the vertices, only in pieces near a tunnel.
            let near_portal = portals.v.iter().any(|(_, _, _, bb)| {
                ax <= bb[1] && ax + PIECE >= bb[0] && az <= bb[3] && az + PIECE >= bb[2]
            });
            // (none in a tunnel's mouth, whose triangles are left out by their corners)
            let rock = rock.as_ref().filter(|r| !near_portal && r.in_piece([ax, az], res, n));
            let tags: Vec<i8> = if near_portal {
                (0..=n)
                    .flat_map(|k| (0..=n).map(move |i| (i, k)))
                    .map(|(i, k)| portals.tag(t, ax + i as f64 * res, az + k as f64 * res))
                    .collect()
            } else {
                Vec::new()
            };
            // `low`: which vertices lie well inside a formation (under the road or paving).
            let hidden: Vec<bool> = if low_geometry() {
                (0..=n)
                    .flat_map(|k| (0..=n).map(move |i| (i, k)))
                    .map(|(i, k)| t.formation_gap(ax + i as f64 * res, az + k as f64 * res) < -1.0)
                    .collect()
            } else {
                Vec::new()
            };
            let across = |ids: [(usize, usize); 3]| {
                if tags.is_empty() {
                    return false;
                }
                let tg = ids.map(|(i, k)| tags[k * (n + 1) + i]);
                tg.contains(&0) && (tg.contains(&-1) || tg.contains(&1))
            };
            // (shallow-water triangles: their own layer, drawn over the sea plane or the
            // lake's surface; the water of this piece is the lake near it, else the sea)
            let mut water: Vec<([[f32; 4]; 3], [Vec3; 3])> = Vec::new();
            let piece_lake = t.water_near(c[0], c[1]).is_some();
            let piece_water = water_level(t, c[0], c[1]);
            // (split mode: the plain grid triangles kept as a record, `GridPiece`)
            let grid_mode = tiles.split_keeps(c[0], c[1]);
            let mut grid_tris: Vec<(u32, [f32; 4])> = Vec::new();
            let b = tiles.ground(c[0], c[1], 0);
            for k in 0..n {
                for i in 0..n {
                    let (a, bb, cc, d) = (p(i, k), p(i + 1, k), p(i + 1, k + 1), p(i, k + 1));
                    let ids = [
                        [(i, k), (i + 1, k), (i + 1, k + 1)],
                        [(i, k), (i + 1, k + 1), (i, k + 1)],
                    ];
                    for (tri, sub) in [([a, bb, cc], 0), ([a, cc, d], 1)] {
                        if across(ids[sub as usize]) {
                            continue;
                        }
                        if !hidden.is_empty()
                            && ids[sub as usize]
                                .iter()
                                .all(|&(i, k)| hidden[k * (n + 1) + i])
                        {
                            continue;
                        }
                        let centre = (tri[0] + tri[1] + tri[2]) / 3.0;
                        // Shallow water (`shallow_water`): over every triangle with a vertex
                        // in it, the colour and opacity smooth across the triangle.
                        let sl = piece_water as f32;
                        let depth = tri.map(|v| sl - v.y);
                        // (on `low`, only over the shore's own triangles: the band past
                        // them costs more triangles than the low budget has)
                        let fade = if low_geometry() { 0.0 } else { WATER_FADE };
                        // (by a lake only where the land cover has water: ground under its
                        // level behind the shore is dry)
                        // (water within 6 m of the triangle: the cover's cells are 4 m, the
                        // ground's nodes 2 m, and other land cover may lie over a shore cell)
                        let in_water = !piece_lake
                            || (depth.iter().any(|&d| d > 0.0)
                                && (-2..=2).any(|a| (-2..=2).any(|b| scene.cover.at(crate::meshes::wx(centre.x) + 3.0 * a as f64, crate::meshes::wz(centre.z) + 3.0 * b as f64) == Cover::Sea)));
                        if in_water && depth.iter().any(|&d| d > 0.0) && depth.iter().any(|&d| d < fade.max(1e-3)) {
                            water.push((depth.map(shallow_water), tri.map(|v| v.with_y(sl + 0.03))));
                        }
                        if deep_bed(t, piece_water, piece_lake, &tri, centre.y) {
                            // Deep bed: hidden under the water's surface anyway.
                            continue;
                        }
                        let nrm = (tri[1] - tri[0]).cross(tri[2] - tri[0]).normalize_or_zero();
                        let slope = (1.0 - nrm.y * nrm.y).max(0.0).sqrt() / nrm.y.abs().max(0.05);
                        let jit = hash(cx * 1000 + i as i64, cz * 1000 + k as i64 * 2 + sub);
                        let (ylo, yhi) = (
                            tri[0].y.min(tri[1].y).min(tri[2].y),
                            tri[0].y.max(tri[1].y).max(tri[2].y),
                        );
                        b.colour = terrain_colour(t, scene, centre, slope, jit, ylo, yhi);
                        // (across a village retaining wall's line: cut along it)
                        if let Some((parts, curtain)) = wall_cut_tri(t, sh, tri) {
                            for pc in parts {
                                if rock.is_some_and(|r| r.beside(&pc, tri, b.colour, &mut rows)) {
                                    for r in rows.drain(..) {
                                        b.tri(r.tri[0], r.tri[1], r.tri[2], Some(centre - Vec3::Y * 100.0));
                                    }
                                    continue;
                                }
                                for e in 1..pc.len() - 1 {
                                    b.tri(pc[0], pc[e], pc[e + 1], Some(centre - Vec3::Y * 100.0));
                                }
                            }
                            for (q, back) in curtain {
                                // (the earth of the step's face, as the skirts')
                                let keep = b.colour;
                                b.colour = SKIRT;
                                b.tri(q[0], q[1], q[2], Some(back));
                                b.tri(q[0], q[2], q[3], Some(back));
                                b.colour = keep;
                            }
                            continue;
                        }
                        // (steep rock: in its beds, each row a triangle of its own)
                        if rock.is_some_and(|r| r.rows(tri, slope, b.colour, &mut rows)) {
                            for r in rows.drain(..) {
                                b.colour = r.colour;
                                b.tri(r.tri[0], r.tri[1], r.tri[2], None);
                            }
                            continue;
                        }
                        if grid_mode {
                            grid_tris.push((((k * n + i) * 2 + sub as usize) as u32, b.colour));
                            continue;
                        }
                        b.tri(tri[0], tri[1], tri[2], Some(centre - Vec3::Y));
                    }
                }
            }
            if !water.is_empty() {
                let wb = tiles.ground(c[0], c[1], LAYER_WATER);
                for (col, tri) in water {
                    water_tri(wb, tri, col);
                }
            }
            // Skirts: 3 m down along the piece edges (hide cracks to coarser neighbours),
            // over a tunnel to its roof at most (`strip_foot`, from the edge's lower end), none
            // at its mouths.
            let mut grid_skirts: Vec<(u32, f32)> = Vec::new();
            let inside = v3(c[0], hs[(n / 2) * (n + 1) + n / 2] + 50.0, c[1]);
            let nres: [f64; 4] = [(0i64, -1i64), (0, 1), (-1, 0), (1, 0)]
                .map(|(dx, dz)| piece_res(t, sh, ax + dx as f64 * PIECE, az + dz as f64 * PIECE));
            // (`low`: none on an edge inside the chunk whose neighbour has the same
            // resolution: nothing to crack there.)
            let need: [bool; 4] = if low_geometry() {
                let nb = [(0, -1), (0, 1), (-1, 0), (1, 0)];
                let mut v = [true; 4];
                for (k, (dx, dz)) in nb.into_iter().enumerate() {
                    let (qx, qz): (i64, i64) = (px + dx, pz + dz);
                    v[k] = qx < 0
                        || qz < 0
                        || qx >= per
                        || qz >= per
                        || nres[k] > res
                        || (nres[k] < res && skirt_gap(t, sh, ax, az, res, nres[k], k) > 0.25);
                }
                v
            } else {
                [true; 4]
            };
            let depth = |k: usize, e: usize| skirt_depth(t, sh, ax, az, res, nres[k], k, e) as f32;
            for e in 0..n {
                for (k, (pa, pb)) in [
                    (p(e, 0), p(e + 1, 0)),
                    (p(e, n), p(e + 1, n)),
                    (p(0, e), p(0, e + 1)),
                    (p(n, e), p(n, e + 1)),
                ]
                .into_iter()
                .enumerate()
                {
                    if !need[k] {
                        continue;
                    }
                    // (rows that have moved end on the same points in a neighbour of the same resolution: no crack, and
                    // a skirt under the edge as it was would stand before them)
                    if nres[k] == res && rock.is_some_and(|r| r.moved(pa, pb)) {
                        continue;
                    }
                    // (deep bed, its ground left out above: nothing there shows a crack)
                    if deep_bed(t, piece_water, piece_lake, &[pa, pb], pa.y.max(pb.y)) {
                        continue;
                    }
                    if !tags.is_empty() {
                        let ends = [
                            [(e, 0), (e + 1, 0)],
                            [(e, n), (e + 1, n)],
                            [(0, e), (0, e + 1)],
                            [(n, e), (n, e + 1)],
                        ][k];
                        if ends.iter().any(|&(i, kk)| tags[kk * (n + 1) + i] == 0) {
                            continue;
                        }
                    }
                    let deep = depth(k, e).min(pa.y.min(pb.y) - portals.strip_foot(t, pa, pb));
                    if deep <= 0.0 {
                        continue;
                    }
                    let down = Vec3::Y * deep;
                    // (across a village retaining wall's line: each part at its side's level
                    // up to the line, as the cut triangles beside it - else a shard of skirt
                    // hangs in front of the wall's face)
                    let cut = wall_cut_tri(t, sh, [pa, pb, pb]);
                    if grid_mode && cut.is_none() {
                        grid_skirts.push(((k * n + e) as u32, deep));
                        continue;
                    }
                    let b = tiles.at(c[0], c[1], 0);
                    b.colour = SKIRT;
                    if let Some((parts, _)) = cut {
                        for pc in parts {
                            let (lo, hi) = pc.iter().fold((pc[0], pc[0]), |(lo, hi), q| {
                                let f = |v: Vec3| (v - pa).dot(pb - pa);
                                (if f(*q) < f(lo) { *q } else { lo }, if f(*q) > f(hi) { *q } else { hi })
                            });
                            b.quad(lo, hi, hi - down, lo - down, Some(inside));
                        }
                        continue;
                    }
                    b.quad(pa, pb, pb - down, pa - down, Some(inside));
                }
            }
            if grid_mode {
                tiles.push_grid(GridPiece { ax, az, res, n, hs: hs.iter().map(|&h| h as f32).collect(), tris: grid_tris, skirts: grid_skirts });
            }
        }
    }
}

/// Depth of the skirt under segment `e` of edge `k` (0 / 1 along x at z = az / az +
/// PIECE, 2 / 3 along z at x = ax / ax + PIECE) of the terrain piece at (ax, az) drawn at
/// `res`, its neighbour across that edge at `nres`: 3 m, or deeper where the neighbour's
/// coarser edge runs more than 2.5 m under this piece's vertices, or this piece's edge
/// more than 2.5 m over a finer neighbour's vertices (on steep hillsides a 16 m edge left
/// thin cracks of sky under a 3 m skirt). Test `resolution_borders_are_closed`.
#[allow(clippy::too_many_arguments)]
pub(crate) fn skirt_depth(
    t: &SceneTerrain,
    sh: &Shared,
    ax: f64,
    az: f64,
    res: f64,
    nres: f64,
    k: usize,
    e: usize,
) -> f64 {
    (skirt_need(t, sh, ax, az, res, nres, k, e) + 0.5).max(3.0)
}

/// How far the neighbour's coarser edge runs under this piece's vertices on segment `e`
/// of edge `k`, or this piece's edge over a finer neighbour's vertices (0 at the same
/// resolution).
#[allow(clippy::too_many_arguments)]
fn skirt_need(
    t: &SceneTerrain,
    sh: &Shared,
    ax: f64,
    az: f64,
    res: f64,
    nres: f64,
    k: usize,
    e: usize,
) -> f64 {
    if nres == res {
        return 0.0;
    }
    let hy = |u: f64| {
        let q = match k {
            0 => [ax + u, az],
            1 => [ax + u, az + PIECE],
            2 => [ax, az + u],
            _ => [ax + PIECE, az + u],
        };
        drawn_y(t, sh, q[0], q[1])
    };
    let line = |u: f64, step: f64| {
        let u0 = ((u / step).floor() * step).min(PIECE - step);
        let f = (u - u0) / step;
        hy(u0) + f * (hy(u0 + step) - hy(u0))
    };
    let u0 = e as f64 * res;
    if nres > res {
        [u0, u0 + res]
            .iter()
            .map(|&u| hy(u) - line(u, nres))
            .fold(0.0, f64::max)
    } else {
        let m = (res / nres).round() as usize;
        (1..m)
            .map(|j| u0 + j as f64 * nres)
            .map(|u| line(u, res) - hy(u))
            .fold(0.0, f64::max)
    }
}

/// The largest gap along edge `k` of the piece at (ax, az) (at `res`) where its edge runs
/// over a finer neighbour's (at `nres`) vertices (`low`: the coarser piece's skirt is drawn
/// only where there is one).
#[allow(clippy::too_many_arguments)]
fn skirt_gap(
    t: &SceneTerrain,
    sh: &Shared,
    ax: f64,
    az: f64,
    res: f64,
    nres: f64,
    k: usize,
) -> f64 {
    let n = (PIECE / res) as usize;
    (0..n)
        .map(|e| skirt_need(t, sh, ax, az, res, nres, k, e))
        .fold(0.0, f64::max)
}

/// Spacing of the hillside crown lattice [m] (one candidate per cell, jittered).
const HILL_CELL: f64 = 6.0;

/// Hillside vegetation added at run time (not on `low`): on green covers with a slope of
/// about 12-100 %, one candidate per `HILL_CELL` lattice cell, kept with a probability
/// rising with the slope (orchard 0.8, scrub 0.85, wood 0.45, grass 0.45): grey-green olive
/// crowns in loose rows (orchards, and grass on terrace-steep slopes) or dark scrub
/// cushions, 10-12 triangles each, set on the drawn terrain surface. None among vines. None within 3 m of a
/// road's formation, on paving, sand, rock or water, within 2.5 m of a building, minor road
/// or railway. In the tree layer (its draw group and visibility range).
fn hill_cover(
    tiles: &mut Tiles,
    t: &SceneTerrain,
    scene: &m7_scene::Scene,
    sh: &Shared,
    key: (i32, i32),
    ground: &ChunkGround,
) {
    let ext = near_extent(t.grid());
    let (kx0, kz0) = (key.0 as f64 * CHUNK, key.1 as f64 * CHUNK);
    let ck = [kx0 - 4.0, kx0 + CHUNK + 4.0, kz0 - 4.0, kz0 + CHUNK + 4.0];
    let hit = |bb: [f64; 4]| bb[0] < ck[1] && bb[1] > ck[0] && bb[2] < ck[3] && bb[3] > ck[2];
    let blds: Vec<[f64; 4]> = scene
        .buildings
        .iter()
        .filter(|b| b.pts.len() >= 3)
        .map(|b| bbox2(b.pts.iter().copied()))
        .filter(|bb| hit(*bb))
        .map(|bb| [bb[0] - 2.5, bb[1] + 2.5, bb[2] - 2.5, bb[3] + 2.5])
        .collect();
    let mut segs: Vec<([f64; 2], [f64; 2])> = Vec::new();
    for l in scene.minor.iter().chain(scene.railway.iter()) {
        for w in l.pts.windows(2) {
            let (a, b) = ([w[0][0], w[0][2]], [w[1][0], w[1][2]]);
            if hit([
                a[0].min(b[0]),
                a[0].max(b[0]),
                a[1].min(b[1]),
                a[1].max(b[1]),
            ]) {
                segs.push((a, b));
            }
        }
    }
    let near_seg = |x: f64, z: f64| {
        segs.iter().any(|&(a, b)| {
            let d = [b[0] - a[0], b[1] - a[1]];
            let u = (((x - a[0]) * d[0] + (z - a[1]) * d[1])
                / (d[0] * d[0] + d[1] * d[1]).max(1e-9))
            .clamp(0.0, 1.0);
            (x - a[0] - u * d[0]).hypot(z - a[1] - u * d[1]) < 3.5
        })
    };
    let per = (CHUNK / PIECE) as i64;
    let cells = (PIECE / HILL_CELL).ceil() as i64;
    for pz in 0..per {
        for px in 0..per {
            let (ax, az) = (kx0 + px as f64 * PIECE, kz0 + pz as f64 * PIECE);
            if ax < ext[0] || ax + PIECE > ext[1] || az < ext[2] || az + PIECE > ext[3] {
                continue;
            }
            let res = ground.lod(ax, az).expect("in the chunk").res;
            // Height of the drawn terrain surface (its triangles, split like `terrain_mesh`).
            let surf = |x: f64, z: f64| -> (f64, f64) {
                let (fi, fk) = (
                    ((x - ax) / res).floor().clamp(0.0, PIECE / res - 1.0),
                    ((z - az) / res).floor().clamp(0.0, PIECE / res - 1.0),
                );
                let (x0, z0) = (ax + fi * res, az + fk * res);
                let (u, v) = (
                    ((x - x0) / res).clamp(0.0, 1.0),
                    ((z - z0) / res).clamp(0.0, 1.0),
                );
                let (h00, h10, h11, h01) = (
                    ground.drawn_y(t, sh, x0, z0),
                    ground.drawn_y(t, sh, x0 + res, z0),
                    ground.drawn_y(t, sh, x0 + res, z0 + res),
                    ground.drawn_y(t, sh, x0, z0 + res),
                );
                let y = if u >= v {
                    h00 + (h10 - h00) * u + (h11 - h10) * v
                } else {
                    h00 + (h11 - h01) * u + (h01 - h00) * v
                };
                let g = ((h10 - h00 + h11 - h01) * 0.5 / res)
                    .hypot((h01 - h00 + h11 - h10) * 0.5 / res);
                (y, g)
            };
            // Lattice anchored on the absolute grid (cells never straddle pieces twice).
            let gi0 = (ax / HILL_CELL).floor() as i64;
            let gk0 = (az / HILL_CELL).floor() as i64;
            for dk in -1..=cells {
                for di in -1..=cells {
                    let (gi, gk) = (gi0 + di, gk0 + dk);
                    let h1 = hash(gi * 31 + 5, gk * 17 + 3);
                    let h2 = hash(gi * 13 + 9, gk * 29 + 1);
                    let cover = scene.cover.at(gi as f64 * HILL_CELL, gk as f64 * HILL_CELL);
                    let (p_keep, olive) = match cover {
                        Cover::Orchard => (0.8, true),
                        Cover::Scrub => (0.85, h1 < 0.3),
                        Cover::Trees => (0.45, false),
                        Cover::Grass => (0.45, h1 < 0.55),
                        _ => continue,
                    };
                    // Olives in loose rows: little jitter across the rows (z), more along.
                    let (jx, jz) = if olive {
                        (0.5 + 1.6 * (h2 - 0.5), 0.5 + 0.5 * (h1 - 0.5))
                    } else {
                        (h2, h1)
                    };
                    let (x, z) = (
                        (gi as f64 + jx as f64) * HILL_CELL,
                        (gk as f64 + jz as f64) * HILL_CELL,
                    );
                    if x < ax || x >= ax + PIECE || z < az || z >= az + PIECE {
                        continue;
                    }
                    let (y, slope) = surf(x, z);
                    let hill = smooth01(((slope - 0.12) / 0.2) as f32)
                        * (1.0 - smooth01(((slope - 1.0) / 0.3) as f32));
                    if hash(gi * 7 + 11, gk * 3 + 13) >= p_keep * hill {
                        continue;
                    }
                    if y < water_level(t, x, z) + 1.5
                        || t.formation_gap(x, z) < 3.0
                        || blds
                            .iter()
                            .any(|b| x > b[0] && x < b[1] && z > b[2] && z < b[3])
                        || near_seg(x, z)
                    {
                        continue;
                    }
                    if let Some(l) = t.level_at(x, z) {
                        if l > y - 1.0 {
                            continue;
                        }
                    }
                    let k = hash(gi * 101 + 7, gk * 53 + 19);
                    // (from the build origin, as the chunk's meshes: `Call::Olive`)
                    let base = v3(x, y, z);
                    let twist = k * 3.0;
                    let call = if olive {
                        // Grey-green olive crown, rounded, a little off the ground.
                        let r = 1.5 + 0.8 * k;
                        Call::Olive { base, r, twist, colour: shade([0.40, 0.46, 0.32, 1.0], 0.86 + 0.2 * h2) }
                    } else {
                        // Scrub clump (lentisk, broom, dry grass tussock): a low rounded
                        // dome on the ground, olive, dry yellow-green or dark macchia.
                        let r = 0.8 + 0.9 * k;
                        Call::Scrub { base, r, twist, colour: shade(SCRUB_TONES[((h2 * 7.0) as usize) % 3], 0.88 + 0.2 * h1) }
                    };
                    tiles.call(x, z, 3, call);
                }
            }
        }
    }
}

/// The scrub clumps' tones: olive, dry yellow-green, dark macchia.
const SCRUB_TONES: [[f32; 4]; 3] = [[0.34, 0.39, 0.21, 1.0], [0.48, 0.48, 0.29, 1.0], [0.20, 0.28, 0.14, 1.0]];

/// A low rounded clump on the ground at `base`: a ring of `n` points (radius `r`) a hand
/// under the ground, a narrower ring at 0.55 `h` (turned half a step) and a low apex at
/// `h` (3 n triangles; on `low` the ring straight to the apex, n triangles).
fn dome(b: &mut MeshBuilder, base: Vec3, r: f32, h: f32, n: usize, twist: f32) {
    let ring = |y: f32, rr: f32, off: f32| -> Vec<Vec3> {
        (0..n)
            .map(|i| {
                let a = (i as f32 + off) / n as f32 * std::f32::consts::TAU + twist;
                base + Vec3::new(rr * a.cos(), y, rr * a.sin())
            })
            .collect()
    };
    let r0 = ring(-0.15, r, 0.0);
    let top = base + Vec3::Y * h;
    let c = base + Vec3::Y * (0.3 * h);
    if low_geometry() {
        for i in 0..n {
            b.tri(r0[i], r0[(i + 1) % n], top, Some(c));
        }
        return;
    }
    let r1 = ring(0.55 * h, 0.78 * r, 0.5);
    for i in 0..n {
        let j = (i + 1) % n;
        b.tri(r0[i], r0[j], r1[i], Some(c));
        b.tri(r0[j], r1[j], r1[i], Some(c));
        b.tri(r1[i], r1[j], top, Some(c));
    }
}

/// Lateral knots of a cross-section (fractions chosen so the crown and the edge lines
/// fall on vertices).
fn knots(hw: [f64; 2], verge: f64, median: f64, kerb: [f64; 2]) -> Vec<f64> {
    let mut k = Vec::new();
    for side in [-1.0, 1.0] {
        let i = if side < 0.0 { 0 } else { 1 };
        let h = hw[i];
        let el = h - shoulder(h);
        // Always the same number of knots (degenerate quads are dropped by the builder);
        // a kerbed side has its face between `h` and `h + KERB_CHAMFER`.
        let face = if kerb[i] > 0.0 {
            m7_scene::terrain::KERB_CHAMFER
        } else {
            0.0
        };
        let v = [
            h + verge.max(kerb[i]),
            h + face,
            h,
            el,
            0.5 * (el + median.max(0.5)),
            median.max(0.5),
            0.5 * median.max(0.0),
        ];
        for d in v {
            k.push(side * d);
        }
    }
    k.push(0.0);
    k.sort_by(|a, b| a.total_cmp(b));
    k
}

/// The part of a convex polygon where `a x + b z + c <= 0` (heights interpolated).
/// Splits polygon `pc` along the carriageways' edges `edges` (`SceneTerrain::asphalt_edges`):
/// the pieces on some carriageway, and the piece off all of them.
pub(crate) fn split_at_edges(pc: &[Vec3], edges: &[[f64; 3]]) -> (Vec<Vec<Vec3>>, Vec<Vec3>) {
    let mut rest = pc.to_vec();
    let mut on = Vec::new();
    for e in edges {
        let g = model_plane(*e);
        on.push(clip3(&rest, g));
        rest = clip3(&rest, [-g[0], -g[1], -g[2]]);
        if rest.len() < 3 {
            break;
        }
    }
    (on, rest)
}

/// Mean of a polygon's corners.
pub(crate) fn centroid(pc: &[Vec3]) -> Vec3 {
    pc.iter().copied().sum::<Vec3>() / pc.len().max(1) as f32
}

pub(crate) fn clip3(poly: &[Vec3], h: [f32; 3]) -> Vec<Vec3> {
    let f = |p: Vec3| h[0] * p.x + h[1] * p.z + h[2];
    let n = poly.len();
    let mut out = Vec::with_capacity(n + 2);
    for i in 0..n {
        let (p, q) = (poly[i], poly[(i + 1) % n]);
        let (fp, fq) = (f(p), f(q));
        if fp <= 0.0 {
            out.push(p);
        }
        if (fp < 0.0 && fq > 0.0) || (fp > 0.0 && fq < 0.0) {
            out.push(p.lerp(q, fp / (fp - fq)));
        }
    }
    out
}

/// The pieces of a convex polygon (a mesh's vertices, `v3`) outside the world's rectangles
/// [x0, x1, z0, z1] (convex pieces; the polygon itself when it misses them all).
fn outside_rects(poly: Vec<Vec3>, rects: &[[f64; 4]]) -> Vec<Vec<Vec3>> {
    let mut pieces = vec![poly];
    let o = crate::meshes::origin();
    for r in rects {
        // (measured from the origin the vertices are, as `v3`)
        let [x0, x1, z0, z1] = match o {
            [0.0, 0.0] => r.map(|v| v as f32),
            _ => [(r[0] - o[0]) as f32, (r[1] - o[0]) as f32, (r[2] - o[1]) as f32, (r[3] - o[1]) as f32],
        };
        let mut next = Vec::new();
        for pc in pieces {
            let (lo, hi) = pc.iter().fold(
                (Vec3::splat(f32::INFINITY), Vec3::splat(f32::NEG_INFINITY)),
                |(lo, hi), p| (lo.min(*p), hi.max(*p)),
            );
            if hi.x <= x0 || lo.x >= x1 || hi.z <= z0 || lo.z >= z1 {
                next.push(pc);
                continue;
            }
            if lo.x >= x0 && hi.x <= x1 && lo.z >= z0 && hi.z <= z1 {
                continue;
            }
            let west = clip3(&pc, [1.0, 0.0, -x0]);
            let rest = clip3(&pc, [-1.0, 0.0, x0]);
            let east = clip3(&rest, [-1.0, 0.0, x1]);
            let mid = clip3(&rest, [1.0, 0.0, -x1]);
            let north = clip3(&mid, [0.0, 1.0, -z0]);
            let south = clip3(&mid, [0.0, -1.0, z1]);
            next.extend(
                [west, east, north, south]
                    .into_iter()
                    .filter(|q| q.len() >= 3),
            );
        }
        pieces = next;
    }
    pieces
}

/// How far outside a chunk a junction may lie and still cut what the chunk draws of a road
/// [m]: more than half the widest formation and the longest painted or mended piece.
const RECTS_NEAR: f64 = 64.0;

/// The bridge or tunnel road `ri` is on at station `s`, if any.
fn gap_at(t: &SceneTerrain, ri: usize, s: f64) -> Option<&m7_scene::terrain::Gap> {
    t.gaps(ri).iter().find(|g| s >= g.s[0] && s <= g.s[1])
}

/// `low`: two samples per section from sample `i` of road `ri` where nothing changes across
/// the middle one, else one.
fn low_step(t: &SceneTerrain, ri: usize, i: usize) -> usize {
    let ss = t.samples(ri);
    if i + 2 < ss.len()
        && knots(ss[i + 1].hw, ss[i + 1].verge, ss[i + 1].median, ss[i + 1].kerb).len()
            == knots(ss[i].hw, ss[i].verge, ss[i].median, ss[i].kerb).len()
        && gap_at(t, ri, ss[i].s).is_none()
        && gap_at(t, ri, ss[i + 1].s).is_none()
        && gap_at(t, ri, ss[i + 2].s).is_none()
        && ss[i + 1].surf == ss[i].surf
    {
        2
    } else {
        1
    }
}

/// Height of road `ri`'s own level at (s, d) and its point (x, z): the deck on a bridge,
/// the floor in a tunnel, the surface elsewhere (with roughness and junction blending).
pub(crate) fn road_y(t: &SceneTerrain, ri: usize, s: f64, d: f64, x: f64, z: f64) -> f64 {
    t.level_height_bare(x, z, t.design_y(ri, s, d) + 0.3)
}

/// A road in a tunnel or on a bridge passes under or over another, or a junction, whose level is this
/// far from its own [m] (as `OVERLAP_DY` in the ground model, with room for a road's fall across it).
const PASSES: f64 = 2.0;

/// Whether road `ri`'s surface at (x, z), `s` along it and `y` high, is left to another road that owns
/// the place: not in its own tunnel or on its own bridge, where the other, or the junction that the other's
/// surface is cut for (`rects_at`), passes over or under. (Over a tunnel's floor that is any other level, as in the
/// ground model: a low underpass has the road over it a metre up.)
fn left_to_other(t: &SceneTerrain, ri: usize, s: f64, [x, z]: [f64; 2], y: f64) -> bool {
    let own = gap_at(t, ri, s);
    let least = if own.is_some_and(|g| g.kind == m7_scene::format::StructKind::Tunnel) { m7_scene::terrain::OVERLAP_DY } else { PASSES };
    let passes = |l: Option<f64>| l.is_some_and(|l| (l - y).abs() > least);
    t.owner_road(x, z).is_some_and(|o| o != ri) && !(own.is_some() && (passes(t.owner_level(x, z)) || t.patch_level(x, z).is_some() && passes(Some(t.height_at_bare(x, z)))))
}

/// The junctions' rectangles that road `ri`'s surface is cut at, `s` along it: none where its own bridge passes
/// over the junction there, and in its own tunnel only where the junction is drawn on the floor (tunnels that
/// meet), not on the hill over the bore.
fn rects_at<'a>(t: &SceneTerrain, ri: usize, s: f64, rects: &'a [[f64; 4]]) -> &'a [[f64; 4]] {
    let Some(own) = gap_at(t, ri, s).filter(|_| !rects.is_empty()) else { return rects };
    let ss = t.samples(ri);
    let hw = ss[ss.partition_point(|q| q.s < s).min(ss.len() - 1)].hw;
    let tunnel = own.kind == m7_scene::format::StructKind::Tunnel;
    // (how far from the road a junction lies: over a tunnel its surface as drawn, `height_at_bare`)
    let off = |(s, d): (f64, f64)| {
        let p = t.road_point(ri, s, d).0;
        t.patch_level(p[0], p[1]).map(|l| (if tunnel { t.height_at_bare(p[0], p[1]) } else { l } - t.design_y(ri, s, d)).abs())
    };
    // (and a metre on either side: a rectangle's corner)
    let mut off = [0.0, -1.0, 1.0].into_iter().flat_map(|u| [-hw[0], 0.0, hw[1]].map(|d| (s + u, d))).filter_map(off);
    let clear = if tunnel { !off.any(|v| v < m7_scene::terrain::OVERLAP_DY) } else { off.any(|v| v > PASSES) };
    if clear {
        &[]
    } else {
        rects
    }
}

/// Road surface (asphalt and verges) of road `ri` as 1 m ruled quads with exact heights,
/// plus a skirt under each formation edge. Quads owned by another road are left to it;
/// inside junction patches the junction view draws the paving (quads across a patch's
/// border are cut along it). On bridges and in tunnels the ribbon follows the deck /
/// floor and stops at the structure's half widths.
fn road_mesh(
    tiles: &mut Tiles,
    t: &SceneTerrain,
    scene: &m7_scene::Scene,
    sh: &Shared,
    ri: usize,
    rects: &[[f64; 4]],
) {
    let ss = t.samples(ri);
    let low = low_geometry();
    let mut next = 0;
    for i in 0..ss.len() - 1 {
        if i < next {
            continue;
        }
        // (paired from the even stations, a rule each scene brick follows on its own)
        let mut step = if low && (ss[i].s.round() as i64).rem_euclid(2) == 0 { low_step(t, ri, i) } else { 1 };
        // (a pair whose halves are filed in two bricks is drawn as two: the brick beside may
        // be in the near detail)
        if step == 2 {
            let mid = |j: usize| [0.5 * (ss[j].p[0] + ss[j + 1].p[0]), 0.5 * (ss[j].p[1] + ss[j + 1].p[1])];
            if tiles.apart(&[mid(i), mid(i + 1)]) {
                step = 1;
            }
        }
        next = i + step;
        let (a, b) = (&ss[i], &ss[i + step]);
        if !tiles.near(a.p[0], a.p[1], 8.0) {
            continue;
        }
        // Same knot fractions at both ends: use each section's own widths.
        let mut ka = knots(a.hw, a.verge, a.median, a.kerb);
        let mut kb = knots(b.hw, b.verge, b.median, b.kerb);
        if ka.len() != kb.len() {
            continue;
        }
        let gap = gap_at(t, ri, a.s).or_else(|| gap_at(t, ri, b.s)).copied();
        let rects = rects_at(t, ri, 0.5 * (a.s + b.s), rects);
        if let Some(g) = gap {
            for k in ka.iter_mut().chain(kb.iter_mut()) {
                // Just inside the level's half widths (beyond them the ground is the hill
                // over a tunnel, the valley under a deck).
                *k = k.clamp(-g.half[0] + 0.02, g.half[1] - 0.02);
            }
        }
        let pt = |s: &m7_scene::RoadSample, d: f64| {
            let p = [s.p[0] + d * s.n[0], s.p[1] + d * s.n[1]];
            v3(p[0], road_y(t, ri, s.s, d, p[0], p[1]), p[1])
        };
        let ra: Vec<Vec3> = ka.iter().map(|&d| pt(a, d)).collect();
        let rb: Vec<Vec3> = kb.iter().map(|&d| pt(b, d)).collect();
        let mid = 0.5 * (a.p[0] + b.p[0]);
        let midz = 0.5 * (a.p[1] + b.p[1]);
        let bld = tiles.at(mid, midz, 1);
        // Asphalt laid in different years: about half the 40-90 m stretches a little
        // darker or lighter (sharp joints across the road), and a faint darker band down
        // each lane's middle between the wheel tracks (vertex colours, no triangles).
        // (One tone, the base, wherever this ribbon overlaps another's formation or is
        // on a structure: two ribbons' stretches of different years would meet
        // in patches there; a junction patch is drawn in the base tone.)
        let shared = gap.is_some()
            || [
                (a, -(a.hw[0] + a.verge)),
                (a, a.hw[1] + a.verge),
                (a, 0.0),
                (b, -(b.hw[0] + b.verge)),
                (b, b.hw[1] + b.verge),
            ]
            .iter()
            .any(|&(q, d)| {
                let p = [q.p[0] + d * q.n[0], q.p[1] + d * q.n[1]];
                t.hits(p[0], p[1]).iter().flatten().any(|h| {
                    h.road != ri && h.beyond == 0.0 && h.d.abs() <= h.lat.formation(h.d) + 1.0
                })
            });
        let lay = if shared {
            1.0
        } else {
            let k = (a.s / 64.0 + 0.4 * hash((a.s / 64.0).floor() as i64, t.piece(ri).id as i64 + 501) as f64)
                .floor() as i64;
            let h = hash(k, t.piece(ri).id as i64 + 977);
            if h < 0.5 {
                1.0
            } else {
                0.92 + 0.15 * (h - 0.5)
            }
        };
        let lane_mid = |hw: [f64; 2], median: f64, side: usize| {
            let h = hw[side];
            0.5 * (h - shoulder(h) + median.max(0.5))
        };
        let is_mid = |q: &m7_scene::RoadSample, d: f64| {
            (d.abs() - lane_mid(q.hw, q.median, if d < 0.0 { 0 } else { 1 })).abs() < 1e-6
        };
        let mids: Vec<Vec3> = ka
            .iter()
            .zip(&ra)
            .filter(|(&d, _)| is_mid(a, d))
            .chain(kb.iter().zip(&rb).filter(|(&d, _)| is_mid(b, d)))
            .map(|(_, p)| *p)
            .collect();
        for j in 0..ka.len() - 1 {
            let c = (ra[j] + ra[j + 1] + rb[j] + rb[j + 1]) / 4.0;
            if (ka[j + 1] - ka[j]).abs() < 1e-6 && (kb[j + 1] - kb[j]).abs() < 1e-6 {
                continue;
            }
            // (left to another road only if that one owns the quad's centre and all its
            // corners: decided by the centre alone, a quad whose centre another ribbon owned
            // was dropped even where that ribbon's own quads did not reach, and the ground
            // showed through as green slivers between overlapping ribbons near km 11.6)
            let other = |v: Vec3| left_to_other(t, ri, 0.5 * (a.s + b.s), [crate::meshes::wx(v.x), crate::meshes::wz(v.z)], v.y as f64);
            if other(c) && [ra[j], ra[j + 1], rb[j], rb[j + 1]].into_iter().all(other) {
                continue;
            }
            let dm = 0.5 * (ka[j] + ka[j + 1]);
            // (a verge lying on another ribbon's asphalt - ramps side by side, overlapping
            // at their ends - is that asphalt, as `SceneTerrain::surface` has it)
            // (and the gore between two lanes, paved, as the physics has it)
            let own_asphalt = dm.abs() < if dm < 0.0 { a.hw[0] } else { a.hw[1] };
            let jit = hash(t.sample_no(ri, i) as i64, j as i64 + 100 * t.piece(ri).id as i64);
            let kerbed = (if dm < 0.0 { a.kerb[0] } else { a.kerb[1] }) > 0.0;
            // (a plain verge beside another ribbon: split exactly where the surface the tyres
            // feel turns from verge to paved gore, not coloured whole by its centre)
            let gore = if !own_asphalt && !kerbed && a.surf == m7_scene::format::surf::ASPHALT {
                t.gore_half_plane(ri, crate::meshes::wx(c.x), crate::meshes::wz(c.z))
            } else {
                None
            };
            let under = (!own_asphalt && gore.is_none()).then(|| t.surface_near_model(crate::meshes::wx(c.x), crate::meshes::wz(c.z), c.y as f64 + 0.3).0);
            // (... or on a street laid in setts)
            let on_setts = under == Some(m7_scene::terrain::Surface::Stone);
            let on_asphalt = own_asphalt || on_setts || matches!(under, Some(m7_scene::terrain::Surface::Asphalt | m7_scene::terrain::Surface::Paint));
            let asphalt_c = match a.surf {
                _ if on_setts => crate::setts_view::LAID,
                // (the old streets: setts laid in fans, `setts_view`)
                m7_scene::format::surf::STONE => crate::setts_view::LAID,
                m7_scene::format::surf::GRAVEL => shade(GRAVEL, 0.93 + 0.14 * jit),
                _ => shade(ASPHALT, (0.97 + 0.06 * jit) * lay as f32),
            };
            let island = !on_asphalt
                && !kerbed
                && a.surf == m7_scene::format::surf::ASPHALT
                && t.enclosed_by_paving(crate::meshes::wx(c.x), crate::meshes::wz(c.z));
            // (a verge in a hole or narrow seam of the paving - a piazza's seams, the strip
            // between the main road and a street beside it - is drawn paved, see
            // `SceneTerrain::paving_hole`)
            let verge_c = if kerbed {
                shade(PAVEMENT, 0.95 + 0.08 * jit)
            } else if !on_asphalt && !island && t.paving_hole(crate::meshes::wx(c.x), crate::meshes::wz(c.z)) {
                asphalt_c
            } else {
                shade(VERGE, 0.95 + 0.1 * jit)
            };
            let n0 = bld.pos.len();
            for pc in outside_rects(vec![ra[j], ra[j + 1], rb[j + 1], rb[j]], rects)
            {
                // (in an island between ribbons: cut along the other carriageways' edges, grass
                // off all of them right to where the edges meet, see `island_wedge`)
                let wedge = if !own_asphalt
                    && !kerbed
                    && a.surf == m7_scene::format::surf::ASPHALT
                    && (gore.is_some() || on_asphalt)
                {
                    let edges = t.asphalt_edges(crate::meshes::wx(c.x), crate::meshes::wz(c.z), c.y as f64, Some(ri), 1.5);
                    let (on, off) = split_at_edges(&pc, &edges);
                    let m = centroid(&off);
                    (off.len() >= 3 && t.island_wedge(crate::meshes::wx(m.x), crate::meshes::wz(m.z))).then(|| {
                        let mut v: Vec<(Vec<Vec3>, [f32; 4])> =
                            on.into_iter().map(|p| (p, asphalt_c)).collect();
                        // (each triangle of the fan on its own: at the island's tip the edges
                        // found within 1.5 m and the surface part a few centimetres; a
                        // triangle there on the asphalt is asphalt)
                        for k in 1..off.len() - 1 {
                            let tri = vec![off[0], off[k], off[k + 1]];
                            let m = centroid(&tri);
                            let asphalt = !t.island_wedge(crate::meshes::wx(m.x), crate::meshes::wz(m.z))
                                && matches!(
                                    t.surface(crate::meshes::wx(m.x), crate::meshes::wz(m.z)).0,
                                    m7_scene::terrain::Surface::Asphalt
                                        | m7_scene::terrain::Surface::Paint
                                );
                            v.push((tri, if asphalt { asphalt_c } else { gore_grass(jit, &tint_at([crate::meshes::wx(m.x), crate::meshes::wz(m.z)])) }));
                        }
                        v
                    })
                } else {
                    None
                };
                let parts = match (wedge, gore) {
                    (Some(v), _) => v,
                    (None, Some(g)) => {
                        // (the unpaved rest of a verge facing the other ribbon: the grass of
                        // the island between them, whose edge is then the asphalt's edge)
                        let side = if dm < 0.0 { -1.0 } else { 1.0 };
                        let facing = side * (a.n[0] * g[0] + a.n[1] * g[1]) < 0.0;
                        let g = model_plane(g);
                        // (not in a hole or narrow seam of the paving: paved there, `verge_c`;
                        // nor where the surface has it as asphalt after all - the half-plane is
                        // the nearest other ribbon's edge only, straight: the gore's tip)
                        let off = clip3(&pc, [-g[0], -g[1], -g[2]]);
                        let m = centroid(&off);
                        let (mx, mz) = (crate::meshes::wx(m.x), crate::meshes::wz(m.z));
                        let paved = off.len() >= 3
                            && matches!(
                                t.surface_near_model(mx, mz, m.y as f64 + 0.3).0,
                                m7_scene::terrain::Surface::Asphalt
                                    | m7_scene::terrain::Surface::Paint
                            );
                        let grass = island || (facing && off.len() >= 3 && !t.paving_hole(mx, mz));
                        vec![
                            (clip3(&pc, g), asphalt_c),
                            (
                                off,
                                if paved {
                                    asphalt_c
                                } else if grass {
                                    gore_grass(jit, &tint_at([mx, mz]))
                                } else {
                                    verge_c
                                },
                            ),
                        ]
                    }
                    // (a plain verge on an island enclosed by paving: the island's grass too)
                    (None, None) => vec![(
                        pc,
                        if on_asphalt {
                            asphalt_c
                        } else if island {
                            gore_grass(jit, &tint_at([crate::meshes::wx(c.x), crate::meshes::wz(c.z)]))
                        } else {
                            verge_c
                        },
                    )],
                };
                for (pc, col) in parts {
                    if pc.len() < 3 {
                        continue;
                    }
                    bld.colour = col;
                    for k in 1..pc.len() - 1 {
                        bld.tri(pc[0], pc[k], pc[k + 1], Some(c - Vec3::Y));
                    }
                }
            }
            if on_asphalt && a.surf == m7_scene::format::surf::ASPHALT && !mids.is_empty() {
                for k in n0..bld.pos.len() {
                    let v = Vec3::from(bld.pos[k]);
                    if mids.iter().any(|m| m.distance_squared(v) < 1e-6) {
                        let c = &mut bld.col[k];
                        *c = [c[0] * 0.93, c[1] * 0.93, c[2] * 0.93, 1.0];
                    }
                }
            }
        }
        if gap.is_some() {
            // The deck's sides / the bore's walls close the edges.
            continue;
        }
        // The ground strips beyond the formation edges (`STRIP`; the terrain is held under
        // them, `edge_pull`), and the skirts under their outer edges or, where there is no
        // strip, under the formation edges.
        let last = ka.len() - 1;
        let (la, lb) = (t.lateral(ri, i, 0.0), t.lateral(ri, i + step - 1, 1.0));
        let mut edges = [(ra[0], rb[0]), (ra[last], rb[last])];
        for (side, edge) in edges.iter_mut().enumerate() {
            if low || !strip_lateral(&la, side) || !strip_lateral(&lb, side) {
                continue;
            }
            let sg = if side == 0 { -1.0 } else { 1.0 };
            let (da, db) = (
                sg * (a.hw[side] + a.verge.max(a.kerb[side]) + STRIP),
                sg * (b.hw[side] + b.verge.max(b.kerb[side]) + STRIP),
            );
            let out = |q: &m7_scene::RoadSample, d: f64| {
                let p = [q.p[0] + d * q.n[0], q.p[1] + d * q.n[1]];
                v3(p[0], t.ground_at(p[0], p[1]), p[1])
            };
            let (oa, ob) = (out(a, da), out(b, db));
            // (none where it would fold on the inside of a tight bend)
            let (ie, oe) = (edge.1 - edge.0, ob - oa);
            if ie.x * oe.x + ie.z * oe.z <= 0.0 {
                continue;
            }
            let sc = (edge.0 + edge.1 + oa + ob) / 4.0;
            // (nor where its middle or an outer corner is on another ribbon's formation, its
            // own surface there, or on paving - a paved gore, a junction's mouth)
            let taken =
                |p: Vec3| {
                    let (x, z) = (crate::meshes::wx(p.x), crate::meshes::wz(p.z));
                    t.hits(x, z).iter().flatten().any(|h| {
                        h.road != ri && h.beyond == 0.0 && h.d.abs() <= h.lat.formation(h.d)
                    }) || matches!(
                        t.surface(x, z).0,
                        m7_scene::terrain::Surface::Asphalt
                            | m7_scene::terrain::Surface::Paint
                            | m7_scene::terrain::Surface::Stone
                            | m7_scene::terrain::Surface::Pavement
                    )
                };
            // (nor inside another road's tunnel, where a road ends at its mouth: the ground there is
            // the hill over it)
            let under = |p: Vec3| {
                let roof = sh.portals.over_bore(t, crate::meshes::wx(p.x), crate::meshes::wz(p.z));
                roof.is_some_and(|y| (edge.0.y.max(edge.1.y) as f64) < y - OVER_CROWN)
            };
            if taken(sc) || taken(oa) || taken(ob) || under(oa) || under(ob) {
                continue;
            }
            let nrm = (edge.1 - edge.0).cross(oa - edge.0).normalize_or_zero();
            let slope = (1.0 - nrm.y * nrm.y).max(0.0).sqrt() / nrm.y.abs().max(0.05);
            let jit = hash(t.sample_no(ri, i) as i64, side as i64 + 31 * t.piece(ri).id as i64 + 7);
            let ys = [edge.0.y, edge.1.y, oa.y, ob.y];
            let (ylo, yhi) = (
                ys.iter().copied().fold(f32::INFINITY, f32::min),
                ys.iter().copied().fold(f32::NEG_INFINITY, f32::max),
            );
            let below = Some(sc - Vec3::Y);
            for pc in outside_rects(vec![edge.0, edge.1, ob, oa], rects) {
                bld.colour = terrain_colour(t, scene, centroid(&pc), slope, jit, ylo, yhi);
                for k in 1..pc.len() - 1 {
                    bld.tri(pc[0], pc[k], pc[k + 1], below);
                }
            }
            *edge = (oa, ob);
        }
        bld.colour = FORMATION_SKIRT;
        for (ea, eb) in edges {
            let c = (ea + eb) / 2.0;
            if crate::junction_view::inside_any(rects, crate::meshes::wx(c.x), crate::meshes::wz(c.z)) {
                continue;
            }
            if let Some(o) = t.owner_road(crate::meshes::wx(c.x), crate::meshes::wz(c.z)) {
                if o != ri {
                    continue;
                }
            }
            // (nor where the edge lies on another ribbon's formation: the two surfaces,
            // triangulated differently, cross each other by a few centimetres there and the
            // skirt showed through as dark slivers)
            // (or within the paved gore's reach of it: at the km 11.6 island's corner the skirt
            // showed as a thin dark line along the grass's edge)
            if t.hits(crate::meshes::wx(c.x), crate::meshes::wz(c.z))
                .iter()
                .flatten()
                .any(|h| h.road != ri && h.beyond == 0.0 && h.d.abs() <= h.lat.formation(h.d) + 1.5)
            {
                continue;
            }
            // (nor on a gore island enclosed by paving: the patch or ground beside it lies a
            // few centimetres lower and the skirt showed as a thin dark line in the grass)
            if t.enclosed_by_paving(crate::meshes::wx(c.x), crate::meshes::wz(c.z)) {
                continue;
            }
            // (its foot 0.5 m out: a face leaning back like the shoulder's cut, lit like the
            // ground; a vertical one stood in its own shade as a dark band along the verge)
            let centre = (ra[last / 2] + rb[last / 2]) / 2.0;
            let out = Vec3::new(c.x - centre.x, 0.0, c.z - centre.z).normalize_or_zero() * 0.5;
            let down = Vec3::Y * 0.8 - out;
            bld.quad(ea, eb, eb - down, ea - down, Some(centre));
        }
    }
}

/// What of a strip's piece from s0 to s1 lies outside the rectangles (`at`: the place of a station on the strip): one that
/// crosses a side is cut there, where the junction's own line begins.
fn outside(rects: &[[f64; 4]], s0: f64, s1: f64, at: impl Fn(f64) -> [f64; 2]) -> Option<(f64, f64)> {
    let within = |s: f64| {
        let p = at(s);
        crate::junction_view::inside_any(rects, p[0], p[1])
    };
    if rects.is_empty() {
        return Some((s0, s1));
    }
    let (first, last) = (within(s0), within(s1));
    if first == last {
        return (!first).then_some((s0, s1));
    }
    let (mut a, mut b) = (s0, s1);
    for _ in 0..8 {
        let m = 0.5 * (a + b);
        if within(m) == first { a = m } else { b = m }
    }
    Some(if first { (b, s1) } else { (s0, a) })
}

/// A painted strip on road `ri` from s0 to s1 at lateral offset d (width w), 0.5 m pieces
/// (none inside junction patches: their paint is in the scene's paint list).
fn stripe(
    bld: &mut MeshBuilder,
    t: &SceneTerrain,
    rects: &[[f64; 4]],
    ri: usize,
    s0: f64,
    s1: f64,
    d: f64,
    w: f64,
    lift: f64,
) {
    let n = ((s1 - s0) / 0.5).ceil().max(1.0) as usize;
    // (On the surface as driven and drawn (`road_y`): where overlapping ribbons share one
    // blended surface, the ribbon's own design height floats over or sinks under it.)
    let at = |s: f64, dd: f64| {
        let (p, _, _) = t.road_point(ri, s, dd);
        v3(p[0], road_y(t, ri, s, dd, p[0], p[1]) + lift, p[1])
    };
    for k in 0..n {
        let (sa, sb) = (
            s0 + (s1 - s0) * k as f64 / n as f64,
            s0 + (s1 - s0) * (k + 1) as f64 / n as f64,
        );
        let Some((sa, sb)) = outside(rects_at(t, ri, 0.5 * (sa + sb), rects), sa, sb, |s| t.road_point(ri, s, d).0) else { continue };
        // (each 0.5 m piece only where this ribbon owns the surface: where another ribbon's
        // surface is drawn - lanes overlapping beside a node or a deck, a junction mouth -
        // its markings, not this one's, laid over each other in ragged fragments)
        let (pm, _, _) = t.road_point(ri, 0.5 * (sa + sb), d);
        if left_to_other(t, ri, 0.5 * (sa + sb), pm, t.design_y(ri, 0.5 * (sa + sb), d)) {
            continue;
        }
        let (a, b, c, e) = (
            at(sa, d - 0.5 * w),
            at(sb, d - 0.5 * w),
            at(sb, d + 0.5 * w),
            at(sa, d + 0.5 * w),
        );
        bld.quad(a, b, c, e, Some((a + c) / 2.0 - Vec3::Y));
    }
}

/// An edge line in a junction section: `stripe`'s pieces, less those lying on another
/// ribbon's asphalt (inside the union of the carriageways).
/// (`SceneTerrain::paint_hidden` decides each piece, whoever owns the surface there: it
/// closes short breaks in the outer edge and drops short stubs, see `edge_paint`.)
fn stripe_outer(
    bld: &mut MeshBuilder,
    t: &SceneTerrain,
    rects: &[[f64; 4]],
    ri: usize,
    s0: f64,
    s1: f64,
    d: f64,
) {
    let n = ((s1 - s0) / 0.5).ceil().max(1.0) as usize;
    let at = |s: f64, dd: f64| {
        let (p, _, _) = t.road_point(ri, s, dd);
        v3(p[0], road_y(t, ri, s, dd, p[0], p[1]) + PAINT_LIFT, p[1])
    };
    let w = LINE_W;
    for k in 0..n {
        let (sa, sb) = (
            s0 + (s1 - s0) * k as f64 / n as f64,
            s0 + (s1 - s0) * (k + 1) as f64 / n as f64,
        );
        let Some((sa, sb)) = outside(rects_at(t, ri, 0.5 * (sa + sb), rects), sa, sb, |s| t.road_point(ri, s, d).0) else { continue };
        let (pm, _, _) = t.road_point(ri, 0.5 * (sa + sb), d);
        if t.paint_hidden(ri, 0.5 * (sa + sb), true, pm[0], pm[1]) {
            continue;
        }
        let (a, b, c, e) = (
            at(sa, d - 0.5 * w),
            at(sb, d - 0.5 * w),
            at(sb, d + 0.5 * w),
            at(sa, d + 0.5 * w),
        );
        bld.quad(a, b, c, e, Some((a + c) / 2.0 - Vec3::Y));
    }
}

/// Direction arrows painted on a one-way street (direction of increasing s): one 8 m in
/// from the street's first end and every 35 m on, off junction patches where it can
/// (`arrow_stations`); 4 m long, draped on the street. Where the scene says so (`Road::arrows`).
fn oneway_arrows(tiles: &mut Tiles, t: &SceneTerrain, ri: usize, sh: &Shared) {
    for &s in sh.arrows[ri].get_or_init(|| arrow_stations(t, ri, sh.rects.all())) {
        let (c, _, _) = t.road_point(ri, s, 0.0);
        if !tiles.near(c[0], c[1], 4.0) {
            continue;
        }
        // (On the surface as driven: the street's, or a junction patch's.)
        let at = |u: f64, v: f64| {
            let (p, _, y) = t.road_point(ri, s + u, v);
            v3(
                p[0],
                t.level_height_bare(p[0], p[1], y + 0.5) + PAINT_LIFT,
                p[1],
            )
        };
        let bld = tiles.at(c[0], c[1], 1);
        bld.colour = PAINT;
        // Shaft (0.5 m pieces, so it follows the street's grade), then the head.
        for k in 0..5 {
            let (u0, u1) = (-2.0 + 0.5 * k as f64, -1.5 + 0.5 * k as f64);
            let (p, q, r, e) = (at(u0, -0.12), at(u1, -0.12), at(u1, 0.12), at(u0, 0.12));
            bld.quad(p, q, r, e, Some((p + r) / 2.0 - Vec3::Y));
        }
        let (h0, h1, h2) = (at(0.5, -0.45), at(2.0, 0.0), at(0.5, 0.45));
        bld.tri(h0, h1, h2, Some((h0 + h2) / 2.0 - Vec3::Y));
    }
}

/// Stations of the arrows on one-way street `ri` (see `oneway_arrows`): from the whole
/// street's first station (`SceneTerrain::piece`) every `ARROW_EVERY` m, 8 m in from either
/// end, each at the nearest clear station within 10 m (0.25 m steps: open, off the junction
/// rectangles `rects`, on the samples there are); a street under 18 m has one, at its
/// middle. Where the first finds no clear station (a street that starts, or lies whole, in
/// junctions), it stands on the stretch within those 10 m farthest from the patches'
/// borders, laid on the patch there: every one-way street shows its direction. Each is
/// found from the street round it alone, so two scene bricks holding it agree, and a whole
/// scene with them; two neighbours, each moved 10 m towards the other, still stand 15 m
/// apart.
pub(crate) fn arrow_stations(t: &SceneTerrain, ri: usize, rects: &[[f64; 4]]) -> Vec<f64> {
    const ARROW_EVERY: f64 = 35.0;
    let ss = t.samples(ri);
    let (Some(f), Some(l)) = (ss.first(), ss.last()) else {
        return Vec::new();
    };
    let a = t.piece(ri).s0;
    let b = t.piece(ri).s1;
    let at = |s: f64| ss.get(ss.partition_point(|q| q.s < s).min(ss.len() - 1));
    let clear = |s: f64| {
        s - 2.5 >= a
            && s + 2.5 <= b
            && s - 2.5 >= f.s
            && s + 2.5 <= l.s
            && [-2.5, -1.25, 0.0, 1.25, 2.5].iter().all(|&u| {
                let (p, _, _) = t.road_point(ri, s + u, 0.0);
                at(s + u).is_some_and(|q| q.flags & flags::CLOSED == 0) && !crate::junction_view::inside_any(rects, p[0], p[1])
            })
    };
    let wanted: Vec<f64> = if b - a < 18.0 {
        vec![0.5 * (a + b)]
    } else {
        let (k0, k1) = (((f.s - 10.0 - a - 8.0) / ARROW_EVERY).floor().max(0.0) as i64, ((l.s + 10.0 - a - 8.0) / ARROW_EVERY).ceil() as i64);
        (k0..=k1).map(|k| a + 8.0 + ARROW_EVERY * k as f64).filter(|&w| w <= b - 8.0).collect()
    };
    let first = if b - a < 18.0 { 0.5 * (a + b) } else { a + 8.0 };
    // (how far inside a patch the arrow at `s` lies at its least; none where it does not
    // fit on the open street)
    let inside = |s: f64| {
        let fits = s - 2.5 >= a.max(f.s) && s + 2.5 <= b.min(l.s);
        let free = |s: f64| {
            let (p, _, _) = t.road_point(ri, s, 0.0);
            let open = at(s).is_some_and(|q| q.flags & flags::CLOSED == 0);
            open.then(|| t.patch_sdf(p[0], p[1]).map_or(f64::INFINITY, |d| -d.1))
        };
        fits.then(|| Some(free(s - 2.5)?.min(free(s)?).min(free(s + 2.5)?))).flatten().map(|d| (s, d))
    };
    wanted
        .into_iter()
        .filter_map(|w| {
            let near = || (0..=40).flat_map(|k| [w + 0.25 * k as f64, w - 0.25 * k as f64]);
            near().find(|&s| clear(s)).or_else(|| {
                // (the nearest of equals)
                let best = near().filter_map(inside).fold(None, |m: Option<(f64, f64)>, x| if m.is_none_or(|m| x.1 > m.1) { Some(x) } else { m });
                (w == first).then(|| best.map(|b| b.0)).flatten()
            })
        })
        .collect()
}

/// Lane and edge markings, centre dashes, the hatched median.
fn paint(tiles: &mut Tiles, t: &SceneTerrain, ri: usize, rects: &[[f64; 4]]) {
    let ss = t.samples(ri);
    let owned = |s: f64, d: f64| {
        let (p, _, _) = t.road_point(ri, s, d);
        !left_to_other(t, ri, s, p, t.design_y(ri, s, d))
    };
    // (`SceneTerrain::junction_sections`: the tyres feel no paint where none is drawn)
    let jn = t.junction_sections(ri);
    for i in 0..ss.len() - 1 {
        let (a, b) = (&ss[i], &ss[i + 1]);
        if a.flags & flags::CLOSED != 0
            || b.flags & flags::CLOSED != 0
            || !tiles.near(a.p[0], a.p[1], 2.0)
        {
            continue;
        }
        let bld = tiles.at(a.p[0], a.p[1], 1);
        bld.colour = PAINT;
        let (s0, s1) = (a.s, b.s);
        // Edge lines (in a junction section only the outer edge of the carriageways'
        // union: no piece lying on another ribbon's asphalt).
        for (k, side, flag) in [
            (0usize, -1.0, flags::NO_EDGE_LEFT),
            (1, 1.0, flags::NO_EDGE_RIGHT),
        ] {
            if a.flags & flag == 0 {
                let d = side * (a.hw[k] - shoulder(a.hw[k]));
                if jn[i] {
                    stripe_outer(bld, t, rects, ri, s0, s1, d);
                } else {
                    stripe(bld, t, rects, ri, s0, s1, d, LINE_W, PAINT_LIFT);
                }
            }
        }
        if jn[i] {
            // No lane, centre or median lines where carriageways overlap.
            continue;
        }
        if a.median > 0.05 {
            for side in [-1.0, 1.0] {
                stripe(
                    bld,
                    t,
                    rects,
                    ri,
                    s0,
                    s1,
                    side * a.median,
                    LINE_W,
                    PAINT_LIFT,
                );
            }
        } else if a.flags & flags::NO_CENTRE == 0 {
            if a.flags & flags::SOLID_CENTRE != 0 {
                stripe(bld, t, rects, ri, s0, s1, 0.0, LINE_W, PAINT_LIFT);
            } else {
                // Dashes: the part of [s0, s1] inside a dash.
                let base = (s0 / DASH_PERIOD).floor() * DASH_PERIOD;
                for p0 in [base, base + DASH_PERIOD] {
                    let (lo, hi) = (s0.max(p0), s1.min(p0 + DASH));
                    if hi > lo + 0.01 {
                        stripe(bld, t, rects, ri, lo, hi, 0.0, LINE_W, PAINT_LIFT);
                    }
                }
            }
        }
    }
    // Hatching in the median: diagonal stripes every 5 m, 0.4 m wide. (A part's road: at
    // the whole road's stations, from its first; those off the part are other parts'.)
    let first = t.piece(ri).first as usize;
    let mut s = t.piece(ri).s0;
    let end = t.piece(ri).s1;
    while s < end - 10.0 {
        let w = s.round().max(0.0) as usize;
        if w < first || w - first >= ss.len() {
            s += 5.0;
            continue;
        }
        let i = w - first;
        let m = ss[i].median;
        if m > 0.6
            && ss[i].flags & flags::CLOSED == 0
            && !jn[i]
            && tiles.near(ss[i].p[0], ss[i].p[1], 2.0)
        {
            let n = (2.0 * m / 0.5).ceil() as usize;
            let len = 1.2 * m;
            let bld = tiles.at(ss[i].p[0], ss[i].p[1], 1);
            bld.colour = PAINT;
            for k in 0..n {
                let (u0, u1) = (k as f64 / n as f64, (k + 1) as f64 / n as f64);
                let (d0, d1) = (
                    -m + 0.15 + (2.0 * m - 0.3) * u0,
                    -m + 0.15 + (2.0 * m - 0.3) * u1,
                );
                let (sa, sb) = (s + len * u0, s + len * u1);
                if !owned(0.5 * (sa + sb), 0.5 * (d0 + d1)) {
                    continue;
                }
                let at = |ss_: f64, dd: f64| {
                    let (p, _, _) = t.road_point(ri, ss_, dd);
                    v3(p[0], road_y(t, ri, ss_, dd, p[0], p[1]) + PAINT_LIFT, p[1])
                };
                let (a, b, c, e) = (
                    at(sa - 0.25, d0),
                    at(sb - 0.25, d1),
                    at(sb + 0.25, d1),
                    at(sa + 0.25, d0),
                );
                if crate::junction_view::inside_any(
                    rects,
                    crate::meshes::wx((a.x + c.x) / 2.0),
                    crate::meshes::wz((a.z + c.z) / 2.0),
                ) {
                    continue;
                }
                bld.quad(a, b, c, e, Some((a + c) / 2.0 - Vec3::Y));
            }
        }
        s += 5.0;
    }
}

/// Repaired patches of asphalt (`Roughness::patches`): a slightly different tint.
fn repairs(tiles: &mut Tiles, t: &SceneTerrain, ri: usize, rects: &[[f64; 4]]) {
    for (k, rp) in t.roughness().patches(ri).iter().enumerate() {
        let (p, _, _) = t.road_point(ri, rp.s[0], 0.0);
        if !tiles.near(p[0], p[1], 2.0) {
            continue;
        }
        // None where the surface is shared (on or near a bridge, on another ribbon's
        // formation, in a junction patch): drawn at this ribbon's own design height, a
        // patch there floated over or sank under the surface drawn (another ribbon's, a
        // patch's) and showed as a lighter or darker rectangle.
        let shared = t
            .gaps(ri)
            .iter()
            .any(|g| rp.s[1] > g.s[0] - 15.0 && rp.s[0] < g.s[1] + 15.0)
            || {
                let mut s = rp.s[0];
                let mut hit = false;
                while s <= rp.s[1] + 1e-6 && !hit {
                    for d in [rp.d[0], rp.d[1], 0.5 * (rp.d[0] + rp.d[1])] {
                        let (q, _, _) = t.road_point(ri, s, d);
                        hit |= crate::junction_view::inside_any(rects, q[0], q[1])
                            || t.hits(q[0], q[1]).iter().flatten().any(|h| {
                                h.road != ri
                                    && h.beyond == 0.0
                                    && h.d.abs() <= h.lat.formation(h.d) + 1.0
                            });
                    }
                    s += 1.0;
                }
                hit
            };
        if shared {
            continue;
        }
        let bld = tiles.at(p[0], p[1], 1);
        let jit = hash(t.piece(ri).id as i64 + 31, k as i64);
        bld.colour = if rp.dz < 0.0 {
            shade(ASPHALT, 0.86 + 0.04 * jit)
        } else {
            shade([0.33, 0.33, 0.35, 1.0], 0.97 + 0.05 * jit)
        };
        let (d0, d1) = (rp.d[0].min(rp.d[1]), rp.d[0].max(rp.d[1]));
        // A full-width patch spans the road's widest section ([-half, half] over the whole
        // road): cut it to the local asphalt, metre by metre (beyond the edge the surface
        // extrapolated from the crossfall stands up out of the verge as a grey slab).
        let ss = t.samples(ri);
        // (counted from the whole road's first station and sample: a part's road starts
        // further on, `SceneTerrain::piece`)
        let (s_first, first) = (t.piece(ri).s0, t.piece(ri).first as usize);
        let mut s = rp.s[0];
        while s < rp.s[1] - 1e-6 {
            let s1 = (s.floor() + 1.0).min(rp.s[1]);
            let q = &ss[(((s - s_first).max(0.0) as usize).saturating_sub(first)).min(ss.len() - 1)];
            let (a, b) = (d0.max(-q.hw[0]), d1.min(q.hw[1]));
            if b > a + 0.05 {
                stripe(bld, t, rects, ri, s, s1, 0.5 * (a + b), b - a, 0.006);
            }
            s = s1;
        }
    }
}

/// Concrete barrier blocks with red / white panels across a closed road end.
fn barrier(tiles: &mut Tiles, pts: &[[f64; 3]]) {
    for (k, w) in pts.windows(2).enumerate() {
        let (a, b) = (v3(w[0][0], w[0][1], w[0][2]), v3(w[1][0], w[1][1], w[1][2]));
        let bld = tiles.at(w[0][0], w[0][2], 2);
        let d = b - a;
        let yaw = (-d.z).atan2(d.x);
        let c = (a + b) / 2.0;
        let len = d.with_y(0.0).length();
        bld.colour = [0.78, 0.77, 0.74, 1.0];
        bld.cuboid(
            c + Vec3::Y * 0.25,
            Vec3::new(0.5 * len, 0.30, 0.30),
            Quat::from_rotation_y(yaw),
        );
        bld.cuboid(
            c + Vec3::Y * 0.70,
            Vec3::new(0.5 * len, 0.16, 0.18),
            Quat::from_rotation_y(yaw),
        );
        bld.colour = if k % 2 == 0 {
            [0.85, 0.12, 0.10, 1.0]
        } else {
            [0.96, 0.96, 0.96, 1.0]
        };
        bld.cuboid(
            c + Vec3::Y * 1.05,
            Vec3::new(0.5 * len, 0.18, 0.03),
            Quat::from_rotation_y(yaw),
        );
        if k % 3 == 0 {
            bld.colour = POST;
            cylinder(bld, c + Vec3::Y * 0.85, Vec3::Y, 0.4, 0.04, 5);
        }
    }
}

/// Railway: ballast bank, concrete sleepers and two rails; the overhead line (the line is electrified at
/// 3 kV DC: OSM `electrified=contact_line`): a mast every 50 m beside the track, its
/// cantilever over the track and the contact wire.
/// Level crossing (Italian style, drawn only): the rails' heads and dark flangeway strips
/// inside them across the road, as its paint; on each road approach, where `Crossing::posts` finds room, a St Andrew's cross (white
/// boards edged red) on a post and a half barrier with its red-and-white boom raised; a
/// small relay cabin beside the track.
fn level_crossing(tiles: &mut Tiles, scene: &m7_scene::Scene, t: &SceneTerrain, c: &m7_scene::terrain::Crossing) {
    use m7_scene::ground::{RAIL_HALF_W, RAIL_OFF, XING_HOLD, XING_PIECE};
    use m7_scene::terrain::HUT;
    let bld = tiles.at(c.centre[0], c.centre[1], LAYER_THIN);
    // Over the road's asphalt (and within `XING_HOLD` of its edge) the rails are flush
    // with the road and felt as the road: the ground set leaves the bed out there. Their
    // heads and the dark flangeways inside them are drawn on the road as its paint is,
    // `PAINT_LIFT` over the road as drawn (drawn only, as paint is), in pieces of
    // `XING_PIECE` wholly in that reach.
    let on = |p: Vec3| {
        t.crossing_road(crate::meshes::wx(p.x), crate::meshes::wz(p.z), p.y as f64, XING_HOLD)
            .is_some()
    };
    let mark = |p: Vec3| {
        let y = t.level_height_bare(crate::meshes::wx(p.x), crate::meshes::wz(p.z), p.y as f64 + 0.5) + PAINT_LIFT;
        Vec3::new(p.x, y as f32, p.z)
    };
    for w in c.pts.windows(2) {
        let (a, b) = (v3(w[0][0], w[0][1], w[0][2]), v3(w[1][0], w[1][1], w[1][2]));
        let n = Vec3::new(-(b - a).z, 0.0, (b - a).x).normalize_or_zero();
        let k = ((b - a).length() / XING_PIECE as f32).ceil().max(1.0) as usize;
        for j in 0..k {
            let (p, q) = (
                a + (b - a) * (j as f32 / k as f32),
                a + (b - a) * ((j + 1) as f32 / k as f32),
            );
            for sd in [-1.0f32, 1.0] {
                // (inside face of the head, its outside face, the flangeway's inner edge)
                let (fi, fo) = (
                    (RAIL_OFF - RAIL_HALF_W) as f32,
                    (RAIL_OFF + RAIL_HALF_W) as f32,
                );
                let fw = fi - FLANGEWAY;
                for (lo, hi, colour) in [(fw, fi, [0.10, 0.10, 0.10, 1.0]), (fi, fo, RAIL_RGB)] {
                    let (i, o) = (n * sd * lo, n * sd * hi);
                    let cs = [p + i, q + i, q + o, p + o];
                    if !cs.iter().all(|&v| on(v)) {
                        continue;
                    }
                    bld.colour = colour;
                    bld.quad(
                        mark(cs[0]),
                        mark(cs[1]),
                        mark(cs[2]),
                        mark(cs[3]),
                        // (facing up: the hint is the point the face looks away from)
                        Some(p - Vec3::Y * 5.0),
                    );
                }
            }
        }
    }
    let td = c.along();
    let ground = |p: [f64; 2]| t.height_at_bare(p[0], p[1]);
    for [gate, boards] in c.posts(t, scene).into_iter().flatten() {
        // (across the road from it to the post, and towards the traffic that comes)
        let across = |q: &m7_scene::terrain::Stand| Vec3::new(q.out[0] as f32, 0.0, q.out[1] as f32);
        let out = across(&boards);
        let yaw = Quat::from_rotation_arc(Vec3::X, out);
        let from = Vec3::new((boards.at[0] - c.centre[0]) as f32, 0.0, (boards.at[1] - c.centre[1]) as f32);
        let face = Vec3::new(-out.z, 0.0, out.x);
        let face = if face.dot(from) < 0.0 { -face } else { face };
        // St Andrew's cross.
        let p = boards.at;
        let g = ground(p) as f32;
        let base = v3(p[0], g as f64, p[1]);
        bld.colour = [0.55, 0.56, 0.56, 1.0];
        bld.cuboid(base + Vec3::Y * 1.25, Vec3::new(0.05, 1.25, 0.05), yaw);
        for k in [-1.0f32, 1.0] {
            let rot = Quat::from_axis_angle(face, k * std::f32::consts::FRAC_PI_4) * yaw;
            let c0 = base + Vec3::Y * 2.25 + face * 0.06;
            bld.colour = [0.78, 0.10, 0.10, 1.0];
            bld.cuboid(c0, Vec3::new(0.62, 0.10, 0.015), rot);
            bld.colour = [0.93, 0.93, 0.91, 1.0];
            bld.cuboid(c0, Vec3::new(0.57, 0.06, 0.025), rot);
        }
        // Half barrier: cabinet and the raised boom (striped), leaning back a little.
        let (q, right) = (gate.at, across(&gate));
        let yaw = Quat::from_rotation_arc(Vec3::X, right);
        let gq = ground(q) as f32;
        let bq = v3(q[0], gq as f64, q[1]);
        bld.colour = [0.62, 0.63, 0.60, 1.0];
        bld.cuboid(bq + Vec3::Y * 0.55, Vec3::new(0.22, 0.55, 0.22), yaw);
        let len = (gate.half + 0.4) as f32;
        let segs = 6;
        let tilt = Quat::from_axis_angle(
            right.cross(Vec3::Y).normalize_or_zero(),
            0.08,
        );
        for k in 0..segs {
            bld.colour = if k % 2 == 0 {
                [0.80, 0.12, 0.10, 1.0]
            } else {
                [0.94, 0.94, 0.92, 1.0]
            };
            let h0 = 1.0 + len * (k as f32 + 0.5) / segs as f32;
            bld.cuboid(
                bq + tilt * (Vec3::Y * h0) + Vec3::Y * 0.0,
                Vec3::new(0.05, 0.5 * len / segs as f32, 0.05),
                tilt * yaw,
            );
        }
    }
    let Some(p) = c.hut(t, scene) else { return };
    // Relay cabin beside the track.
    let g = ground(p) as f32;
    let rot = Quat::from_rotation_arc(Vec3::X, Vec3::new(td[0] as f32, 0.0, td[1] as f32));
    let base = v3(p[0], g as f64, p[1]);
    bld.colour = [0.80, 0.74, 0.62, 1.0];
    bld.cuboid(base + Vec3::Y * 1.1, Vec3::new(1.1, 1.1, 0.8), rot);
    bld.colour = [0.45, 0.44, 0.42, 1.0];
    bld.cuboid(base + Vec3::Y * 2.27, Vec3::new(HUT[0] as f32, 0.07, HUT[1] as f32), rot);
}

/// The railway's bridge decks (girder, arch and street decks) in plan: centre line and
/// half width (`m7_scene::ground::rail_decks`).
pub(crate) fn rail_decks(scene: &m7_scene::Scene) -> Vec<(Vec<[f64; 2]>, f64)> {
    m7_scene::ground::rail_decks(scene)
}

/// Whether (x, z) lies on one of the railway's bridge decks (`rail_decks`, 1 m margin
/// across, not past its ends).
pub(crate) fn on_rail_deck(decks: &[(Vec<[f64; 2]>, f64)], x: f64, z: f64) -> bool {
    m7_scene::ground::on_rail_deck(decks, x, z)
}

/// The railway bank's side on side `sd` of the part a-b of a segment off the decks (`ma`,
/// `mb` the offset vectors of its cross-sections there, `m7_scene::ground::miters`), as
/// the ground set has it (`m7_scene::ground::bank`): from the bank's foot (2.6 m out,
/// 0.3 m under the bed) down to 0.5 m under the lowest drawn ground at the foot and 3.5 m
/// out (at least 0.6 m); `None` on a bridge deck (the deck carries the track) or over
/// ground more than 15 m down (an unmodelled structure). Its top at a and b, then its
/// bottom at b and a.
pub(crate) fn rail_skirt(
    t: &SceneTerrain,
    decks: &[(Vec<[f64; 2]>, f64)],
    a: Vec3,
    b: Vec3,
    ma: [f64; 2],
    mb: [f64; 2],
    sd: f32,
) -> Option<[Vec3; 4]> {
    let p = |v: Vec3| [crate::meshes::wx(v.x), v.y as f64, crate::meshes::wz(v.z)];
    let q = m7_scene::ground::bank(
        &|x, z| t.ground_at(x, z),
        decks,
        p(a),
        p(b),
        ma,
        mb,
        sd as f64,
    )?;
    Some(q.map(|r| v3(r[0], r[1], r[2])))
}

/// The railway's masts: per mast its foot point on the bed's line (`c`) and the unit
/// normal towards its side; the pole stands 2.4 m out from 0.5 m under the bed (into the
/// ballast bank's slope) to 7 m over it. `on_road`: whether a place at a height lies on a
/// road or beside it; a mast due there stands up to 14 m on or back instead.
pub(crate) fn rail_masts(pts: &[[f64; 3]], stations: &[[f64; 2]], on_road: impl Fn([f64; 2], f64) -> bool) -> Vec<(Vec3, Vec3, Vec3)> {
    const SPAN: f64 = 50.0;
    let len = |w: &[[f64; 3]]| (w[1][0] - w[0][0]).hypot(w[1][2] - w[0][2]);
    let at = |s: f64| {
        let mut acc = 0.0;
        let w = pts.windows(2).find(|w| {
            acc += len(w);
            len(w) > 1e-6 && s <= acc
        })?;
        let f = ((s - (acc - len(w))) / len(w)) as f32;
        let (a, b) = (v3(w[0][0], w[0][1], w[0][2]), v3(w[1][0], w[1][1], w[1][2]));
        let dir = (b - a).with_y(0.0).normalize_or_zero();
        (f >= 0.0).then_some((a + (b - a) * f, Vec3::new(-dir.z, 0.0, dir.x), dir))
    };
    let plan = |p: Vec3| [crate::meshes::wx(p.x), crate::meshes::wz(p.z)];
    let all = pts.windows(2).map(len).sum::<f64>();
    let due = (0..).map(|k| (k as f64 + 0.5) * SPAN).take_while(|s| *s <= all);
    let stands = |s: f64| {
        let near = (0..15).map(|k| ((k + 1) / 2) as f64 * if k % 2 == 0 { 2.0 } else { -2.0 });
        near.filter_map(|by| at(s + by)).find(|(c, n, _)| !on_road(plan(*c + *n * 2.4), c.y as f64))
    };
    let clear = |m: &(Vec3, Vec3, Vec3)| {
        let c = plan(m.0);
        !stations.iter().any(|q| (q[0] - c[0]).hypot(q[1] - c[1]) < crate::structures_view::STATION_REACH)
    };
    due.filter_map(stands).filter(clear).collect()
}

/// Whether a place lies within half a metre of a road that runs at about height `y` there.
pub(crate) fn beside_road(t: &SceneTerrain, p: [f64; 2], y: f64) -> bool {
    t.formation_gap(p[0], p[1]) < 0.5 && (t.level_height_bare(p[0], p[1], y + 1.5) - y).abs() < 1.5
}

#[cfg(test)]
mod mast_tests {
    /// Masts stand 50 m apart; one that a road is in the way of stands before or after it.
    #[test]
    fn no_mast_stands_in_a_road() {
        let track: Vec<[f64; 3]> = (0..=100).map(|i| [2.0 * i as f64, 5.0, 0.0]).collect();
        let x = |road: [f64; 2]| -> Vec<i32> {
            super::rail_masts(&track, &[], |p, _| (road[0]..road[1]).contains(&p[0])).iter().map(|m| crate::meshes::wx(m.0.x).round() as i32).collect()
        };
        assert_eq!(x([0.0, 0.0]), [25, 75, 125, 175]);
        assert_eq!(x([70.0, 78.0]), [25, 79, 125, 175]);
        assert_eq!(x([74.0, 85.0]), [25, 73, 125, 175]);
    }
}

/// The track's masts every 50 m (none within `STATION_REACH` of a station in `stations`:
/// portal gantries there, `structures_view::station`), its contact wire, and the cross
/// walls closing the bank where its sides stop at a bridge deck. The bed itself (ballast,
/// the bank's sides, sleepers, rails) is the ground set's (`ground_set`).
fn railway(
    tiles: &mut Tiles,
    t: &SceneTerrain,
    pts: &[[f64; 3]],
    stations: &[[f64; 2]],
    decks: &[(Vec<[f64; 2]>, f64)],
) {
    for (c, n, dir) in rail_masts(pts, stations, |p, y| beside_road(t, p, y)) {
        let bld = tiles.at(crate::meshes::wx(c.x), crate::meshes::wz(c.z), 2);
        let rot = Quat::from_rotation_arc(Vec3::X, dir);
        // Mast (a grey steel pole), its foot in the ballast shoulder (the bank's slope lies
        // 0.16 m under the bed 2.4 m out: the pole had stood over it).
        bld.colour = [0.46, 0.47, 0.46, 1.0];
        let foot = c + n * 2.4;
        bld.cuboid(foot + Vec3::Y * 3.25, Vec3::new(0.12, 3.75, 0.12), rot);
        // Cantilever to over the track, and the dropper bracket.
        bld.cuboid(
            c + n * 1.25 + Vec3::Y * 6.6,
            Vec3::new(0.04, 0.04, 1.2),
            rot,
        );
        bld.cuboid(
            c + n * 0.1 + Vec3::Y * 6.15,
            Vec3::new(0.03, 0.45, 0.03),
            rot,
        );
    }
    for w in pts.windows(2) {
        // Contact wire, 5.6 m above the rails: a thin dark strip, one face each way, tilted
        // 45 degrees across the track (4 cm across and 4 cm high). Flat, it was seen edge on
        // from anywhere near its height, the usual view of it from the road some way off:
        // well under a pixel wide, drawn as a dotted line.
        let (a, b) = (v3(w[0][0], w[0][1], w[0][2]), v3(w[1][0], w[1][1], w[1][2]));
        let dir = (b - a).with_y(0.0).normalize_or_zero();
        let n = Vec3::new(-dir.z, 0.0, dir.x);
        let bld = tiles.at(w[0][0], w[0][2], LAYER_THIN);
        bld.colour = [0.20, 0.21, 0.20, 1.0];
        let h = Vec3::Y * 6.05;
        let e = (n + Vec3::Y) * 0.02;
        let side = n - Vec3::Y;
        for k in [-1.0f32, 1.0] {
            bld.quad(
                a + h - e,
                b + h - e,
                b + h + e,
                a + h + e,
                Some(a + h + side * k),
            );
        }
    }
    // Where the bank's sides stop (at a bridge deck, `m7_scene::ground::bank`), a cross
    // wall closing the bank between them: through the gap the far side showed its back
    // (survey shot deck91_e1a). (`low`: the sides are not drawn, nor the walls.)
    // (per segment: whether it has a bank's side on either side)
    let m = m7_scene::ground::miters(pts);
    let mut skirted_before: Option<bool> = None;
    for (k, w) in pts.windows(2).enumerate() {
        let (a, b) = (v3(w[0][0], w[0][1], w[0][2]), v3(w[1][0], w[1][1], w[1][2]));
        let dir = (b - a).with_y(0.0).normalize_or_zero();
        let n = Vec3::new(-dir.z, 0.0, dir.x);
        // (a segment running onto a deck: its bank on the part off the deck, to 5 cm from
        // the deck's reach, `m7_scene::ground::bank_span`)
        let span = m7_scene::ground::bank_span(decks, w[0], w[1]);
        let cut = span.and_then(|(f0, _, c)| {
            c.map(|f| {
                let c = a + (b - a) * f as f32;
                if f0 > 0.0 {
                    (c, b)
                } else {
                    (c, a)
                }
            })
        });
        let has = !low_geometry()
            && span.is_some_and(|(f0, f1, _)| {
                let l = |f: f64| {
                    [
                        m[k][0] + (m[k + 1][0] - m[k][0]) * f,
                        m[k][1] + (m[k + 1][1] - m[k][1]) * f,
                    ]
                };
                let (pa, pb) = (a + (b - a) * f0 as f32, a + (b - a) * f1 as f32);
                [-1.0f32, 1.0]
                    .iter()
                    .any(|&sd| rail_skirt(t, decks, pa, pb, l(f0), l(f1), sd).is_some())
            });
        let on_b = on_rail_deck(decks, w[1][0], w[1][2]);
        let cap = match cut {
            Some((c, away)) if has => Some((c, away)),
            Some(_) => None,
            None if skirted_before.is_some_and(|h| h != has) => Some((
                a,
                if has {
                    b
                } else {
                    pts.get(k.wrapping_sub(1))
                        .map_or(a - dir, |q| v3(q[0], q[1], q[2]))
                },
            )),
            None => None,
        };
        if let Some((c, away)) = cap {
            let bld = tiles.at(w[0][0], w[0][2], 2);
            let bottom = |p: Vec3| t.ground_at(crate::meshes::wx(p.x), crate::meshes::wz(p.z)) as f32 - 0.5;
            let (l, r) = (c - n * 2.6 - Vec3::Y * 0.3, c + n * 2.6 - Vec3::Y * 0.3);
            let lo = bottom(l).min(bottom(r)).min(bottom(c));
            if lo < l.y {
                bld.colour = BALLAST_RGB;
                bld.quad(l, r, r.with_y(lo), l.with_y(lo), Some(away));
                // (a slab 0.1 m thick: its back face 0.1 m towards the sides, facing them -
                // from under the bank on that side the single face showed its back, survey
                // shots rail0_000b and road95_00005_chase)
                let o = (away - c).with_y(0.0).normalize_or_zero() * 0.1;
                let (l2, r2) = (l + o, r + o);
                bld.quad(l2, r2, r2.with_y(lo), l2.with_y(lo), Some(c - o * 10.0));
                // (and its bottom edge and both ends closed: open ends showed the slab's
                // inside past the end of a bank side, a slit beside Via Cesare Battisti's
                // bridge, whose deck is 0.24 m off the track's centre there)
                bld.quad(
                    l.with_y(lo),
                    r.with_y(lo),
                    r2.with_y(lo),
                    l2.with_y(lo),
                    Some((l + r2) * 0.5),
                );
                let mid = (l + r2) * 0.5;
                bld.quad(l, l2, l2.with_y(lo), l.with_y(lo), Some(mid.with_y(0.5 * (l.y + lo))));
                bld.quad(r, r2, r2.with_y(lo), r.with_y(lo), Some(mid.with_y(0.5 * (r.y + lo))));
            }
        }
        skirted_before = Some(if cut.is_some() { !on_b && has } else { has });
    }
}

/// The railway's ballast, the bank's colour.
pub(crate) const BALLAST_RGB: [f32; 4] = [0.56, 0.51, 0.46, 1.0];
/// The concrete sleepers' colour.
pub(crate) const SLEEPER_RGB: [f32; 4] = [0.52, 0.50, 0.47, 1.0];
/// The rails' colour.
pub(crate) const RAIL_RGB: [f32; 4] = [0.30, 0.28, 0.27, 1.0];
/// Width of the dark flangeway drawn inside each rail's head across a level crossing [m]
/// (the old picture's figure, kept; flagged: a real flangeway is about 7 cm).
const FLANGEWAY: f32 = 0.08;

/// The ground set's triangles (`m7_scene::ground`, the very ones the wheels feel) that
/// chunk `key` draws (`own`). The railway's bed: ballast, the bank's sides and rails on
/// layer 2, the concrete sleepers on layer 6 (drawn to 350 m); `low` leaves out the bank's
/// sides (as it left out the skirts) and the sleepers' side ramps: what is left lies on or
/// under the felt bed, never over it. Station platforms on layer 2
/// (`structures_view::platform_colour`); railway bridge decks' tops between the parapets on
/// the structures' layer (`structures_view::deck_colour`), the fills behind their ends on
/// layer 2 as the bed (top in the ballast's colour, sides as the bank's, not on `low`);
/// the earth behind walls that hold ground on the walls' layer, shaded per wall segment as
/// before (`scenery_view::earth_colour`; on every geometry setting: it is the ground felt
/// there). The wall's top band, felt with the earth, is the wall's own mesh's
/// (`scenery_view::wall_mesh`, under its coping).
fn ground_set(tiles: &mut Tiles, t: &SceneTerrain, geo: &m7_scene::geo::Georef, key: (i32, i32)) {
    use m7_scene::ground::Part;
    let Some(g) = t.ground_chunk(key) else { return };
    let low = low_geometry();
    // (each wall's look key, `scenery_view::wall_key`, once per wall)
    let mut keys: std::collections::HashMap<usize, i64> = std::collections::HashMap::new();
    let mut key_of = |wi: usize, w: &m7_scene::format::Wall| {
        *keys.entry(wi).or_insert_with(|| crate::scenery_view::wall_key(w, geo))
    };
    for (j, tri) in g.tris().iter().enumerate().filter(|(_, tri)| tri.own) {
        let [a, b, c] = tri.p.map(|q| v3(q[0], q[1], q[2]));
        let (layer, colour) = match tri.part {
            Part::Ballast => (2, BALLAST_RGB),
            Part::Bank if low => continue,
            Part::Bank => (2, BALLAST_RGB),
            Part::Sleeper => {
                if low && (b - a).cross(c - a).normalize_or_zero().y.abs() < 0.5 {
                    continue;
                }
                (6, SLEEPER_RGB)
            }
            Part::Rail => (2, RAIL_RGB),
            Part::Platform(f) => (2, crate::structures_view::platform_colour(f)),
            Part::Deck { arch } => (
                crate::structures_view::LAYER_SCENERY,
                crate::structures_view::deck_colour(arch),
            ),
            Part::Level { asphalt } => (crate::structures_view::LAYER_SCENERY, crate::structures_view::level_colour(asphalt)),
            // (the fill behind a deck's end as the bed's formation: its top in the
            // ballast's colour, its sides as the bank's, not on `low`)
            Part::DeckEnd { side: true } if low => continue,
            Part::DeckEnd { .. } => (2, BALLAST_RGB),
            Part::Fill => {
                let (Some((w, i)), Some((wi, _))) = (drawn_earth(t, g, j), g.fill_source(j)) else {
                    continue;
                };
                (
                    crate::scenery_view::LAYER_WALLS,
                    crate::scenery_view::earth_colour(key_of(wi, w), i),
                )
            }
            Part::WallTop => continue,
        };
        // (filed where its source starts, as the walls' own meshes are: a scene brick draws
        // the cells inside it and holds what starts there)
        let at = g.anchor(j).expect("a built chunk set's triangles have their source's place");
        let bld = tiles.at(at[0], at[1], layer);
        bld.colour = colour;
        // (every triangle of the set faces upwards: its ramps outwards and up)
        bld.tri(a, b, c, Some((a + b + c) / 3.0 - Vec3::Y));
    }
}

/// Whether triangle `j` of chunk set `g` is earth behind a wall as the picture draws it
/// (`ground_set`, in the chunk that owns it): a `Part::Fill` triangle whose wall holds
/// ground, with that wall and segment (the earth's shade). The one rule for the earth drawn
/// and the earth the minor roads' strip lies on (`MinorEarth`).
fn drawn_earth<'a>(
    t: &'a SceneTerrain,
    g: &m7_scene::ground::GroundChunk,
    j: usize,
) -> Option<(&'a m7_scene::format::Wall, usize)> {
    if g.tris()[j].part != m7_scene::ground::Part::Fill {
        return None;
    }
    let (wi, i) = g.fill_source(j)?;
    Some((t.ground_sets().fill_wall(wi)?, i))
}

/// Minor road or track: a 4 m strip laid on the top ground as drawn (drawn only: the
/// wheels feel the ground under it). Each segment drawn (`minor_drawn`) is cut along the
/// model's 2 m ground lattice and its diagonals (`minor_strip`), so that every piece lies
/// within one triangle of the terrain mesh, and is laid on that triangle `PAINT_LIFT` over
/// it (`minor_ground`, on every setting), on `LAYER_MINOR`. Where the earth behind a wall
/// (`MinorEarth`) is drawn over that triangle, the part of the piece the earth is over is
/// laid on the earth as well, on `LAYER_MINOR_EARTH`, which is drawn as far as the earth
/// is: up close the strip on the terrain lies hidden under the earth, and beyond the
/// earth's range the strip on the terrain shows, on the terrain drawn there. A segment
/// belongs to the chunk its start lies in.
pub(crate) fn minor_road(
    tiles: &mut Tiles,
    t: &SceneTerrain,
    sh: &Shared,
    ground: &ChunkGround,
    earth: &MinorEarth,
    pts: &[[f64; 3]],
) {
    for w in pts.windows(2) {
        let (a, b) = ([w[0][0], w[0][2]], [w[1][0], w[1][2]]);
        // (the other chunks the line crosses would build the segment only to drop it)
        if !tiles.near(a[0], a[1], 0.0) || !minor_drawn(t, a, b) {
            continue;
        }
        let colour = [0.47, 0.46, 0.45, 1.0];
        minor_strip(
            a,
            b,
            &|x, z, at| minor_ground(t, sh, ground, x, z, at),
            earth,
            &mut |p, nrm, on_earth| {
                if !on_earth && minor_hangs(t, sh, ground, &p) {
                    return;
                }
                // (`MeshBuilder::tri` facing up, with the normal of the triangle the piece
                // lies on, worked out the same way for every piece on it: `build_chunk`
                // shares their corners)
                let layer = if on_earth {
                    LAYER_MINOR_EARTH
                } else {
                    LAYER_MINOR
                };
                // (a piece goes with the brick it lies in: it is laid on that ground)
                let at = tiles.beside(a, [0, 2].map(|k| (p[0][k] + p[1][k] + p[2][k]) / 3.0));
                let bld = tiles.at(at[0], at[1], layer);
                let [p0, mut p1, mut p2] = p.map(|q| v3(q[0], q[1], q[2]));
                let n = (p1 - p0).cross(p2 - p0);
                if n.length_squared() < 1e-14 {
                    return;
                }
                if n.y < 0.0 {
                    std::mem::swap(&mut p1, &mut p2);
                }
                let nrm = Vec3::new(nrm[0] as f32, nrm[1] as f32, nrm[2] as f32);
                for q in [p0, p1, p2] {
                    bld.pos.push(q.into());
                    bld.nor.push(nrm.into());
                    bld.col.push(colour);
                }
            },
        );
    }
}

/// Whether the minor road's segment from `a` to `b` (plan) is drawn: not a point, and not
/// across or next to the scene's roads (they own that ground: within 3 m of a formation,
/// checked every metre along the segment, not only at its ends).
pub(crate) fn minor_drawn(t: &SceneTerrain, a: [f64; 2], b: [f64; 2]) -> bool {
    let len = (b[0] - a[0]).hypot(b[1] - a[1]);
    if len < 1e-6 {
        return false;
    }
    let k = len.ceil() as usize;
    !(0..=k).any(|i| {
        let f = i as f64 / k as f64;
        t.formation_gap(a[0] + f * (b[0] - a[0]), a[1] + f * (b[1] - a[1])) < 3.0
    })
}

/// How far past a minor road's segment its strip reaches in plan [m]: its half width, 2 m,
/// and 1 m more (a box that holds the strip whole).
pub(crate) const MINOR_REACH: f64 = 3.0;

/// One triangle of the earth behind walls as the minor roads' strip lies on it: its
/// corners counter-clockwise in plan, its plane as y = c0 + cx x + cz z, its upward unit
/// normal, its plan box [x0, x1, z0, z1] (and, for the tests, its corners as drawn, world
/// x, y, z).
pub(crate) struct EarthTri {
    p: [[f64; 2]; 3],
    c: [f64; 3],
    nrm: [f64; 3],
    bb: [f64; 4],
    #[cfg(test)]
    pub(crate) tri: [[f64; 3]; 3],
}

impl EarthTri {
    /// `q` as the strip lies on it; `None` for a triangle standing on edge in plan, which
    /// has no height over it (the set leaves those out already, `ground::fill_tris`; this
    /// is a guard).
    fn new(q: [[f64; 3]; 3]) -> Option<EarthTri> {
        let (e1, e2) = (
            [q[1][0] - q[0][0], q[1][1] - q[0][1], q[1][2] - q[0][2]],
            [q[2][0] - q[0][0], q[2][1] - q[0][1], q[2][2] - q[0][2]],
        );
        // (the normal e1 x e2; its y is minus the plan determinant)
        let mut n = [
            e1[1] * e2[2] - e1[2] * e2[1],
            e1[2] * e2[0] - e1[0] * e2[2],
            e1[0] * e2[1] - e1[1] * e2[0],
        ];
        if n[1].abs() < 1e-12 {
            return None;
        }
        if n[1] < 0.0 {
            n = n.map(|v| -v);
        }
        let l = (n[0] * n[0] + n[1] * n[1] + n[2] * n[2]).sqrt();
        let c = [
            q[0][1] + (n[0] * q[0][0] + n[2] * q[0][2]) / n[1],
            -n[0] / n[1],
            -n[2] / n[1],
        ];
        let mut p = q.map(|v| [v[0], v[2]]);
        if minor_area(&p) < 0.0 {
            p.swap(1, 2);
        }
        let bb = [
            p.iter().map(|v| v[0]).fold(f64::INFINITY, f64::min),
            p.iter().map(|v| v[0]).fold(f64::NEG_INFINITY, f64::max),
            p.iter().map(|v| v[1]).fold(f64::INFINITY, f64::min),
            p.iter().map(|v| v[1]).fold(f64::NEG_INFINITY, f64::max),
        ];
        Some(EarthTri {
            p,
            c,
            nrm: n.map(|v| v / l),
            bb,
            #[cfg(test)]
            tri: q,
        })
    }

    /// The height of its plane over (x, z).
    #[inline]
    pub(crate) fn y(&self, p: [f64; 2]) -> f64 {
        self.c[0] + self.c[1] * p[0] + self.c[2] * p[1]
    }

    /// Its edges in plan, counter-clockwise, each with its outward unit normal.
    #[cfg(test)]
    pub(crate) fn edges(&self) -> [([f64; 2], [f64; 2], [f64; 2]); 3] {
        std::array::from_fn(|j| {
            let (u, w) = (self.p[j], self.p[(j + 1) % 3]);
            let l = (w[0] - u[0]).hypot(w[1] - u[1]);
            (u, w, [(w[1] - u[1]) / l, -(w[0] - u[0]) / l])
        })
    }

    /// Whether (x, z) lies on it in plan, within `eps` [m] of its edges.
    #[cfg(test)]
    pub(crate) fn contains(&self, q: [f64; 2], eps: f64) -> bool {
        self.edges()
            .iter()
            .all(|(u, _, n)| (q[0] - u[0]) * n[0] + (q[1] - u[1]) * n[1] <= eps)
    }
}

/// The earth behind walls as drawn (`drawn_earth`: the very triangles `ground_set` draws,
/// on every setting) over a box in plan, gathered once for the minor roads of a chunk
/// (`build_chunk`), indexed by the model's 2 m lattice cells their plan boxes cover. Each
/// triangle once: a triangle is listed in every chunk of the set it reaches, and kept once
/// here (by its bits). The wall's top band (`Part::WallTop`) is not among them: the wall's
/// own mesh draws it, and the strip follows the earth up to the wall.
#[derive(Default)]
pub(crate) struct MinorEarth {
    pub(crate) tris: Vec<EarthTri>,
    cells: std::collections::HashMap<(i64, i64), Vec<u32>>,
}

impl MinorEarth {
    /// The earth whose plan box meets `bb` ([x0, x1, z0, z1]).
    pub(crate) fn over(t: &SceneTerrain, bb: [f64; 4]) -> MinorEarth {
        use m7_scene::ground::key_of;
        use m7_scene::terrain::MESH_CELL;
        let (k0, k1) = (key_of(bb[0], bb[2]), key_of(bb[1], bb[3]));
        let mut seen = std::collections::HashSet::new();
        let mut out = MinorEarth::default();
        for kz in k0.1..=k1.1 {
            for kx in k0.0..=k1.0 {
                let Some(g) = t.ground_chunk((kx, kz)) else {
                    continue;
                };
                for j in g.earth_start()..g.tris().len() {
                    if drawn_earth(t, g, j).is_none() {
                        continue;
                    }
                    let q = g.tris()[j].p;
                    let Some(e) = EarthTri::new(q) else { continue };
                    if e.bb[1] < bb[0] || e.bb[0] > bb[1] || e.bb[3] < bb[2] || e.bb[2] > bb[3] {
                        continue;
                    }
                    if !seen.insert(q.map(|v| v.map(f64::to_bits))) {
                        continue;
                    }
                    let n = out.tris.len() as u32;
                    let cell = |v: f64| (v / MESH_CELL).floor() as i64;
                    for i in cell(e.bb[0])..=cell(e.bb[1]) {
                        for k in cell(e.bb[2])..=cell(e.bb[3]) {
                            out.cells.entry((i, k)).or_default().push(n);
                        }
                    }
                    out.tris.push(e);
                }
            }
        }
        out
    }

    /// The triangles whose plan box covers lattice cell (i, k).
    #[inline]
    fn in_cell(&self, i: i64, k: i64) -> &[u32] {
        self.cells.get(&(i, k)).map_or(&[], |v| v.as_slice())
    }

    /// The triangles whose plan box covers the lattice cell of (x, z).
    #[cfg(test)]
    pub(crate) fn near(&self, x: f64, z: f64) -> impl Iterator<Item = &EarthTri> {
        use m7_scene::terrain::MESH_CELL;
        self.in_cell(
            (x / MESH_CELL).floor() as i64,
            (z / MESH_CELL).floor() as i64,
        )
        .iter()
        .map(|&n| &self.tris[n as usize])
    }
}

/// The height a minor road's strip is laid at (less its lift): the terrain as drawn, at
/// (x, z) on the triangle of the terrain mesh that holds the lattice triangle the strip's
/// piece lies on (`at`, that lattice triangle's centroid): the terrain piece (32 m) is the
/// one `at` lies in, and its resolution decides the triangle (`ChunkGround::surface` picks
/// the piece by (x, z) itself, the next one for a corner on a piece's far border, whose
/// triangle there differs where the two pieces' resolutions do). On every setting:
/// `low`'s coarser, lowered terrain is what it draws there.
pub(crate) fn minor_ground(
    t: &SceneTerrain,
    sh: &Shared,
    ground: &ChunkGround,
    x: f64,
    z: f64,
    at: [f64; 2],
) -> f64 {
    let (ax, az) = (
        (at[0] / PIECE).floor() * PIECE,
        (at[1] / PIECE).floor() * PIECE,
    );
    let res = match ground.lod(ax, az) {
        Some(l) => l.res,
        None => piece_res(t, sh, ax, az),
    };
    on_cell(x, z, res, |a, b| ground.drawn_y(t, sh, a, b)).0
}

/// Whether a piece of a minor road's strip lies on a terrain triangle that is left out
/// (`terrain_mesh`: across a tunnel's portal face, where the headwall and its wings stand):
/// nothing would carry it, and it would hang over the tunnel's mouth.
pub(crate) fn minor_hangs(t: &SceneTerrain, sh: &Shared, ground: &ChunkGround, p: &[[f64; 3]; 3]) -> bool {
    let [x, z] = [0, 2].map(|i| (p[0][i] + p[1][i] + p[2][i]) / 3.0);
    if !near_portal(sh, x, z) {
        return false;
    }
    let (ax, az) = ((x / PIECE).floor() * PIECE, (z / PIECE).floor() * PIECE);
    let res = ground.lod(ax, az).map_or_else(|| piece_res(t, sh, ax, az), |l| l.res);
    let (cx, cz) = ((x / res).floor() * res, (z / res).floor() * res);
    let side = if x - cx >= z - cz { [cx + res, cz] } else { [cx, cz + res] };
    let tags = [[cx, cz], side, [cx + res, cz + res]].map(|q| sh.portals.tag(t, q[0], q[1]));
    tags.contains(&0) && (tags.contains(&-1) || tags.contains(&1))
}

/// The 4 m strip of a minor road's segment from `a` to `b` (plan), as triangles in the
/// world (x, y, z): the strip cut by the lines of the model's ground lattice
/// (`m7_scene::terrain::MESH_CELL`, 2 m, anchored at world (0, 0)) and each cell's
/// diagonal from its low corner to its high one (the split of `SceneTerrain::natural` and
/// of the terrain mesh, whose coarser pieces, 4 to 16 m on the same anchor and split, are
/// made of whole lattice triangles), each piece's corners at `height` (the drawn
/// terrain's, asked with the centroid of the lattice triangle the piece lies on) plus
/// `PAINT_LIFT`: so each piece lies on one triangle of the terrain mesh, lifted. A plain grid without the diagonals would leave the strip's pieces folded
/// across the terrain's triangles, over and under them on slopes. Each triangle comes with
/// the upward unit normal of the lattice triangle it lies on (from `height` at that
/// triangle's corners), and `false`: on the terrain.
///
/// Where a triangle of `earth` (the earth behind walls, `MinorEarth`) is over the terrain
/// triangle's plane in part of a piece, the piece is also cut by that earth triangle's
/// three edges and by the line where its plane meets the terrain's (both planes are linear
/// in x, z, so the line is straight and the cut exact), and the part where the earth is
/// higher is emitted on the earth's plane, lifted, with the earth triangle's upward normal
/// and `true`: every such part is planar on the earth where the earth is the top drawn
/// surface, and none spans a crease between the earth and the terrain (it would cut into
/// the one or float over the other). Earth triangles are taken one by one, each part
/// keeping the plane it lies on, so that where two overlap the highest wins. The piece on
/// the terrain is emitted whole all the same (under the earth, hidden by it up close; the
/// strip shown where the earth is not drawn, beyond its range).
///
/// The lift is the road paint's (`PAINT_LIFT`, 12 mm): the same task, a drawn-only face
/// over a surface it must win against in the depth buffer. The figure has no recorded
/// basis (assumed; flagged): it is what the paint has held with.
pub(crate) fn minor_strip(
    a: [f64; 2],
    b: [f64; 2],
    height: &dyn Fn(f64, f64, [f64; 2]) -> f64,
    earth: &MinorEarth,
    emit: &mut impl FnMut([[f64; 3]; 3], [f64; 3], bool),
) {
    use m7_scene::terrain::MESH_CELL;
    let len = (b[0] - a[0]).hypot(b[1] - a[1]);
    if len < 1e-6 {
        return;
    }
    // (half its width, the old strip's 2 m)
    const HALF: f64 = 2.0;
    let n = [-(b[1] - a[1]) / len * HALF, (b[0] - a[0]) / len * HALF];
    let mut quad = vec![
        [a[0] - n[0], a[1] - n[1]],
        [b[0] - n[0], b[1] - n[1]],
        [b[0] + n[0], b[1] + n[1]],
        [a[0] + n[0], a[1] + n[1]],
    ];
    if minor_area(&quad) < 0.0 {
        quad.reverse();
    }
    let lo = |c: usize| quad.iter().map(|p| p[c]).fold(f64::INFINITY, f64::min);
    let hi = |c: usize| quad.iter().map(|p| p[c]).fold(f64::NEG_INFINITY, f64::max);
    let (k0, k1) = (
        (lo(1) / MESH_CELL).floor() as i64,
        (hi(1) / MESH_CELL).floor() as i64,
    );
    for k in k0..=k1 {
        // (a row of cells, then each cell of the row the strip reaches)
        let cz = k as f64 * MESH_CELL;
        let row = minor_clip(&quad, |p| p[1] - cz, Some((1, cz)));
        let row = minor_clip(&row, |p| cz + MESH_CELL - p[1], Some((1, cz + MESH_CELL)));
        if row.len() < 3 {
            continue;
        }
        let x0 = row.iter().map(|p| p[0]).fold(f64::INFINITY, f64::min);
        let x1 = row.iter().map(|p| p[0]).fold(f64::NEG_INFINITY, f64::max);
        for i in (x0 / MESH_CELL).floor() as i64..=(x1 / MESH_CELL).floor() as i64 {
            let cx = i as f64 * MESH_CELL;
            let cell = minor_clip(&row, |p| p[0] - cx, Some((0, cx)));
            let cell = minor_clip(&cell, |p| cx + MESH_CELL - p[0], Some((0, cx + MESH_CELL)));
            if cell.len() < 3 {
                continue;
            }
            // (the cell's two triangles: u >= v and u <= v, u and v across the cell)
            for side in [1.0, -1.0] {
                let piece = minor_clip(&cell, |p| side * ((p[0] - cx) - (p[1] - cz)), None);
                // (a piece under 1 mm2 is a sliver along a line, dropped)
                if piece.len() < 3 || minor_area(&piece) < 1e-6 {
                    continue;
                }
                // (the lattice triangle's centroid, for the terrain piece it lies in, and
                // its corners, counter-clockwise from above: its normal)
                let at = if side > 0.0 {
                    [cx + 2.0 / 3.0 * MESH_CELL, cz + 1.0 / 3.0 * MESH_CELL]
                } else {
                    [cx + 1.0 / 3.0 * MESH_CELL, cz + 2.0 / 3.0 * MESH_CELL]
                };
                let c = if side > 0.0 {
                    [
                        [cx, cz],
                        [cx + MESH_CELL, cz + MESH_CELL],
                        [cx + MESH_CELL, cz],
                    ]
                } else {
                    [
                        [cx, cz],
                        [cx, cz + MESH_CELL],
                        [cx + MESH_CELL, cz + MESH_CELL],
                    ]
                };
                let c = c.map(|p| [p[0], height(p[0], p[1], at), p[1]]);
                let (e1, e2) = (
                    [c[1][0] - c[0][0], c[1][1] - c[0][1], c[1][2] - c[0][2]],
                    [c[2][0] - c[0][0], c[2][1] - c[0][1], c[2][2] - c[0][2]],
                );
                let nrm = [
                    e1[1] * e2[2] - e1[2] * e2[1],
                    e1[2] * e2[0] - e1[0] * e2[2],
                    e1[0] * e2[1] - e1[1] * e2[0],
                ];
                let l = (nrm[0] * nrm[0] + nrm[1] * nrm[1] + nrm[2] * nrm[2]).sqrt();
                let nrm = nrm.map(|v| v / l);
                // (the piece on the terrain, whole)
                let v: Vec<[f64; 3]> = piece
                    .iter()
                    .map(|p| [p[0], height(p[0], p[1], at) + PAINT_LIFT, p[1]])
                    .collect();
                for m in 1..v.len() - 1 {
                    if minor_area(&[piece[0], piece[m], piece[m + 1]]).abs() >= 1e-6 {
                        emit([v[0], v[m], v[m + 1]], nrm, false);
                    }
                }
                // (the earth whose plan box meets the piece's: none, nearly everywhere)
                let pb = [
                    piece.iter().map(|p| p[0]).fold(f64::INFINITY, f64::min),
                    piece.iter().map(|p| p[0]).fold(f64::NEG_INFINITY, f64::max),
                    piece.iter().map(|p| p[1]).fold(f64::INFINITY, f64::min),
                    piece.iter().map(|p| p[1]).fold(f64::NEG_INFINITY, f64::max),
                ];
                let meets = |e: &EarthTri| {
                    !(pb[1] < e.bb[0] || pb[0] > e.bb[1] || pb[3] < e.bb[2] || pb[2] > e.bb[3])
                };
                let near = earth.in_cell(i, k);
                if !near.iter().any(|&n| meets(&earth.tris[n as usize])) {
                    continue;
                }
                // (the piece's parts, each with the surface it lies on: `None` the terrain
                // triangle, `Some(n)` earth triangle n)
                let y_on = |on: Option<usize>, p: [f64; 2]| match on {
                    None => height(p[0], p[1], at),
                    Some(n) => earth.tris[n].y(p),
                };
                let mut parts: Vec<(Vec<[f64; 2]>, Option<usize>)> = vec![(piece, None)];
                for &n in near {
                    let (ki, e) = (n as usize, &earth.tris[n as usize]);
                    if !meets(e) {
                        continue;
                    }
                    let mut next = Vec::with_capacity(parts.len());
                    for (poly, on) in parts {
                        let (x0, x1, z0, z1) = (
                            poly.iter().map(|p| p[0]).fold(f64::INFINITY, f64::min),
                            poly.iter().map(|p| p[0]).fold(f64::NEG_INFINITY, f64::max),
                            poly.iter().map(|p| p[1]).fold(f64::INFINITY, f64::min),
                            poly.iter().map(|p| p[1]).fold(f64::NEG_INFINITY, f64::max),
                        );
                        if x1 < e.bb[0] || x0 > e.bb[1] || z1 < e.bb[2] || z0 > e.bb[3] {
                            next.push((poly, on));
                            continue;
                        }
                        // (the earth's edges, each positive on its inner side)
                        let edge = |j: usize| {
                            let (u, w) = (e.p[j], e.p[(j + 1) % 3]);
                            move |p: [f64; 2]| {
                                (w[0] - u[0]) * (p[1] - u[1]) - (w[1] - u[1]) * (p[0] - u[0])
                            }
                        };
                        let mut inside = poly.clone();
                        for j in 0..3 {
                            inside = minor_clip(&inside, edge(j), None);
                        }
                        // (where the earth is over the surface the part lies on)
                        let over = |p: [f64; 2]| y_on(Some(ki), p) - y_on(on, p);
                        let up = minor_clip(&inside, over, None);
                        // (no area: nowhere over it, or touching it along a line)
                        if up.len() < 3 || minor_area(&up) < 1e-12 {
                            next.push((poly, on));
                            continue;
                        }
                        // (the earth is over it in part: the part cut by the earth's
                        // edges (outside one edge and inside the ones before), then inside
                        // by the line where the planes meet; a part under 1 mm2 is dropped,
                        // the part on the earth too: a sliver kept whole on the lower
                        // surface would leave its corners under the earth, by as much as
                        // a steep earth rises across it)
                        let mut cur = poly;
                        for j in 0..3 {
                            let f = edge(j);
                            let out = minor_clip(&cur, |p| -f(p), None);
                            if out.len() >= 3 && minor_area(&out) >= 1e-6 {
                                next.push((out, on));
                            }
                            cur = minor_clip(&cur, f, None);
                        }
                        let down = minor_clip(&cur, |p| -over(p), None);
                        if down.len() >= 3 && minor_area(&down) >= 1e-6 {
                            next.push((down, on));
                        }
                        if minor_area(&up) >= 1e-6 {
                            next.push((up, Some(ki)));
                        }
                    }
                    parts = next;
                }
                // (the parts on the earth; those on the terrain are in the piece above)
                for (poly, on) in &parts {
                    let Some(n) = *on else { continue };
                    let v: Vec<[f64; 3]> = poly
                        .iter()
                        .map(|&p| [p[0], y_on(*on, p) + PAINT_LIFT, p[1]])
                        .collect();
                    for m in 1..v.len() - 1 {
                        if minor_area(&[poly[0], poly[m], poly[m + 1]]).abs() >= 1e-6 {
                            emit([v[0], v[m], v[m + 1]], earth.tris[n].nrm, true);
                        }
                    }
                }
            }
        }
    }
}

/// Signed plan area of a polygon (counter-clockwise in x, z positive).
fn minor_area(p: &[[f64; 2]]) -> f64 {
    let mut s = 0.0;
    for i in 0..p.len() {
        let (u, v) = (p[i], p[(i + 1) % p.len()]);
        s += u[0] * v[1] - v[0] * u[1];
    }
    0.5 * s
}

/// The part of convex polygon `poly` where the linear `f` is not negative. With `on` =
/// (axis, value), the cut points are set exactly on that axis-aligned line (a lattice
/// line): the pieces either side then have the same corner there in f64, and nearly
/// always after the cast to f32 too (pieces on different terrain triangles carry
/// different normals and do not share corners in the mesh anyway).
fn minor_clip(
    poly: &[[f64; 2]],
    f: impl Fn([f64; 2]) -> f64,
    on: Option<(usize, f64)>,
) -> Vec<[f64; 2]> {
    let mut out = Vec::with_capacity(poly.len() + 2);
    for i in 0..poly.len() {
        let (p, r) = (poly[i], poly[(i + 1) % poly.len()]);
        let (fp, fr) = (f(p), f(r));
        if fp >= 0.0 {
            out.push(p);
        }
        if (fp > 0.0 && fr < 0.0) || (fp < 0.0 && fr > 0.0) {
            let s = fp / (fp - fr);
            let mut q = [p[0] + s * (r[0] - p[0]), p[1] + s * (r[1] - p[1])];
            if let Some((c, v)) = on {
                q[c] = v;
            }
            out.push(q);
        }
    }
    out
}

/// Low-poly blob (rings x segments) for canopies.
fn blob(b: &mut MeshBuilder, c: Vec3, r: f32, scale: Vec3, segs: usize, rings: usize, twist: f32) {
    let (segs, rings) = if low_geometry() {
        ((segs - 1).max(4), 2)
    } else {
        (segs, rings)
    };
    let mut pts: Vec<Vec<Vec3>> = Vec::new();
    for i in 0..=rings {
        let phi = std::f32::consts::PI * i as f32 / rings as f32;
        let row = (0..segs)
            .map(|k| {
                let a =
                    (k as f32 + 0.5 * (i % 2) as f32) / segs as f32 * std::f32::consts::TAU + twist;
                c + Vec3::new(phi.sin() * a.cos(), phi.cos(), phi.sin() * a.sin()) * r * scale
            })
            .collect();
        pts.push(row);
    }
    for i in 0..rings {
        for k in 0..segs {
            let j = (k + 1) % segs;
            if i == 0 {
                b.tri(pts[0][0], pts[1][j], pts[1][k], Some(c));
            } else if i == rings - 1 {
                b.tri(pts[i][k], pts[i][j], pts[rings][0], Some(c));
            } else {
                b.quad(pts[i][k], pts[i][j], pts[i + 1][j], pts[i + 1][k], Some(c));
            }
        }
    }
}

fn tree(b: &mut MeshBuilder, tr: &m7_scene::format::Tree, k: usize) {
    let base = v3(tr.p[0] as f64, (tr.p[1] - 0.1) as f64, tr.p[2] as f64);
    let h = tr.height;
    let jit = hash(k as i64, 77);
    let twist = jit * 3.0;
    if tr.kind == 10 || tr.kind == 11 {
        // (a bay lies as its row does, on the ground: x along the row and up with it, z to its right; one is up to 5 % higher
        // than another, which has no basis but the look)
        let [x, up, z] = tr.row.unwrap_or([1.0, 0.0, 0.0]);
        let (along, right, foot) = (Vec3::new(x, up, z), Vec3::new(-z, 0.0, x), base + 0.1 * Vec3::Y);
        // (a row wanders, by up to 0.42 m to either side: by the place on the ground, so that one bay goes on where another ends)
        let sway = |x: f32| {
            let p = foot + along * x;
            let wave = |cell: f64, seed: i64| value_noise(crate::meshes::wx(p.x), crate::meshes::wz(p.z), cell, seed) - 0.5;
            0.6 * wave(9.0, 701) + 0.24 * wave(2.5, 703)
        };
        return pergola(b, |p| foot + along * p.x + Vec3::Y * p.y + right * (p.z + sway(p.x)), tr.kind == 11, h * (0.95 + 0.1 * jit), k as i64);
    }
    if let Some(m) = tree_model(tr.kind) {
        let turn = Quat::from_rotation_y(twist);
        // (as far as the kind's own below)
        let by = if matches!(tr.kind, 0 | 4) { 0.88 + 0.24 * jit } else { 0.9 + 0.2 * jit };
        for f in if low_geometry() { &m.lighter } else { &m.near } {
            b.colour = match m.tones.len() {
                _ if !f.shaded => f.colour,
                0 => shade(f.colour, by),
                n => shade(m.tones[k % n], by),
            };
            let [p, q, r] = f.at.map(|p| base + turn * (Vec3::from(p) * h));
            b.tri(p, q, r, None);
        }
        return;
    }
    let trunk = [0.40, 0.30, 0.20, 1.0];
    // (`low`: three-sided trunks, simpler crowns, see `blob`.)
    let ts = if low_geometry() { 3 } else { 4 };
    match tr.kind {
        1 => {
            // Umbrella pine: bare trunk, flat wide crown.
            b.colour = trunk;
            cylinder(b, base, Vec3::Y, h * 0.78, 0.04 * h + 0.06, ts);
            b.colour = shade([0.22, 0.38, 0.19, 1.0], 0.9 + 0.2 * jit);
            blob(
                b,
                base + Vec3::Y * h * 0.84,
                h * 0.38,
                Vec3::new(1.0, 0.35, 1.0),
                7,
                3,
                twist,
            );
        }
        2 => {
            // Cypress: tall narrow cone.
            b.colour = shade([0.15, 0.29, 0.15, 1.0], 0.9 + 0.2 * jit);
            let r = 0.13 * h;
            let ring: Vec<Vec3> = (0..6)
                .map(|i| {
                    let a = i as f32 / 6.0 * std::f32::consts::TAU + twist;
                    base + Vec3::new(r * a.cos(), h * 0.08, r * a.sin())
                })
                .collect();
            let tip = base + Vec3::Y * h;
            for i in 0..6 {
                b.tri(
                    ring[i],
                    ring[(i + 1) % 6],
                    tip,
                    Some(base + Vec3::Y * h * 0.4),
                );
            }
        }
        3 => {
            // Scrub: a low rounded clump on the ground.
            b.colour = shade(SCRUB_TONES[k % 3], 0.9 + 0.2 * jit);
            dome(b, base, h * 0.6, h * 0.75, 6, twist);
        }
        9 => {
            // Flowering broom: a low round shrub, bright yellow.
            b.colour = shade([0.86, 0.74, 0.16, 1.0], 0.9 + 0.2 * jit);
            dome(b, base, h * 0.6, h * 0.8, 6, twist);
        }
        4 => {
            // Orchard tree (citrus / olive): short trunk, small dense round crown.
            b.colour = trunk;
            cylinder(b, base, Vec3::Y, h * 0.35, 0.025 * h + 0.04, ts);
            b.colour = shade([0.17, 0.31, 0.14, 1.0], 0.88 + 0.24 * jit);
            blob(
                b,
                base + Vec3::Y * h * 0.62,
                h * 0.36,
                Vec3::new(1.0, 0.9, 1.0),
                6,
                3,
                twist,
            );
        }
        6 => {
            // Olive: short gnarled trunk, low wide round crown, grey-green.
            b.colour = trunk;
            cylinder(b, base, Vec3::Y, h * 0.3, 0.04 * h + 0.05, ts);
            b.colour = shade([0.40, 0.46, 0.33, 1.0], 0.9 + 0.2 * jit);
            blob(
                b,
                base + Vec3::Y * h * 0.58,
                h * 0.46,
                Vec3::new(1.0, 0.7, 1.0),
                6,
                3,
                twist,
            );
        }
        7 => {
            // Citrus: small dense round crown, dark green, down to the ground.
            b.colour = trunk;
            cylinder(b, base, Vec3::Y, h * 0.25, 0.02 * h + 0.04, ts);
            b.colour = shade([0.11, 0.26, 0.10, 1.0], 0.9 + 0.2 * jit);
            blob(
                b,
                base + Vec3::Y * h * 0.55,
                h * 0.4,
                Vec3::new(1.0, 1.0, 1.0),
                6,
                3,
                twist,
            );
        }
        8 => {
            // Palm: a thin trunk curving a little (two pieces), 7 drooping fronds (two
            // tapered quads each, bent at mid length; both faces lit from above).
            b.colour = [0.50, 0.42, 0.32, 1.0];
            let lean = Vec3::new(twist.cos(), 0.0, twist.sin()) * 0.06 * h;
            let mid = base + Vec3::Y * h * 0.5 + lean * 0.3;
            let top = base + Vec3::Y * h + lean;
            cylinder(
                b,
                base,
                (mid - base).normalize(),
                (mid - base).length(),
                0.17,
                3,
            );
            cylinder(
                b,
                mid,
                (top - mid).normalize(),
                (top - mid).length(),
                0.13,
                3,
            );
            b.colour = shade([0.30, 0.46, 0.20, 1.0], 0.9 + 0.2 * jit);
            let n = 7;
            for i in 0..n {
                let a = twist + i as f32 / n as f32 * std::f32::consts::TAU;
                let d = Vec3::new(a.cos(), 0.0, a.sin());
                let s = Vec3::new(-a.sin(), 0.0, a.cos());
                let l = 0.38 * h.min(8.0);
                let p1 = top + d * l * 0.5 + Vec3::Y * l * 0.12;
                let p2 = top + d * l + Vec3::Y * -l * 0.35;
                let w = 0.35 * l;
                for up in [-1.0f32, 1.0] {
                    b.quad(
                        top - s * 0.05,
                        top + s * 0.05,
                        p1 + s * w * 0.5,
                        p1 - s * w * 0.5,
                        Some(top + Vec3::Y * up),
                    );
                    b.tri(
                        p1 - s * w * 0.5,
                        p1 + s * w * 0.5,
                        p2,
                        Some(p1 + Vec3::Y * up),
                    );
                }
            }
        }
        5 => {
            // Reeds: a few thin tall blades, both faces.
            b.colour = shade([0.64, 0.66, 0.40, 1.0], 0.9 + 0.2 * jit);
            for i in 0..4 {
                let a = twist + i as f32 * 1.7;
                let lean = Vec3::new(a.cos(), 0.0, a.sin());
                let side = Vec3::new(-a.sin(), 0.0, a.cos()) * 0.05;
                let foot = base + lean * 0.12;
                let tip = foot + Vec3::Y * h * (0.8 + 0.2 * hash(k as i64, i)) + lean * 0.3 * h;
                b.tri(foot - side, foot + side, tip, Some(foot + lean));
                b.tri(foot - side, foot + side, tip, Some(foot - lean));
            }
        }
        _ => {
            // Round shrub / holm oak.
            if h > 2.5 {
                b.colour = trunk;
                cylinder(b, base, Vec3::Y, h * 0.4, 0.03 * h + 0.05, ts);
            }
            b.colour = shade([0.26, 0.40, 0.18, 1.0], 0.88 + 0.24 * jit);
            blob(
                b,
                base + Vec3::Y * h * 0.6,
                h * 0.42,
                Vec3::new(1.0, 0.85, 1.0),
                6,
                3,
                twist,
            );
        }
    }
}

/// The wood of a pergola and the vines' stems: by eye.
const VINE_POST: [f32; 4] = [0.47, 0.41, 0.33, 1.0];
const VINE_STEM: [f32; 4] = [0.40, 0.31, 0.22, 1.0];
/// The leaves' picture is shaded from plant to plant by one of these, and each a little on from there: by eye.
const VINE_TINTS: [[f32; 4]; 4] = [[0.96, 0.96, 0.92, 1.0], [0.84, 0.92, 0.84, 1.0], [1.0, 0.95, 0.80, 1.0], [0.88, 0.88, 0.86, 1.0]];

/// A bay of a pergola, [m] along its row, up and to its right (`at` places them), as high as `h`; `k` says how it differs from
/// others. The figures are `m7_scene::format::BAYS`'s. Estimates by eye: a post of 5.5 cm, four stems, how the leaves lie.
///
/// The leaves are panels with a stretch of `leaves_view`'s picture on them, in a mesh of their own: each lies on an arm and goes over
/// into one that hangs from its end. They are twisted, each another way: seen along the arms, leaves in one plane shrink to stripes.
/// Near by a panel is as good as a plant: each has its own length, reach, place and green. A post stands a little off its place and
/// leans. How much of all that is by eye.
fn pergola(b: &mut MeshBuilder, at: impl Fn(Vec3) -> Vec3, single: bool, h: f32, k: i64) {
    use crate::leaves_view::{ARM, SPAN};
    const HALF: f32 = m7_scene::format::BAYS[0][0] as f32 / 2.0;
    const HEEL: f32 = 0.90;
    const FOOT: f32 = -0.15;
    const R: f32 = 0.055;
    let v = Vec3::new;
    let low = low_geometry();
    let chance = |n: i64| hash(k, 300 + n);
    // Seen from both sides.
    let sheet = |b: &mut MeshBuilder, c: &[Vec3]| {
        for k in 2..c.len() {
            let [p, q, r] = [c[0], c[k - 1], c[k]].map(&at);
            b.tri(p, q, r, None);
            b.tri(r, q, p, None);
        }
    };
    let arms: &[f32] = if single { &[1.99] } else { &[-1.75, 1.75] };
    // (a post up to 0.2 m along the row and 6 cm across from its place, its top up to 8 cm from over its foot)
    let off = |n: i64, by: f32| by * (2.0 * chance(n) - 1.0);
    let foot = v(off(1, 0.2), 0.0, off(2, 0.06));
    let lean = v(off(3, 0.08), 0.0, off(4, 0.08)) / h;
    let post = |y: f32| foot + lean * y + Vec3::Y * y;
    b.colour = shade(VINE_POST, 0.85 + 0.3 * chance(0));
    if low {
        let r = v(R, 0.0, 0.0);
        sheet(b, &[post(FOOT) - r, post(FOOT) + r, post(h) + r, post(h) - r]);
    } else {
        let corner = |k: usize, y: f32| {
            let t = k as f32 / 3.0 * std::f32::consts::TAU;
            at(post(y) + v(-t.sin() * R, 0.0, -t.cos() * R))
        };
        for k in 0..3 {
            b.quad(corner(k, FOOT), corner(k + 1, FOOT), corner(k + 1, h), corner(k, h), Some(at(post(0.5 * h))));
        }
        for &out in arms {
            sheet(b, &[post(HEEL - 0.28), post(HEEL - 0.16), v(foot.x, h - 0.03, out)]);
        }
        b.colour = VINE_STEM;
        for n in 0..4 {
            let (x, z, lean) = (-1.9 + 1.25 * n as f32 + off(10 + n, 0.3), off(40 + n, 0.08), off(20 + n, 0.2));
            // (some stems are twice as thick as others)
            let r = 0.018 + 0.018 * chance(50 + n);
            sheet(b, &[v(x - r, FOOT, z), v(x + r, FOOT, z), v(x + lean, HEEL + 0.08, off(30 + n, 0.06))]);
        }
    }
    let leaves = &mut **b.leaves.get_or_insert_with(|| Box::new(MeshBuilder::new()));
    let mut face = |colour: [f32; 4], c: [(Vec3, [f32; 2]); 3]| {
        leaves.colour = colour;
        let had = leaves.pos.len();
        leaves.tri(at(c[0].0), at(c[1].0), at(c[2].0), None);
        // (one of no size is left out)
        if leaves.pos.len() > had {
            leaves.uv.extend(c.map(|c| c.1));
        }
    };
    // Panels side by side along the row, each over a part of the next.
    let (panels, half, twist): (i64, f32, [f32; 2]) = if low { (1, HALF, [0.10, 0.10]) } else { (3, 1.05, [0.42, 0.24]) };
    for (&out, arm) in arms.iter().zip(0i64..) {
        for c in 0..panels {
            let chance = |n: i64| chance(100 + 60 * arm + 20 * c + n);
            // A plant is up to 7 % higher or lower than another: the arm's way outwards for it, and what stands on that.
            let rise = (h - HEEL) * (0.93 + 0.14 * chance(9));
            let long = out.hypot(rise);
            let (e, n) = (v(0.0, rise, out) / long, v(0.0, out.abs(), -rise * out.signum()) / long);
            // (from where in the picture, and which way round)
            let (from, way) = (chance(0), if chance(1) < 0.5 { 1.0 } else { -1.0 });
            let place = |x: f32, m: f32| [from + way * x / SPAN[0], m / SPAN[1]];
            // One side of a panel stands over the arm's plane and the other under it, by turns; at its end less, and at times the
            // other way round.
            let side = if (c + arm) % 2 == 0 { 1.0 } else { -1.0 };
            let up = [side * twist[0] * (0.45 + 0.55 * chance(2)), side * twist[1] * (1.6 * chance(3) - 0.6)];
            // Its length along the row up to 15 % more than the least, and its place: the first and the last of a bay reach up to
            // 0.25 m into the next bays and never fall short of them, or the row would have gaps.
            let (mid, half) = match c {
                _ if panels == 1 => (0.0, half),
                0 | 2 => {
                    let half = half * (1.0 + 0.15 * chance(10));
                    ((c - 1) as f32 * (HALF + 0.25 * chance(11) - half), half)
                }
                _ => (0.2 * (2.0 * chance(11) - 1.0), half * (1.0 + 0.15 * chance(10))),
            };
            // (lighter or darker, and towards yellow or blue)
            let warm = 0.09 * (2.0 * chance(12) - 1.0);
            let [red, green, blue, _] = shade(VINE_TINTS[(chance(4) * 4.0) as usize % 4], 0.82 + 0.18 * chance(5));
            let tint = [red * (1.0 + warm), green, blue * (1.0 - warm), 1.0].map(|v| v.min(1.0));
            // Where a panel goes over, each of its corners at another place: in one line along the row, the fold is a ruled edge of
            // the shadow on the ground. What hangs from there comes to a point and leans well out, by another angle on every panel:
            // under a high sun its leaves then end the shadow, not the fold.
            let short = [0.5 * chance(7), 0.5 * chance(8)];
            let lean = 0.4 + 0.3 * chance(6);
            let [l, r] = [(-1.0, short[0]), (1.0, short[1])].map(|(k, short)| {
                let on = |s: f32, off: f32, m: f32| (v(mid + k * half, HEEL, 0.0) + e * s + n * (k * off), place(k * half, m));
                [on(0.0, up[0], 0.0), on(long - short, up[1], ARM - short)]
            });
            let t = 0.2 + 0.6 * chance(2);
            let drop = SPAN[1] - ARM + short[0] + (short[1] - short[0]) * t;
            let tip = (l[1].0.lerp(r[1].0, t) - v(0.0, 0.85 * drop, -lean * drop * out.signum()), place((2.0 * t - 1.0) * half, SPAN[1]));
            for t in [[l[0], r[0], r[1]], [l[0], r[1], l[1]], [l[1], r[1], tip]] {
                face(tint, t);
            }
        }
    }
}

/// Dry grass and straw tones of the verge tufts, and the small shrubs' greens.
const TUFTS: [[f32; 4]; 3] = [
    [0.80, 0.73, 0.48, 1.0],
    [0.70, 0.68, 0.42, 1.0],
    [0.58, 0.63, 0.36, 1.0],
];
const SHRUBS: [[f32; 4]; 2] = [[0.33, 0.42, 0.22, 1.0], [0.40, 0.45, 0.25, 1.0]];
/// Spacing of the delineator posts along the road [m] (Italian extra-urban roads: 50 m).
const DELINEATOR: f64 = 50.0;

/// Roadside detail beside road `ri`, view only (nothing here is a contact): dry grass
/// tufts and small shrubs (under 0.4 m) on the gravel verge and just beyond it, and on the
/// main road white delineator posts every 50 m on each side (reflector red on the right,
/// white on the left, as in Italy) where there is no guard rail. None on bridges, in
/// tunnels, beside a retaining wall, on a kerbed pavement, in junctions, on paved ground or
/// on the beach.
fn verge_detail(
    tiles: &mut Tiles,
    t: &SceneTerrain,
    scene: &m7_scene::Scene,
    sh: &Shared,
    ground: &ChunkGround,
    ri: usize,
) {
    let ss = t.samples(ri);
    if ss.len() < 2 {
        return;
    }
    let main = ri == 0;
    // (posts are left out within 3 m of a guard rail's point)
    let near_rail = |p: [f64; 2]| scene.rails.iter().flat_map(|l| &l.pts).any(|q| (q[0] - p[0]).hypot(q[2] - p[1]) < 3.0);
    let room = |q: &m7_scene::RoadSample, side: usize, p: [f64; 2]| {
        let flag = if side == 0 {
            flags::WALL_LEFT
        } else {
            flags::WALL_RIGHT
        };
        if q.flags & (flag | flags::CLOSED) != 0
            || q.kerb[side] > 0.0
            || q.surf != m7_scene::format::surf::ASPHALT
        {
            return false;
        }
        if sh.rects.hold(p[0], p[1])
            || t.owner_road(p[0], p[1]).is_some_and(|o| o != ri)
        {
            return false;
        }
        // (nothing standing on a surface the car drives on as asphalt - another lane lying
        // on this verge, a paved gore - within half a metre)
        let paved = |x: f64, z: f64| {
            let (sf, hit) = t.surface(x, z);
            matches!(
                sf,
                m7_scene::terrain::Surface::Asphalt
                    | m7_scene::terrain::Surface::Paint
                    | m7_scene::terrain::Surface::Stone
                    | m7_scene::terrain::Surface::Pavement
                    | m7_scene::terrain::Surface::Island
            ) && hit.is_none_or(|h| h.road != ri || h.d.abs() > h.lat.asphalt(h.d))
        };
        if [[0.0, 0.0], [0.5, 0.0], [-0.5, 0.0], [0.0, 0.5], [0.0, -0.5]]
            .iter()
            .any(|o| paved(p[0] + o[0], p[1] + o[1]))
        {
            return false;
        }
        !matches!(
            scene.cover.at(p[0], p[1]),
            Cover::Paved | Cover::Sand | Cover::Sea | Cover::Gravel | Cover::Ballast
        )
    };
    let mut next_post = [DELINEATOR * 0.5; 2];
    for (i, q) in ss.iter().enumerate() {
        // (the whole road's numbers: `SceneTerrain::piece`)
        let (rn, si) = (t.piece(ri).id as usize, t.sample_no(ri, i));
        if !tiles.near(q.p[0], q.p[1], 4.0) || gap_at(t, ri, q.s).is_some() {
            continue;
        }
        for side in 0..2 {
            let sg = if side == 0 { -1.0 } else { 1.0 };
            let edge = q.hw[side] + q.verge;
            let at = |d: f64| [q.p[0] + sg * d * q.n[0], q.p[1] + sg * d * q.n[1]];
            let y_at =
                |d: f64, p: [f64; 2]| verge_ground_y(t, sh, ground, ri, q.s, sg * d, edge, p);
            // Tufts: about one per 1.3 m of verge, scattered across it and up to 1.8 m beyond.
            let h0 = hash(si as i64 * 2 + side as i64, 7_000 + rn as i64);
            if h0 < 0.75 {
                let d = q.hw[side]
                    + 0.35
                    + (q.verge + 1.5) * hash(si as i64, 9_100 + side as i64 + 3 * rn as i64) as f64;
                let p = at(d);
                if room(q, side, p) {
                    let y = y_at(d, p);
                    // (Not where the drawn ground drops off a bank or into a cutting.)
                    if (y - y_at(q.hw[side], at(q.hw[side]))).abs() < 1.2 {
                        let k = (hash(si as i64, 31 + side as i64) * 3.0) as usize % 3;
                        let size = 0.25 + 0.25 * hash(si as i64, 57 + side as i64);
                        tuft(
                            tiles.at(p[0], p[1], LAYER_VERGE),
                            v3(p[0], y - 0.03, p[1]),
                            size,
                            TUFTS[k],
                            h0,
                        );
                    }
                }
            }
            // Small shrubs: about one per 14 m, a little further out.
            if hash(si as i64 * 3 + side as i64, 4_400 + rn as i64) < 0.07 {
                let d = edge + 0.4 + 1.6 * hash(si as i64, 5_500 + side as i64) as f64;
                let p = at(d);
                if room(q, side, p) {
                    let y = y_at(d, p);
                    if (y - y_at(q.hw[side], at(q.hw[side]))).abs() < 1.5 {
                        let k = (hash(si as i64, 77) * 2.0) as usize % 2;
                        let r = 0.28 + 0.14 * hash(si as i64, 78) as f32;
                        let bld = tiles.at(p[0], p[1], LAYER_VERGE);
                        bld.colour = shade(SHRUBS[k], 0.92 + 0.14 * hash(si as i64, 79));
                        blob(
                            bld,
                            v3(p[0], y + 0.6 * r as f64 * 0.55, p[1]),
                            r,
                            Vec3::new(1.1, 0.62, 1.0),
                            5,
                            2,
                            hash(si as i64, 80) * 3.0,
                        );
                    }
                }
            }
            // Delineator posts on the main road.
            if main && q.s >= next_post[side] {
                next_post[side] = q.s + DELINEATOR;
                let d = edge + 0.25;
                let p = at(d);
                if room(q, side, p) && !near_rail(p) {
                    let y = y_at(d, p);
                    let nb = &ss[(i + 1).min(ss.len() - 1)];
                    let pa = &ss[i.saturating_sub(1)];
                    let along =
                        Vec3::new((nb.p[0] - pa.p[0]) as f32, 0.0, (nb.p[1] - pa.p[1]) as f32)
                            .normalize_or(Vec3::X);
                    delineator(
                        tiles.at(p[0], p[1], LAYER_VERGE),
                        v3(p[0], y, p[1]),
                        along,
                        side == 1,
                    );
                }
            }
        }
    }
}

/// A dry grass tuft: five blades (two-sided triangles) fanning out and up from a common
/// root, `h` tall.
fn tuft(b: &mut MeshBuilder, base: Vec3, h: f32, colour: [f32; 4], seed: f32) {
    for k in 0..5 {
        let a = seed * 40.0 + k as f32 * 1.2566 + 0.4 * (seed * 13.0 + k as f32).sin();
        let dir = Vec3::new(a.cos(), 0.0, a.sin());
        let side = Vec3::new(-dir.z, 0.0, dir.x);
        let hk = h * (0.75 + 0.25 * ((seed * 7.0 + k as f32 * 3.1).sin() * 0.5 + 0.5));
        let tip = base + dir * (0.45 * hk) + Vec3::Y * hk;
        let (p, q) = (
            base + side * 0.05 - dir * 0.02,
            base - side * 0.05 - dir * 0.02,
        );
        b.colour = shade(colour, 0.92 + 0.05 * (k % 3) as f32);
        let n0 = b.nor.len();
        b.tri(p, q, tip, Some(base + dir + Vec3::Y * 0.5));
        b.tri(p, q, tip, Some(base - dir - Vec3::Y * 0.5));
        // (Lit like the ground under them, as thin sunlit blades look, whichever face is
        // seen; a face's own normal leaves half the blades black.)
        let up: [f32; 3] = (Vec3::Y + dir * 0.35).normalize().into();
        for n in &mut b.nor[n0..] {
            *n = up;
        }
    }
}

/// A white delineator post (1 m, a black band near the top with a reflector on both
/// faces: red seen on the driver's right, white on the left). `along`: the direction of
/// increasing station; `right`: the post is right of it.
fn delineator(b: &mut MeshBuilder, base: Vec3, along: Vec3, right: bool) {
    let rot = Quat::from_mat3(&Mat3::from_cols(along, Vec3::Y, along.cross(Vec3::Y)));
    b.colour = [0.94, 0.94, 0.92, 1.0];
    b.cuboid(base + Vec3::Y * 0.42, Vec3::new(0.05, 0.47, 0.06), rot);
    b.colour = [0.08, 0.08, 0.09, 1.0];
    b.cuboid(base + Vec3::Y * 0.80, Vec3::new(0.052, 0.08, 0.062), rot);
    // (The face towards traffic coming along `along` is on that traffic's right when the
    // post is: red; the other face, seen by the opposite lane on its left: white.)
    for s in [-1.0f32, 1.0] {
        let red = (s < 0.0) == right;
        b.colour = if red {
            [0.85, 0.10, 0.08, 1.0]
        } else {
            [0.95, 0.95, 0.90, 1.0]
        };
        b.cuboid(
            base + Vec3::Y * 0.80 + along * (s * 0.055),
            Vec3::new(0.004, 0.045, 0.03),
            rot,
        );
    }
}

#[cfg(test)]
mod tree_model_tests {
    use super::*;
    use crate::overrides::{self, Overrides};
    use m7_scene::format::Tree;
    use std::sync::Arc;

    const HEIGHT: f32 = 20.0;

    /// A tree's triangles, drawn at either detail with what `o` says.
    fn drawn(o: Option<Arc<Overrides>>, low: bool, kind: u8) -> MeshBuilder {
        let mut b = MeshBuilder::new();
        let tr = Tree { p: [12.0, 3.1, -6.0], height: HEIGHT, kind, row: None };
        with_overrides(o, || with_low(low, || Call::Tree { tr, k: 7 }.draw(&mut b)));
        b
    }

    /// A tree 7 of this kind and height, 0.1 m of it under a ground 3.1 m high.
    fn tall(o: &Option<Arc<Overrides>>, low: bool, kind: u8, height: f32) -> MeshBuilder {
        drawn_as(o, low, kind, height, 7)
    }

    /// `tall`, the tree of this key.
    fn drawn_as(o: &Option<Arc<Overrides>>, low: bool, kind: u8, height: f32, k: u32) -> MeshBuilder {
        let mut b = MeshBuilder::new();
        let tr = Tree { p: [12.0, 3.1, -6.0], height, kind, row: None };
        with_overrides(o.clone(), || with_low(low, || Call::Tree { tr, k }.draw(&mut b)));
        b
    }

    /// At the height their trunks are made for, 7.5 m, 5 m, 12 m, 4 m and 3 m, they are the code's own to 1 mm, crown and trunk, in
    /// its colours, at either detail. (At the castle rock's medians, 7.6 m and 5.3 m, the trunk's radius is off by 0.7 mm
    /// and 3 mm: it is scaled by the height, where the code adds 5 cm to any, and 6 cm to a pine's. A model is turned the other way round than the code turns its crown: the
    /// turn is taken back here. The code's trunk does not turn, so of a trunk the radius is held.)
    #[test]
    fn each_tree_with_a_trunk_is_the_codes_shape() {
        let o = Some(overrides::of(&overrides::tests::assets()));
        let base = Vec3::new(12.0, 3.0, -6.0);
        // (the triangles near and lighter: the code's, whose trunk has two ends, and the model's)
        let six = [(40, 32), (22, 16)];
        for (kind, height, tris) in [(0, 7.5, six), (6, 5.0, six), (1, 12.0, [(44, 36), (24, 18)]), (4, 4.0, six), (7, 3.0, six)] {
            for (low, (had, tris)) in [false, true].into_iter().zip(tris) {
                let what = format!("kind {kind}, low {low}");
                let (code, model) = (tall(&None, low, kind, height), tall(&o, low, kind, height));
                assert_eq!((code.pos.len(), model.pos.len()), (3 * had, 3 * tris), "{what}");
                let of_trunk = |c: &[f32; 4]| (c[0] - 0.40).abs() + (c[1] - 0.30).abs() + (c[2] - 0.20).abs() < 1e-3;
                let part = |b: &MeshBuilder, trunk: bool, turn: f32| -> Vec<Vec3> {
                    let turn = Quat::from_rotation_y(turn);
                    let of = b.pos.iter().zip(&b.col).filter(|v| of_trunk(v.1) == trunk);
                    of.map(|v| turn * (Vec3::from(*v.0) - base)).collect()
                };
                let twist = hash(7, 77) * 3.0;
                let (a, b) = (part(&code, false, 0.0), part(&model, false, -2.0 * twist));
                assert_eq!(a.len(), b.len(), "{what}: the crowns' triangles");
                for (one, other) in [(&a, &b), (&b, &a)] {
                    for p in one {
                        let off = other.iter().map(|q| p.distance(*q)).fold(f32::MAX, f32::min);
                        assert!(off < 1e-3, "{what}: a corner at {p}, {off} from the other's nearest");
                    }
                }
                let radius = |v: &[Vec3]| v.iter().map(|p| p.x.hypot(p.z)).fold(0.0, f32::max);
                let (a, b) = (part(&code, true, 0.0), part(&model, true, 0.0));
                assert!((radius(&a) - radius(&b)).abs() < 1e-3, "{what}: {} and {}", radius(&a), radius(&b));
                assert!(b.iter().all(|p| (p.x.hypot(p.z) - radius(&a)).abs() < 1e-3), "{what}");
                let crown = |b: &MeshBuilder| *b.col.iter().find(|c| !of_trunk(c)).unwrap();
                assert!(crown(&code).iter().zip(crown(&model)).all(|(a, b)| (a - b).abs() < 1e-3), "{what}");
            }
        }
    }

    /// A round tree of 2 m stands on the ground; the code's crown, which has no trunk so low, hangs over it.
    #[test]
    fn a_low_round_tree_stands_on_the_ground() {
        let o = Some(overrides::of(&overrides::tests::assets()));
        for low in [false, true] {
            let foot = |o| tall(o, low, 0, 2.0).pos.iter().map(|p| p[1] - 3.0).fold(f32::MAX, f32::min);
            assert!(foot(&o).abs() < 1e-3 && foot(&None) > 0.4, "{} and {}", foot(&o), foot(&None));
        }
    }

    /// The triangles are `n`, with corners on each of `rings` (height over the tree's base, distance
    /// from its axis) and on nothing else, and every face looks outward.
    fn is_the_shape(b: &MeshBuilder, n: usize, rings: &[(f32, f32)]) {
        assert_eq!(b.pos.len(), 3 * n);
        let base = Vec3::new(12.0, 3.0, -6.0);
        let mut met = vec![false; rings.len()];
        for p in &b.pos {
            let v = Vec3::from(*p) - base;
            let on = rings.iter().position(|r| (v.y - r.0).abs() < 2e-3 && (v.x.hypot(v.z) - r.1).abs() < 2e-3);
            met[on.unwrap_or_else(|| panic!("a corner at {v}"))] = true;
        }
        assert!(met.iter().all(|m| *m), "{met:?}");
        for (t, nor) in b.pos.chunks_exact(3).zip(b.nor.chunks_exact(3)) {
            let mid = t.iter().map(|p| Vec3::from(*p)).sum::<Vec3>() / 3.0 - base;
            assert!(Vec3::from(nor[0]).dot(Vec3::new(mid.x, 0.0, mid.z)) > 0.0, "a face looks inward");
        }
    }

    #[test]
    fn a_cypress_is_drawn_from_its_model() {
        let o = overrides::of(&overrides::tests::assets());
        is_the_shape(&drawn(Some(o.clone()), false, 2), 30, &[(0.6, 0.9), (6.0, 1.5), (14.0, 1.0), (20.0, 0.0)]);
        let low = drawn(Some(o.clone()), true, 2);
        is_the_shape(&low, 5, &[(1.6, 1.5), (20.0, 0.0)]);
        // (shaded as the code's own is, by the same draw)
        let (code, model) = (drawn(None, true, 2).col[0], low.col[0]);
        assert!(code.iter().zip(model).all(|(a, b)| (a - b).abs() < 1e-3), "{code:?}, {model:?}");
    }

    /// The bits of what is drawn, folded.
    fn fold(b: &MeshBuilder) -> u64 {
        let words = b.pos.iter().flatten().chain(b.nor.iter().flatten()).chain(b.col.iter().flatten());
        words.fold(0xcbf2_9ce4_8422_2325, |h: u64, v| (h ^ u64::from(v.to_bits())).wrapping_mul(0x0000_0100_0000_01b3))
    }

    /// The meshes of the first four kinds as they were before a kind's foliage could have several tones (the cypress's
    /// before a file could have a trunk), 29 December 2026: to the bit where they were recorded; elsewhere the tests of their
    /// shapes hold them to millimetres.
    #[test]
    fn the_cypress_is_drawn_as_before_and_so_are_the_next_three() {
        let o = overrides::of(&overrides::tests::assets());
        let before: [(u8, [u64; 2]); 4] = [
            (0, [0x95d3_100a_9234_b1f9, 0xab49_64bf_d80b_9329]),
            (1, [0xce95_c5c0_9137_dc4e, 0x243d_7d9c_ebf0_890d]),
            (2, [0x6463_ca0d_9721_1af5, 0x80c9_2953_8c3c_ac13]),
            (6, [0xe3cf_1c97_047a_5c94, 0xba4f_306d_bd00_d73d]),
        ];
        let now = before.map(|(kind, _)| (kind, [false, true].map(|low| fold(&drawn(Some(o.clone()), low, kind)))));
        assert!(!crate::near::EXACT_HERE || now == before, "{now:#x?}");
    }

    /// The trunk is of one colour in every tree; the foliage goes from tree to tree, as far as the code's.
    #[test]
    fn only_the_foliage_is_shaded_from_tree_to_tree() {
        for (key, kind) in crate::tree_models::KINDS {
            let (least, most) = if ["round", "orchard"].contains(&key) { (0.88, 1.12) } else { (0.9, 1.1) };
            let o = Some(Arc::new(overrides::tests::one_of(kind, overrides::tests::trunked(key))));
            let trees = [1, 2, 3].map(|k| {
                let mut b = MeshBuilder::new();
                let tr = Tree { p: [0.0; 3], height: HEIGHT, kind, row: None };
                with_overrides(o.clone(), || Call::Tree { tr, k }.draw(&mut b));
                b.col
            });
            let foliage = overrides::tests::FOLIAGE[1];
            for (k, col) in (1..).zip(&trees) {
                // (the first triangle is the trunk's)
                assert_eq!(col[0], trees[0][0], "kind {kind}");
                let by = least + (most - least) * hash(k, 77);
                assert!((col[3][1] - foliage * by).abs() < 1e-3, "kind {kind}: {} for {}", col[3][1], foliage * by);
            }
            assert!(trees[0][3] != trees[1][3]);
        }
    }

    /// A foliage of several tones has the one the tree's key says, shaded as any; the trunk is as it was.
    #[test]
    fn a_kinds_foliage_takes_its_tone_by_the_trees_key() {
        let own = overrides::tests::FOLIAGE;
        let more = [[0.2, 0.5, 0.1], [0.6, 0.3, 0.4]];
        let o = Some(Arc::new(overrides::tests::one_of(3, overrides::tests::toned("scrub", &more))));
        let tones = [own, crate::model_read::srgb([0.2, 0.5, 0.1, 1.0]), crate::model_read::srgb([0.6, 0.3, 0.4, 1.0])];
        for low in [false, true] {
            for k in 0..7 {
                let b = drawn_as(&o, low, 3, 2.0, k);
                let want = shade(tones[k as usize % 3], 0.9 + 0.2 * hash(k as i64, 77));
                assert!(b.col[..3].iter().all(|c| c[0] == b.col[0][0]) && (b.col[0][0] - 0.40).abs() < 1e-3, "the trunk's {:?}", b.col[0]);
                assert!(b.col[3..].iter().all(|c| c.iter().zip(want).all(|(a, b)| (a - b).abs() < 1e-3)), "key {k}: {:?} for {want:?}", b.col[3]);
            }
        }
    }

    /// Triangles about the tree's base, each with its normal, turned by `turn`.
    fn triangles(b: &MeshBuilder, turn: f32) -> Vec<([Vec3; 3], Vec3)> {
        let (turn, base) = (Quat::from_rotation_y(turn), Vec3::new(12.0, 3.0, -6.0));
        let at = |p: &[f32; 3]| turn * (Vec3::from(*p) - base);
        let all = b.pos.chunks_exact(3).zip(b.nor.chunks_exact(3));
        all.map(|(t, n)| ([at(&t[0]), at(&t[1]), at(&t[2])], turn * Vec3::from(n[0]))).collect()
    }

    /// The two are the same triangles that look the same way, each corner within 1 mm, in whatever order.
    fn are_the_same(code: &[([Vec3; 3], Vec3)], model: &[([Vec3; 3], Vec3)], what: &str) {
        assert_eq!(code.len(), model.len(), "{what}");
        for (t, n) in code {
            let on = |u: &[Vec3; 3]| t.iter().all(|p| u.iter().any(|q| p.distance(*q) < 1e-3));
            assert!(model.iter().any(|(u, m)| on(u) && n.dot(*m) > 0.999), "{what}: no triangle at {t:?} that looks to {n}");
        }
    }

    /// At 1 m, the height its foot under the ground is made for, a bush from its model is the code's own to 1 mm, in the
    /// code's colour whatever the tree's key. (A model is turned the other way round: the turn is taken back.)
    #[test]
    fn a_bush_is_the_codes_shape() {
        let o = Some(overrides::of(&overrides::tests::assets()));
        for (kind, name) in [(9, "broom"), (3, "scrub")] {
            for (low, tris) in [(false, 18), (true, 6)] {
                for k in 0..6 {
                    let what = format!("{name}, low {low}, key {k}");
                    let (code, model) = (drawn_as(&None, low, kind, 1.0, k), drawn_as(&o, low, kind, 1.0, k));
                    assert_eq!(code.pos.len(), 3 * tris, "{what}");
                    are_the_same(&triangles(&code, 0.0), &triangles(&model, -6.0 * hash(k as i64, 77)), &what);
                    assert!(code.col[0].iter().zip(model.col[0]).all(|(a, b)| (a - b).abs() < 1e-3), "{what}: {:?} and {:?}", code.col[0], model.col[0]);
                    assert!(model.col.iter().all(|c| *c == model.col[0]), "{what}");
                }
            }
        }
    }

    /// The triangles of a tree's foliage (or of its trunk, of this colour), as `triangles`.
    fn of_colour(b: &MeshBuilder, trunk: [f32; 3], foliage: bool, turn: f32) -> Vec<([Vec3; 3], Vec3)> {
        let is = |c: &[f32; 4]| c.iter().zip(trunk).all(|(a, b)| (a - b).abs() < 1e-3);
        let all = triangles(b, turn).into_iter().zip(b.col.chunks_exact(3));
        all.filter(|(_, c)| is(&c[0]) != foliage).map(|(t, _)| t).collect()
    }

    /// At 2 m the reeds' blades stand on the code's feet and lean as its own do; each has a length of its own in the
    /// range of the code's, which draws one by chance for every blade.
    #[test]
    fn the_reeds_are_the_codes_but_for_the_blades_lengths() {
        let o = Some(overrides::of(&overrides::tests::assets()));
        for low in [false, true] {
            for k in 0..6 {
                let what = format!("low {low}, key {k}");
                let (code, model) = (drawn_as(&None, low, 5, 2.0, k), drawn_as(&o, low, 5, 2.0, k));
                assert!(code.col[0].iter().zip(model.col[0]).all(|(a, b)| (a - b).abs() < 1e-3), "{what}");
                let (code, model) = (triangles(&code, 0.0), triangles(&model, -6.0 * hash(k as i64, 77)));
                assert_eq!((code.len(), model.len()), (8, 8), "{what}");
                // (a blade's highest corner is its tip)
                let split = |t: &[Vec3; 3]| {
                    let mut t = *t;
                    t.sort_by(|a, b| a.y.total_cmp(&b.y));
                    t
                };
                for (t, _) in &code {
                    let [a, b, tip] = split(t);
                    let same = |u: &&[Vec3; 3]| [a, b].iter().all(|p| u[..2].iter().any(|q| p.distance(*q) < 1e-3));
                    let model: Vec<[Vec3; 3]> = model.iter().map(|m| split(&m.0)).collect();
                    let on: Vec<&[Vec3; 3]> = model.iter().filter(same).collect();
                    assert_eq!(on.len(), 2, "{what}: a blade's two sides on {a} and {b}");
                    for u in on {
                        assert!((u[2].x - tip.x).hypot(u[2].z - tip.z) < 1e-3, "{what}: the tip at {} for {tip}", u[2]);
                        assert!([u[2].y, tip.y].iter().all(|y| (1.6 - 1e-3..=2.0 + 1e-3).contains(y)), "{what}: {} and {}", u[2].y, tip.y);
                    }
                }
            }
        }
    }

    /// At 8 m the palm's fronds are the code's own to 1 mm, and its trunk goes through the same three points, as thick.
    /// (Its three sides turn with the tree, which the code's do not, so the trunk's corners are held by their distance from
    /// the points.) Of a trunk's ends the model has the two that can be seen.
    #[test]
    fn the_palm_is_the_codes_shape_at_8_m() {
        let o = Some(overrides::of(&overrides::tests::assets()));
        let bark = [0.50, 0.42, 0.32];
        for low in [false, true] {
            for k in 0..6 {
                let what = format!("low {low}, key {k}");
                let (code, model) = (drawn_as(&None, low, 8, 8.0, k), drawn_as(&o, low, 8, 8.0, k));
                assert_eq!((code.pos.len(), model.pos.len()), (3 * 66, 3 * 56), "{what}");
                let back = -6.0 * hash(k as i64, 77);
                are_the_same(&of_colour(&code, bark, true, 0.0), &of_colour(&model, bark, true, back), &what);
                let green = |b: &MeshBuilder| *b.col.last().unwrap();
                let green = [green(&code), *model.col.iter().find(|c| (c[0] - bark[0]).abs() > 1e-3).unwrap()];
                assert!(green[0].iter().zip(green[1]).all(|(a, b)| (a - b).abs() < 1e-3), "{what}: {green:?}");
                let twist = 3.0 * hash(k as i64, 77);
                let lean = Vec3::new(twist.cos(), 0.0, twist.sin()) * 0.48;
                let (mid, top) = (Vec3::Y * 4.0 + lean * 0.3, Vec3::Y * 8.0 + lean);
                let on = [(Vec3::ZERO, 0.17), (mid, 0.17), (mid, 0.13), (top, 0.13)];
                for (b, turn) in [(&code, 0.0), (&model, back)] {
                    let mut met = [false; 4];
                    for (t, nor) in of_colour(b, bark, false, turn) {
                        // (an end looks along the trunk, a side away from its middle)
                        let of = (t[0] + t[1] + t[2]) / 3.0;
                        let axis = lean * if of.y < 4.0 { 0.6 * of.y / 8.0 } else { 0.3 + 1.4 * (of.y / 8.0 - 0.5) } + Vec3::Y * of.y;
                        assert!(nor.y.abs() > 0.9 || nor.dot(of - axis) > 0.0, "{what}: a face of the trunk looks inward at {of}");
                        for p in t {
                            let at = on.iter().position(|(c, r)| (p.distance(*c) - r).abs() < 1e-3);
                            // (the code's ends have a corner in their middle)
                            let middle = on.iter().any(|(c, _)| p.distance(*c) < 1e-3);
                            assert!(at.is_some() || middle, "{what}: a corner of the trunk at {p}");
                            at.into_iter().for_each(|n| met[n] = true);
                        }
                    }
                    assert_eq!(met, [true; 4], "{what}");
                }
            }
        }
    }

    /// A bay of kind 10 or 11 whose row runs so, on the ground at (12, 3.1, -6): its wood, and its leaves.
    fn bay_drawn(low: bool, kind: u8, row: [f32; 3], k: u32) -> [MeshBuilder; 2] {
        let mut b = MeshBuilder::new();
        let height = m7_scene::format::BAYS[kind as usize - 10][2] as f32;
        let tr = Tree { p: [12.0, 3.1, -6.0], height, kind, row: Some(row) };
        with_low(low, || Call::Tree { tr, k }.draw(&mut b));
        let leaves = *b.leaves.take().expect("a bay without leaves");
        [b, leaves]
    }

    /// A bay's leaves go 2.5 m each way along its row, rise with it, and lie out to the arms' ends: to both sides of a double
    /// pergola, to the right alone of a single one; from there shoots hang and lean out, up to 0.75 m farther. Its posts stand in the row.
    #[test]
    fn a_bay_lies_along_its_row() {
        for (kind, out, top) in [(10, [-1.75f32, 1.75], 2.125f32), (11, [0.0, 1.99], 1.83)] {
            for (turn, rise) in [(0.0f32, 0.0), (35.0, 0.0), (90.0, 0.2), (215.0, -0.1)] {
                for (low, k) in [(false, 1), (false, 2), (true, 3), (true, 4)] {
                    let (s, c) = turn.to_radians().sin_cos();
                    let [wood, leaves] = bay_drawn(low, kind, [c, rise, s], k);
                    // (along the row, up from its line, to its right)
                    let of = |b: &MeshBuilder| -> Vec<[f32; 3]> { b.pos.iter().map(|p| Vec3::from(*p) - Vec3::new(12.0, 3.1, -6.0)).map(|d| [d.x * c + d.z * s, d.y - rise * (d.x * c + d.z * s), d.z * c - d.x * s]).collect() };
                    let ends = |v: &[[f32; 3]], k: usize| v.iter().map(|p| p[k]).fold([f32::MAX, f32::MIN], |e, v| [e[0].min(v), e[1].max(v)]);
                    let (w, l) = (of(&wood), of(&leaves));
                    let what = format!("kind {kind}, row at {turn}, low {low}: {:?} {:?} {:?}", ends(&l, 0), ends(&l, 1), ends(&l, 2));
                    let near = |a: [f32; 2], b: [f32; 2], by: f32| (a[0] - b[0]).abs() < by && (a[1] - b[1]).abs() < by;
                    // (a second layer lies up to 0.3 m under the first; a bay is up to 5 % higher or lower than another)
                    // (near, a plant at a bay's end reaches up to 0.25 m into the next one; lighter, a bay ends where the next begins)
                    assert!(ends(&l, 0).iter().all(|v| (-2e-3..if low { 2e-3 } else { 0.252 }).contains(&(v.abs() - 2.5))), "{what}");
                    for (reach, arm) in ends(&l, 2).into_iter().zip(out) {
                        assert!(if arm == 0.0 { reach.abs() < 0.35 + SWAY } else { (-0.45 - SWAY..0.75 + SWAY).contains(&((reach - arm) * arm.signum())) }, "{what}");
                    }
                    assert!((ends(&l, 1)[1] - top).abs() < 0.30 && (0.35..1.05).contains(&ends(&l, 1)[0]), "{what}");
                    assert!((ends(&w, 1)[1] - top).abs() < 0.06 * top && (-0.2..0.0).contains(&ends(&w, 1)[0]), "{what}");
                    assert!(near(ends(&w, 2), if low { [0.0, 0.0] } else { out }, 0.12 + SWAY), "{what}: the wood {:?}", ends(&w, 2));
                }
            }
        }
    }

    /// Every leaf of the picture is on its triangle: a place on it for each corner, on the picture from the arms' heel to the
    /// shoots' tips. `low` has no more triangles than an orchard's trees on as much ground, 16 for 27.5 m2.
    #[test]
    fn a_bays_leaves_have_their_places_on_the_picture() {
        for kind in [10, 11] {
            let [long, apart, _] = m7_scene::format::BAYS[kind as usize - 10];
            for low in [false, true] {
                let [wood, leaves] = bay_drawn(low, kind, [0.6, 0.1, 0.8], 7);
                assert!(wood.uv.is_empty() && leaves.uv.len() == leaves.pos.len() && !leaves.pos.is_empty());
                let v = leaves.uv.iter().map(|u| u[1]).fold([f32::MAX, f32::MIN], |e, v| [e[0].min(v), e[1].max(v)]);
                assert_eq!(v, [0.0, 1.0]);
                let tris = (wood.pos.len() + leaves.pos.len()) / 3;
                assert!(!low || tris as f64 / (long * apart) <= 16.0 / 27.5, "kind {kind}: {tris}");
                assert!(tris <= 36, "kind {kind}: {tris}");
            }
        }
    }

    /// How far a row wanders to either side at the most [m].
    const SWAY: f32 = 0.42;

    /// The plants of a row of 40 bays on level ground along x: the corners of each one's leaves, along the row, up and across, and
    /// their colour. (A plant is a panel, three faces.)
    fn plants_of_a_row(low: bool, kind: u8) -> Vec<(Vec<[f32; 3]>, [f32; 4])> {
        let height = m7_scene::format::BAYS[kind as usize - 10][2] as f32;
        let bay = |n: u32| {
            let mut b = MeshBuilder::new();
            let tr = Tree { p: [12.0 + 5.0 * n as f32, 3.1, -6.0], height, kind, row: Some([1.0, 0.0, 0.0]) };
            with_low(low, || Call::Tree { tr, k: n * 7 + 1 }.draw(&mut b));
            let l = *b.leaves.unwrap();
            let one = |(p, c): (&[[f32; 3]], &[[f32; 4]])| (p.iter().map(|p| [p[0] - 9.5, p[1] - 3.1, p[2] + 6.0]).collect(), c[0]);
            l.pos.chunks(9).zip(l.col.chunks(9)).map(one).collect::<Vec<_>>()
        };
        (0..40).flat_map(bay).collect()
    }

    /// A row wanders, by a little and without a break: its leaves have no gap, and a plant's foot is near the last one's.
    #[test]
    fn a_row_wanders_without_a_gap() {
        for (kind, low) in [(10, false), (10, true), (11, false), (11, true)] {
            let mut feet: Vec<[f32; 3]> = plants_of_a_row(low, kind).iter().map(|(p, _)| {
                let x = p.iter().map(|p| p[0]).fold([f32::MAX, f32::MIN], |e, v| [e[0].min(v), e[1].max(v)]);
                // (the first two corners are at the heel, one to either side of the arm's plane)
                [x[0], x[1], 0.5 * (p[0][2] + p[1][2])]
            }).collect();
            feet.sort_by(|a, b| a[0].total_cmp(&b[0]));
            let mut to = 0.0f32;
            for f in &feet {
                assert!(f[0] < to + 3e-3, "kind {kind}, low {low}: a gap from {to} to {}", f[0]);
                to = to.max(f[1]);
            }
            assert!(to > 199.9);
            assert!(feet.iter().all(|f| f[2].abs() <= SWAY));
            let span = feet.iter().map(|f| f[2]).fold([f32::MAX, f32::MIN], |e, v| [e[0].min(v), e[1].max(v)]);
            assert!(span[1] - span[0] > 0.25, "kind {kind}, low {low}: {span:?}");
            assert!(feet.windows(2).all(|w| (w[1][2] - w[0][2]).abs() < 0.35), "kind {kind}, low {low}");
        }
    }

    /// Each plant has its own green, length and reach, and none is far from the others.
    #[test]
    fn each_plant_has_its_own_green_and_size() {
        for kind in [10, 11] {
            let of: Vec<[f32; 4]> = plants_of_a_row(false, kind).iter().map(|(p, c)| {
                let ends = |k: usize| p.iter().map(|p| p[k]).fold([f32::MAX, f32::MIN], |e, v| [e[0].min(v), e[1].max(v)]);
                [c[1], c[0] / c[2], ends(0)[1] - ends(0)[0], ends(1)[1]]
            }).collect();
            for (k, (what, least, most)) in [("light", 0.06, 0.32), ("hue", 0.10, 0.75), ("length", 0.08, 0.35), ("height", 0.05, 0.60)].into_iter().enumerate() {
                let mean = of.iter().map(|v| v[k]).sum::<f32>() / of.len() as f32;
                let ends = of.iter().map(|v| v[k]).fold([f32::MAX, f32::MIN], |e, v| [e[0].min(v), e[1].max(v)]);
                let apart = (ends[1] - ends[0]) / if k < 2 { mean } else { 1.0 };
                assert!((least..most).contains(&apart), "kind {kind}, {what}: {ends:?}");
                let same = of.windows(2).filter(|w| (w[0][k] - w[1][k]).abs() < 1e-3).count();
                assert!(same * 20 < of.len(), "kind {kind}, {what}: {same} of {} as the one before", of.len());
            }
        }
    }

    /// Two bays are not alike: other parts of the picture, another height.
    #[test]
    fn no_two_bays_are_alike() {
        let all: Vec<[MeshBuilder; 2]> = (0..8).map(|k| bay_drawn(false, 10, [1.0, 0.0, 0.0], k)).collect();
        for (i, a) in all.iter().enumerate() {
            for b in &all[i + 1..] {
                assert!(a[1].uv != b[1].uv && a[1].pos != b[1].pos);
            }
        }
    }

    /// A bay is stored with the way of its row; a tree without one as it was, in six words.
    #[test]
    fn a_bay_is_stored_whole() {
        let bay = Call::Tree { tr: Tree { p: [1.0, 2.0, 3.0], height: 2.125, kind: 10, row: Some([0.6, -0.1, 0.8]) }, k: 9 };
        let tree = Call::Tree { tr: Tree { p: [1.0, 2.0, 3.0], height: 7.0, kind: 1, row: None }, k: 9 };
        for (call, words) in [(bay, 9), (tree, 6)] {
            let (kind, w) = call.to_words();
            assert_eq!((kind, w.len()), (0, words));
            assert_eq!(Call::from_words(kind, &w), Some(call));
        }
    }

    /// Without a model a tree is the code's, and so it is once the scope is left, however it is left.
    #[test]
    fn every_other_tree_is_the_codes() {
        use crate::tree_models::{KINDS, TREES};
        let o = overrides::of(&overrides::tests::assets());
        let same = |a: &MeshBuilder, b: &MeshBuilder| a.pos == b.pos && a.nor == b.nor && a.col == b.col;
        for low in [false, true] {
            for (_, kind) in KINDS.into_iter().filter(|k| !TREES.contains(&k.0)) {
                assert!(same(&drawn(Some(o.clone()), low, kind), &drawn(None, low, kind)), "kind {kind}");
            }
            // (nor do the others need a file, where one is there)
            let one = Arc::new(overrides::tests::one_of(2, overrides::tests::cypress(|_| {})));
            for kind in (0..=9).filter(|k| *k != 2) {
                assert!(same(&drawn(Some(one.clone()), low, kind), &drawn(None, low, kind)), "kind {kind}");
            }
            assert_eq!(drawn(None, low, 2).pos.len(), 3 * 6);
            assert!(same(&drawn(Some(Arc::default()), low, 2), &drawn(None, low, 2)));
        }
        let left = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| with_overrides(Some(o.clone()), || panic!("left"))));
        assert!(left.is_err());
        let mut b = MeshBuilder::new();
        Call::Tree { tr: Tree { p: [0.0; 3], height: HEIGHT, kind: 2, row: None }, k: 7 }.draw(&mut b);
        assert_eq!(b.pos.len(), 3 * 6);
    }
}

#[cfg(test)]
mod paving_tests {
    use super::*;
    use m7_scene::terrain::Surface;

    /// Whether a drawn colour is grass (the gore islands' and the flat fields' yellow-green,
    /// the hillsides' olive): clearly greener than blue and not redder than green.
    fn grassy(c: [f32; 4]) -> bool {
        c[1] - c[2] > 0.15 && c[1] >= c[0]
    }

    /// A strip's piece that crosses a junction's side ends there, wherever on the piece that is: no hole is left and nothing is
    /// painted twice.
    #[test]
    fn a_strips_piece_ends_at_a_junctions_side() {
        let rects = [[10.0, 20.0, -5.0, 5.0]];
        let cut = |s0: f64| super::outside(&rects, s0, s0 + 0.5, |s| [s, 0.0]);
        for side in [0.05, 0.24, 0.26, 0.45] {
            let (a, b) = cut(10.0 - side).unwrap();
            assert!(a == 10.0 - side && (b - 10.0).abs() < 0.01, "{side} m before it: {a} to {b}");
            let (a, b) = cut(20.0 - side).unwrap();
            assert!((a - 20.0).abs() < 0.01 && b == 20.5 - side, "{side} m before the far one: {a} to {b}");
        }
        assert_eq!((cut(15.0), cut(5.0)), (None, Some((5.0, 5.5))));
    }

    /// No grass lies on paving anywhere in the scene: no grass-coloured face of the terrain,
    /// the ribbons (verges, ground strips), the junction patches or the structures has its
    /// centre 0.1 m or more inside a carriageway's asphalt, paint or setts, a pavement or a
    /// junction's paving, or a hole or narrow seam of the paving (`SceneTerrain::paving_hole`), at or above
    /// that surface (a face 5 cm or more under it is hidden by it). The gore islands between
    /// two open ribbons and the raised islands' planted tops are not paving (the gore,
    /// `SceneTerrain::island_wedge`, is drawn as grass to the
    /// carriageways' edges on the paved gore, by design, e.g. km 11.6). In the village the
    /// gore rule took any unpaved spot with asphalt within 40 m all round for an island:
    /// grass patches in a piazza's asphalt, a grass strip over a street's half, a grass
    /// tongue on the shoulder beside the main road. Every chunk a road runs through.
    #[test]
    fn no_grass_on_paving() {
        for of in [crate::made::town(), crate::made::country()] {
            no_grass_on_the_paving_of(&RoadScene::made(of));
        }
    }

    fn no_grass_on_the_paving_of(road: &RoadScene) {
        let (scene, t) = (&road.scene, road.terrain.as_ref());
        let sh = shared(t, scene);
        let mut keys = std::collections::BTreeSet::new();
        for ri in 0..t.road_count() {
            for s in t.samples(ri) {
                keys.insert((
                    (s.p[0] / CHUNK).floor() as i32,
                    (s.p[1] / CHUNK).floor() as i32,
                ));
            }
        }
        let keys: Vec<(i32, i32)> = keys.into_iter().collect();
        let threads = std::thread::available_parallelism()
            .map_or(4, |n| n.get())
            .min(8);
        let next = std::sync::atomic::AtomicUsize::new(0);
        let found = std::sync::Mutex::new((0usize, 0usize, Vec::<(u8, [f32; 4])>::new()));
        std::thread::scope(|s| {
            for _ in 0..threads {
                s.spawn(|| loop {
                    let j = next.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
                    let Some(&key) = keys.get(j) else { break };
                    let (x0, z0) = (key.0 as f64 * CHUNK, key.1 as f64 * CHUNK);
                    let mut tiles = Tiles::chunk([x0, x0 + CHUNK, z0, z0 + CHUNK]);
                    terrain_mesh(&mut tiles, t, scene, &sh, key);
                    for ri in 0..t.road_count() {
                        road_mesh(&mut tiles, t, scene, &sh, ri, sh.rects.all());
                    }
                    crate::junction_view::spawn_junctions(&mut tiles, scene, t, &sh.isl);
                    crate::structures_view::spawn_structures(&mut tiles, scene, t);
                    let (mut grass, mut bad, mut at) = (0usize, 0usize, Vec::new());
                    for ((_, _, layer), b) in tiles.into_layers() {
                        if ![
                            0,
                            1,
                            crate::junction_view::LAYER_JUNCTION,
                            crate::structures_view::LAYER_STRUCTURES,
                        ]
                        .contains(&layer)
                        {
                            continue;
                        }
                        for (k, p) in b.pos.chunks(3).enumerate() {
                            if !grassy(b.col[3 * k]) {
                                continue;
                            }
                            grass += 1;
                            // (slivers under 0.02 m2 left out: nothing to see)
                            let (e1, e2) = (
                                Vec3::from(p[1]) - Vec3::from(p[0]),
                                Vec3::from(p[2]) - Vec3::from(p[0]),
                            );
                            if e1.cross(e2).length() * 0.5 < 0.02 {
                                continue;
                            }
                            let c = [
                                (p[0][0] + p[1][0] + p[2][0]) / 3.0,
                                (p[0][1] + p[1][1] + p[2][1]) / 3.0,
                                (p[0][2] + p[1][2] + p[2][2]) / 3.0,
                            ];
                            let (x, z) = (crate::meshes::wx(c[0]), crate::meshes::wz(c[2]));
                            // (hidden under the surface, or the planted top of a raised island)
                            if (c[1] as f64) < t.height_at(x, z) - 0.05 || sh.isl.near(x, z, 0.05) {
                                continue;
                            }
                            // (0.1 m or more inside it: the drawn edges and the surface's
                            // differ by millimetres to centimetres)
                            let paved_at = |x: f64, z: f64| {
                                (matches!(
                                    t.surface(x, z).0,
                                    Surface::Asphalt
                                        | Surface::Paint
                                        | Surface::Stone
                                        | Surface::Pavement
                                ) && !t.island_wedge(x, z))
                                    || t.paving_hole(x, z)
                            };
                            let paving =
                                [(0.0, 0.0), (0.1, 0.0), (-0.1, 0.0), (0.0, 0.1), (0.0, -0.1)]
                                    .iter()
                                    .all(|(dx, dz)| paved_at(x + dx, z + dz));
                            if paving {
                                bad += 1;
                                at.push((
                                    layer,
                                    [c[0], c[1], c[2], b.col[3 * k][1] - b.col[3 * k][2]],
                                ));
                            }
                        }
                    }
                    let mut f = found.lock().unwrap();
                    f.0 += grass;
                    f.1 += bad;
                    f.2.extend(at);
                });
            }
        });
        let (grass, bad, at) = found.into_inner().unwrap();
        let mut spots: std::collections::BTreeMap<(u8, i64, i64), usize> = Default::default();
        for (layer, c) in &at {
            *spots
                .entry((
                    *layer,
                    (c[0] / 10.0).floor() as i64,
                    (c[2] / 10.0).floor() as i64,
                ))
                .or_default() += 1;
        }
        for ((layer, i, k), n) in spots.iter().take(40) {
            eprintln!(
                "  grass on paving: layer {layer}, {n} faces near ({}, {})",
                i * 10 + 5,
                k * 10 + 5
            );
        }
        for (layer, c) in at.iter().take(12) {
            let (x, z) = (crate::meshes::wx(c[0]), crate::meshes::wz(c[2]));
            eprintln!("    layer {layer} ({x:.2}, {:.2}, {z:.2}) green-blue {:.2} surface {:?} h {:.2} patch {:?} wedge {} enclosed {} hole {}", c[1], c[3], t.surface(x, z).0, t.height_at(x, z), t.patch_sdf(x, z), t.island_wedge(x, z), t.enclosed_by_paving(x, z), t.paving_hole(x, z));
        }
        eprintln!(
            "{} chunks: {grass} grass-coloured faces, {bad} of them on paving",
            keys.len()
        );
        assert!(grass > 100, "{grass} faces of grass");
        assert_eq!(bad, 0, "grass on paving: {bad} faces");
    }
}

#[cfg(test)]
mod high_ground {
    use super::*;

    /// Above `BARE_FROM` every cover is bare rock, the hillsides' patches and terraces too;
    /// below it nothing changes with it.
    #[test]
    fn high_ground_is_bare_rock_whatever_grows_below() {
        let col = |cover, y, slope, x: f64| {
            let base = cover_rgb(cover);
            hillside_detail(ground_colour(base, base, &Tint::NONE, slope, y, 0.5), base, slope, x, -x, y, f32::NAN)
        };
        for k in 0..200 {
            let (x, slope) = (k as f64 * 31.0, 0.05 + 0.004 * k as f32);
            for cover in [Cover::Trees, Cover::Scrub, Cover::Grass] {
                assert_eq!(col(cover, 2600.0, slope, x), col(Cover::Rock, 2600.0, slope, x));
            }
            assert_ne!(col(Cover::Trees, 1900.0, slope, x), col(Cover::Rock, 1900.0, slope, x));
        }
    }
}

/// The ground's colours where an area gives it some (`area_look`).
#[cfg(test)]
mod area_tests {
    use super::*;
    use crate::area_look::tests::{entry, here, square, text};
    use crate::area_look::AreaLook;
    use crate::made::{cell, middle};
    use std::sync::Arc;

    const ROCK: [f32; 4] = [1.0, 0.0, 0.0, 1.0];
    const STEEP: [f32; 4] = [0.0, 1.0, 0.0, 1.0];
    const HILL: [f32; 4] = [0.0, 0.0, 1.0, 1.0];
    const SAND: [f32; 4] = [16.0 / 255.0, 16.0 / 255.0, 16.0 / 255.0, 1.0];
    const GRASS: [f32; 4] = [128.0 / 255.0, 64.0 / 255.0, 32.0 / 255.0, 1.0];

    /// Whole, 2 km to each side of the made-up brick's middle, in those colours.
    fn turned() -> Option<Arc<AreaLook>> {
        let colours = r#""rock": "FF0000", "steep": "00FF00", "hill": "0000FF", "sand": "101010", "grass": "804020""#;
        Some(here(&[("a.ron", text(&[entry("all", colours, 0.0, &square([0.0; 2], 2000.0))]))]))
    }

    fn close(a: [f32; 4], b: [f32; 4]) {
        assert!(a.iter().zip(b).all(|(a, b)| (a - b).abs() < 1e-6), "{a:?} for {b:?}");
    }

    /// The ground of kind `c` at the brick's middle.
    fn at(c: Cover, slope: f32, y: f32, jit: f32) -> [f32; 4] {
        let t = tint_at(middle(cell()));
        ground_colour(cover_rgb(c), shown(&t, c), &t, slope, y, jit)
    }

    /// `ground_colour` as it was before there were areas (a708e32e).
    fn plain(base: [f32; 4], slope: f32, y: f32, jitter: f32) -> [f32; 4] {
        let c = mix(base, HILL_GREEN, 0.8 * hillness(base, slope));
        let c = mix(c, [0.56, 0.52, 0.46, 1.0], ((slope - 0.7) / 0.8).clamp(0.0, 0.8));
        let c = mix(c, [0.58, 0.55, 0.40, 1.0], ((y - 150.0) / 500.0).clamp(0.0, 0.18));
        shade(mix(c, cover_rgb(Cover::Rock), bareness(y)), 0.93 + 0.14 * jitter)
    }

    #[test]
    fn without_a_look_the_ground_has_the_codes_colours_to_the_bit() {
        let p = middle(cell());
        let mut grid = m7_scene::format::CoverGrid::dense(p[0] - 8.0, p[1] - 8.0, 4.0, 4, 4, (0..16).map(|k| [2, 5, 1][k % 3]).collect());
        grid.far = m7_scene::lattice::Dense::default();
        for c in Cover::ALL {
            for (slope, y) in [0.0, 0.2, 0.9, 1.6].into_iter().flat_map(|s| [0.0, 400.0, 2300.0].map(|y| (s, y))) {
                // (the scope of a set that has none is the same as no scope)
                for look in [None, Some(Arc::default())] {
                    assert_eq!(with_area_look(look, || at(c, slope, y, 0.3)), plain(cover_rgb(c), slope, y, 0.3), "{c:?}");
                }
            }
        }
        for k in 0..40 {
            let (x, z) = (p[0] - 6.0 + 0.3 * k as f64, p[1] + 5.0 - 0.2 * k as f64);
            assert_eq!(shown_blend(&grid, x, z, &tint_at([x, z])), cover_blend(&grid, x, z));
        }
        assert_eq!(gore_grass(0.3, &tint_at(p)), plain(cover_rgb(Cover::Grass), 0.0, 0.0, 0.3));
    }

    #[test]
    fn an_area_colours_the_kind_the_hillside_and_the_steep_ground() {
        with_area_look(turned(), || {
            // (a jitter of a half shades by one)
            close(at(Cover::Rock, 0.0, 0.0, 0.5), ROCK);
            close(at(Cover::Rock, 0.0, 0.0, 1.0), shade(ROCK, 1.07));
            close(at(Cover::Rock, 1.5, 0.0, 0.5), mix(ROCK, STEEP, 0.8));
            // A kind it does not name keeps its own, and is on a slope towards the area's green.
            let share = 0.8 * hillness(cover_rgb(Cover::Trees), 0.3);
            assert!(share > 0.5);
            close(at(Cover::Trees, 0.0, 0.0, 0.5), cover_rgb(Cover::Trees));
            close(at(Cover::Trees, 0.3, 0.0, 0.5), mix(cover_rgb(Cover::Trees), HILL, share));
            // Over the tree line all is the area's rock.
            for c in [Cover::Trees, Cover::Sand, Cover::Paved] {
                close(at(c, 0.4, 2600.0, 0.5), ROCK);
            }
            // The sea's bed is not the land's to colour.
            close(at(Cover::Sea, 0.0, 0.0, 0.5), cover_rgb(Cover::Sea));
        });
    }

    #[test]
    fn the_kind_decides_and_the_area_colours() {
        let p = middle(cell());
        with_area_look(turned(), || {
            // Grass turned brown: as much of a hillside as grass is, not as the brown would be.
            let share = 0.8 * hillness(cover_rgb(Cover::Grass), 0.15);
            assert!(share > 0.05 && (share - 0.8 * hillness(GRASS, 0.15)).abs() > 0.05);
            close(at(Cover::Grass, 0.15, 0.0, 0.5), mix(GRASS, HILL, share));
            close(gore_grass(0.5, &tint_at(p)), GRASS);
        });
    }

    /// A beach turned dark is as wet at the waterline as before: the share of the wet band in its colour is the same.
    #[test]
    fn a_beach_turned_dark_keeps_its_wet_band() {
        let (scene, t) = crate::made::coast();
        let m = middle(cell());
        crate::meshes::with_origin([m[0].round(), m[1].round()], || {
            let mut wet = 0;
            for (x, z) in (0..20).flat_map(|i| (0..150).map(move |k| (m[0] - 600.0 + 40.0 * i as f64, m[1] + 740.0 + k as f64))) {
                if cover_blend(&scene.cover, x, z) != cover_rgb(Cover::Sand) {
                    continue;
                }
                let y = t.ground_at(x, z);
                let colour = || terrain_colour(t, scene, v3(x, y, z), 0.0, 0.5, y as f32, y as f32);
                let share = |c: [f32; 4], dry: [f32; 4]| (c[0] - dry[0]) / (0.46 - dry[0]);
                let before = share(colour(), plain(cover_rgb(Cover::Sand), 0.0, y as f32, 0.5));
                let after = share(with_area_look(turned(), colour), SAND);
                assert!((before - after).abs() < 1e-4, "{before} and {after} at {y} m");
                wet += (after > 0.3) as usize;
            }
            assert!(wet > 20, "{wet} places in the wet band");
        });
    }

    /// The ground's pictures ask it wherever they colour ground: with every kind of ground, the slopes' green and the
    /// steep earth turned red, no face is left in the green of a kind of the code's.
    #[test]
    fn no_face_of_ground_keeps_the_codes_green() {
        let red: Vec<String> = m7_scene::placed::Tone::ALL.iter().map(|t| format!("{:?}: \"FF0000\"", t.name())).collect();
        let look = Some(here(&[("a.ron", text(&[entry("all", &red.join(", "), 0.0, &square([0.0; 2], 4000.0))]))]));
        // (the grass of an island between ribbons: a shade of it, on the layers of the roads and of the junctions)
        let grass = gore_grass(0.5, &Tint::NONE);
        let is = |c: &[f32; 4]| {
            let k = c[0] / grass[0];
            (0.92..1.08).contains(&k) && (0..3).all(|j| (c[j] - k * grass[j]).abs() < 1e-3)
        };
        let m = middle(cell());
        let (i, k) = ((m[0] / CHUNK).floor() as i32, (m[1] / CHUNK).floor() as i32);
        let mut before = [0; 2];
        for made in [crate::made::town(), crate::made::country()] {
            let road = RoadScene::made(made);
            crate::meshes::with_origin([i as f64 * CHUNK, k as f64 * CHUNK], || {
                let sh = shared(&road.terrain, &road.scene);
                for key in (-3..3).flat_map(|a| (-3..3).map(move |b| (i + a, k + b))) {
                    let bb = [key.0 as f64 * CHUNK, (key.0 + 1) as f64 * CHUNK, key.1 as f64 * CHUNK, (key.1 + 1) as f64 * CHUNK];
                    let count = || chunk_tiles(&road, &sh, key, Tiles::chunk(bb)).into_layers().filter(|((_, _, l), _)| [0, 1, crate::junction_view::LAYER_JUNCTION, LAYER_MINOR].contains(l)).fold([0; 2], |mut n, ((_, _, l), b)| {
                        n[(l > 0) as usize] += b.col.iter().filter(|c| is(c)).count();
                        n
                    });
                    let n = count();
                    before = [before[0] + n[0], before[1] + n[1]];
                    assert_eq!(with_area_look(look.clone(), count), [0; 2], "chunk {key:?}");
                }
            });
        }
        println!("{before:?} corners in that grass without it: the terrain's, the roads' and the junctions'");
        assert!(before[0] > 100);
    }

    #[test]
    fn the_look_is_put_back() {
        let p = middle(cell());
        let rock = || shown(&tint_at(p), Cover::Rock);
        let left = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| with_area_look(turned(), || panic!("left"))));
        assert!(left.is_err());
        assert_eq!(rock(), cover_rgb(Cover::Rock));
        with_area_look(turned(), || {
            close(rock(), ROCK);
            assert_eq!(with_area_look(None, rock), cover_rgb(Cover::Rock));
            close(rock(), ROCK);
        });
    }
}

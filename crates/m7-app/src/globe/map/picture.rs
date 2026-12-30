//! A cell of the map as a picture: the relief from the heights, lit from the north-west, the land by its height or in the
//! game's colours, what grows on it, the lakes and the sea; and the piece of the sphere it is laid on.

use super::*;
use crate::road_view;
use bevy::image::{ImageAddressMode, ImageFilterMode, ImageSampler, ImageSamplerDescriptor};
use bevy::render::render_resource::{Extent3d, TextureDimension, TextureFormat};
use m7_open_format::NONE;
use m7_osm_format::land;
use m7_scene::Cover;

/// The game's class of ground for what the map says grows there.
fn class_of(kind: u8) -> Cover {
    match kind {
        land::TREES => Cover::Trees,
        land::SCRUB => Cover::Scrub,
        land::ORCHARD => Cover::Orchard,
        land::ROCK => Cover::Rock,
        land::GRAVEL => Cover::Gravel,
        land::SAND => Cover::Sand,
        land::WETLAND => Cover::Wetland,
        land::TOWN | land::PARKING | land::SQUARE => Cover::Paved,
        _ => Cover::Grass,
    }
}

/// What varies slowly over a picture, worked out every eighth pixel: the light on the large forms, and how much of the
/// land cover is shown.
pub(super) struct Slow {
    n: usize,
    v: Vec<[f32; 2]>,
}

impl Slow {
    pub(super) fn of(b: &Box2, height: impl Fn(f64, f64) -> f32, cover: impl Fn(P) -> f32) -> Slow {
        let side = b.n / 8 + 2;
        let one = |m: usize| {
            let (x, z) = (b.x0 + (8 * (m % side)) as f64 * b.px, b.z0 + (8 * (m / side)) as f64 * b.px);
            const D: f64 = 260.0;
            let (mut gx, mut gz) = (0.0, 0.0);
            for o in [-200.0, 0.0, 200.0] {
                gx += (height(x + D, z + o) - height(x - D, z + o)) / (6.0 * D as f32);
                gz += (height(x + o, z + D) - height(x + o, z - D)) / (6.0 * D as f32);
            }
            [light(1.5 * gx, 1.5 * gz), cover([x, z])]
        };
        Slow { n: b.n, v: (0..side * side).map(one).collect() }
    }

    fn at(&self, m: usize) -> [f32; 2] {
        let (n, side) = (self.n, self.n / 8 + 2);
        let (u, v) = ((m % n) as f32 / 8.0, (m / n) as f32 / 8.0);
        let (i, k) = (u as usize, v as usize);
        let (s, t) = (u - i as f32, v - k as f32);
        let g = |a: usize, b: usize| self.v[(k + b) * side + i + a];
        [0, 1].map(|d| (1.0 - t) * ((1.0 - s) * g(0, 0)[d] + s * g(1, 0)[d]) + t * ((1.0 - s) * g(0, 1)[d] + s * g(1, 1)[d]))
    }
}

/// How light ground of this slope is under a light from the north-west, 45 degrees high: 1 where it is level.
fn light(gx: f32, gz: f32) -> f32 {
    Vec3::new(-gx, 1.0, -gz).normalize().dot(Vec3::new(-0.5, std::f32::consts::FRAC_1_SQRT_2, -0.5)).max(0.0) * std::f32::consts::SQRT_2
}

/// The relief goes over into the globe's plain land over this much ground at the region's edge [m].
pub(super) const FADE: f64 = 7_000.0;

/// The land by its height [m]: a drawing's choice.
const HEIGHTS: [(f32, C3); 7] = [
    (0.0, [0.875, 0.905, 0.800]),
    (250.0, [0.905, 0.920, 0.815]),
    (700.0, [0.940, 0.930, 0.840]),
    (1300.0, [0.930, 0.900, 0.825]),
    (1900.0, [0.905, 0.885, 0.850]),
    (2500.0, [0.940, 0.940, 0.940]),
    (3100.0, [0.985, 0.990, 1.000]),
];

fn cover_of(kind: u8) -> Option<(C3, f32)> {
    Some(match kind {
        land::TREES => ([0.690, 0.800, 0.620], 0.85),
        land::SCRUB => ([0.790, 0.840, 0.660], 0.75),
        land::ORCHARD => ([0.850, 0.875, 0.640], 0.80),
        land::GRASS => ([0.850, 0.905, 0.720], 0.75),
        land::PITCH | land::CEMETERY => ([0.740, 0.860, 0.680], 0.80),
        land::ROCK | land::GRAVEL => ([0.860, 0.845, 0.820], 0.85),
        land::SAND => ([0.955, 0.910, 0.760], 0.90),
        land::WETLAND => ([0.770, 0.860, 0.800], 0.70),
        land::TOWN => ([0.900, 0.865, 0.835], 0.90),
        land::PARKING | land::SQUARE => ([0.925, 0.915, 0.900], 0.90),
        land::POOL => (PALE.water, 1.0),
        _ => return None,
    })
}

fn mix(a: C3, b: C3, t: f32) -> C3 {
    [0, 1, 2].map(|i| a[i] + (b[i] - a[i]) * t)
}

pub(super) fn soft(a: f32, b: f32, x: f32) -> f32 {
    let t = ((x - a) / (b - a)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

fn by_height(h: f32) -> C3 {
    let k = HEIGHTS.iter().position(|s| s.0 > h).unwrap_or(HEIGHTS.len()).clamp(1, HEIGHTS.len() - 1);
    let (a, b) = (HEIGHTS[k - 1], HEIGHTS[k]);
    mix(a.1, b.1, ((h - a.0) / (b.0 - a.0)).clamp(0.0, 1.0))
}

/// Heights on a whole window of nodes, no gaps left, and how much of a node is land (0: the sea).
pub(super) struct Field {
    pub(super) i0: i64,
    pub(super) k0: i64,
    pub(super) ni: usize,
    h: Vec<f32>,
    land: Vec<f32>,
}

impl Field {
    /// The height and the share of land at a place in nodes, smooth in its slope too (a cubic B-spline).
    pub(super) fn at(&self, u: f64, v: f64) -> (f32, f32) {
        let nk = self.h.len() / self.ni;
        let (i, k) = (u.floor(), v.floor());
        let w = |t: f64| {
            let s = 1.0 - t;
            [s * s * s, 3.0 * t * t * t - 6.0 * t * t + 4.0, 3.0 * s * s * s - 6.0 * s * s + 4.0, t * t * t].map(|x| (x / 6.0) as f32)
        };
        let (a, b) = (w(u - i), w(v - k));
        let (mut h, mut l) = (0.0, 0.0);
        for (dk, wk) in b.iter().enumerate() {
            let kk = (k as i64 - self.k0 + dk as i64 - 1).clamp(0, nk as i64 - 1) as usize;
            for (di, wi) in a.iter().enumerate() {
                let ii = (i as i64 - self.i0 + di as i64 - 1).clamp(0, self.ni as i64 - 1) as usize;
                h += wk * wi * self.h[kk * self.ni + ii];
                l += wk * wi * self.land[kk * self.ni + ii];
            }
        }
        (h, l)
    }
}

/// The place in the coarse model's nodes of a direction.
pub(super) fn node_of(d: [f64; 3]) -> P {
    let ll = s2cell::latlon_of_xyz(d);
    [(ll[1] * 3600.0 - 0.5) / 2.0, (0.5 - ll[0] * 3600.0) / 2.0]
}

/// The coarse ground of level-9 cell `c`: its own nodes and those beside it.
pub(super) fn coarse_field(f: &S2Frame, c: Cell, fars: &[Arc<Far>], listed: &BTreeSet<Cell>) -> Field {
    let bb = f.bbox(c);
    let at = [(0, 2), (0, 3), (1, 2), (1, 3)].map(|(a, b)| node_of(f.xyz(bb[a], bb[b])));
    let lo = [0, 1].map(|d| at.iter().map(|p| p[d]).fold(f64::INFINITY, f64::min) as i64 - 24);
    let hi = [0, 1].map(|d| at.iter().map(|p| p[d]).fold(f64::NEG_INFINITY, f64::max) as i64 + 24);
    let (ni, nk) = ((hi[0] - lo[0]) as usize, (hi[1] - lo[1]) as usize);
    let (mut h, mut land) = (vec![f32::NAN; ni * nk], vec![1.0; ni * nk]);
    for g in fars {
        let n = &g.nodes;
        for k in n.k0.max(lo[1])..(n.k0 + n.nk as i64).min(hi[1]) {
            for i in n.i0.max(lo[0])..(n.i0 + n.ni as i64).min(hi[0]) {
                let v = n.v[(k - n.k0) as usize * n.ni + (i - n.i0) as usize];
                if v != NONE {
                    let m = (k - lo[1]) as usize * ni + (i - lo[0]) as usize;
                    h[m] = v as f32 * 0.1;
                    land[m] = if v == 0 { 0.0 } else { 1.0 };
                }
            }
        }
    }
    // (a node missing in a cell that is listed is the sea; one of a cell that is not is not known)
    for m in (0..h.len()).filter(|&m| h[m].is_nan()).collect::<Vec<_>>() {
        let (i, k) = (lo[0] + (m % ni) as i64, lo[1] + (m / ni) as i64);
        let (lon, lat) = ((2.0 * i as f64 + 0.5) / 3600.0, (0.5 - 2.0 * k as f64) / 3600.0);
        if listed.contains(&Cell::of_latlon(lat, lon, 9)) {
            (h[m], land[m]) = (0.0, 0.0);
        }
    }
    let mut field = Field { i0: lo[0], k0: lo[1], ni, h, land };
    close(&mut field);
    field
}

/// The gaps that are left, from what lies beside them.
fn close(f: &mut Field) {
    let (ni, nk) = (f.ni, f.h.len() / f.ni);
    if f.h.iter().all(|h| h.is_nan()) {
        f.h.fill(0.0);
        f.land.fill(0.0);
        return;
    }
    for step in 0..4 {
        for m in 0..ni * nk {
            let m = if step % 2 == 0 { m } else { ni * nk - 1 - m };
            if !f.h[m].is_nan() {
                continue;
            }
            let (i, k) = (m % ni, m / ni);
            let beside = [(i > 0).then(|| m - 1), (i + 1 < ni).then_some(m + 1), (k > 0).then(|| m - ni), (k + 1 < nk).then_some(m + ni)];
            if let Some(n) = beside.into_iter().flatten().find(|&n| !f.h[n].is_nan()) {
                (f.h[m], f.land[m]) = (f.h[n], f.land[n]);
            }
        }
    }
}

/// The picture of a box of a frame: `n` by `n` pixels of `px` metres from (`x0`, `z0`).
#[derive(Clone, Copy)]
pub(super) struct Box2 {
    x0: f64,
    z0: f64,
    px: f64,
    /// Pixels along a side.
    n: usize,
}

impl Box2 {
    pub(super) fn round(b: [f64; 4], n: usize) -> Box2 {
        let px = (b[1] - b[0]).max(b[3] - b[2]) / (n as f64 - 8.0);
        Box2 { x0: b[0] - 4.0 * px, z0: b[2] - 4.0 * px, px, n }
    }
    fn of(&self, p: P) -> P {
        [(p[0] - self.x0) / self.px, (p[1] - self.z0) / self.px]
    }
}

/// How much of each pixel lies in the rings (an odd number of times), added to `cov`.
pub(super) fn fill(cov: &mut [f32], b: &Box2, rings: &[Vec<[i32; 2]>]) {
    let side = b.n;
    let rings: Vec<Vec<P>> = rings.iter().map(|r| r.iter().map(|p| b.of([p[0] as f64 * 0.01, p[1] as f64 * 0.01])).collect()).collect();
    let (lo, hi) = rings.iter().flatten().fold((f64::INFINITY, f64::NEG_INFINITY), |a, p| (a.0.min(p[1]), a.1.max(p[1])));
    if !(hi > 0.0 && lo < side as f64) {
        return;
    }
    const SUB: usize = 4;
    let mut xs: Vec<f64> = Vec::new();
    for row in lo.max(0.0) as usize..=(hi.max(0.0) as usize).min(side - 1) {
        for s in 0..SUB {
            let y = row as f64 + (s as f64 + 0.5) / SUB as f64;
            xs.clear();
            for r in &rings {
                for (n, a) in r.iter().enumerate() {
                    let c = r[(n + 1) % r.len()];
                    if (a[1] <= y) != (c[1] <= y) {
                        xs.push(a[0] + (y - a[1]) / (c[1] - a[1]) * (c[0] - a[0]));
                    }
                }
            }
            xs.sort_by(f64::total_cmp);
            for w in xs.chunks_exact(2) {
                let (a, c) = (w[0].clamp(0.0, side as f64), w[1].clamp(0.0, side as f64));
                let mut i = a as usize;
                while (i as f64) < c && i < side {
                    cov[row * side + i] += ((c.min(i as f64 + 1.0) - a.max(i as f64)) / SUB as f64) as f32;
                    i += 1;
                }
            }
        }
    }
}

/// The ground nothing maps, as the game colours it (`stream::far_base`), but the mean of its scrub, trees and dry grass:
/// from above their regular mixture is a pattern.
fn unmapped(h: f32, slope: f32, tint: &road_view::Tint) -> ([f32; 4], [f32; 4]) {
    static SHARES: std::sync::OnceLock<[(Cover, f32); 3]> = std::sync::OnceLock::new();
    let shares = SHARES.get_or_init(|| {
        let n = 200;
        let all: Vec<_> = (0..n * n).map(|m| Cover::unmapped(100.0, 0.0, (m % n) as f64 * 37.0, (m / n) as f64 * 41.0)).collect();
        [Cover::Scrub, Cover::Trees, Cover::Grass].map(|c| (c, all.iter().filter(|a| **a == c).count() as f32 / all.len() as f32))
    });
    let here = Cover::unmapped(h as f64, slope as f64, 0.0, 0.0);
    if matches!(here, Cover::Rock | Cover::Sand) {
        return (road_view::cover_rgb(here), road_view::shown(tint, here));
    }
    let mean = |of: &dyn Fn(Cover) -> [f32; 4]| {
        let c = shares.map(|(c, t)| of(c).map(|v| v * t));
        std::array::from_fn(|j| c[0][j] + c[1][j] + c[2][j])
    };
    (mean(&road_view::cover_rgb), mean(&|c| road_view::shown(tint, c)))
}

/// The colours of a cell's picture. `cover`: the land cover is drawn too.
pub(super) fn picture(b: &Box2, at: impl Fn(f64, f64) -> (f32, f32), slow: &Slow, maps: &[Arc<Map>], cover: bool, dark: bool) -> Vec<C3> {
    let n = b.n;
    let place = |m: usize| [b.x0 + ((m % n) as f64 + 0.5) * b.px, b.z0 + ((m / n) as f64 + 0.5) * b.px];
    let (h, sea): (Vec<f32>, Vec<f32>) = (0..n * n).map(|m| at(place(m)[0], place(m)[1])).unzip();
    let grad: Vec<[f32; 2]> = (0..n * n)
        .map(|m| {
            let (i, k, w) = (m % n, m / n, 2.0 * b.px as f32);
            [(h[k * n + (i + 1).min(n - 1)] - h[k * n + i.saturating_sub(1)]) / w, (h[(k + 1).min(n - 1) * n + i] - h[k.saturating_sub(1) * n + i]) / w]
        })
        .collect();
    let slope = |m: usize| grad[m][0].hypot(grad[m][1]);
    let slows: Vec<[f32; 2]> = (0..n * n).map(|m| slow.at(m)).collect();
    let mut out: Vec<C3> = if dark { Vec::new() } else { h.iter().map(|h| by_height(*h)).collect() };
    // (the code's colour, which decides, and the one shown, by the areas: as the far view's ground, `world_bake::Land::node`)
    let tints: Vec<_> = if dark { (0..n * n).map(|m| road_view::tint_at(place(m))).collect() } else { Vec::new() };
    let mut both: Vec<_> = if dark { (0..n * n).map(|m| unmapped(h[m], slope(m), &tints[m])).collect() } else { Vec::new() };
    let ink = Ink::of(dark);
    let mut cov = vec![0f32; n * n];
    if cover {
        // (by kind, so that two bricks' parts of one wood meet without a line)
        for kind in [land::GRASS, land::ROCK, land::GRAVEL, land::SCRUB, land::ORCHARD, land::WETLAND, land::TREES, land::TOWN, land::SAND, land::CEMETERY, land::PITCH, land::PARKING, land::SQUARE, land::POOL] {
            let Some((colour, much)) = cover_of(kind) else { continue };
            cov.fill(0.0);
            maps.iter().for_each(|m| m.land.iter().filter(|l| l.kind == kind).for_each(|l| fill(&mut cov, b, &l.rings)));
            for m in (0..n * n).filter(|&m| cov[m] > 0.0) {
                let t = cov[m].min(1.0) * slows[m][1];
                if dark {
                    let (base, seen) = (road_view::cover_rgb(class_of(kind)), road_view::shown(&tints[m], class_of(kind)));
                    for j in 0..4 {
                        both[m].0[j] += (base[j] - both[m].0[j]) * t;
                        both[m].1[j] += (seen[j] - both[m].1[j]) * t;
                    }
                } else {
                    out[m] = mix(out[m], colour, much * t);
                }
            }
        }
    }
    if dark {
        out = (0..n * n).map(|m| road_view::ground_colour(both[m].0, both[m].1, &tints[m], slope(m), h[m], 0.5)).map(|c| [c[0], c[1], c[2]]).collect();
    }
    for m in 0..n * n {
        let s = 0.55 * light(1.15 * grad[m][0], 1.15 * grad[m][1]) + 0.45 * slows[m][0];
        out[m] = if dark {
            out[m].map(|v| v * (0.58 + 0.42 * s))
        } else if s < 1.0 {
            // (shadows cool, lights warm)
            let t = 0.80 * (1.0 - s).min(1.0);
            [0.42, 0.47, 0.60].iter().zip(out[m]).map(|(d, c)| c * (1.0 - t * (1.0 - d))).collect::<Vec<_>>().try_into().unwrap()
        } else {
            mix(out[m], [1.0, 0.99, 0.94], ((s - 1.0) * 1.1).min(0.65))
        };
    }
    cov.fill(0.0);
    maps.iter().for_each(|m| m.waters.iter().for_each(|w| fill(&mut cov, b, &w.rings)));
    for m in 0..n * n {
        // (the shore a little darker, over a pixel or two)
        let lake = cov[m].min(1.0);
        out[m] = mix(mix(out[m], ink.water, lake), ink.shore, 0.5 * (1.0 - (2.0 * lake - 1.0).abs()));
        let edge = soft(0.44, 0.56, sea[m]);
        out[m] = mix(mix(ink.sea, out[m], edge), ink.shore, 0.45 * (1.0 - (2.0 * edge - 1.0).abs()));
    }
    out
}

/// A picture with its smaller copies, averaged as the colours are stored (sRGB): a choice, for a map.
pub(super) fn image(mut now: Vec<C3>, side: usize) -> Image {
    let (mut data, mut n, mut levels) = (Vec::with_capacity(side * side * 16 / 3), side, 0);
    loop {
        data.extend(now.iter().flat_map(|c| [c[0], c[1], c[2], 1.0].map(|v| (v.clamp(0.0, 1.0) * 255.0).round() as u8)));
        levels += 1;
        if n == 1 {
            break;
        }
        let half = n / 2;
        now = (0..half * half)
            .map(|m| {
                let (x, y) = (2 * (m % half), 2 * (m / half));
                [0, 1, 2].map(|i| 0.25 * (now[y * n + x][i] + now[y * n + x + 1][i] + now[(y + 1) * n + x][i] + now[(y + 1) * n + x + 1][i]))
            })
            .collect();
        n = half;
    }
    let size = Extent3d { width: side as u32, height: side as u32, depth_or_array_layers: 1 };
    let mut im = Image::new(size, TextureDimension::D2, data[..4 * side * side].to_vec(), TextureFormat::Rgba8UnormSrgb, RenderAssetUsages::RENDER_WORLD);
    im.texture_descriptor.mip_level_count = levels;
    im.data = Some(data);
    im.sampler = ImageSampler::Descriptor(ImageSamplerDescriptor {
        address_mode_u: ImageAddressMode::ClampToEdge,
        address_mode_v: ImageAddressMode::ClampToEdge,
        mag_filter: ImageFilterMode::Linear,
        min_filter: ImageFilterMode::Linear,
        mipmap_filter: ImageFilterMode::Linear,
        anisotropy_clamp: 4,
        ..default()
    });
    im
}

/// The cell on the sphere with its picture on it. `clear`: how much of the picture is seen at a place.
pub(super) fn sheet(f: &S2Frame, c: Cell, b: &Box2, clear: impl Fn(P) -> f32) -> Mesh {
    const M: usize = 24;
    let k = f.corners(c);
    let (mut pos, mut nor, mut uv, mut col, mut idx) = (Vec::new(), Vec::new(), Vec::new(), Vec::new(), Vec::new());
    for t in 0..=M {
        for s in 0..=M {
            let (s, t) = (s as f64 / M as f64, t as f64 / M as f64);
            let p = [0, 1].map(|d| (1.0 - t) * ((1.0 - s) * k[0][d] + s * k[1][d]) + t * ((1.0 - s) * k[3][d] + s * k[2][d]));
            let d = unit(f.xyz(p[0], p[1]));
            pos.push(vertex(d, R));
            nor.push(vertex(d, 1.0));
            uv.push(b.of(p).map(|v| (v / b.n as f64) as f32));
            col.push([1.0, 1.0, 1.0, clear(p)]);
        }
    }
    let w = M as u32 + 1;
    for t in 0..M as u32 {
        for s in 0..M as u32 {
            let a = t * w + s;
            idx.extend([a, a + 1, a + w + 1, a, a + w + 1, a + w]);
        }
    }
    Mesh::new(PrimitiveTopology::TriangleList, RenderAssetUsages::RENDER_WORLD)
        .with_inserted_attribute(Mesh::ATTRIBUTE_POSITION, pos)
        .with_inserted_attribute(Mesh::ATTRIBUTE_NORMAL, nor)
        .with_inserted_attribute(Mesh::ATTRIBUTE_UV_0, uv)
        .with_inserted_attribute(Mesh::ATTRIBUTE_COLOR, col)
        .with_inserted_indices(Indices::U32(idx))
}

/// A brick's ground every 16 m over the box of its picture, gone over into the coarse one where it ends; and how much of
/// each node is the finer's.
pub(super) fn fine_field(b: &Box2, near: &[Arc<Far>], coarse: &impl Fn(f64, f64) -> (f32, f32)) -> (Field, Vec<f32>) {
    const PAST: usize = 48;
    let bb = [b.x0, b.z0].map(|v| (v / 16.0).floor() as i64 - PAST as i64);
    let side = (b.n as f64 * b.px / 16.0) as usize + 2 * PAST + 2;
    let node = |m: usize| (bb[0] + (m % side) as i64, bb[1] + (m / side) as i64);
    let low: Vec<_> = (0..side * side).map(|m| coarse(node(m).0 as f64 * 16.0, node(m).1 as f64 * 16.0)).collect();
    let own: Vec<_> = (0..side * side).map(|m| near.iter().find_map(|g| g.nodes.get(node(m).0, node(m).1))).collect();
    // How far a node lies in the finer ground: all of it from some 600 m in. (The sea is no edge of it.)
    let mut far_in: Vec<f32> = (0..side * side).map(|m| if own[m].is_some() || low[m].1 < 0.5 { 60.0 } else { 0.0 }).collect();
    for back in [false, true] {
        for m in 0..side * side {
            let m = if back { side * side - 1 - m } else { m };
            let (i, k) = (m % side, m / side);
            for (di, dk, l) in [(-1i64, 0i64, 1.0f32), (0, -1, 1.0), (-1, -1, 1.414), (1, -1, 1.414)] {
                let (a, q) = if back { (i as i64 - di, k as i64 - dk) } else { (i as i64 + di, k as i64 + dk) };
                if a >= 0 && q >= 0 && a < side as i64 && q < side as i64 {
                    far_in[m] = far_in[m].min(far_in[q as usize * side + a as usize] + l);
                }
            }
        }
    }
    let t: Vec<f32> = far_in.iter().map(|d| soft(1.0, 38.0, *d)).collect();
    let (h, land) = (0..side * side)
        .map(|m| own[m].map_or(low[m], |h| (low[m].0 + (h as f32 * 0.01 - low[m].0) * t[m], low[m].1 + (1.0 - low[m].1) * t[m].max(if low[m].1 < 0.9 { 1.0 } else { 0.0 }))))
        .unzip();
    (Field { i0: bb[0], k0: bb[1], ni: side, h, land }, t)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A square with a square hole covers what lies between them, to a part of a pixel; what lies outside the picture
    /// is left out.
    #[test]
    fn rings_cover_what_lies_between_them() {
        let b = Box2 { x0: 0.0, z0: 0.0, px: 1.0, n: 16 };
        let square = |a: i32, c: i32| vec![[a, a], [c, a], [c, c], [a, c]];
        let of = |rings: &[Vec<[i32; 2]>]| {
            let mut cov = vec![0.0; 256];
            fill(&mut cov, &b, rings);
            cov
        };
        // (corners in centimetres: 2 to 10.5 m, the hole 4 to 6 m)
        let cov = of(&[square(200, 1050), square(400, 600)]);
        assert_eq!((cov[3 * 16 + 3], cov[5 * 16 + 5], cov[5 * 16 + 10], cov[16 + 1]), (1.0, 0.0, 0.5, 0.0));
        assert!((cov.iter().sum::<f32>() - (8.5 * 8.5 - 4.0)).abs() < 1e-3);
        assert_eq!(of(&[square(-5000, 5000)]), vec![1.0; 256]);
        assert_eq!(of(&[square(2000, 3000)]), vec![0.0; 256]);
    }

    /// Level ground is lit as it is; a slope to the north-west more, one to the south-east less.
    #[test]
    fn the_light_comes_from_the_north_west() {
        assert!((light(0.0, 0.0) - 1.0).abs() < 1e-6);
        // (x to the east, z to the south: ground that falls to the north-west rises along both)
        assert!(light(0.5, 0.5) > 1.1 && light(-0.5, -0.5) < 0.6);
    }
}

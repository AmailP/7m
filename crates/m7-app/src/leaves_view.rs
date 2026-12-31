//! The leaves of the vines on a pergola: a stretch of its canopy painted in code, seen through between the leaves. A bay
//! (`road_view::pergola`) shows a part of it on a few faces, each bay another, so its outline is that of the leaves. No shader of
//! ours: what is not leaf is left out by the engine's own mask, in the shadows too. All of it is by eye, held against no
//! measurement; the leaves are twice as large as a vine's, or none would be seen from a car.

use bevy::asset::RenderAssetUsages;
use bevy::image::{ImageAddressMode, ImageFilterMode, ImageSampler, ImageSamplerDescriptor};
use bevy::prelude::*;
use bevy::render::render_resource::{Extent3d, TextureDimension, TextureFormat};
use std::f32::consts::{PI, TAU};

/// The leaves' draw layer and group: drawn as far as the trees, and shading as they do.
pub(crate) const LAYER_LEAVES: u8 = 22;
/// What the picture shows [m]: so much of a row, where it repeats, and so much from the arms' heel outwards.
pub(crate) const SPAN: [f32; 2] = [5.0, 3.0];
/// Where the arms end in it [m]: a double pergola's are 2.14 m long, a single one's 2.20 m. Past it shoots hang.
pub(crate) const ARM: f32 = 2.17;
/// Its size [texels], half as many high: one for every level, since the leaves are what the vines look like. (2.7 MB with its copies.)
const WIDE: usize = 1024;

/// sRGB.
const GREENS: [[f32; 3]; 6] = [[0.36, 0.50, 0.20], [0.44, 0.56, 0.23], [0.28, 0.42, 0.16], [0.41, 0.49, 0.20], [0.55, 0.58, 0.28], [0.32, 0.47, 0.21]];
const CANE: [f32; 3] = [0.42, 0.33, 0.23];
/// How many leaves are tried, and of how many the canopy is where it is thickest.
const TRIED: usize = 1500;
const THICKEST: f32 = 0.55;

/// Numbers from 0 to 1, the same on every machine.
struct Draw(u64);

impl Draw {
    fn next(&mut self) -> f32 {
        self.0 = self.0.wrapping_add(0x9E37_79B9_7F4A_7C15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        ((z ^ (z >> 31)) >> 40) as f32 / (1u64 << 24) as f32
    }

    fn within(&mut self, a: f32, b: f32) -> f32 {
        a + (b - a) * self.next()
    }
}

/// The picture: red, green and blue in sRGB, and how much of a texel is leaf.
struct Canvas {
    size: [usize; 2],
    px: Vec<[f32; 4]>,
}

impl Canvas {
    /// Paints what `at` says of a place [m] from the middle (u along the row, m outwards), up to `r` from it; round the row's end.
    fn dab(&mut self, [u, m]: [f32; 2], r: f32, at: impl Fn(f32, f32) -> Option<[f32; 3]>) {
        let [w, h] = self.size;
        let per = [w as f32 / SPAN[0], h as f32 / SPAN[1]];
        let (c, reach) = ([u * per[0], m * per[1]], per.map(|p| (r * p).ceil() as i32 + 1));
        for y in (c[1] as i32 - reach[1]).max(0)..=(c[1] as i32 + reach[1]).min(h as i32 - 1) {
            for x in c[0] as i32 - reach[0]..=c[0] as i32 + reach[0] {
                if let Some([r, g, b]) = at((x as f32 + 0.5 - c[0]) / per[0], (y as f32 + 0.5 - c[1]) / per[1]) {
                    self.px[y as usize * w + x.rem_euclid(w as i32) as usize] = [r, g, b, 1.0];
                }
            }
        }
    }

    /// A vine's leaf: five lobes, a notch at the stalk, a darker middle vein, lighter towards one side.
    fn leaf(&mut self, at: [f32; 2], r: f32, turn: f32, c: [f32; 3]) {
        self.dab(at, r, |dx, dy| {
            let (a, q) = (dy.atan2(dx) - turn, dx.hypot(dy) / r);
            let from_stalk = PI - a.sin().atan2(a.cos()).abs();
            let edge = (0.74 + 0.24 * (2.5 * a).cos().abs()) * (1.0 - 0.55 * (-12.0 * from_stalk * from_stalk).exp());
            let light = 1.0 + 0.16 * (0.6 * dx - 0.8 * dy) / r - if (a.sin() * q).abs() < 0.05 { 0.10 } else { 0.0 };
            (q < edge).then(|| c.map(|v| v * light))
        });
    }
}

fn painted(w: usize) -> Canvas {
    // (what is not leaf has the leaves' mean, which shows through nowhere)
    let mut on = Canvas { size: [w, w / 2], px: vec![[0.33, 0.45, 0.19, 0.0]; w * w / 2] };
    let mut d = Draw(7);
    // The canes, under the leaves.
    for _ in 0..16 {
        let (u, lean, long) = (d.within(0.0, SPAN[0]), d.within(-0.25, 0.25), d.within(1.4, 2.3));
        for m in (0..(long / 0.012) as usize).map(|n| 0.012 * n as f32) {
            on.dab([(u + lean * m).rem_euclid(SPAN[0]), m], 0.011, |dx, dy| (dx.hypot(dy) < 0.011).then_some(CANE));
        }
    }
    // Shoots that hang from the arms' ends: where along the row, and how long.
    let shoots: Vec<[f32; 2]> = (0..9).map(|_| [d.within(0.0, SPAN[0]), d.within(0.25, 0.78)]).collect();
    // The leaves stand in clumps, with gaps between: waves along the row, each aslant by another angle.
    let mut c = Draw(21);
    let waves: Vec<[f32; 4]> = (1..=6).map(|k| [k as f32, c.within(0.0, TAU), c.within(-2.2, 2.2), 0.55 / (k as f32).sqrt()]).collect();
    let clump = |u: f32, m: f32| waves.iter().map(|[k, a, aslant, high]| high * (k * TAU * u / SPAN[0] + a + aslant * m).sin()).sum::<f32>();
    for n in 0..TRIED {
        let (u, m) = (d.within(0.0, SPAN[0]), d.within(0.0, SPAN[1]));
        let grown = if m < ARM {
            // (bare at the heel, a fringe along the arms' ends)
            THICKEST * ((m - 0.05) / 0.5).clamp(0.0, 1.0) * ((clump(u, m) + 0.35) / 1.1).clamp(0.05, 1.0) + if m > 1.8 { 0.12 } else { 0.0 }
        } else {
            let on_shoot = shoots.iter().filter(|s| m - ARM < s[1]).map(|s| {
                let by = (u - s[0]).abs();
                1.0 - by.min(SPAN[0] - by) / 0.16
            });
            2.0 * on_shoot.fold(0.0, f32::max) + 0.5 * (1.0 - (m - ARM) / 0.12).max(0.0)
        };
        let (chance, r, turn, green, light) = (d.next(), d.within(0.055, 0.095), d.within(0.0, TAU), d.next(), d.within(0.80, 1.14));
        if chance < grown {
            // (the later ones lie over the others: lighter)
            let light = light * (0.86 + 0.2 * n as f32 / TRIED as f32);
            let c = GREENS[(green * GREENS.len() as f32) as usize % GREENS.len()];
            on.leaf([u, m.min(SPAN[1] - r - 0.02)], r, turn, c.map(|v| v * light));
        }
    }
    on
}

/// The picture and its smaller copies: widths, heights, texels. A copy has as much leaf as the picture, or a field would
/// thin out with the distance: what is seen of a texel is all or nothing. The smallest have more, the last is all leaf: too green
/// far off rather than bare.
fn levels(wide: usize) -> Vec<(usize, usize, Vec<[f32; 4]>)> {
    let Canvas { size: [mut w, mut h], mut px } = painted(wide);
    let seen = |px: &[[f32; 4]], k: f32| px.iter().filter(|p| p[3] * k > 0.5).count() as f32 / px.len() as f32;
    let first = seen(&px, 1.0);
    let mut out = Vec::new();
    loop {
        let (mut lo, mut hi) = (0.25, 8.0);
        for _ in 0..14 {
            let k = 0.5 * (lo + hi);
            *(if seen(&px, k) > first { &mut hi } else { &mut lo }) = k;
        }
        let k = if out.is_empty() { 1.0 } else { hi };
        out.push((w, h, px.iter().map(|p| [p[0], p[1], p[2], (p[3] * k).min(1.0)]).collect()));
        if w == 1 && h == 1 {
            return out;
        }
        let (nw, nh) = ((w / 2).max(1), (h / 2).max(1));
        let half = |i: usize| {
            let (x, y) = ((w / nw) * (i % nw), (h / nh) * (i / nw));
            let four = [(0, 0), (1, 0), (0, 1), (1, 1)].map(|(a, b)| px[(y + b).min(h - 1) * w + (x + a).min(w - 1)]);
            // (the colour of what is leaf alone)
            let leaf: f32 = four.iter().map(|p| p[3]).sum();
            let mean = |k: usize| if leaf > 0.0 { four.iter().map(|p| p[k] * p[3]).sum::<f32>() / leaf } else { four[0][k] };
            [mean(0), mean(1), mean(2), 0.25 * leaf]
        };
        px = (0..nw * nh).map(half).collect();
        (w, h) = (nw, nh);
    }
}

fn image() -> Image {
    let levels = levels(WIDE);
    // (how much is leaf goes from none to all close about a half: under `AlphaToCoverage` the engine's shadows take all over 0.05)
    let bytes = |px: &[[f32; 4]]| px.iter().flat_map(|p| [p[0], p[1], p[2], 8.0 * (p[3] - 0.5) + 0.5].map(|v| (v.clamp(0.0, 1.0) * 255.0).round() as u8)).collect::<Vec<u8>>();
    let size = Extent3d { width: WIDE as u32, height: WIDE as u32 / 2, depth_or_array_layers: 1 };
    let mut im = Image::new(size, TextureDimension::D2, bytes(&levels[0].2), TextureFormat::Rgba8UnormSrgb, RenderAssetUsages::RENDER_WORLD);
    im.texture_descriptor.mip_level_count = levels.len() as u32;
    im.data = Some(levels.iter().flat_map(|l| bytes(&l.2)).collect());
    im.sampler = ImageSampler::Descriptor(ImageSamplerDescriptor {
        address_mode_u: ImageAddressMode::Repeat,
        mag_filter: ImageFilterMode::Linear,
        min_filter: ImageFilterMode::Linear,
        mipmap_filter: ImageFilterMode::Linear,
        anisotropy_clamp: 4,
        ..default()
    });
    im
}

/// How the leaves' edges are cut: smoothed with every other edge where the camera smooths them, and hard where it does not (there the
/// engine draws `AlphaToCoverage` leaves black and glaring).
pub(crate) fn edges(preset: crate::quality::Preset) -> AlphaMode {
    if preset.msaa() == Msaa::Off {
        AlphaMode::Mask(0.5)
    } else {
        AlphaMode::AlphaToCoverage
    }
}

pub(crate) fn material(images: &mut Assets<Image>) -> StandardMaterial {
    StandardMaterial {
        base_color: Color::WHITE,
        base_color_texture: Some(images.add(image())),
        perceptual_roughness: 0.9,
        // (little sheen: a panel seen along its face towards the sun is all of one angle, and would shine white as no canopy does)
        reflectance: 0.1,
        alpha_mode: AlphaMode::Mask(0.5),
        cull_mode: None,
        double_sided: true,
        ..default()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::quality::Preset;

    fn shown(px: &[[f32; 4]]) -> f32 {
        px.iter().filter(|p| p[3] > 0.5).count() as f32 / px.len() as f32
    }

    /// Somewhat under a quarter of the picture is leaf and cane, and its smaller copies have as much: a field far off is no
    /// thinner than one near by.
    #[test]
    fn as_much_is_leaf_in_every_copy() {
        let all = levels(WIDE);
        assert_eq!((all[0].0, all[0].1, all.last().unwrap().0, all.last().unwrap().1), (WIDE, WIDE / 2, 1, 1));
        let first = shown(&all[0].2);
        assert!((0.20..0.26).contains(&first), "{first}");
        for (w, h, px) in all.iter().filter(|l| l.1 >= 16) {
            assert!((shown(px) - first).abs() < 0.02, "{w} by {h}: {} for {first}", shown(px));
        }
    }

    /// Along the row the picture goes on where it ends; at the heel and at the shoots' tips there is nothing to cut.
    #[test]
    fn the_picture_repeats_along_the_row() {
        let (w, h, px) = levels(WIDE).swap_remove(0);
        let differ = |a: usize, b: usize| (0..h).filter(|y| (px[y * w + a][3] > 0.5) != (px[y * w + b][3] > 0.5)).count();
        let inside = (0..w - 1).map(|x| differ(x, x + 1)).max().unwrap();
        assert!(differ(w - 1, 0) <= inside, "{} at the seam, {inside} at most inside", differ(w - 1, 0));
        assert!((0..w).all(|x| px[(h - 1) * w + x][3] == 0.0));
    }

    /// The leaves are of many greens: no one of them has more than a fifth.
    #[test]
    fn the_green_is_uneven() {
        let (_, _, px) = levels(WIDE).swap_remove(0);
        let mut n = std::collections::HashMap::new();
        for p in px.iter().filter(|p| p[3] > 0.5) {
            *n.entry([0, 1, 2].map(|k| (p[k] * 16.0) as i32)).or_insert(0usize) += 1;
        }
        let all: usize = n.values().sum();
        assert!(n.len() > 20 && n.values().all(|v| 5 * v < all), "{} tones", n.len());
    }

    /// The leaves are drawn as far as the trees and shade as they do, under either sky.
    #[test]
    fn leaves_are_drawn_and_shade_as_trees() {
        for p in Preset::ALL {
            assert_eq!(p.range(LAYER_LEAVES), p.range(3));
            for sky in [false, true] {
                assert_eq!(crate::stream::chunk_casts(LAYER_LEAVES, p, sky), crate::stream::chunk_casts(3, p, sky));
            }
        }
        assert!(crate::stream::surface(LAYER_LEAVES) == crate::stream::Surface::Leaves && crate::stream::layer_group(LAYER_LEAVES) == LAYER_LEAVES);
    }

    #[test]
    fn edges_are_smoothed_where_the_camera_smooths_them() {
        for p in Preset::ALL {
            assert_eq!(edges(p) == AlphaMode::Mask(0.5), p.msaa() == Msaa::Off);
        }
        assert_eq!(edges(Preset::Low), AlphaMode::Mask(0.5));
    }

    #[test]
    fn the_material_is_seen_through_and_from_both_sides() {
        let mut images = Assets::<Image>::default();
        let m = material(&mut images);
        assert!(m.alpha_mode == AlphaMode::Mask(0.5) && m.double_sided && m.cull_mode.is_none());
        let im = images.get(m.base_color_texture.as_ref().unwrap()).unwrap();
        assert_eq!((im.texture_descriptor.size.width as usize, im.texture_descriptor.mip_level_count), (WIDE, WIDE.ilog2() + 1));
        assert_eq!(im.data.as_ref().unwrap().len(), 4 * levels(WIDE).iter().map(|l| l.0 * l.1).sum::<usize>());
    }
}
